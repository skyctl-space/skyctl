//! `skyctl-stack watch`: stack recordings as they finish, at low priority, without disturbing a recording.
//!
//! The recorder (skyctl-server) writes `capture.state` into its settings folder (is it busy, where does it write) and a
//! `<recording>.ready` marker beside each finished recording. The stacker reads those, never talks to the recorder, and keeps its
//! own settings in `stack.json` and its status in `stack-status.json` in the same folder.

use crate::calib::CalSet;
use crate::ser::Ser;
use crate::session::{self, Entry};
use crate::stack::Options;
use crate::telemetry::{self, Counters, Log, Sampler};
use serde_json::json;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Policy {
    /// Work only while nothing is recording (default for a Pi that is also the recorder: safest).
    WhenIdle,
    /// Work also in the gaps of a recording that waits for its next burst, when the gap is long enough.
    BetweenBursts,
    /// Work whenever there is something to do (the stacker is still nice 19).
    Always,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    pub enabled: bool,
    pub policy: Policy,
    /// The shortest gap (seconds) in which `between_bursts` starts a stack.
    pub min_gap_s: f64,
    pub keep_percent: f64,
    pub multipoint: bool,
    /// Multi-point tuning (see `Options`): the half-width of an alignment point's box and how far a point may move, in binned pixels, and the
    /// share of the 90th-percentile detail a point needs. Only for people who compare stacks; the defaults suit most recordings.
    pub ap_half: usize,
    pub search: usize,
    pub min_structure: f64,
    pub threads: usize,
    /// 32-bit float FITS (otherwise unsigned 16-bit).
    pub float: bool,
    /// Raw flat and dark recordings (SER), absolute or relative to the recorder's storage folder.
    pub flat: Option<String>,
    pub darks: Vec<String>,
    /// Also stack finished recordings that have no `.ready` marker (made before the marker existed, or by other programs). Off by
    /// default, so that switching the service on does not start on every old recording on the drive.
    pub include_unmarked: bool,
    /// Keep telemetry (CPU, priority, throttling, temperature, what the recorder was doing) in `logs/<date>/stack.jsonl`.
    pub telemetry: bool,
    /// Prominence lanes: draw a black disc over the Sun after stacking (the recorded frames are raw), and its size as a multiple of the radius.
    pub disc_mask: bool,
    pub disc_scale: f64,
}

impl Default for Config {
    fn default() -> Self {
        Config { enabled: true, policy: Policy::BetweenBursts, min_gap_s: 15.0, keep_percent: 25.0, multipoint: true, ap_half: 24, search: 14, min_structure: 0.05, threads: 2, float: true, flat: None, darks: Vec::new(), include_unmarked: false, telemetry: true, disc_mask: true, disc_scale: 1.0 }
    }
}

