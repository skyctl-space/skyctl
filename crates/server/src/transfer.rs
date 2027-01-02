//! Copying and moving recordings between storage devices: one checked job on a worker thread of its own (ADR 0096).
//!
//! The job is not in the engine: it is file I/O, never touches the camera or the mount, and asks the engine's status (through `busy`) before every
//! block whether something records. One job at a time. Every file is written to a hidden part file, flushed, dropped from the page cache, read back
//! from the drive and compared (BLAKE3 and size) with what was read from the source; only then is it renamed into place, and only when
//! every file of a unit is checked does a move delete that unit's source files. The journal is on the box (the state folder), never on a drive.

use crate::devices::{rounded, Device, Identity};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

const BLOCK: usize = 8 * 1024 * 1024;
const PLAN_TTL: Duration = Duration::from_secs(600);
const PLAN_MAX: usize = 16;
const HISTORY: usize = 20;
/// Same-size files that already sit on the destination are compared while planning up to this many bytes; the rest is decided by the job.
const PLAN_COMPARE_BUDGET: u64 = 512 * 1024 * 1024;
const PART_SUFFIX: &str = ".skyctl-part";
/// A log written this recently is taken to be open.
const OPEN_LOG_SECS: u64 = 600;

pub type DeviceSource = Arc<dyn Fn() -> Vec<Device> + Send + Sync>;
pub type BusyFn = Arc<dyn Fn() -> bool + Send + Sync>;
pub type EventSink = Arc<dyn Fn(&str, Value) + Send + Sync>;
pub type GuardFn = Arc<dyn Fn(&Path) -> bool + Send + Sync>;

/// What the job needs from the rest of the server.
#[derive(Clone)]
pub struct Env {
    pub devices: DeviceSource,
    pub busy: BusyFn,
    pub sink: EventSink,
    /// A path that belongs to the box itself (never copied).
    pub protected: GuardFn,
    /// The settings file: its folder is the state folder, where the journal is, and the calibration pins are read from it.
    pub config_file: PathBuf,
}

/// Test hooks: a fault at a point of the copy. Empty in production.
#[derive(Default, Clone)]
pub struct Hooks {
    /// Called before every block written to the destination; an error is the error of that write.
    pub on_write: Option<Arc<dyn Fn(&str, u64) -> Option<std::io::Error> + Send + Sync>>,
    /// Called after a file was written and flushed, before it is read back (a test changes the file here).
    pub after_flush: Option<Arc<dyn Fn(&Path) + Send + Sync>>,
}

// ---- the job as it is journalled and shown ----

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DevRef {
    pub id: String,
    pub label: String,
    pub identity: Identity,
    /// The SkyCtl folder, relative to the mount.
    pub root_rel: String,
    pub fstype: Option<String>,
    pub max_file_bytes: Option<u64>,
    pub cluster: u64,
    pub reserve_bytes: u64,
}