impl Config {
    pub fn load(dir: &Path) -> Config {
        std::fs::read_to_string(dir.join("stack.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn options(&self) -> Options {
        Options { keep: (self.keep_percent / 100.0).clamp(0.01, 1.0), multipoint: self.multipoint, ap_half: self.ap_half.clamp(8, 64), search: self.search.clamp(4, 40), min_structure: self.min_structure.clamp(0.0, 1.0), threads: self.threads.max(1), disc_mask: self.disc_mask, disc_scale: self.disc_scale.clamp(0.8, 1.2), ..Options::default() }
    }
}

/// What the recorder says about itself (`capture.state`).
#[derive(Deserialize, Clone, Debug)]
pub struct Recorder {
    pub state: String,
    pub busy: bool,
    pub next_in_s: Option<f64>,
    pub dir: String,
    pub updated: f64,
}

pub fn read_recorder(dir: &Path) -> Option<Recorder> {
    serde_json::from_str(&std::fs::read_to_string(dir.join("capture.state")).ok()?).ok()
}

/// A recorder whose file has not been refreshed for this long is taken to be stopped.
const STALE_S: f64 = 40.0;

/// Whether the stacker may work now, and why not. A stale or missing state file means the recorder is not running.
pub fn may_work(cfg: &Config, rec: Option<&Recorder>, now_unix: f64) -> (bool, &'static str) {
    let Some(r) = rec.filter(|r| now_unix - r.updated <= STALE_S) else { return (true, "the recorder is not running") };
    match cfg.policy {
        Policy::Always => (true, "always"),
        _ if r.busy => (false, "a recording is writing frames"),
        Policy::WhenIdle => if r.state == "idle" { (true, "idle") } else { (false, "a recording is under way") },
        Policy::BetweenBursts => match r.next_in_s {
            // an idle recorder has no next burst, whatever countdown its file still carries (a recording stopped while it waited left one, and the stacker stayed paused for good)
            Some(g) if g < cfg.min_gap_s && r.state != "idle" => (false, "the next burst is too close"),
            _ => (true, "between bursts"),
        },
    }
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Status {
    /// "idle" | "working" | "paused" | "disabled"
    pub state: String,
    pub reason: String,
    pub current: Option<String>,
    pub pending: usize,
    pub done: usize,
    pub last_error: Option<String>,
    pub last: Option<Entry>,
    /// Measuring old stacks (`POST /api/stack/measure`): how many wait, how many are done since the stacker started, the one in hand.
    pub measure: MeasureStatus,
    /// Working out the seeing of recordings (`POST /api/stack/seeing`) and stacking the best bursts together (`POST /api/stack/best`): the same counters.
    pub seeing: MeasureStatus,
    pub combine: MeasureStatus,
    pub root: String,
    pub updated: f64,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct MeasureStatus {
    pub queued: usize,
    pub done: usize,
    pub failed: usize,
    pub current: Option<String>,
    pub last_error: Option<String>,
}

/// Where the recorder's server leaves requests to measure stacks: one small file each (`{"paths": ["stacks/<day>/stack_x.fits", ...]}`,
/// relative to the storage folder), so that the two programs never write the same file. The stacker reads and deletes them.
pub const MEASURE_REQUESTS: &str = "measure-requests";

/// Moves the requested stacks into the queue (those below `stacks/`, `.fits`, no `..`, not already queued).
fn take_measure_requests(state_dir: &Path, root: &Path, queue: &mut std::collections::VecDeque<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(state_dir.join(MEASURE_REQUESTS)) else { return };
    let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().map_or(false, |e| e == "json")).collect();
    files.sort();
    for f in files {
        let v: Option<serde_json::Value> = std::fs::read_to_string(&f).ok().and_then(|t| serde_json::from_str(&t).ok());
        for p in v.as_ref().and_then(|v| v["paths"].as_array()).into_iter().flatten().filter_map(|p| p.as_str()) {
            let rel = Path::new(p);
            if rel.starts_with("stacks") && rel.extension().map_or(false, |e| e == "fits") && rel.components().all(|c| matches!(c, std::path::Component::Normal(_))) {
                let full = root.join(rel);
                if !queue.contains(&full) {
                    queue.push_back(full);
                }
            }
        }
        let _ = std::fs::remove_file(&f);
    }
}

/// Where the server leaves requests to work out the seeing of recordings (`{"recordings": ["2026-12-08/seq_100000.ser", ...]}`) and to stack the best
/// of several bursts together (the same shape: one request is one combined stack of the recordings it lists). One small file each, as above.
pub const SEEING_REQUESTS: &str = "seeing-requests";
pub const COMBINE_REQUESTS: &str = "combine-requests";

/// The recordings of every request file in `dir/<kind>` (one list per file, the file is deleted), each as a path below `root`: a `.ser`, no `..`,
/// not inside `stacks/`. A request with a path that does not qualify is dropped whole.
fn take_recording_requests(state_dir: &Path, kind: &str, root: &Path) -> Vec<Vec<PathBuf>> {
    let Ok(rd) = std::fs::read_dir(state_dir.join(kind)) else { return vec![] };
    let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().map_or(false, |e| e == "json")).collect();
    files.sort();
    let mut out = Vec::new();
    for f in files {
        let v: Option<serde_json::Value> = std::fs::read_to_string(&f).ok().and_then(|t| serde_json::from_str(&t).ok());
        let list: Vec<PathBuf> = v.as_ref().and_then(|v| v["recordings"].as_array()).into_iter().flatten().filter_map(|p| p.as_str()).map(PathBuf::from).collect();
        let ok = !list.is_empty() && list.iter().all(|rel| !rel.starts_with("stacks") && rel.extension().map_or(false, |e| e == "ser") && rel.components().all(|c| matches!(c, std::path::Component::Normal(_))));
        if ok {
            out.push(list.into_iter().map(|rel| root.join(rel)).collect());
        }
        let _ = std::fs::remove_file(&f);
    }
    out
}

/// The darks and the flat the settings name that are there, and those that are not.
pub(crate) fn configured_masters(cfg: &Config, root: &Path) -> (Vec<PathBuf>, Option<PathBuf>, Vec<PathBuf>) {
    let there = |p: &PathBuf| !matches!(p.try_exists(), Ok(false));
    let (darks, mut missing): (Vec<PathBuf>, Vec<PathBuf>) = cfg.darks.iter().map(|d| resolve(root, d)).partition(there);
    let flat = cfg.flat.as_ref().map(|f| resolve(root, f)).and_then(|f| if there(&f) { Some(f) } else { missing.push(f); None });
    (darks, flat, missing)
}

/// Loads the dark and flat the settings name (again when they change); without them (or when they cannot be read) stacking goes on without calibration.
fn ensure_cals(cfg: &Config, root: &Path, cals: &mut Option<(String, CalSet)>, status: &mut Status, log: &dyn Fn(&str)) {
    let key = format!("{:?}{:?}", cfg.flat, cfg.darks);
    if cals.as_ref().map(|c| c.0 != key).unwrap_or(true) {
        let (darks, flat, missing) = configured_masters(cfg, root);
        for m in &missing {
            // not an error: the file was deleted, or its drive is not here; the settings keep it for when it comes back
            log(&format!("calibration: {} is not on the drive: not used", m.display()));
        }
        match CalSet::load(&darks, flat.as_deref()) {
            Ok(c) => *cals = Some((key, c)),
            Err(e) => {
                status.last_error = Some(format!("calibration: {e}"));
                log(&format!("calibration: {e}"));
                *cals = Some((key, CalSet::default())); // stack without calibration rather than not at all
            }
        }
    }
}

fn now_unix() -> f64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0) }