impl DevRef {
    fn of(d: &Device) -> DevRef {
        DevRef { id: d.id.clone(), label: d.label.clone(), identity: d.identity.clone(), root_rel: d.root_rel(), fstype: d.fstype.clone(), max_file_bytes: d.max_file_bytes, cluster: d.cluster, reserve_bytes: d.reserve_bytes }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileJ {
    pub rel: String,
    pub size: u64,
    pub mtime: u64,
    /// `waiting`, `copying`, `flushing`, `checking`, `checked`, `skipped` (identical on the destination), `failed`, `refused`, `changed`.
    pub state: String,
    pub hash: Option<String>,
    #[serde(default)]
    pub bytes_done: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl FileJ {
    fn terminal(&self) -> bool {
        matches!(self.state.as_str(), "checked" | "skipped" | "failed" | "refused" | "changed")
    }
    fn good(&self) -> bool {
        matches!(self.state.as_str(), "checked" | "skipped")
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UnitJ {
    pub name: String,
    /// `recording`, `stack`, `master`, `logs`, `folder`.
    pub kind: String,
    /// A copy is all this unit ever gets (logs, darks and flats).
    pub keep_source: bool,
    pub files: Vec<FileJ>,
    #[serde(default)]
    pub source_deleted: bool,
    /// The stacker's entries of this unit (a stack): added to the destination's manifest, and taken out of the source's by a move.
    #[serde(default)]
    pub entries: Vec<Value>,
    #[serde(default)]
    pub manifest_added: bool,
    #[serde(default)]
    pub manifest_removed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
}

impl UnitJ {
    fn bytes(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    /// `copy` or `move`.
    pub op: String,
    /// `running`, `paused`, `interrupted`, `done`, `done_with_problems`, `cancelled`, `failed`.
    pub state: String,
    /// `recording`, `device_gone`, `read_only`, `full`, `restart`, `identity_changed` while paused or interrupted.
    pub reason: Option<String>,
    /// Which drive the reason is about (its label).
    pub reason_label: Option<String>,
    pub from: DevRef,
    pub to: DevRef,
    pub units: Vec<UnitJ>,
    pub started_unix: f64,
    pub ended_unix: Option<f64>,
    pub error: Option<String>,
    /// The record written on the destination (relative to its SkyCtl folder).
    pub record: Option<String>,
    /// Darks and flats pinned by path that the destination holds, after a library copy for a changed capture drive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repointed: Option<Value>,
    /// The capture drive's library copy that follows a change of capture drive.
    #[serde(default)]
    pub library_copy: bool,
    #[serde(default)]
    pub skipped: Vec<Value>,
    #[serde(default)]
    pub rate_bytes_s: f64,
}

impl Job {
    fn active(&self) -> bool {
        matches!(self.state.as_str(), "running" | "paused" | "interrupted")
    }
    fn bytes_total(&self) -> u64 {
        self.units.iter().map(UnitJ::bytes).sum()
    }
    fn bytes_done(&self) -> u64 {
        self.units.iter().flat_map(|u| &u.files).map(|f| if f.good() { f.size } else { f.bytes_done.min(f.size) }).sum()
    }
    fn files_total(&self) -> usize {
        self.units.iter().map(|u| u.files.len()).sum()
    }
    fn files_checked(&self) -> usize {
        self.units.iter().flat_map(|u| &u.files).filter(|f| f.good()).count()
    }
    fn problems(&self) -> usize {
        self.units.iter().flat_map(|u| &u.files).filter(|f| matches!(f.state.as_str(), "failed" | "refused" | "changed")).count()
    }
    fn eta_s(&self) -> Option<u64> {
        (self.state == "running" && self.rate_bytes_s > 1.0).then(|| ((self.bytes_total().saturating_sub(self.bytes_done())) as f64 / self.rate_bytes_s) as u64)
    }
    /// The small object of `status.transfer`.
    pub fn status_json(&self) -> Value {
        json!({
            "id": self.id, "op": self.op, "state": self.state, "reason_key": self.reason, "reason_label": self.reason_label,
            "from_label": self.from.label, "to_label": self.to.label,
            "bytes_done": self.bytes_done(), "bytes_total": self.bytes_total(),
            "files_checked": self.files_checked(), "files_total": self.files_total(),
            "rate_bytes_s": self.rate_bytes_s as u64, "eta_s": self.eta_s(),
        })
    }
    fn full_json(&self) -> Value {
        let mut v = self.status_json();
        v["error"] = json!(self.error);
        v["started_unix"] = json!(self.started_unix);
        v["ended_unix"] = json!(self.ended_unix);
        v["record"] = json!(self.record);
        v["problems"] = json!(self.problems());
        v["skipped"] = json!(self.skipped);
        v["repointed"] = json!(self.repointed);
        v["library_copy"] = json!(self.library_copy);
        v["from"] = json!({ "device": self.from.id, "label": self.from.label });
        v["to"] = json!({ "device": self.to.id, "label": self.to.label });
        v["units"] = Value::Array(
            self.units
                .iter()
                .map(|u| {
                    let state = if u.refused.is_some() { "refused" } else if u.files.iter().any(|f| f.state == "failed") { "failed" } else if u.source_deleted { "moved" } else if u.files.iter().all(FileJ::good) { "checked" } else if u.files.iter().any(|f| matches!(f.state.as_str(), "copying" | "flushing" | "checking")) { "copying" } else { "waiting" };
                    let busy = u.files.iter().find(|f| matches!(f.state.as_str(), "copying" | "flushing" | "checking"));
                    json!({
                        "name": u.name, "kind": u.kind, "state": state, "files": u.files.len(), "bytes": u.bytes(),
                        "file_state": busy.map(|f| f.state.clone()), "file_percent": busy.map(|f| if f.size == 0 { 100 } else { f.bytes_done * 100 / f.size }),
                        "refused": u.refused, "keep_source": u.keep_source,
                    })
                })
                .collect(),
        );
        v["files"] = Value::Array(
            self.units
                .iter()
                .filter(|u| u.files.iter().any(|f| matches!(f.state.as_str(), "failed" | "refused" | "changed")))
                .flat_map(|u| u.files.iter().filter(|f| matches!(f.state.as_str(), "failed" | "refused" | "changed")).map(|f| json!({ "path": f.rel, "state": f.state, "note": f.note })))
                .collect(),
        );
        v
    }
}

// ---- errors for the routes ----

#[derive(Debug)]
pub struct ApiErr {
    pub status: u16,
    pub key: &'static str,
    pub params: Vec<(&'static str, String)>,
}

impl ApiErr {
    fn new(status: u16, key: &'static str) -> ApiErr {
        ApiErr { status, key, params: vec![] }
    }
    fn with(mut self, k: &'static str, v: impl Into<String>) -> ApiErr {
        self.params.push((k, v.into()));
        self
    }
    /// The English text (remembering its key for `error_body`).
    pub fn text(&self) -> String {
        crate::msg::keyed(self.key, &self.params.iter().map(|(k, v)| (*k, v.clone())).collect::<Vec<_>>())
    }
}

#[derive(Deserialize)]
pub struct FromSide {
    pub device: String,
    #[serde(default)]
    pub paths: Vec<String>,
}
#[derive(Deserialize)]
pub struct ToSide {
    pub device: String,
}
fn yes() -> bool {
    true
}
#[derive(Deserialize)]
pub struct PlanReq {
    pub op: String,
    pub from: FromSide,
    pub to: ToSide,
    #[serde(default = "yes")]
    pub with_stacks: bool,
    #[serde(default = "yes")]
    pub with_calibration: bool,
}

struct Planned {
    job: Job,
    needed: u64,
    at: Instant,
}

enum Fail {
    Cancelled,
    /// A problem that pauses: the reason, and which drive (`from` or `to`).
    Pause(&'static str, &'static str),
    Hard(String),
}

#[derive(Default)]
struct Inner {
    job: Option<Job>,
    plans: BTreeMap<String, Planned>,
    history: Vec<Job>,
    worker: bool,
    resume: bool,
    cancel: bool,
    /// When the paused-for-recording pause began (not counted in the rate).
    sample: Option<(Instant, u64)>,
}

pub struct Hub {
    env: Env,
    dir: PathBuf,
    block: usize,
    pub hooks: Mutex<Hooks>,
    inner: Mutex<Inner>,
    cv: Condvar,
    ready: AtomicBool,
}

// ---- the registry, so that the status of any caller can find the hub of its state folder ----

fn registry() -> &'static Mutex<BTreeMap<PathBuf, Arc<Hub>>> {
    static R: OnceLock<Mutex<BTreeMap<PathBuf, Arc<Hub>>>> = OnceLock::new();
    R.get_or_init(Default::default)
}

/// Makes (or returns) the hub of the state folder of `config_file`. The first call decides the environment.
pub fn attach(env: Env) -> Arc<Hub> {
    let key = env.config_file.clone();
    let mut r = registry().lock().unwrap();
    if let Some(h) = r.get(&key) {
        return h.clone();
    }
    let h = Hub::new(env, BLOCK);
    r.insert(key, h.clone());
    h
}

/// The hub of this settings file, if one was attached.
pub fn hub_for(config_file: &Path) -> Option<Arc<Hub>> {
    registry().lock().ok()?.get(config_file).cloned()
}

/// Puts `transfer` into a status.
pub fn stamp(s: &mut crate::status::Status, config_file: &Path) {
    s.transfer = hub_for(config_file).and_then(|h| h.status_json());
}

fn now_unix() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

fn mtime_secs(md: &std::fs::Metadata) -> u64 {
    md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0)
}

fn new_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    format!("tr{:010x}", h.finish() & 0xff_ffff_ffff)
}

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

fn part_name(name: &str, job: &str) -> String {
    format!(".{name}.{job}{PART_SUFFIX}")
}

fn is_part(name: &str) -> bool {
    name.ends_with(PART_SUFFIX)
}

/// The stem that a recording and its notes share: `burst_001.ser`, `burst_001.json` and `burst_001_part2.ser` are one recording; `x_master.fits` and
/// `x_master.json` one master.
pub fn group_key(name: &str) -> String {
    let mut s = name.to_string();
    for _ in 0..2 {
        if let Some((stem, ext)) = s.rsplit_once('.') {
            if matches!(ext.to_ascii_lowercase().as_str(), "ser" | "fits" | "fit" | "json" | "jsonl" | "jpg" | "jpeg" | "png" | "txt" | "log" | "tif" | "tiff") {
                s = stem.to_string();
            }
        }
    }
    if let Some(i) = s.rfind("_part") {
        if s[i + 5..].chars().all(|c| c.is_ascii_digit()) && s.len() > i + 5 {
            s.truncate(i);
        }
    }
    s.strip_suffix("_master").map(str::to_string).unwrap_or(s)
}

fn kind_of_rel(rel: &str) -> &'static str {
    match rel.split('/').next().unwrap_or("") {
        "stacks" => "stack",
        "calibration" => "master",
        "logs" => "logs",
        _ => "recording",
    }
}

/// How a failed write or read is told apart: the drive is full, read-only, gone, or something else.
fn classify(e: &std::io::Error, which: &'static str) -> Fail {
    use std::io::ErrorKind as K;
    match e.raw_os_error() {
        #[cfg(unix)]
        Some(code) if code == libc::ENOSPC || code == libc::EDQUOT => return Fail::Pause("full", which),
        #[cfg(unix)]
        Some(code) if code == libc::EROFS => return Fail::Pause("read_only", which),
        #[cfg(unix)]
        Some(code) if code == libc::EIO || code == libc::ENODEV || code == libc::ENXIO || code == libc::ESTALE || code == libc::ENOTCONN || code == libc::ESHUTDOWN => return Fail::Pause("device_gone", which),
        _ => {}
    }
    match e.kind() {
        K::NotFound | K::BrokenPipe | K::NotConnected => Fail::Pause("device_gone", which),
        _ => Fail::Hard(e.to_string()),
    }
}

fn hash_stream(mut r: impl std::io::Read, block: usize, mut each: impl FnMut() -> Result<(), Fail>) -> Result<(String, u64), Fail> {
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0u8; block];
    let mut n = 0u64;
    loop {
        each()?;
        let k = r.read(&mut buf).map_err(|e| classify(&e, "to"))?;
        if k == 0 {
            break;
        }
        h.update(&buf[..k]);
        n += k as u64;
    }
    Ok((h.finalize().to_hex().to_string(), n))
}

fn sync_dir(p: &Path) {
    #[cfg(unix)]
    if let Ok(f) = std::fs::File::open(p) {
        let _ = f.sync_all();
    }
    let _ = p;
}

#[cfg(target_os = "linux")]
fn drop_cache(f: &std::fs::File) {
    use std::os::unix::io::AsRawFd;
    unsafe { libc::posix_fadvise(f.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED) };
}
#[cfg(not(target_os = "linux"))]
fn drop_cache(_f: &std::fs::File) {}

/// Renames without replacing what is there: `RENAME_NOREPLACE` where the kernel and the filesystem have it, otherwise a check then the rename (the job
/// is the only writer of that folder while it runs).
fn rename_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::ffi::OsStrExt;
        let (a, b) = (std::ffi::CString::new(from.as_os_str().as_bytes())?, std::ffi::CString::new(to.as_os_str().as_bytes())?);
        let r = unsafe { libc::syscall(libc::SYS_renameat2, libc::AT_FDCWD, a.as_ptr(), libc::AT_FDCWD, b.as_ptr(), 1u32 /* RENAME_NOREPLACE */) };
        if r == 0 {
            return Ok(());
        }
        let e = std::io::Error::last_os_error();
        if !matches!(e.raw_os_error(), Some(libc::EINVAL) | Some(libc::ENOSYS)) {
            return Err(e);
        }
    }
    if std::fs::symlink_metadata(to).is_ok() {
        return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists));
    }
    std::fs::rename(from, to)
}

/// Bytes in words, for the English text of a check (the page formats the numbers itself).
pub fn human(b: u64) -> String {
    let f = b as f64;
    if f >= 1e9 { format!("{:.1} GB", f / 1e9) } else if f >= 1e6 { format!("{:.0} MB", f / 1e6) } else { format!("{b} bytes") }
}

fn local_stamp() -> String {
    let n = chrono::Local::now();
    n.format("%Y-%m-%d_%H%M%S").to_string()
}