fn write_status(dir: &Path, st: &Status) {
    let path = dir.join("stack-status.json");
    let tmp = path.with_extension("json.tmp");
    let _ = std::fs::write(&tmp, serde_json::to_vec_pretty(st).unwrap_or_default()).and_then(|_| std::fs::rename(&tmp, &path));
}

/// Recordings that are finished and not stacked yet: those with a `.ready` marker, and, if `include_unmarked`, complete SER files
/// (from older recorders or other programs) that have not been touched for ten minutes.
pub fn pending(root: &Path, out: &Path, failed: &HashSet<PathBuf>, include_unmarked: bool) -> Vec<PathBuf> {
    // bursts the recorder stacked from memory are in the manifest already: their video, if it was kept, is not stacked a second time
    let done: HashSet<String> = session::read_manifest(&out).into_iter().map(|e| e.source).collect();
    session::find_recordings(root)
        .into_iter()
        .filter(|p| !failed.contains(p) && !session::is_stacked(root, out, p) && !done.contains(session::rel_name(p, root).as_str()))
        .filter(|p| {
            if let Ok(marker) = std::fs::read_to_string(skyctl_ready_marker(p)) {
                // a recording until Stop says it is video only (it may hold hundreds of thousands of frames)
                return !marker.contains("\"stack\":false");
            }
            if !include_unmarked {
                return false;
            }
            let old = std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map_or(false, |a| a > Duration::from_secs(600));
            old && Ser::open(p).map(|s| s.is_complete()).unwrap_or(false)
        })
        .collect()
}

/// `<name>.ready` (kept in step with `skyctl_capture::sink::ready_marker_path`).
fn skyctl_ready_marker(recording: &Path) -> PathBuf {
    let mut n = recording.as_os_str().to_os_string();
    n.push(".ready");
    PathBuf::from(n)
}

fn resolve(root: &Path, p: &str) -> PathBuf {
    let pb = PathBuf::from(p);
    if pb.is_absolute() { pb } else { root.join(pb) }
}