// ---- the hub ----

impl Hub {
    pub fn new(env: Env, block: usize) -> Arc<Hub> {
        let dir = env.config_file.parent().map(|p| p.join("transfer")).unwrap_or_else(|| PathBuf::from("transfer"));
        let h = Arc::new(Hub { env, dir, block: block.max(1), hooks: Mutex::new(Hooks::default()), inner: Mutex::new(Inner::default()), cv: Condvar::new(), ready: AtomicBool::new(false) });
        h.load();
        h.ready.store(true, Ordering::SeqCst);
        h
    }

    fn event(&self, name: &str, detail: Value) {
        (self.env.sink)(name, detail);
    }

    /// Reads the journals: a job that was running or paused is `interrupted` and waits for Resume; the finished ones are the history.
    fn load(&self) {
        let _ = std::fs::create_dir_all(&self.dir);
        let mut jobs: Vec<Job> = std::fs::read_dir(&self.dir)
            .map(|rd| rd.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "json")).filter_map(|e| std::fs::read_to_string(e.path()).ok()).filter_map(|t| serde_json::from_str::<Job>(&t).ok()).collect())
            .unwrap_or_default();
        jobs.sort_by(|a, b| b.started_unix.partial_cmp(&a.started_unix).unwrap_or(std::cmp::Ordering::Equal));
        let mut g = self.inner.lock().unwrap();
        for mut j in jobs {
            if j.active() {
                if g.job.is_some() {
                    // a second unfinished journal (it should not exist): not resumable
                    j.state = "cancelled".into();
                    j.ended_unix = Some(now_unix());
                    self.persist(&j);
                    g.history.push(j);
                    continue;
                }
                j.state = "interrupted".into();
                j.reason = Some("restart".into());
                j.reason_label = None;
                self.persist(&j);
                self.event("transfer_interrupted", json!({ "job": j.id, "op": j.op }));
                g.job = Some(j);
            } else {
                g.history.push(j);
            }
        }
        for old in g.history.iter().skip(HISTORY) {
            let _ = std::fs::remove_file(self.dir.join(format!("{}.json", old.id)));
        }
        g.history.truncate(HISTORY);
    }

    fn persist(&self, j: &Job) {
        let _ = std::fs::create_dir_all(&self.dir);
        let path = self.dir.join(format!("{}.json", j.id));
        let tmp = self.dir.join(format!("{}.tmp", j.id));
        let Ok(bytes) = serde_json::to_vec(j) else { return };
        let ok = (|| -> std::io::Result<()> {
            use std::io::Write;
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(&bytes)?;
            f.sync_all()?;
            std::fs::rename(&tmp, &path)
        })();
        if let Err(e) = ok {
            log::warn!("transfer: the journal could not be written: {e}");
        }
    }

    fn with_job<R>(&self, f: impl FnOnce(&mut Job) -> R) -> Option<R> {
        let mut g = self.inner.lock().unwrap();
        g.job.as_mut().map(f)
    }

    /// Changes the job and writes the journal.
    fn change<R>(&self, f: impl FnOnce(&mut Job) -> R) -> Option<R> {
        let mut g = self.inner.lock().unwrap();
        let r = g.job.as_mut().map(f);
        if let Some(j) = g.job.as_ref() {
            self.persist(j);
        }
        r
    }

    /// `status.transfer`: null when there is no job.
    pub fn status_json(&self) -> Option<Value> {
        let g = self.inner.lock().ok()?;
        g.job.as_ref().map(Job::status_json).or_else(|| g.history.first().filter(|j| now_unix() - j.ended_unix.unwrap_or(0.0) < 300.0).map(Job::status_json))
    }

    /// `GET /api/transfer`.
    pub fn list_json(&self) -> Value {
        let g = self.inner.lock().unwrap();
        json!({
            "job": g.job.as_ref().map(Job::full_json),
            "last": g.history.iter().map(Job::full_json).collect::<Vec<_>>(),
        })
    }

    /// The ids of the drives a job holds now.
    pub fn busy_devices(&self) -> Vec<String> {
        let g = self.inner.lock().unwrap();
        g.job.as_ref().filter(|j| j.active()).map(|j| vec![j.from.id.clone(), j.to.id.clone()]).unwrap_or_default()
    }

    // ---- the plan ----

    /// What a copy or move would do, and whether it can be started. Changes nothing on any drive.
    pub fn plan(&self, req: PlanReq) -> Result<Value, ApiErr> {
        if req.op != "copy" && req.op != "move" {
            return Err(ApiErr::new(400, "error.transfer.bad_op"));
        }
        if req.from.paths.is_empty() {
            return Err(ApiErr::new(400, "error.transfer.nothing_chosen"));
        }
        if req.from.device == req.to.device {
            return Err(ApiErr::new(400, "error.transfer.same_device"));
        }
        let devices = (self.env.devices)();
        let find = |id: &str| devices.iter().find(|d| d.id == id).cloned();
        let (Some(src), Some(dst)) = (find(&req.from.device), find(&req.to.device)) else { return Err(ApiErr::new(404, "error.transfer.unknown_device")) };
        for d in [&src, &dst] {
            if d.duplicate_id {
                return Err(ApiErr::new(409, "transfer.refuse.same_id").with("id", d.id.clone()));
            }
        }
        let mut checks: Vec<Value> = vec![];
        let mut block = false;
        fn check(key: &str, level: &str, params: Vec<(&str, String)>, checks: &mut Vec<Value>) {
            let text = crate::msg::render(key, &params);
            checks.push(json!({ "key": key, "level": level, "params": crate::msg::params_object(&params), "text": text }));
        }
        // the destination's folder: its own, per the folder rule (a drive that has `rustflare/` keeps it) // rustflare-legacy
        let dst_root = dst.root.clone();
        let lands = dst_root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();

        let busy = (self.env.busy)();
        if busy {
            block = true;
            check("transfer.check.recording", "block", vec![], &mut checks);
        } else {
            check("transfer.check.idle", "ok", vec![], &mut checks);
        }
        if dst.read_only || dst.problem.is_some() {
            block = true;
            check("transfer.check.read_only", "block", vec![("drive", dst.label.clone())], &mut checks);
        }
        let units_out = self.collect_units(&src, &dst, &dst_root, &req, now_unix())?;
        let CollectOut { mut units, refused, skipped, needed } = units_out;
        // order: recordings first, their stacks, the masters, the logs
        let rank = |k: &str| match k { "recording" | "folder" => 0, "stack" => 1, "master" => 2, _ => 3 };
        units.sort_by_key(|u| rank(&u.kind));
        let bytes: u64 = units.iter().map(UnitJ::bytes).sum();
        let files: usize = units.iter().map(|u| u.files.len()).sum();
        let free = dst.free.unwrap_or(0);
        let margin = (needed / 100).max(256 * 1024 * 1024).min(needed.max(256 * 1024 * 1024));
        let reserve = dst.reserve_bytes;
        let required = needed.saturating_add(margin).saturating_add(reserve);
        let free_after = free.saturating_sub(needed);
        if units.is_empty() {
            block = true;
            check("transfer.check.nothing", "block", vec![], &mut checks);
        }
        if free < required && needed > 0 {
            block = true;
            check("transfer.check.room", "block", vec![("needed", human(needed)), ("free", human(free))], &mut checks);
        } else {
            check("transfer.check.room_ok", "ok", vec![("needed", human(needed)), ("free", human(free)), ("after", human(free_after))], &mut checks);
        }
        check("transfer.check.lands", "ok", vec![("folder", lands.clone()), ("drive", dst.label.clone())], &mut checks);
        if !refused.is_empty() || !skipped.is_empty() {
            check("transfer.check.clashes", "warn", vec![("skipped", skipped.len().to_string()), ("refused", refused.len().to_string())], &mut checks);
        } else {
            check("transfer.check.no_clashes", "ok", vec![], &mut checks);
        }
        if req.op == "move" {
            check("transfer.check.verify_move", "ok", vec![], &mut checks);
        }
        let rate = 30.0 * 1_000_000.0 / 1.5;
        let estimate_s = (bytes as f64 / rate).ceil() as u64;
        check("transfer.check.estimate", "ok", vec![("files", files.to_string()), ("minutes", (estimate_s / 60).max(1).to_string())], &mut checks);

        let job = Job {
            id: new_id(),
            op: req.op.clone(),
            state: "planned".into(),
            reason: None,
            reason_label: None,
            from: DevRef::of(&src),
            to: DevRef { root_rel: dst.root_rel(), ..DevRef::of(&dst) },
            units,
            started_unix: 0.0,
            ended_unix: None,
            error: None,
            record: None,
            repointed: None,
            library_copy: false,
            skipped: skipped.clone(),
            rate_bytes_s: 0.0,
        };
        let unit_json: Vec<Value> = job.units.iter().map(|u| json!({ "name": u.name, "kind": u.kind, "files": u.files.len(), "bytes": u.bytes(), "keep_source": u.keep_source })).collect();
        let token = new_token();
        {
            let mut g = self.inner.lock().unwrap();
            g.plans.retain(|_, p| p.at.elapsed() < PLAN_TTL);
            while g.plans.len() >= PLAN_MAX {
                let Some(k) = g.plans.iter().min_by_key(|(_, p)| p.at).map(|(k, _)| k.clone()) else { break };
                g.plans.remove(&k);
            }
            g.plans.insert(token.clone(), Planned { job, needed, at: Instant::now() });
        }
        self.event("transfer_planned", json!({ "op": req.op, "from": src.id, "to": dst.id, "files": files, "bytes": bytes }));
        Ok(json!({
            "token": token, "op": req.op, "units": unit_json, "files": files, "bytes": bytes, "needed_bytes": needed, "free": free, "free_after": free_after,
            "reserve_bytes": reserve, "lands_in": lands, "skipped": skipped, "refused": refused, "checks": checks, "estimate_s": estimate_s, "can_start": !block,
            "from": { "device": src.id, "label": src.label }, "to": { "device": dst.id, "label": dst.label },
        }))
    }

    fn collect_units(&self, src: &Device, dst: &Device, dst_root: &Path, req: &PlanReq, now: f64) -> Result<CollectOut, ApiErr> {
        let src_root = src.root.clone();
        let mut files: BTreeMap<String, (u64, u64)> = BTreeMap::new(); // rel -> (size, mtime)
        let mut skipped: Vec<Value> = vec![];
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let mut tops: Vec<String> = vec![];
        for p in &req.from.paths {
            let rel = p.trim_matches('/').to_string();
            if rel.is_empty() || !crate::devices::rel_is_plain(&rel) {
                return Err(ApiErr::new(400, "error.transfer.bad_path"));
            }
            let full = crate::devices::path_under(&src_root, &rel).map_err(|_| ApiErr::new(400, "error.transfer.bad_path"))?;
            if (self.env.protected)(&full) {
                return Err(ApiErr::new(400, "error.transfer.bad_path"));
            }
            if std::fs::symlink_metadata(&full).is_err() {
                return Err(ApiErr::new(404, "error.transfer.missing_path").with("path", rel));
            }
            tops.push(rel);
        }
        let is_capture_drive = src.capture;
        for rel in &tops {
            walk(&src_root.join(rel), rel, &mut |frel, md| {
                if frel.starts_with("logs/") && is_capture_drive {
                    let open = frel.split('/').nth(1) == Some(today.as_str()) || now - mtime_secs(md) as f64 <= OPEN_LOG_SECS as f64;
                    if open {
                        skipped.push(json!({ "path": frel, "reason_key": "transfer.skip.open_log" }));
                        return;
                    }
                }
                files.insert(frel.to_string(), (md.len(), mtime_secs(md)));
            });
        }
        let mut units = group_units(&files, req.op == "move");
        // stacks that go with the recordings, and the masters their catalogs name
        let recording_files: BTreeSet<String> = units.iter().filter(|u| u.kind == "recording").flat_map(|u| u.files.iter().map(|f| f.rel.clone())).collect();
        let have: BTreeSet<String> = units.iter().flat_map(|u| u.files.iter().map(|f| f.rel.clone())).collect();
        if req.with_stacks && !recording_files.is_empty() {
            let stacks = src_root.join("stacks");
            let mut found: BTreeMap<String, (BTreeMap<String, (u64, u64)>, Vec<Value>)> = BTreeMap::new();
            for e in skyctl_stack::session::manifest_values(&stacks) {
                let (Some(source), Some(output)) = (e["source"].as_str(), e["output"].as_str()) else { continue };
                if !recording_files.contains(source) || !crate::devices::rel_is_plain(output) {
                    continue;
                }
                let out_rel = format!("stacks/{output}");
                let (dir, name) = out_rel.rsplit_once('/').map(|(d, n)| (d.to_string(), n.to_string())).unwrap_or_default();
                let key = group_key(&name);
                let entry = found.entry(format!("{dir}/{key}")).or_default();
                if let Ok(rd) = std::fs::read_dir(src_root.join(&dir)) {
                    for f in rd.flatten() {
                        let fname = f.file_name().to_string_lossy().to_string();
                        if is_part(&fname) || group_key(&fname) != key || fname.starts_with('.') || fname.starts_with("manifest.") {
                            continue;
                        }
                        let Ok(md) = f.metadata() else { continue };
                        if md.is_file() {
                            entry.0.insert(format!("{dir}/{fname}"), (md.len(), mtime_secs(&md)));
                        }
                    }
                }
                entry.1.push(e);
            }
            for (name, (fs, entries)) in found {
                let fs: BTreeMap<_, _> = fs.into_iter().filter(|(r, _)| !have.contains(r)).collect();
                if fs.is_empty() {
                    continue;
                }
                let mut u = unit_of(name, "stack", &fs, req.op == "move");
                u.entries = entries;
                units.push(u);
            }
        }
        if req.with_calibration {
            let mut wanted: BTreeSet<String> = BTreeSet::new();
            let dirs: BTreeSet<String> = units.iter().filter(|u| u.kind == "recording").flat_map(|u| u.files.iter().filter_map(|f| f.rel.rsplit_once('/').map(|(d, _)| d.to_string()))).collect();
            for d in dirs {
                if let Ok(t) = std::fs::read_to_string(src_root.join(&d).join("catalog.json")) {
                    if let Ok(v) = serde_json::from_str::<Value>(&t) {
                        calibration_paths(&v, &mut wanted);
                    }
                }
            }
            let have: BTreeSet<String> = units.iter().flat_map(|u| u.files.iter().map(|f| f.rel.clone())).collect();
            let mut found: BTreeMap<String, BTreeMap<String, (u64, u64)>> = BTreeMap::new();
            for w in wanted {
                let Some((dir, name)) = w.rsplit_once('/') else { continue };
                let key = group_key(name);
                if let Ok(rd) = std::fs::read_dir(src_root.join(dir)) {
                    for f in rd.flatten() {
                        let fname = f.file_name().to_string_lossy().to_string();
                        if is_part(&fname) || fname.starts_with('.') || group_key(&fname) != key {
                            continue;
                        }
                        let Ok(md) = f.metadata() else { continue };
                        let frel = format!("{dir}/{fname}");
                        if md.is_file() && !have.contains(&frel) {
                            found.entry(format!("{dir}/{key}")).or_default().insert(frel, (md.len(), mtime_secs(&md)));
                        }
                    }
                }
            }
            for (name, fs) in found {
                units.push(unit_of(name, "master", &fs, true));
            }
        }
        // what is on the destination already, and what the destination cannot hold
        let mut refused: Vec<Value> = vec![];
        let mut budget = PLAN_COMPARE_BUDGET;
        let mut keep: Vec<UnitJ> = vec![];
        let mut needed = 0u64;
        'unit: for mut u in units {
            for f in &u.files {
                if let Some(max) = dst.max_file_bytes {
                    if f.size > max {
                        refused.push(json!({ "path": f.rel, "reason_key": "transfer.refuse.fat32", "params": { "file": f.rel.rsplit('/').next().unwrap_or(&f.rel), "size": f.size.to_string(), "fs": dst.fstype.clone().unwrap_or_default() } }));
                        continue 'unit;
                    }
                }
                let target = dst_root.join(&f.rel);
                if let Ok(md) = std::fs::symlink_metadata(&target) {
                    if !md.is_file() || md.len() != f.size {
                        refused.push(json!({ "path": f.rel, "reason_key": "transfer.refuse.clash", "params": { "file": f.rel } }));
                        continue 'unit;
                    }
                }
            }
            for f in u.files.iter_mut() {
                let target = dst_root.join(&f.rel);
                if std::fs::symlink_metadata(&target).is_ok() {
                    // the same size: identical only when the contents are, which is read while there is budget; else the job decides
                    if budget >= f.size {
                        budget -= f.size;
                        let a = hash_path(&src_root.join(&f.rel));
                        let b = hash_path(&target);
                        match (a, b) {
                            (Some(a), Some(b)) if a == b => {
                                f.state = "skipped".into();
                                f.hash = Some(a);
                                skipped.push(json!({ "path": f.rel, "reason_key": "transfer.skip.identical" }));
                            }
                            _ => {
                                refused.push(json!({ "path": f.rel, "reason_key": "transfer.refuse.clash", "params": { "file": f.rel } }));
                                continue 'unit;
                            }
                        }
                    }
                }
            }
            needed += u.files.iter().filter(|f| f.state != "skipped").map(|f| rounded(f.size, dst.cluster)).sum::<u64>();
            keep.push(u);
        }
        Ok(CollectOut { units: keep, refused, skipped, needed })
    }

    // ---- starting ----

    /// Starts the planned job. `want` is `copy` or `move`: the route must match the plan.
    pub fn start(self: &Arc<Self>, token: &str, want: &str) -> Result<Value, ApiErr> {
        let planned = {
            let mut g = self.inner.lock().unwrap();
            if g.job.as_ref().is_some_and(Job::active) {
                return Err(ApiErr::new(409, "error.transfer.one_at_a_time"));
            }
            g.plans.retain(|_, p| p.at.elapsed() < PLAN_TTL);
            let Some(p) = g.plans.get(token) else { return Err(ApiErr::new(409, "error.transfer.stale_plan")) };
            if p.job.op != want {
                return Err(ApiErr::new(400, "error.transfer.bad_op"));
            }
            g.plans.remove(token).unwrap()
        };
        if (self.env.busy)() {
            return Err(ApiErr::new(409, "error.transfer.recording"));
        }
        let mut job = planned.job;
        // what runs is what was shown: a source that changed, or a destination that filled, makes the plan stale
        let devices = (self.env.devices)();
        let (Some(src), Some(dst)) = (devices.iter().find(|d| d.id == job.from.id), devices.iter().find(|d| d.id == job.to.id)) else { return Err(ApiErr::new(409, "error.transfer.stale_plan")) };
        if !src.identity.is_same(&job.from.identity) || !dst.identity.is_same(&job.to.identity) || src.duplicate_id || dst.duplicate_id {
            return Err(ApiErr::new(409, "error.transfer.stale_plan"));
        }
        if dst.read_only {
            return Err(ApiErr::new(409, "transfer.paused.read_only").with("drive", dst.label.clone()));
        }
        for u in &job.units {
            for f in &u.files {
                match std::fs::metadata(src.root.join(&f.rel)) {
                    Ok(m) if m.len() == f.size && mtime_secs(&m) == f.mtime => {}
                    _ => return Err(ApiErr::new(409, "error.transfer.stale_plan")),
                }
            }
        }
        let need = planned.needed;
        if need > 0 && dst.free.unwrap_or(0) < need.saturating_add(dst.reserve_bytes) {
            return Err(ApiErr::new(409, "error.transfer.stale_plan"));
        }
        // the destination's folder is made now, by the folder rule: never a second one, never a rename
        let root = dst.mount.join(&job.to.root_rel);
        if std::fs::create_dir_all(&root).is_err() {
            return Err(ApiErr::new(409, "error.transfer.cannot_make_folder").with("drive", dst.label.clone()));
        }
        job.state = "running".into();
        job.started_unix = now_unix();
        let view = job.full_json();
        {
            let mut g = self.inner.lock().unwrap();
            g.cancel = false;
            g.resume = false;
            g.sample = Some((Instant::now(), 0));
            self.persist(&job);
            g.job = Some(job.clone());
            g.worker = true;
        }
        self.event("transfer_started", json!({ "job": job.id, "op": job.op, "from": job.from.id, "to": job.to.id, "files": job.files_total(), "bytes": job.bytes_total() }));
        self.spawn(false);
        Ok(view)
    }

    /// Marks the job as the library copy that follows a change of capture drive.
    pub fn mark_library_copy(&self) {
        self.change(|j| j.library_copy = true);
    }

    fn spawn(self: &Arc<Self>, resumed: bool) {
        let me = self.clone();
        let spawned = std::thread::Builder::new().name("transfer".into()).spawn(move || me.run(resumed));
        if let Err(e) = spawned {
            self.finish_failed(format!("the worker thread could not start: {e}"));
        }
    }

    pub fn cancel(self: &Arc<Self>) -> Result<Value, ApiErr> {
        let (has_worker, id) = {
            let mut g = self.inner.lock().unwrap();
            let Some(j) = g.job.as_ref().filter(|j| j.active()) else { return Err(ApiErr::new(409, "error.transfer.no_job")) };
            let id = j.id.clone();
            g.cancel = true;
            self.cv.notify_all();
            (g.worker, id)
        };
        if !has_worker {
            // an interrupted job has no worker: finish it here
            self.sweep_parts();
            self.finish(|j| j.state = "cancelled".into());
        }
        self.event("transfer_cancelled", json!({ "job": id }));
        Ok(json!({ "ok": true }))
    }

    /// Resume after a pause for a problem or a restart. The drives must be there and be the ones of the plan: else 409 with the reason.
    pub fn resume(self: &Arc<Self>) -> Result<Value, ApiErr> {
        let (reason, spawn) = {
            let g = self.inner.lock().unwrap();
            let Some(j) = g.job.as_ref().filter(|j| matches!(j.state.as_str(), "paused" | "interrupted")) else { return Err(ApiErr::new(409, "error.transfer.nothing_to_resume")) };
            (j.reason.clone(), !g.worker)
        };
        if reason.as_deref() == Some("recording") {
            return Err(ApiErr::new(409, "error.transfer.recording"));
        }
        if (self.env.busy)() {
            return Err(ApiErr::new(409, "error.transfer.recording"));
        }
        if let Err(Fail::Pause(r, which)) = self.resolve_pair().map(|_| ()) {
            let label = self.label_of(which);
            return Err(ApiErr::new(409, if r == "read_only" { "transfer.paused.read_only" } else if r == "identity_changed" { "transfer.paused.identity_changed" } else { "transfer.paused.device_gone" }).with("drive", label));
        }
        {
            let mut g = self.inner.lock().unwrap();
            g.resume = true;
            if spawn {
                g.worker = true;
                g.cancel = false;
                g.sample = Some((Instant::now(), g.job.as_ref().map_or(0, Job::bytes_done)));
            }
            if let Some(j) = g.job.as_mut() {
                if spawn {
                    j.state = "running".into();
                    j.reason = None;
                    j.reason_label = None;
                }
            }
            if let Some(j) = g.job.as_ref() {
                self.persist(j);
            }
            self.cv.notify_all();
        }
        self.event("transfer_resumed", json!({ "job": self.with_job(|j| j.id.clone()) }));
        if spawn {
            self.spawn(true);
        }
        Ok(json!({ "ok": true }))
    }

    fn label_of(&self, which: &str) -> String {
        self.with_job(|j| if which == "from" { j.from.label.clone() } else { j.to.label.clone() }).unwrap_or_default()
    }

    // ---- the worker ----

    fn cancelled(&self) -> bool {
        self.inner.lock().unwrap().cancel
    }

    fn set_state(&self, state: &str, reason: Option<&str>, label: Option<String>) {
        self.change(|j| {
            j.state = state.into();
            j.reason = reason.map(str::to_string);
            j.reason_label = label;
        });
    }

    /// Both drives, by identity: the folder of each as it is now.
    fn resolve_pair(&self) -> Result<(PathBuf, PathBuf), Fail> {
        let (from, to) = self.with_job(|j| (j.from.clone(), j.to.clone())).ok_or_else(|| Fail::Hard("no job".into()))?;
        let devices = (self.env.devices)();
        let one = |r: &DevRef, which: &'static str, write: bool| -> Result<PathBuf, Fail> {
            let Some(d) = devices.iter().find(|d| d.id == r.id) else { return Err(Fail::Pause("device_gone", which)) };
            if d.duplicate_id || !d.identity.is_same(&r.identity) {
                return Err(Fail::Pause("identity_changed", which));
            }
            if !d.mount.is_dir() {
                return Err(Fail::Pause("device_gone", which));
            }
            if write && d.read_only {
                return Err(Fail::Pause("read_only", which));
            }
            Ok(d.mount.join(&r.root_rel))
        };
        Ok((one(&from, "from", false)?, one(&to, "to", true)?))
    }

    /// Waits while something records, writes or stacks: the job carries on by itself afterwards. Called before every block.
    fn gate(&self) -> Result<(), Fail> {
        let mut paused = false;
        loop {
            if self.cancelled() {
                return Err(Fail::Cancelled);
            }
            if (self.env.busy)() {
                if !paused {
                    paused = true;
                    self.set_state("paused", Some("recording"), None);
                    self.event("transfer_paused", json!({ "job": self.with_job(|j| j.id.clone()), "reason": "recording" }));
                }
                let g = self.inner.lock().unwrap();
                let _ = self.cv.wait_timeout(g, Duration::from_millis(50));
                continue;
            }
            if paused {
                self.set_state("running", None, None);
                self.event("transfer_resumed", json!({ "job": self.with_job(|j| j.id.clone()), "after": "recording" }));
                if let Ok(mut g) = self.inner.lock() {
                    let b = g.job.as_ref().map_or(0, Job::bytes_done);
                    g.sample = Some((Instant::now(), b));
                }
            }
            return Ok(());
        }
    }

    /// A problem pauses the job with its reason; this waits for Resume (or a cancel).
    fn pause_wait(&self, reason: &'static str, which: &'static str) -> Result<(), Fail> {
        let label = self.label_of(which);
        // before the state says "paused": a Resume that comes right after it must not be wiped
        self.inner.lock().unwrap().resume = false;
        self.set_state("paused", Some(reason), Some(label));
        self.event("transfer_paused", json!({ "job": self.with_job(|j| j.id.clone()), "reason": reason, "drive": which }));
        let mut g = self.inner.lock().unwrap();
        loop {
            if g.cancel {
                return Err(Fail::Cancelled);
            }
            if g.resume {
                g.resume = false;
                break;
            }
            g = self.cv.wait_timeout(g, Duration::from_millis(100)).unwrap().0;
        }
        drop(g);
        self.set_state("running", None, None);
        if let Ok(mut g) = self.inner.lock() {
            let b = g.job.as_ref().map_or(0, Job::bytes_done);
            g.sample = Some((Instant::now(), b));
        }
        Ok(())
    }

    fn retrying<T>(&self, mut op: impl FnMut() -> Result<T, Fail>) -> Result<T, Fail> {
        loop {
            match op() {
                Err(Fail::Pause(r, w)) => {
                    // an error on the way says the drive is gone; what the drive is now says which problem it really is
                    let (r, w) = match (r, self.resolve_pair()) {
                        ("device_gone", Err(Fail::Pause(r2, w2))) => (r2, w2),
                        other => (other.0, w),
                    };
                    self.pause_wait(r, w)?
                }
                other => return other,
            }
        }
    }

    fn run(self: Arc<Self>, resumed: bool) {
        crate::storage::lower_thread_priority();
        let outcome = (|| -> Result<(), Fail> {
            if resumed {
                self.retrying(|| self.recheck())?;
            }
            let n = self.with_job(|j| j.units.len()).unwrap_or(0);
            for u in 0..n {
                self.retrying(|| self.process_unit(u))?;
            }
            Ok(())
        })();
        match outcome {
            Ok(()) => {
                self.finish(|j| j.state = if j.problems() > 0 { "done_with_problems".into() } else { "done".into() });
            }
            Err(Fail::Cancelled) => {
                self.sweep_parts();
                self.finish(|j| j.state = "cancelled".into());
            }
            Err(Fail::Hard(e)) => self.finish_failed(e),
            Err(Fail::Pause(..)) => unreachable!("a pause is waited out by `retrying`"),
        }
    }

    fn finish_failed(&self, e: String) {
        self.sweep_parts();
        let text = e.clone();
        self.finish(move |j| {
            j.state = "failed".into();
            j.error = Some(text);
        });
        self.event("transfer_failed", json!({ "job": self.with_job(|j| j.id.clone()), "error": e }));
    }

    /// Ends the job: its final state, the record of checksums on the destination, the history, an event.
    fn finish(&self, set: impl FnOnce(&mut Job)) {
        let Some(mut job) = self.with_job(|j| {
            set(j);
            j.ended_unix = Some(now_unix());
            j.reason = None;
            j.clone()
        }) else { return };
        // the record, when the destination is there
        let devices = (self.env.devices)();
        let dst = devices.iter().find(|d| d.id == job.to.id).filter(|d| d.identity.is_same(&job.to.identity));
        let dst_root = dst.map(|d| d.mount.join(&job.to.root_rel));
        if let Some(root) = &dst_root {
            if let Some(rel) = write_record(root, &job) {
                job.record = Some(rel.clone());
                self.with_job(|j| j.record = Some(rel));
            }
        }
        // the active darks and flats are referenced by paths relative to the storage folder, which a copy keeps: check that the copied library holds them
        if job.library_copy && job.state.starts_with("done") {
            if let Some(root) = &dst_root {
                let r = check_pins(&self.env.config_file, root);
                job.repointed = Some(r.clone());
                self.with_job(|j| j.repointed = Some(r));
            }
        }
        self.persist(&job);
        let from_id = job.from.id.clone();
        let bytes = job.bytes_done();
        let name = match job.state.as_str() {
            "cancelled" => "transfer_cancelled",
            "failed" => "transfer_failed",
            _ => "transfer_done",
        };
        if name == "transfer_done" {
            self.event(name, json!({ "job": job.id, "op": job.op, "files": job.files_checked(), "bytes": bytes, "seconds": (now_unix() - job.started_unix) as u64, "skipped": job.skipped.len(), "failed": job.problems() }));
        }
        let mut g = self.inner.lock().unwrap();
        g.worker = false;
        g.cancel = false;
        g.job = None;
        g.history.insert(0, job);
        for old in g.history.iter().skip(HISTORY) {
            let _ = std::fs::remove_file(self.dir.join(format!("{}.json", old.id)));
        }
        g.history.truncate(HISTORY);
        drop(g);
        // the listings of both drives are stale now
        if let Some(root) = dst_root {
            crate::browse::forget_under(&root);
        }
        if let Some(d) = devices.iter().find(|d| d.id == from_id) {
            crate::browse::forget_under(&d.root);
        }
        self.cv.notify_all();
    }

    /// Removes the hidden part files of this job from the destination folders of its files.
    fn sweep_parts(&self) {
        let Ok((_, dst_root)) = self.resolve_pair().or_else(|_| {
            // the source may be gone: only the destination matters here
            let to = self.with_job(|j| j.to.clone()).ok_or(())?;
            let devices = (self.env.devices)();
            devices.iter().find(|d| d.id == to.id).map(|d| (PathBuf::new(), d.mount.join(&to.root_rel))).ok_or(())
        }) else { return };
        let Some((id, dirs)) = self.with_job(|j| (j.id.clone(), j.units.iter().flat_map(|u| u.files.iter().filter_map(|f| f.rel.rsplit_once('/').map(|(d, _)| d.to_string()))).collect::<BTreeSet<_>>())) else { return };
        let tag = format!(".{id}{PART_SUFFIX}");
        for d in dirs {
            if let Ok(rd) = std::fs::read_dir(dst_root.join(&d)) {
                for e in rd.flatten() {
                    let n = e.file_name().to_string_lossy().to_string();
                    if n.starts_with('.') && n.ends_with(&tag) {
                        let _ = std::fs::remove_file(e.path());
                    }
                }
            }
        }
    }

    /// After a restart or a pause: the drives are the planned ones; the part files of this job are removed; every file that was checked and whose
    /// source is not yet deleted is hashed again from the destination (a power cut may have left a FAT or exFAT drive in doubt).
    fn recheck(&self) -> Result<(), Fail> {
        let (_, dst_root) = self.resolve_pair()?;
        self.sweep_parts();
        let work: Vec<(usize, usize, String, Option<String>)> = self
            .with_job(|j| j.units.iter().enumerate().filter(|(_, u)| !u.source_deleted).flat_map(|(ui, u)| u.files.iter().enumerate().filter(|(_, f)| f.state == "checked").map(move |(fi, f)| (ui, fi, f.rel.clone(), f.hash.clone()))).collect())
            .unwrap_or_default();
        for (ui, fi, rel, hash) in work {
            self.gate()?;
            let ok = match std::fs::File::open(dst_root.join(&rel)) {
                Ok(f) => hash_stream(f, self.block, || self.gate()).ok().map(|(h, _)| h) == hash,
                Err(_) => false,
            };
            if !ok {
                // what this job wrote and the drive did not keep: gone, and copied again from the start
                let _ = std::fs::remove_file(dst_root.join(&rel));
                self.change(|j| {
                    let f = &mut j.units[ui].files[fi];
                    f.state = "waiting".into();
                    f.bytes_done = 0;
                    f.hash = None;
                });
            }
        }
        Ok(())
    }

    fn process_unit(&self, u: usize) -> Result<(), Fail> {
        let n = self.with_job(|j| j.units[u].files.len()).unwrap_or(0);
        for f in 0..n {
            let done = self.with_job(|j| j.units[u].files[f].terminal()).unwrap_or(true);
            if done {
                continue;
            }
            if self.with_job(|j| j.units[u].refused.is_some()).unwrap_or(false) {
                self.change(|j| {
                    let fl = &mut j.units[u].files[f];
                    fl.state = "refused".into();
                    fl.note = Some("transfer.refuse.unit".into());
                });
                continue;
            }
            self.gate()?;
            self.copy_one(u, f)?;
        }
        self.finish_unit(u)
    }

    fn file_state(&self, u: usize, f: usize, state: &str) {
        self.with_job(|j| j.units[u].files[f].state = state.into());
    }

    fn add_bytes(&self, u: usize, f: usize, n: u64) {
        let mut g = self.inner.lock().unwrap();
        let Some(j) = g.job.as_mut() else { return };
        j.units[u].files[f].bytes_done += n;
        let done = j.bytes_done();
        if let Some((t, b0)) = g.sample {
            let dt = t.elapsed().as_secs_f64();
            if dt >= 0.5 {
                let rate = done.saturating_sub(b0) as f64 / dt;
                if let Some(j) = g.job.as_mut() {
                    j.rate_bytes_s = if j.rate_bytes_s > 0.0 { j.rate_bytes_s * 0.7 + rate * 0.3 } else { rate };
                }
                g.sample = Some((Instant::now(), done));
            }
        }
    }

    fn mark(&self, u: usize, f: usize, state: &str, note: Option<&str>) {
        self.change(|j| {
            let fl = &mut j.units[u].files[f];
            fl.state = state.into();
            fl.note = note.map(str::to_string);
            if state == "refused" || state == "changed" {
                j.units[u].refused = Some(note.unwrap_or("transfer.refuse.clash").to_string());
            }
        });
    }

    fn copy_one(&self, u: usize, f: usize) -> Result<(), Fail> {
        let Some((rel, size, mtime, job_id)) = self.with_job(|j| {
            let fl = &j.units[u].files[f];
            (fl.rel.clone(), fl.size, fl.mtime, j.id.clone())
        }) else { return Err(Fail::Hard("no job".into())) };
        let (src_root, dst_root) = self.resolve_pair()?;
        let src = src_root.join(&rel);
        let dst = dst_root.join(&rel);
        // the file is the one that was planned
        match std::fs::metadata(&src) {
            Ok(m) if m.len() == size && mtime_secs(&m) == mtime => {}
            Ok(_) => {
                self.mark(u, f, "changed", Some("transfer.refuse.changed"));
                return Ok(());
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && src_root.is_dir() => {
                self.mark(u, f, "changed", Some("transfer.refuse.changed"));
                return Ok(());
            }
            Err(e) => return Err(classify(&e, "from")),
        }
        let parent = dst.parent().map(Path::to_path_buf).unwrap_or_else(|| dst_root.clone());
        let name = dst.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let part = parent.join(part_name(&name, &job_id));
        let mut attempt = 0;
        loop {
            attempt += 1;
            // never overwrite: what is there is identical (skipped) or different (refused)
            if let Ok(md) = std::fs::symlink_metadata(&dst) {
                if md.is_file() && md.len() == size {
                    let a = hash_path_gated(&src, self.block, || self.gate())?;
                    let b = hash_path_gated(&dst, self.block, || self.gate())?;
                    if a.is_some() && a == b {
                        self.change(|j| {
                            let fl = &mut j.units[u].files[f];
                            fl.state = "skipped".into();
                            fl.hash = a.clone();
                            fl.bytes_done = size;
                        });
                        return Ok(());
                    }
                }
                self.mark(u, f, "refused", Some("transfer.refuse.clash"));
                return Ok(());
            }
            self.change(|j| {
                let fl = &mut j.units[u].files[f];
                fl.state = "copying".into();
                fl.bytes_done = 0;
            });
            let r = self.write_part(u, f, &src, &part, &rel, size, mtime);
            let hash = match r {
                Ok(h) => h,
                Err(e) => {
                    let _ = std::fs::remove_file(&part);
                    self.change(|j| {
                        let fl = &mut j.units[u].files[f];
                        fl.state = "waiting".into();
                        fl.bytes_done = 0;
                    });
                    return Err(e);
                }
            };
            // read back from the drive
            self.file_state(u, f, "checking");
            if let Some(h) = self.hooks.lock().unwrap().after_flush.clone() {
                h(&part);
            }
            let back = match std::fs::File::open(&part) {
                Ok(fh) => hash_stream(fh, self.block, || self.gate()).map_err(|e| match e {
                    Fail::Pause(r, _) => Fail::Pause(r, "to"),
                    o => o,
                }),
                Err(e) => Err(classify(&e, "to")),
            };
            let back = match back {
                Ok(b) => b,
                Err(e) => {
                    let _ = std::fs::remove_file(&part);
                    self.change(|j| {
                        let fl = &mut j.units[u].files[f];
                        fl.state = "waiting".into();
                        fl.bytes_done = 0;
                    });
                    return Err(e);
                }
            };
            if back.0 != hash || back.1 != size {
                let _ = std::fs::remove_file(&part);
                self.event("transfer_file_mismatch", json!({ "job": job_id, "path": rel, "try": attempt }));
                if attempt >= 2 {
                    self.mark(u, f, "failed", Some("transfer.refuse.mismatch"));
                    return Ok(());
                }
                continue;
            }
            // into place, without replacing anything
            match rename_no_replace(&part, &dst) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let _ = std::fs::remove_file(&part);
                    continue; // somebody wrote the name meanwhile: decided at the top of the loop
                }
                Err(e) => {
                    let _ = std::fs::remove_file(&part);
                    return Err(classify(&e, "to"));
                }
            }
            sync_dir(&parent);
            self.change(|j| {
                let fl = &mut j.units[u].files[f];
                fl.state = "checked".into();
                fl.hash = Some(hash.clone());
                fl.bytes_done = size;
            });
            return Ok(());
        }
    }

    /// Reads the source in blocks and writes the part file, hashing as it reads; flushes the file and its folder and drops it from the page cache.
    fn write_part(&self, u: usize, f: usize, src: &Path, part: &Path, rel: &str, size: u64, mtime: u64) -> Result<String, Fail> {
        use std::io::{Read, Write};
        let _ = std::fs::remove_file(part);
        if let Some(dir) = part.parent() {
            std::fs::create_dir_all(dir).map_err(|e| classify(&e, "to"))?;
        }
        let mut input = std::fs::File::open(src).map_err(|e| classify(&e, "from"))?;
        let mut out = std::fs::OpenOptions::new().write(true).create_new(true).open(part).map_err(|e| classify(&e, "to"))?;
        let mut hasher = blake3::Hasher::new();
        let mut buf = vec![0u8; self.block];
        let mut total = 0u64;
        let hook = self.hooks.lock().unwrap().on_write.clone();
        loop {
            self.gate()?;
            let n = input.read(&mut buf).map_err(|e| classify(&e, "from"))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            if let Some(h) = &hook {
                if let Some(e) = h(rel, total) {
                    return Err(classify(&e, "to"));
                }
            }
            out.write_all(&buf[..n]).map_err(|e| classify(&e, "to"))?;
            total += n as u64;
            self.add_bytes(u, f, n as u64);
        }
        if total != size {
            // the source changed under the copy
            return Err(Fail::Hard(format!("{rel} changed while it was copied")));
        }
        self.file_state(u, f, "flushing");
        let _ = out.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(mtime));
        out.flush().map_err(|e| classify(&e, "to"))?;
        out.sync_all().map_err(|e| classify(&e, "to"))?;
        if let Some(dir) = part.parent() {
            sync_dir(dir);
        }
        drop_cache(&out);
        drop(out);
        Ok(hasher.finalize().to_hex().to_string())
    }

    /// After all the files of a unit: the stacker's entries on the destination, and for a move the source's files, once every one is checked.
    fn finish_unit(&self, u: usize) -> Result<(), Fail> {
        let Some((all_good, op, keep_source, deleted, entries, added, removed, name, kind)) = self.with_job(|j| {
            let un = &j.units[u];
            (un.files.iter().all(FileJ::good) && un.refused.is_none(), j.op.clone(), un.keep_source, un.source_deleted, un.entries.clone(), un.manifest_added, un.manifest_removed, un.name.clone(), un.kind.clone())
        }) else { return Ok(()) };
        if !all_good {
            return Ok(());
        }
        let (src_root, dst_root) = self.resolve_pair()?;
        if !entries.is_empty() && !added {
            let out = dst_root.join("stacks");
            for e in &entries {
                if let Ok(entry) = serde_json::from_value::<skyctl_stack::session::Entry>(e.clone()) {
                    if let Err(err) = skyctl_stack::session::record(&out, &entry) {
                        return Err(classify(&std::io::Error::other(err), "to"));
                    }
                }
            }
            self.change(|j| j.units[u].manifest_added = true);
        }
        if op != "move" || keep_source || deleted {
            return Ok(());
        }
        // verify before delete: the source is still what was copied, and the copy is still there with its size
        let files: Vec<(String, u64, u64)> = self.with_job(|j| j.units[u].files.iter().map(|f| (f.rel.clone(), f.size, f.mtime)).collect()).unwrap_or_default();
        for (rel, size, mtime) in &files {
            match std::fs::metadata(dst_root.join(rel)) {
                Ok(m) if m.len() == *size => {}
                Ok(_) => return Err(Fail::Hard(format!("{rel} on the destination changed before the original was deleted"))),
                Err(e) => return Err(classify(&e, "to")),
            }
            match std::fs::metadata(src_root.join(rel)) {
                Ok(m) if m.len() == *size && mtime_secs(&m) == *mtime => {}
                Ok(_) => {
                    // the original changed since: it is not what was checked, so it stays
                    self.change(|j| j.units[u].refused = Some("transfer.refuse.changed".into()));
                    return Ok(());
                }
                Err(e) => return Err(classify(&e, "from")),
            }
        }
        let mut parents: BTreeSet<PathBuf> = BTreeSet::new();
        for (rel, _, _) in &files {
            let p = src_root.join(rel);
            std::fs::remove_file(&p).map_err(|e| classify(&e, "from"))?;
            if let Some(d) = p.parent() {
                parents.insert(d.to_path_buf());
            }
        }
        for d in &parents {
            sync_dir(d);
        }
        self.change(|j| j.units[u].source_deleted = true);
        if !entries.is_empty() && !removed {
            let out = src_root.join("stacks");
            let mut list = skyctl_stack::session::read_manifest(&out);
            let gone: Vec<(String, String)> = entries.iter().filter_map(|e| Some((e["source"].as_str()?.to_string(), e["output"].as_str()?.to_string()))).collect();
            list.retain(|e| !gone.iter().any(|(s, o)| *s == e.source && *o == e.output));
            if let Err(err) = skyctl_stack::session::write_manifest(&out, &list) {
                return Err(classify(&std::io::Error::other(err), "from"));
            }
            self.change(|j| j.units[u].manifest_removed = true);
        }
        // folders left empty by this unit go (never the top folders of the layout)
        for d in parents {
            let mut cur = d;
            while cur != src_root && cur.starts_with(&src_root) {
                let top = cur.strip_prefix(&src_root).ok().and_then(|r| r.components().next()).map(|c| c.as_os_str().to_string_lossy().to_string()).unwrap_or_default();
                let rel_depth = cur.strip_prefix(&src_root).map(|r| r.components().count()).unwrap_or(0);
                if matches!(top.as_str(), "stacks" | "calibration" | "logs") && rel_depth <= 1 {
                    break;
                }
                if std::fs::remove_dir(&cur).is_err() {
                    break;
                }
                let Some(p) = cur.parent() else { break };
                cur = p.to_path_buf();
            }
        }
        self.event("transfer_unit_moved", json!({ "job": self.with_job(|j| j.id.clone()), "path": name, "kind": kind, "files": files.len(), "bytes": files.iter().map(|f| f.1).sum::<u64>() }));
        Ok(())
    }
}

struct CollectOut {
    units: Vec<UnitJ>,
    refused: Vec<Value>,
    skipped: Vec<Value>,
    needed: u64,
}

fn unit_of(name: String, kind: &str, fs: &BTreeMap<String, (u64, u64)>, movable: bool) -> UnitJ {
    UnitJ {
        name,
        kind: kind.into(),
        keep_source: !movable || kind == "logs" || kind == "master",
        files: fs.iter().map(|(rel, (size, mtime))| FileJ { rel: rel.clone(), size: *size, mtime: *mtime, state: "waiting".into(), hash: None, bytes_done: 0, note: None }).collect(),
        source_deleted: false,
        entries: vec![],
        manifest_added: false,
        manifest_removed: false,
        refused: None,
    }
}

/// Files into units: the files of one folder that share a stem are one unit.
fn group_units(files: &BTreeMap<String, (u64, u64)>, movable: bool) -> Vec<UnitJ> {
    let mut groups: BTreeMap<(String, String), BTreeMap<String, (u64, u64)>> = BTreeMap::new();
    for (rel, v) in files {
        let (dir, name) = rel.rsplit_once('/').unwrap_or(("", rel));
        groups.entry((dir.to_string(), group_key(name))).or_default().insert(rel.clone(), *v);
    }
    groups.into_iter().map(|((dir, key), fs)| unit_of(if dir.is_empty() { key } else { format!("{dir}/{key}") }, kind_of_rel(fs.keys().next().map(String::as_str).unwrap_or("")), &fs, movable)).collect()
}