/// Run until stopped (or, with `once`, until nothing is left to do and the policy allows it). `fallback_root` is used when the
/// recorder's state file does not say where it writes.
pub fn watch(state_dir: &Path, fallback_root: Option<&Path>, once: bool, log: &dyn Fn(&str)) {
    let mut failed: HashSet<PathBuf> = HashSet::new();
    let mut status = Status::default();
    let mut cals: Option<(String, CalSet)> = None; // keyed by the calibration settings, rebuilt when they change
    let mut tlog = Log::new(state_dir, Config::load(state_dir).telemetry);
    tlog.event("start", json!({ "version": env!("CARGO_PKG_VERSION"), "environment": telemetry::environment(), "unit": telemetry::unit_properties("skyctl-stack"), "config": Config::load(state_dir), "sample": telemetry::sample(state_dir) }));
    let (mut last_key, mut last_idle_beat) = (String::new(), Instant::now());
    let mut measure_queue: std::collections::VecDeque<PathBuf> = std::collections::VecDeque::new();
    let mut seeing_queue: std::collections::VecDeque<PathBuf> = std::collections::VecDeque::new();
    let mut combine_queue: std::collections::VecDeque<Vec<PathBuf>> = std::collections::VecDeque::new();
    if !once {
        let dir = state_dir.to_path_buf();
        std::thread::spawn(move || crate::serve::run(&dir, &|m| println!("{m}")));
    }
    loop {
        let cfg = Config::load(state_dir);
        tlog.enabled = cfg.telemetry;
        let rec = read_recorder(state_dir);
        let root = rec.as_ref().filter(|r| now_unix() - r.updated <= STALE_S).map(|r| PathBuf::from(&r.dir)).or_else(|| fallback_root.map(|p| p.to_path_buf()));
        status.root = root.as_ref().map(|r| r.to_string_lossy().to_string()).unwrap_or_default();
        let mut sleep = Duration::from_secs(5);
        match root.as_ref().filter(|r| r.is_dir()) {
            None => {
                status.state = "idle".into();
                status.reason = "no storage folder".into();
                status.pending = 0;
            }
            Some(_) if !cfg.enabled => {
                status.state = "disabled".into();
                status.reason = "switched off in stack.json".into();
            }
            Some(root) => {
                let out = root.join("stacks");
                let todo = pending(root, &out, &failed, cfg.include_unmarked);
                status.pending = todo.len();
                let (ok, why) = may_work(&cfg, rec.as_ref(), now_unix());
                take_measure_requests(state_dir, root, &mut measure_queue);
                status.measure.queued = measure_queue.len();
                for list in take_recording_requests(state_dir, SEEING_REQUESTS, root) {
                    for f in list {
                        if !seeing_queue.contains(&f) { seeing_queue.push_back(f); }
                    }
                }
                combine_queue.extend(take_recording_requests(state_dir, COMBINE_REQUESTS, root));
                (status.seeing.queued, status.combine.queued) = (seeing_queue.len(), combine_queue.len());
                if todo.is_empty() {
                    status.state = "idle".into();
                    status.reason = "nothing to stack".into();
                    status.current = None;
                    // measuring old stacks is the lowest priority: only when there is nothing to stack and no recording of any kind under way
                    // (it reads and rewrites an 11 MB file), one stack per turn
                    let recorder_idle = rec.as_ref().filter(|r| now_unix() - r.updated <= STALE_S).map_or(true, |r| r.state == "idle" && !r.busy);
                    // in this order: the stack the user asked for, the seeing of recordings, the measuring of old stacks
                    if !once && recorder_idle && !(combine_queue.is_empty() && seeing_queue.is_empty() && measure_queue.is_empty()) {
                        ensure_cals(&cfg, root, &mut cals, &mut status, log);
                        let calset = &cals.as_ref().unwrap().1;
                        let rel_of = |f: &Path| session::rel_name(f, root);
                        let (rel, reason) = if let Some(list) = combine_queue.front() {
                            (format!("{} recordings together", list.len()), "stacking the best bursts together")
                        } else if let Some(f) = seeing_queue.front() {
                            (rel_of(f), "working out the seeing of a recording")
                        } else {
                            (rel_of(measure_queue.front().unwrap()), "measuring stacks")
                        };
                        let which = if !combine_queue.is_empty() { 0 } else if !seeing_queue.is_empty() { 1 } else { 2 };
                        let _one_at_a_time = crate::serve::WORK.lock().unwrap();
                        let result: Result<(), String> = match which {
                            0 => {
                                let list = combine_queue.pop_front().unwrap();
                                status.combine.current = Some(rel.clone());
                                status.state = "working".into();
                                status.reason = reason.into();
                                status.current = Some(rel.clone());
                                write_status(state_dir, &status);
                                session::stack_best(root, &out, &list, &cfg.options(), calset, cfg.float).map(|e| { log(&format!("{}: {} of {} frames from {} recordings", e.output, e.kept, e.frames, list.len())); })
                            }
                            1 => {
                                let f = seeing_queue.pop_front().unwrap();
                                status.seeing.current = Some(rel.clone());
                                status.state = "working".into();
                                status.reason = reason.into();
                                status.current = Some(rel.clone());
                                write_status(state_dir, &status);
                                session::seeing_one(root, &out, &f, &cfg.options(), calset).map(|_| ())
                            }
                            _ => {
                                let f = measure_queue.pop_front().unwrap();
                                status.measure.current = Some(rel.clone());
                                status.state = "working".into();
                                status.reason = reason.into();
                                status.current = Some(rel.clone());
                                write_status(state_dir, &status);
                                crate::measure::measure_one(&f).map(|_| ())
                            }
                        };
                        drop(_one_at_a_time);
                        let counters = match which { 0 => &mut status.combine, 1 => &mut status.seeing, _ => &mut status.measure };
                        match result {
                            Ok(()) => { counters.done += 1; counters.last_error = None; }
                            Err(e) => { counters.failed += 1; counters.last_error = Some(format!("{rel}: {e}")); log(&format!("{reason} {rel}: {e}")); }
                        }
                        counters.current = None;
                        (status.measure.queued, status.seeing.queued, status.combine.queued) = (measure_queue.len(), seeing_queue.len(), combine_queue.len());
                        status.current = None;
                        status.state = "idle".into();
                        status.reason = "nothing to stack".into();
                        sleep = Duration::from_millis(300);
                    }
                    if once {
                        write_status(state_dir, &status);
                        tlog.event("state", json!({ "state": status.state, "reason": status.reason, "pending": status.pending, "policy": cfg.policy, "recorder": telemetry::recorder(state_dir) }));
                        return;
                    }
                } else if !ok || (crate::serve::CONNECTED.load(std::sync::atomic::Ordering::Relaxed) && rec.as_ref().map_or(false, |r| r.state != "idle")) {
                    status.state = "paused".into();
                    status.reason = if ok { "stacking from memory while a recording is under way" } else { why }.into();
                    status.current = None;
                    if once {
                        write_status(state_dir, &status);
                        tlog.event("state", json!({ "state": status.state, "reason": status.reason, "pending": status.pending, "policy": cfg.policy, "recorder": telemetry::recorder(state_dir) }));
                        return;
                    }
                    sleep = Duration::from_secs(3);
                } else {
                    ensure_cals(&cfg, root, &mut cals, &mut status, log);
                    let src = todo[0].clone();
                    let rel = session::rel_name(&src, root);
                    status.state = "working".into();
                    status.reason = why.into();
                    status.current = Some(rel.clone());
                    write_status(state_dir, &status);
                    let t = Instant::now();
                    let (before, sampler) = (Counters::take(), Sampler::start(state_dir, &tlog, Duration::from_secs(2)));
                    let rec_before = telemetry::recorder(state_dir);
                    let _one_at_a_time = crate::serve::WORK.lock().unwrap();
                    let result = session::stack_one(root, &out, &src, &cfg.options(), &cals.as_ref().unwrap().1, cfg.float).and_then(|e| session::record(&out, &e).map(|_| e));
                    drop(_one_at_a_time);
                    let (samples, after) = (sampler.stop(), Counters::take());
                    let mut job = before.delta(&after);
                    job["source"] = json!(rel);
                    job["ok"] = json!(result.is_ok());
                    job["error"] = json!(result.as_ref().err());
                    job["policy"] = json!(cfg.policy);
                    job["threads_asked"] = json!(cfg.threads);
                    job["multipoint"] = json!(cfg.multipoint);
                    job["why_allowed"] = json!(why);
                    job["recorder_before"] = rec_before;
                    job["recorder_after"] = telemetry::recorder(state_dir);
                    job["during"] = telemetry::summarize(&samples);
                    job["environment"] = telemetry::environment();
                    if let Ok(e) = &result {
                        job["frames"] = json!(e.frames);
                        job["kept"] = json!(e.kept);
                        job["phases"] = json!(e.phases);
                        job["signal"] = json!(e.signal);
                    }
                    tlog.event("job", job);
                    match result {
                        Ok(e) => {
                            log(&format!("{rel}: {} of {} frames in {:.1} s", e.kept, e.frames, t.elapsed().as_secs_f64()));
                            status.done += 1;
                            status.last = Some(e);
                            status.last_error = None;
                        }
                        Err(e) => {
                            log(&format!("{rel}: {e}"));
                            status.last_error = Some(format!("{rel}: {e}"));
                            failed.insert(src);
                        }
                    }
                    sleep = Duration::from_millis(200); // straight on to the next one
                }
            }
        }
        status.updated = now_unix();
        write_status(state_dir, &status);
        // every change of what the stacker is doing (and why) is a telemetry event, with what the recorder was doing at that moment
        let key = format!("{}|{}", status.state, status.reason);
        if key != last_key {
            last_key = key;
            last_idle_beat = Instant::now();
            tlog.event("state", json!({ "state": status.state, "reason": status.reason, "pending": status.pending, "policy": cfg.policy, "recorder": telemetry::recorder(state_dir) }));
        } else if status.state != "working" && last_idle_beat.elapsed() >= Duration::from_secs(60) {
            last_idle_beat = Instant::now();
            tlog.event("idle", telemetry::sample(state_dir)); // a slow heartbeat: temperature, load and the recorder's state between jobs
        }
        std::thread::sleep(sleep);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(state: &str, busy: bool, next: Option<f64>, age: f64) -> Recorder {
        Recorder { state: state.into(), busy, next_in_s: next, dir: "/x".into(), updated: 1000.0 - age }
    }

    #[test]
    fn a_configured_master_that_was_deleted_is_left_out_and_the_others_are_kept() {
        let root = std::env::temp_dir().join(format!("skyctl-masters-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("here.fits"), b"x").unwrap();
        let cfg = Config { darks: vec!["here.fits".into(), "deleted.fits".into()], flat: Some("gone_flat.fits".into()), ..Default::default() };
        let (darks, flat, missing) = configured_masters(&cfg, &root);
        assert_eq!((darks, flat), (vec![root.join("here.fits")], None));
        assert_eq!(missing, [root.join("deleted.fits"), root.join("gone_flat.fits")]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_policy_never_works_over_a_burst() {
        let mut c = Config::default();
        let now = 1000.0;
        // the recorder is not running (no file, or a stale one): free to work
        assert!(may_work(&c, None, now).0);
        assert!(may_work(&c, Some(&rec("sequence", true, None, 120.0)), now).0);
        // frames are being written: never, under any policy but the explicit "always"
        for p in [Policy::WhenIdle, Policy::BetweenBursts] {
            c.policy = p;
            assert!(!may_work(&c, Some(&rec("sequence", true, None, 1.0)), now).0);
            assert!(!may_work(&c, Some(&rec("flushing", true, None, 1.0)), now).0);
        }
        // a recording waiting for its next burst
        c.policy = Policy::WhenIdle;
        assert!(!may_work(&c, Some(&rec("sequence", false, Some(60.0), 1.0)), now).0);
        c.policy = Policy::BetweenBursts;
        c.min_gap_s = 15.0;
        assert!(may_work(&c, Some(&rec("sequence", false, Some(60.0), 1.0)), now).0);
        assert!(!may_work(&c, Some(&rec("sequence", false, Some(5.0), 1.0)), now).0, "a gap shorter than a stack");
        // idle
        assert!(may_work(&c, Some(&rec("idle", false, None, 1.0)), now).0);
        // idle with a countdown left over from a recording that was stopped while it waited (seen on the Pi, 2026-12-12: 1.1 s, paused for 107 minutes)
        assert!(may_work(&c, Some(&rec("idle", false, Some(1.1), 1.0)), now).0);
        c.policy = Policy::Always;
        assert!(may_work(&c, Some(&rec("sequence", true, None, 1.0)), now).0);
    }

    #[test]
    fn requests_to_measure_are_read_once_and_only_stacks_are_taken() {
        let d = std::env::temp_dir().join(format!("rf-measure-req-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join(MEASURE_REQUESTS)).unwrap();
        std::fs::write(d.join(MEASURE_REQUESTS).join("1.json"), r#"{"paths":["stacks/2026-12-08/a.fits","../etc/x.fits","stacks/../x.fits","2026-12-08/seq.ser","stacks/2026-12-08/a.fits"]}"#).unwrap();
        std::fs::write(d.join(MEASURE_REQUESTS).join("2.json"), "not json").unwrap();
        let mut q = std::collections::VecDeque::new();
        take_measure_requests(&d, Path::new("/drive"), &mut q);
        assert_eq!(q.len(), 1, "{q:?}");
        assert_eq!(q[0], Path::new("/drive/stacks/2026-12-08/a.fits"));
        assert_eq!(std::fs::read_dir(d.join(MEASURE_REQUESTS)).unwrap().count(), 0, "the request files are consumed");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn requests_for_seeing_and_for_the_best_bursts_take_recordings_only() {
        let d = std::env::temp_dir().join(format!("rf-seeing-req-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for k in [SEEING_REQUESTS, COMBINE_REQUESTS] {
            std::fs::create_dir_all(d.join(k)).unwrap();
        }
        std::fs::write(d.join(COMBINE_REQUESTS).join("1.json"), r#"{"recordings":["2026-12-08/a.ser","2026-12-08/b.ser"]}"#).unwrap();
        std::fs::write(d.join(COMBINE_REQUESTS).join("2.json"), r#"{"recordings":["2026-12-08/a.ser","../etc/passwd.ser"]}"#).unwrap();
        std::fs::write(d.join(COMBINE_REQUESTS).join("3.json"), r#"{"recordings":["stacks/2026-12-08/stack_a.fits"]}"#).unwrap();
        std::fs::write(d.join(COMBINE_REQUESTS).join("4.json"), r#"{"recordings":["stacks/x.ser"]}"#).unwrap();
        std::fs::write(d.join(COMBINE_REQUESTS).join("5.json"), "not json").unwrap();
        let got = take_recording_requests(&d, COMBINE_REQUESTS, Path::new("/drive"));
        assert_eq!(got, vec![vec![PathBuf::from("/drive/2026-12-08/a.ser"), PathBuf::from("/drive/2026-12-08/b.ser")]], "one request is one list; a bad path drops the whole request");
        assert_eq!(std::fs::read_dir(d.join(COMBINE_REQUESTS)).unwrap().count(), 0, "the request files are consumed");
        assert!(take_recording_requests(&d, SEEING_REQUESTS, Path::new("/drive")).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_config_has_safe_defaults_and_reads_partial_files() {
        let c: Config = serde_json::from_str(r#"{"keep_percent": 10}"#).unwrap();
        assert_eq!((c.keep_percent, c.policy, c.threads, c.enabled), (10.0, Policy::BetweenBursts, 2, true));
        let c: Config = serde_json::from_str(r#"{"policy":"when_idle","flat":"cal/flat.ser"}"#).unwrap();
        assert_eq!((c.policy, c.flat.as_deref()), (Policy::WhenIdle, Some("cal/flat.ser")));
    }

    #[test]
    fn the_multipoint_tuning_defaults_match_the_command_line_and_are_kept_in_range() {
        let d = Options::default();
        let o = Config::default().options();
        assert_eq!((o.ap_half, o.search, o.min_structure), (d.ap_half, d.search, d.min_structure));
        let c: Config = serde_json::from_str(r#"{"ap_half": 500, "search": 0, "min_structure": 7.0}"#).unwrap();
        let o = c.options();
        assert_eq!((o.ap_half, o.search, o.min_structure), (64, 4, 1.0));
        let c: Config = serde_json::from_str(r#"{"min_structure": 0.01}"#).unwrap();
        assert_eq!(c.options().min_structure, 0.01);
    }
}