/// Every file below `path` (links are not followed, hidden part files are not listed).
fn walk(path: &Path, rel: &str, each: &mut dyn FnMut(&str, &std::fs::Metadata)) {
    let Ok(md) = std::fs::symlink_metadata(path) else { return };
    if md.is_file() {
        let name = rel.rsplit('/').next().unwrap_or(rel);
        if !is_part(name) && !name.starts_with(".skyctl-write-test") {
            each(rel, &md);
        }
    } else if md.is_dir() {
        let Ok(rd) = std::fs::read_dir(path) else { return };
        let mut names: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        names.sort();
        for n in names {
            walk(&path.join(&n), &format!("{rel}/{n}"), each);
        }
    }
}

fn hash_path(p: &Path) -> Option<String> {
    let f = std::fs::File::open(p).ok()?;
    hash_stream(f, BLOCK, || Ok(())).ok().map(|(h, _)| h)
}

fn hash_path_gated(p: &Path, block: usize, mut gate: impl FnMut() -> Result<(), Fail>) -> Result<Option<String>, Fail> {
    match std::fs::File::open(p) {
        Ok(f) => Ok(Some(hash_stream(f, block, &mut gate)?.0)),
        Err(e) => Err(classify(&e, "to")),
    }
}

/// The `calibration/...` paths a catalog names (any string that holds one).
fn calibration_paths(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::String(s) => {
            if let Some(i) = s.find("calibration/") {
                let p = &s[i..];
                if crate::devices::rel_is_plain(p) {
                    out.insert(p.to_string());
                }
            }
        }
        Value::Array(a) => a.iter().for_each(|x| calibration_paths(x, out)),
        Value::Object(o) => o.values().for_each(|x| calibration_paths(x, out)),
        _ => {}
    }
}

/// The record of a finished job on the destination: every file with its size and checksum.
fn write_record(root: &Path, job: &Job) -> Option<String> {
    let dir = root.join("logs").join("transfers");
    std::fs::create_dir_all(&dir).ok()?;
    let name = format!("{}.json", local_stamp());
    let files: Vec<Value> = job.units.iter().flat_map(|u| u.files.iter().map(move |f| json!({ "path": f.rel, "size": f.size, "blake3": f.hash, "state": f.state, "unit": u.name, "source_deleted": u.source_deleted }))).collect();
    let rec = json!({
        "job": job.id, "op": job.op, "state": job.state, "algorithm": "blake3",
        "from": { "device": job.from.id, "label": job.from.label }, "to": { "device": job.to.id, "label": job.to.label },
        "started_unix": job.started_unix, "ended_unix": now_unix(), "files": files,
    });
    let path = dir.join(&name);
    let tmp = dir.join(format!(".{name}.tmp"));
    let ok = (|| -> std::io::Result<()> {
        use std::io::Write;
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(&serde_json::to_vec_pretty(&rec).unwrap_or_default())?;
        f.sync_all()?;
        std::fs::rename(&tmp, &path)
    })();
    ok.ok().map(|_| format!("logs/transfers/{name}"))
}

/// The darks and flats that the calibration plans pin by path are paths relative to the storage folder, which a copy keeps: nothing is rewritten, and
/// this checks that every pinned file is on the drive that is now the capture drive.
pub fn check_pins(config_file: &Path, root: &Path) -> Value {
    let cfg = crate::config::read(config_file);
    let mut pins = 0;
    let mut missing: Vec<String> = vec![];
    if let Some(plans) = cfg.get("calibration_plan").and_then(Value::as_object) {
        for plan in plans.values() {
            for step in ["dark", "flat", "flat_dark"] {
                if let Some(f) = plan.get(step).and_then(|v| v.get("file")).and_then(Value::as_str) {
                    pins += 1;
                    if !root.join(f).is_file() && !missing.contains(&f.to_string()) {
                        missing.push(f.to_string());
                    }
                }
            }
        }
    }
    json!({ "pins": pins, "missing": missing })
}

#[cfg(test)]
mod tests;
