//! The harness itself: recording wrappers around the simulated mount and camera, the normalisers that take away what changes from run to
//! run (ids, times, sizes, positions, counts of periodic things), and the comparison with the golden files.

use super::super::*;
use skyctl_core::{Camera, ControlDesc, Frame, Mount, MountState, ReadMode, Roi, RoiLimits};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use super::ledger::{self, FrameLedger};

// ---------------------------------------------------------------------------------------------------------------------------------
// What the engine sent to the mount and to the camera, in order.

/// The entries of one device, in the order the engine sent them.
#[derive(Default)]
pub(super) struct Ledger(Mutex<Vec<String>>);

impl Ledger {
    pub fn push(&self, s: impl Into<String>) { self.0.lock().unwrap().push(s.into()) }
    pub fn entries(&self) -> Vec<String> { self.0.lock().unwrap().clone() }
}

fn sign(v: f64) -> char { if v > 0.0 { '+' } else if v < 0.0 { '-' } else { '0' } }

/// Switches a scenario can throw while a mock mount is connected.
#[derive(Default)]
pub(super) struct MountSwitches {
    /// Guide pulses reach the mount with their sign turned over: a guider that has lost its calibration (a flip nobody told it about).
    pub invert_guide: AtomicBool,
    /// The mount no longer answers its reads: a power cycle or a cable that came out (the engine drops it after three failed polls).
    pub link_dead: AtomicBool,
    /// The mount refuses every full stop with an error (the stop is still entered in the ledger, the wrapped mount does not get it).
    pub fail_stop: AtomicBool,
    /// PA-2: the mount's slew speeds (`None`: the wrapped mount's own, which the simulator does not state).
    pub speeds: Mutex<Option<Vec<f64>>>,
    /// PA-2: a primary-axis slew never reaches the wrapped mount (a clutch that is open).
    pub ignore_slew: AtomicBool,
    /// PA-2: a primary-axis slew reaches the wrapped mount with its sign turned over (east and west swapped).
    pub invert_slew: AtomicBool,
    /// PA-2: a primary-axis slew also turns the declination axis.
    pub drag_dec: AtomicBool,
    /// PA-2: the mount says it slews, whatever it does.
    pub report_slewing: AtomicBool,
    /// What the mount says a Go to would do to its axes (a driver that chooses the pose itself); unset, the wrapped mount's answer.
    pub preview: std::sync::Mutex<Option<skyctl_core::GotoPreview>>,
}

/// Wraps any mount; every COMMAND that moves or changes it is written to the ledger (the reads are not: they are periodic and only their
/// results matter). Every method of the trait is passed on, so the wrapped driver's own defaults apply.
pub(super) struct RecMount {
    pub inner: Box<dyn Mount>,
    pub ledger: Arc<Ledger>,
    pub switches: Arc<MountSwitches>,
}

impl RecMount {
    fn k(&self) -> f64 { if self.switches.invert_guide.load(Ordering::SeqCst) { -1.0 } else { 1.0 } }
}

impl Mount for RecMount {
    fn read_site_time(&mut self) -> skyctl_core::Result<Option<skyctl_core::MountSiteTime>> { self.inner.read_site_time() }
    fn set_site_time(&mut self, st: &skyctl_core::SiteTime) -> skyctl_core::Result<()> { self.ledger.push("set_site_time"); self.inner.set_site_time(st) }
    fn can_set_site_time(&self) -> bool { self.inner.can_set_site_time() }
    fn goto_equatorial(&mut self, ra: f64, dec: f64) -> skyctl_core::Result<()> { self.ledger.push("goto"); self.inner.goto_equatorial(ra, dec) }
    fn sync_equatorial(&mut self, ra: f64, dec: f64) -> skyctl_core::Result<()> { self.ledger.push("sync"); self.inner.sync_equatorial(ra, dec) }
    fn can_sync(&self) -> bool { self.inner.can_sync() }
    fn goto_preview(&self, ra: f64, dec: f64) -> Option<skyctl_core::GotoPreview> { self.switches.preview.lock().unwrap().or_else(|| self.inner.goto_preview(ra, dec)) }
    fn dec_guide_follows_pier(&self) -> bool { self.inner.dec_guide_follows_pier() }
    fn link(&self) -> Option<skyctl_core::LinkInfo> { self.inner.link() }
    fn state(&mut self) -> skyctl_core::Result<MountState> {
        if self.switches.link_dead.load(Ordering::SeqCst) { return Err(skyctl_core::Error::Mount("no answer (a test cut the link)".into())) }
        let mut st = self.inner.state()?;
        if self.switches.report_slewing.load(Ordering::SeqCst) { st.slewing = Some(true); }
        Ok(st)
    }
    fn equatorial(&mut self) -> skyctl_core::Result<Option<(f64, f64)>> {
        if self.switches.link_dead.load(Ordering::SeqCst) { return Err(skyctl_core::Error::Mount("no answer (a test cut the link)".into())) }
        self.inner.equatorial()
    }
    fn query(&mut self, what: &str) -> skyctl_core::Result<String> { self.inner.query(what) }
    fn why_not_tracking(&mut self) -> Option<String> { self.inner.why_not_tracking() }
    fn raw_flags(&self) -> Option<String> { self.inner.raw_flags() }
    fn pier_pose(&self) -> Option<i8> { self.inner.pier_pose() }
    fn go_home(&mut self) -> skyctl_core::Result<()> { self.ledger.push("go_home"); self.inner.go_home() }
    fn slew_speeds(&self) -> Vec<f64> { self.switches.speeds.lock().unwrap().clone().unwrap_or_else(|| self.inner.slew_speeds()) }
    fn can_search_home(&self) -> bool { self.inner.can_search_home() }
    fn search_home(&mut self) -> skyctl_core::Result<()> { self.ledger.push("search_home"); self.inner.search_home() }
    fn info(&self) -> String { self.inner.info() }
    fn set_tracking(&mut self, enabled: bool) -> skyctl_core::Result<()> { self.ledger.push(format!("set_tracking {enabled}")); self.inner.set_tracking(enabled) }
    fn set_tracking_rate(&mut self, rate: skyctl_core::TrackingRate) -> skyctl_core::Result<()> { self.ledger.push(format!("set_tracking_rate {rate:?}")); self.inner.set_tracking_rate(rate) }
    fn tracking_rate(&mut self) -> skyctl_core::Result<Option<skyctl_core::TrackingRate>> { self.inner.tracking_rate() }
    fn guide(&mut self, a1: skyctl_core::RadPerSec, a2: skyctl_core::RadPerSec) -> skyctl_core::Result<()> {
        let k = self.k();
        self.ledger.push(format!("guide {}{}", sign(a1.0 * k), sign(a2.0 * k)));
        self.inner.guide(skyctl_core::RadPerSec(a1.0 * k), skyctl_core::RadPerSec(a2.0 * k))
    }
    fn guide_sky_signs(&self) -> Option<(f64, f64)> { self.inner.guide_sky_signs() }
    fn pulse_guide(&mut self, a1_ms: i32, a2_ms: i32, rate: skyctl_core::RadPerSec) -> skyctl_core::Result<()> { self.inner.pulse_guide(a1_ms, a2_ms, rate) }
    fn guide_for(&mut self, a1: skyctl_core::RadPerSec, a2: skyctl_core::RadPerSec, d: Duration) -> skyctl_core::Result<()> {
        let k = self.k();
        self.ledger.push(format!("guide {}{}", sign(a1.0 * k), sign(a2.0 * k)));
        self.inner.guide_for(skyctl_core::RadPerSec(a1.0 * k), skyctl_core::RadPerSec(a2.0 * k), d)
    }
    fn slew(&mut self, axis: skyctl_core::Axis, speed: skyctl_core::SlewSpeed) -> skyctl_core::Result<()> {
        let how = if speed.is_zero() { "stop" } else if speed.positive() { "+" } else { "-" };
        self.ledger.push(format!("slew {axis:?} {how}"));
        if axis == skyctl_core::Axis::Primary && !speed.is_zero() {
            if self.switches.ignore_slew.load(Ordering::SeqCst) { return Ok(()) }
            let speed = match speed { skyctl_core::SlewSpeed::Specific(r) if self.switches.invert_slew.load(Ordering::SeqCst) => skyctl_core::SlewSpeed::Specific(skyctl_core::RadPerSec(-r.0)), s => s };
            if self.switches.drag_dec.load(Ordering::SeqCst) { self.inner.slew(skyctl_core::Axis::Secondary, speed)?; }
            return self.inner.slew(axis, speed);
        }
        self.inner.slew(axis, speed)
    }
    fn slewing_speed_supported(&self, speed: skyctl_core::RadPerSec) -> bool { self.inner.slewing_speed_supported(speed) }
    fn stop(&mut self) -> skyctl_core::Result<()> {
        self.ledger.push("stop");
        if self.switches.fail_stop.load(std::sync::atomic::Ordering::SeqCst) { return Err(skyctl_core::Error::Mount("the mount did not answer".into())); }
        self.inner.stop()
    }
    fn stop_again(&mut self) -> skyctl_core::Result<String> { self.ledger.push("stop_again"); self.inner.stop_again() }
}

/// Wraps the simulated camera. The ledger has what the engine DID to the camera (open, binning, region, read mode, cooler, every change of a
/// control); the frames themselves (`capture`) are not entered: their number depends on the speed of the machine.
struct RecCamera {
    inner: Box<dyn Camera>,
    ledger: Arc<Ledger>,
}

impl Camera for RecCamera {
    fn info(&self) -> skyctl_core::CameraInfo { self.inner.info() }
    fn controls(&mut self) -> skyctl_core::Result<Vec<ControlDesc>> { self.inner.controls() }
    fn set_control(&mut self, id: &str, value: f64) -> skyctl_core::Result<()> { self.ledger.push(format!("set_control {id}")); self.inner.set_control(id, value) }
    fn capture(&mut self, timeout: Duration) -> skyctl_core::Result<Frame> { self.inner.capture(timeout) }
    fn bayer(&self) -> Option<skyctl_core::BayerPattern> { self.inner.bayer() }
    fn temperature_c(&mut self) -> Option<f64> { self.inner.temperature_c() }
    fn cooler(&mut self) -> Option<skyctl_core::CoolerStatus> { self.inner.cooler() }
    fn set_cooler(&mut self, req: &skyctl_core::CoolerRequest) -> skyctl_core::Result<()> { self.ledger.push("set_cooler"); self.inner.set_cooler(req) }
    fn housekeeping(&mut self) { self.inner.housekeeping() }
    fn pixel_size_um(&self) -> Option<f64> { self.inner.pixel_size_um() }
    fn sensor_size(&self) -> Option<(u32, u32)> { self.inner.sensor_size() }
    fn roi(&self) -> Option<Roi> { self.inner.roi() }
    fn roi_limits(&self) -> RoiLimits { self.inner.roi_limits() }
    fn halt_stream(&mut self) { self.ledger.push("halt_stream"); self.inner.halt_stream() }
    fn read_modes(&self) -> Vec<ReadMode> { self.inner.read_modes() }
    fn read_mode(&self) -> usize { self.inner.read_mode() }
    fn set_read_mode(&mut self, i: usize) -> skyctl_core::Result<()> { self.ledger.push(format!("set_read_mode {i}")); self.inner.set_read_mode(i) }
    fn binning_modes(&self) -> Vec<u32> { self.inner.binning_modes() }
    fn binning(&self) -> u32 { self.inner.binning() }
    fn set_binning(&mut self, bin: u32) -> skyctl_core::Result<()> { self.ledger.push(format!("set_binning {bin}")); self.inner.set_binning(bin) }
    fn set_roi(&mut self, roi: Roi) -> skyctl_core::Result<()> { self.ledger.push("set_roi"); self.inner.set_roi(roi) }
}

/// The cameras a scenario wants recorded, by the data folder of its engine (`open_camera` asks through `camera_hook`).
static CAMERA_LEDGERS: Mutex<Option<HashMap<PathBuf, Arc<Ledger>>>> = Mutex::new(None);

/// Called by `Engine::open_camera` (test builds only): the simulated camera `id` wrapped in a recorder when the scenario of this data folder asked for one.
pub(crate) fn camera_hook(dir: &Path, sky: &SimSky, id: &str) -> Option<Box<dyn Camera>> {
    let ledger = CAMERA_LEDGERS.lock().unwrap().as_ref().and_then(|m| m.get(dir).cloned());
    let wrap = CAMERA_WRAPS.lock().unwrap().as_ref().and_then(|m| m.get(dir).cloned());
    if ledger.is_none() && wrap.is_none() { return None }
    let inner = skyctl_camera::simulator::SimulatorDriver::new(sky.clone()).open(id).ok()?;
    let cam: Box<dyn Camera> = match ledger {
        Some(ledger) => { ledger.push(format!("open {id}")); Box::new(RecCamera { inner, ledger }) }
        None => inner,
    };
    Some(match wrap { Some(w) => w(cam), None => cam })
}

/// How a test wraps the simulated camera of the engine whose data folder is `dir` (a camera that hangs, a counter), applied by `camera_hook`.
type CameraWrap = Arc<dyn Fn(Box<dyn Camera>) -> Box<dyn Camera> + Send + Sync>;
static CAMERA_WRAPS: Mutex<Option<HashMap<PathBuf, CameraWrap>>> = Mutex::new(None);

/// The simulated camera this engine opens is wrapped by `wrap` (a test that needs a camera that misbehaves).
pub(crate) fn wrap_camera(dir: PathBuf, wrap: impl Fn(Box<dyn Camera>) -> Box<dyn Camera> + Send + Sync + 'static) {
    CAMERA_WRAPS.lock().unwrap().get_or_insert_with(HashMap::new).insert(dir, Arc::new(wrap));
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The normalisers.

/// A string that is a path, a time, an id or a long number is replaced by what it is; any other string stays.
fn mask_str(s: &str) -> String {
    let digits_run = |min: usize| { let mut run = 0; for c in s.chars() { if c.is_ascii_digit() { run += 1; if run >= min { return true } } else { run = 0 } } false };
    if s.contains('/') || s.contains('\\') { return "<path>".into() }
    if s.starts_with("b_") || s.starts_with("e_") || s.starts_with("r_") { return "<id>".into() }
    if s.len() == 8 && s.as_bytes()[2] == b':' && s.as_bytes()[5] == b':' { return "<clock>".into() }
    if digits_run(5) || (s.len() >= 10 && s.as_bytes()[4] == b'-' && s.as_bytes()[7] == b'-') { return "<time>".into() }
    s.chars().take(80).collect()
}

/// Numbers whose VALUE is part of a decision (a count of tries) and stays in the skeleton.
const KEEP_NUMBERS: &[&str] = &["attempt", "retries", "step", "steps", "burst", "bursts", "cycles"];

fn brief(v: &Value, key: &str, depth: usize) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => if KEEP_NUMBERS.contains(&key) && n.is_u64() { n.to_string() } else { "#".into() },
        Value::String(s) => mask_str(s),
        Value::Array(_) => "[..]".into(),
        Value::Object(o) if depth >= 1 => format!("{{{}}}", o.keys().cloned().collect::<Vec<_>>().join(",")),
        Value::Object(o) => o.iter().map(|(k, v)| format!("{k}={}", brief(v, k, depth + 1))).collect::<Vec<_>>().join(" "),
    }
}

/// Events that measure the machine or repeat for as long as something runs: they are not decisions, and how many there are depends on the
/// speed of the computer. A run of them between two decisions is written as one line `~ kind kind`.
const CHATTER: &[&str] = &[
    "frame_gap", "memory", "engine_stalled", "guide_correction", "guide_response", "guide_boost", "exposure", "lane", "disc_position_missing",
    "frames_dropped", "buffer_sized", "tracker_reseeded", "usb_trouble", "session_log_stopped", "mount_slew_finished", "capture_stop_waiting",
    "mount_moving_not_ours",
];

/// Events that are left out altogether: a prediction the Sun model logs on its own schedule, at no decision of the engine.
/// `mount_tracking_changed` is the mount's own flag noticed by the periodic read: when it is noticed, relative to the decisions around it, depends
/// on the read; the command that changed it is in the mount ledger.
/// The others are measurements of the machine (how many there are, and whether there is one at all, depends on its speed).
const IGNORED: &[&str] = &["sun_predicted", "mount_tracking_changed", "frame_gap", "memory", "engine_stalled", "usb_trouble", "buffer_sized", "frames_dropped", "session_log_stopped", "mount_slew_finished", "tracker_reseeded", "tracking_lost", "tracking_found"];

/// The journal of a scenario as a skeleton: one line per decision, in order.
pub(super) fn event_skeleton(events: &[Value], scrub_flip_outcome: bool) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut chatter: Vec<String> = Vec::new();
    fn flush(out: &mut Vec<String>, chatter: &mut Vec<String>) {
        if !chatter.is_empty() {
            chatter.sort();
            chatter.dedup();
            out.push(format!("~ {}", chatter.join(" ")));
            chatter.clear();
        }
    }
    for e in events {
        let kind = e["event"].as_str().unwrap_or("?");
        if IGNORED.contains(&kind) { continue }
        if CHATTER.contains(&kind) { chatter.push(kind.to_string()); continue }
        flush(&mut out, &mut chatter);
        // (the mount's tracking flag is not in it: when the engine notes that it changed, against an event, depends on the mount's read; the ledger has the commands)
        let ctx = format!("guide={} capture={}", e["guide"].as_str().unwrap_or("-"), e["capture"].as_str().unwrap_or("-"));
        let mut detail = e["detail"].clone();
        if scrub_flip_outcome { scrub_flip(kind, &mut detail) }
        let line = format!("{kind} [{}] {ctx} {}", e["severity"].as_str().unwrap_or("-"), brief(&detail, "", 0));
        // the same decision again and again (a repeating kind) is one line
        if out.last().is_some_and(|l| l.trim_end_matches('+') == line) {
            if !out.last().unwrap().ends_with('+') { let l = out.pop().unwrap(); out.push(format!("{l}+")) }
            continue;
        }
        out.push(line);
    }
    // a run of chatter after the last decision is not written: whether the last line of the journal is one depends on the speed of the machine
    canonical_order(out).join("\n") + "\n"
}

/// The events the skeleton hides (`tracking_lost`, `frame_gap`, `engine_stalled`), for the text of a failure: they say whether the machine was starved.
fn hidden_events(events: &[Value]) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut stall = 0.0f64;
    for e in events {
        let kind = e["event"].as_str().unwrap_or("?");
        if !["tracking_lost", "frame_gap", "engine_stalled"].contains(&kind) { continue }
        stall = stall.max(e["detail"]["seconds"].as_f64().unwrap_or(0.0)).max(e["detail"]["gap_s"].as_f64().unwrap_or(0.0));
        lines.push(format!("  seq {} {kind} {}", e["seq"], brief(&e["detail"], "", 0)));
    }
    if lines.is_empty() { return String::new() }
    let mut out = format!("\nevents the comparison hides:\n{}", lines.join("\n"));
    if stall >= 1.0 { out.push_str(&format!("\nthe machine stalled for {stall:.1} s during this scenario; this is not a golden change")) }
    out
}

/// What a flip ENDED in, when the Sun is back in the picture just before it ends (a search that found it): whether the flip's last look judged
/// the picture, or found the tracker not yet holding the Sun, depends on the speed of the machine. A scenario that pins the search, not the end,
/// says so (`Scn::scrub_flip_outcome`) and these fields are left out of its `flip_done` and its notice.
fn scrub_flip(kind: &str, detail: &mut Value) {
    let Some(o) = detail.as_object_mut() else { return };
    if kind == "flip_done" {
        for k in ["result", "summary", "calibration", "turned_over", "turned_over_from", "image_turned_over", "flip_rotation", "framing", "target_px", "post_error_px", "ended_in"] { o.remove(k); }
    }
    if kind == "notice" { for k in ["text", "params", "level"] { o.remove(k); } }
}

/// A notice is raised on its own path, often in the same turn as the event it tells about (`flip_done` and the notice of the flip's result), and
/// which comes first has differed between a Mac and the CI runner. So a notice and the line before it and after it are one group, and a group is
/// written in sorted order: the events of one turn are compared as a set. A line of chatter (`~`) ends a group.
fn canonical_order(mut lines: Vec<String>) -> Vec<String> {
    let is_notice = |l: &str| l.starts_with("notice ");
    let n = lines.len();
    let mut in_group = vec![false; n];
    for i in 0..n {
        if is_notice(&lines[i]) {
            for j in i.saturating_sub(1)..=(i + 1).min(n.saturating_sub(1)) {
                if !lines[j].starts_with('~') { in_group[j] = true }
            }
        }
    }
    let mut i = 0;
    while i < n {
        if !in_group[i] { i += 1; continue }
        let mut j = i;
        while j < n && in_group[j] { j += 1 }
        lines[i..j].sort();
        i = j;
    }
    lines
}

/// The mount's ledger: runs of guide pulses are one line (their number and signs depend on the seeing and the speed of the machine).
pub(super) fn mount_trace(entries: &[String]) -> String {
    let mut out: Vec<String> = Vec::new();
    for e in entries {
        let e = if e.starts_with("guide ") { "guide*".to_string() } else { e.clone() };
        if out.last() != Some(&e) || !e.ends_with('*') { out.push(e) }
    }
    // a search that looks again and again (a goto, then the rate and tracking again) is as long as the machine is slow: two or more of the same
    // three lines in a row are one `(...)*` line
    let mut k = 0;
    let mut folded: Vec<String> = Vec::new();
    while k < out.len() {
        if k + 5 < out.len() && out[k + 3..k + 6] == out[k..k + 3] && out[k].starts_with("goto") {
            let block = out[k..k + 3].to_vec();
            let mut m = k;
            while m + 3 <= out.len() && out[m..m + 3] == block[..] { m += 3 }
            folded.push(format!("({} / {} / {})*", block[0], block[1], block[2]));
            k = m;
        } else { folded.push(out[k].clone()); k += 1 }
    }
    folded.join("\n") + "\n"
}

/// The camera's ledger: a run of control changes is one line with the controls it touched.
pub(super) fn camera_trace(entries: &[String]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut run: Vec<String> = Vec::new();
    fn flush(out: &mut Vec<String>, run: &mut Vec<String>) {
        if !run.is_empty() { run.sort(); run.dedup(); out.push(format!("set_control* {}", run.join(" "))); run.clear() }
    }
    for e in entries {
        if let Some(id) = e.strip_prefix("set_control ") { run.push(id.to_string()); continue }
        flush(&mut out, &mut run);
        out.push(e.clone());
    }
    flush(&mut out, &mut run);
    out.join("\n") + "\n"
}

/// Keys of the status that are measurements of the machine, the clock or the run, not of what the engine decided.
pub(super) const STATUS_DROP: &[&str] = &[
    "perf", "memory", "seq", "epoch", "event_head", "server_time_unix_ms", "server_tz", "fps", "mean", "saturated", "histogram", "histograms", "version",
    "engine_stalled_s", "platform", "uptime_s", "preview_seq", "temperature_c", "temp_c", "last_file", "frames", "disk_free_bytes", "frame_seq", "age_s",
];

/// The status reduced to its shape: strings, enums, booleans, option-ness and short array lengths stay; numbers become their kind (a float is "float").
fn status_shape(v: &Value, key: &str) -> Value {
    match v {
        Value::Object(o) => Value::Object(o.iter().filter(|(k, _)| !STATUS_DROP.contains(&k.as_str()) && !k.ends_with("_ms") && !k.ends_with("_unix") && !k.ends_with("_at"))
            .map(|(k, v)| (k.clone(), status_shape(v, k))).collect()),
        Value::Array(a) if a.len() > 6 => Value::String("array of more than 6".into()),
        Value::Array(a) => Value::Array(a.iter().map(|x| status_shape(x, key)).collect()),
        Value::Number(n) => {
            if ["width", "height", "binning", "bits"].contains(&key) { Value::Number(n.clone()) }
            else if n.is_f64() { json!(if n.as_f64().is_some_and(f64::is_finite) { "float" } else { "float (not finite)" }) } // not even its sign: the sky, and so the sign of an altitude, depends on the time of day
            else { json!("int") }
        }
        Value::String(s) => Value::String(mask_str(s)),
        other => other.clone(),
    }
}

/// The parts of the status that come from the machine the test runs on (or from the clock), not from what the engine decided. A golden must be the
/// same on a Mac, on the CI runner and on a Pi, so these are taken OUT, as a class: whole top-level objects that are probed from the host
/// (`/proc`, `/sys`, `timedatectl`, `statvfs`, the hostname, the libraries found on the disk, the time of day), and the host-probed fields inside
/// the objects that stay (the RAM and the drive the buffer was sized from, the USB link of the camera).
const HOST_TOP: &[&str] = &[
    "box", "setup", "clock", "power", "power_off_available", "session_log", "camera_sdk", "toupcam_sdk", "qhy_sdk", "solver", "startup", "memory", "perf",
    "sky_sun", "sky_targets", "sync_crossed", "usb_trouble", "server_tz", "server_time_unix_ms", "epoch", "event_head", "seq", "version", "engine_stalled_s", "eclipse_settings", "platform",
];
/// `(object, key)` pairs inside the objects that stay.
const HOST_NESTED: &[(&str, &str)] = &[
    ("camera", "usb"), ("capture", "ram_available_mb"), ("capture", "buffer_mb"), ("capture", "buffer_capacity"), ("capture", "buffer_queued"),
    ("capture", "disk_mb_s"), ("capture", "drive_link_mbps"), ("capture", "drive_mb_s"), ("capture", "direct_io"), ("capture", "dropped"),
    ("optics", "measured_radius_px"), ("optics", "measured_scale_arcsec_px"), ("optics", "measured_source"), ("optics", "suggested_effective_focal_mm"), ("optics", "suggested_multiplier"), ("optics", "setup"),
    ("after_burst", "guiding_priority"), ("mount", "site_time"), ("mount", "slewing"), ("mount", "info"), ("mount", "link"), ("mount", "link_up"),
];

pub(super) fn host_free(v: &mut Value) {
    let Some(o) = v.as_object_mut() else { return };
    for k in HOST_TOP { o.remove(*k); }
    for (obj, key) in HOST_NESTED {
        if let Some(Value::Object(inner)) = o.get_mut(*obj) { inner.remove(*key); }
    }
}

/// The tree a scenario wrote, one path per line, with times in names masked and the key set of each JSON note.
fn file_tree(root: &Path) -> String {
    fn mask_name(n: &str) -> String {
        // a day folder (2026-12-14) is a date; then a run of 4 or more digits is a time (the numbering of bursts has 3 digits and stays)
        let b = n.as_bytes();
        let is_date = |i: usize| i + 10 <= b.len() && (0..10).all(|k| if k == 4 || k == 7 { b[i + k] == b'-' } else { b[i + k].is_ascii_digit() });
        let mut dated = String::new();
        let mut i = 0;
        while i < n.len() {
            if is_date(i) { dated.push_str("<date>"); i += 10 } else { dated.push(b[i] as char); i += 1 }
        }
        let n = dated.as_str();
        let mut out = String::new();
        let mut run = String::new();
        for c in n.chars().chain(std::iter::once('\0')) {
            if c.is_ascii_digit() { run.push(c); continue }
            if run.len() >= 4 { out.push_str("<N>") } else { out.push_str(&run) }
            run.clear();
            if c != '\0' { out.push(c) }
        }
        out
    }
    fn walk(root: &Path, d: &Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            let rel = p.strip_prefix(root).unwrap().to_string_lossy().to_string();
            let rel = rel.split('/').map(mask_name).collect::<Vec<_>>().join("/");
            if rel.starts_with("logs") || rel.ends_with(".tmp") { continue }
            if p.is_dir() { out.push(format!("{rel}/")); walk(root, &p, out) } else {
                let keys = if p.extension().is_some_and(|x| x == "json") {
                    std::fs::read(&p).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|v| v.as_object().map(|o| format!(" keys: {}", o.keys().cloned().collect::<Vec<_>>().join(","))))
                } else { None };
                out.push(format!("{rel}{}", keys.unwrap_or_default()));
            }
        }
    }
    let mut v = Vec::new();
    walk(root, root, &mut v);
    v.sort();
    v.join("\n") + "\n"
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The golden files.

fn golden_dir(scenario: &str) -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("golden").join(scenario) }

pub(super) fn recording() -> bool { std::env::var("RECORD_GOLDENS").is_ok_and(|v| !v.is_empty() && v != "0") }

/// A line diff (longest common subsequence) for the failure message: the changed lines with one line of context on each side.
pub(super) fn line_diff(old: &str, new: &str) -> String {
    let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let mut t = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() { for j in (0..b.len()).rev() { t[i][j] = if a[i] == b[j] { t[i + 1][j + 1] + 1 } else { t[i + 1][j].max(t[i][j + 1]) } } }
    let (mut i, mut j) = (0, 0);
    let mut rows: Vec<(char, &str)> = Vec::new();
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] { rows.push((' ', a[i])); i += 1; j += 1 }
        else if j < b.len() && (i == a.len() || t[i][j + 1] >= t[i + 1][j]) { rows.push(('+', b[j])); j += 1 }
        else { rows.push(('-', a[i])); i += 1 }
    }
    let near = |k: usize| (k.saturating_sub(1)..=(k + 1).min(rows.len() - 1)).any(|m| rows[m].0 != ' ');
    let mut out = String::new();
    let mut skipped = false;
    for (k, (c, l)) in rows.iter().enumerate() {
        if *c != ' ' || near(k) { out.push_str(&format!("{c} {l}\n")); skipped = false } else if !skipped { out.push_str("  ...\n"); skipped = true }
    }
    out
}

/// Compares `actual` with the golden file (or writes it when `RECORD_GOLDENS=1`). Returns a message when it differs.
pub(super) fn check_golden(scenario: &str, file: &str, actual: &str) -> Option<String> {
    let path = golden_dir(scenario).join(file);
    if recording() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, actual).unwrap();
        return None;
    }
    match std::fs::read_to_string(&path) {
        Ok(g) if g == actual => None,
        Ok(g) => Some(format!("golden {scenario}/{file} differs (- golden, + this run):\n{}", line_diff(&g, actual))),
        Err(_) => Some(format!("golden {scenario}/{file} does not exist; record it with RECORD_GOLDENS=1 and say why in the pull request. This run produced:\n{actual}")),
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The scenario.

/// A scenario in progress: the engine, its simulated sky, the recorders and the checkpoints.
pub(super) struct Scn {
    pub name: &'static str,
    pub h: Handle,
    pub sky: SimSky,
    pub dir: PathBuf,
    pub storage: Arc<Storage>,
    pub mount: Arc<Ledger>,
    pub camera: Arc<Ledger>,
    pub switches: Arc<MountSwitches>,
    checkpoints: Vec<(String, Value)>,
    /// Leave out how a flip ended (see `scrub_flip`).
    pub scrub_flip_outcome: bool,
    /// Top-level keys of the status left out of THIS scenario's checkpoints, each for a race named where it is set (never a global list).
    pub drop_status: Vec<&'static str>,
    /// What happened to every frame the camera delivered (see `ledger.rs`); recorded by every scenario, a golden only for those that ask (`frames_golden`).
    pub frames: Arc<FrameLedger>,
    /// This scenario's golden is the frame ledger alone (`frames.txt`): the ledger scenarios do not repeat the events, the status and the files of the others.
    frames_only: bool,
    _turn: tokio::sync::SemaphorePermit<'static>,
}

impl Scn {
    /// Starts an engine of its own (its own data folder) and takes its turn on the CPU (`real_time_turn`).
    pub async fn start(name: &'static str) -> Scn { Scn::start_with(name, |_| {}).await }

    /// As `start`, with the camera on its own thread or on the engine thread, whatever the environment says.
    pub async fn start_in_mode(name: &'static str, camera_thread: bool) -> Scn { Scn::start_with_mode(name, |_| {}, camera_thread).await }

    /// The same, with something put in the data folder before the engine starts (a motion-intent record a killed process left, say).
    pub async fn start_with(name: &'static str, prepare: impl FnOnce(&Path)) -> Scn { Scn::start_with_mode(name, prepare, camera_thread_from_env()).await }

    /// As `start`, on the fixed sky clock (`fix_the_sky_clock`): for a scenario whose geometry (the Sun's place, the sidereal time) must not depend on
    /// the date and the time of day it runs. Its helpers read the clock with `skyctl_core::clock::sky_now()`.
    pub async fn start_at_the_fixed_sky(name: &'static str) -> Scn { Scn::start_full(name, |_| {}, camera_thread_from_env(), true).await }

    pub async fn start_with_mode(name: &'static str, prepare: impl FnOnce(&Path), camera_thread: bool) -> Scn { Scn::start_full(name, prepare, camera_thread, false).await }

    async fn start_full(name: &'static str, prepare: impl FnOnce(&Path), camera_thread: bool, fixed_sky: bool) -> Scn {
        let turn = crate::engine::real_time_turn().await;
        let dir = std::env::temp_dir().join(format!("skyctl-scenario-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        prepare(&dir);
        // On macOS a path under /Volumes is a drive (`read_mounts`), and a drive's folder must exist: with TMPDIR on an external disk the data folder is
        // made here (tests only; the server's own checks are unchanged). An internal temp folder stays as it was.
        #[cfg(not(target_os = "linux"))]
        if dir.starts_with("/Volumes") { let _ = std::fs::create_dir_all(dir.join("data")); }
        let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
        let camera = Arc::new(Ledger::default());
        CAMERA_LEDGERS.lock().unwrap().get_or_insert_with(HashMap::new).insert(storage.dir(), camera.clone());
        let frames = Arc::new(FrameLedger::default());
        ledger::register(storage.dir(), frames.clone());
        let sky = SimSky::new();
        if fixed_sky { crate::engine::fix_the_sky_clock(&sky); }
        let (h, _jh) = spawn_with_camera_thread(storage.clone(), Arc::new(AtomicBool::new(false)), Arc::new(preview::Demand::default()), sky.clone(), camera_thread);
        Scn { name, h, sky, dir, storage, mount: Arc::new(Ledger::default()), camera, switches: Arc::new(MountSwitches::default()), checkpoints: Vec::new(), scrub_flip_outcome: false, drop_status: Vec::new(), frames, frames_only: false, _turn: turn }
    }

    /// A command, with the rule that the status is published before the reply (a client that gets the reply and reads the status sees the effect).
    pub async fn cmd(&self, c: Command) -> Reply {
        let before = self.h.status.borrow().seq;
        let r = self.h.call(c).await;
        assert!(self.h.status.borrow().seq > before, "scenario {}: the status was not published between a command and its reply (status.seq {before})", self.name);
        r
    }

    /// A command that must be accepted.
    pub async fn ok(&self, c: Command) -> Value {
        self.cmd(c).await.unwrap_or_else(|e| panic!("scenario {}: a command that must be accepted was refused: {e}", self.name))
    }

    /// Connects the simulated mount, behind the recorder.
    pub async fn connect_sim_mount(&self) {
        self.connect_mount(Box::new(skyctl_mount::simulator::SimMount::new(self.sky.clone()))).await
    }

    /// Connects `inner` (any mount) behind the recorder.
    pub async fn connect_mount(&self, inner: Box<dyn Mount>) {
        let driver = format!("scenario-mount-{}", self.name); // no process id: the status shows this name
        crate::stopwatch::test_support::put(&driver, Box::new(RecMount { inner, ledger: self.mount.clone(), switches: self.switches.clone() }));
        self.ok(Command::ConnectMount { driver, device: None }).await;
    }

    /// Puts a simulated mount where the engine's auto-reconnect finds it again (same driver name as `connect_sim_mount`), without connecting it.
    pub fn offer_sim_mount_again(&self) {
        let inner: Box<dyn Mount> = Box::new(skyctl_mount::simulator::SimMount::new(self.sky.clone()));
        crate::stopwatch::test_support::put(&format!("scenario-mount-{}", self.name), Box::new(RecMount { inner, ledger: self.mount.clone(), switches: self.switches.clone() }));
    }

    /// Waits for the first picture of the camera (its size is known when it opens, before any picture exists).
    pub async fn first_picture(&self) {
        self.until(15.0, "a first picture", |st| st.camera.as_ref().is_some_and(|c| c.picture_ready)).await;
    }

    /// Waits until what `finish` reads has stopped changing: the journal head, the two ledgers and the file tree are the same on three looks
    /// 50 ms apart (the writer threads are then done), for at most 2 s times `test_slack()`.
    async fn settle(&self) {
        let t0 = Instant::now();
        let look = || (self.h.journal.head(), self.mount.entries().len(), self.camera.entries().len(), file_tree(&self.dir.join("data")));
        let (mut last, mut same) = (look(), 0);
        while same < 3 && t0.elapsed().as_secs_f64() < 2.0 * test_slack() {
            tokio::time::sleep(Duration::from_millis(50)).await;
            let now = look();
            if now == last { same += 1 } else { last = now; same = 0 }
        }
    }

    /// Waits for a condition on the status; the deadline (scaled by `test_slack()`) only ends a hung test.
    pub async fn until(&self, secs: f64, what: &str, f: impl Fn(&Status) -> bool) {
        let t0 = Instant::now();
        while t0.elapsed().as_secs_f64() < secs * test_slack() {
            if f(&self.h.status.borrow()) { return }
            tokio::time::sleep(Duration::from_millis(40)).await;
        }
        let s = self.h.status.borrow();
        panic!("scenario {}: {what}: not within {secs} s (guiding {}, capture {}, flip {:?}, goto {}, error {:?})", self.name, s.guiding.state, s.capture.state, s.flip.as_ref().map(|f| f.phase.clone()), s.goto.is_some(), s.error);
    }

    /// Waits until the journal has an event of this kind after `since`; returns its seq.
    pub async fn until_event(&self, secs: f64, kind: &str, since: u64) -> u64 {
        let t0 = Instant::now();
        loop {
            if let Some(e) = self.h.journal.since(since, 2000).events.iter().find(|e| e["event"] == kind) { return e["seq"].as_u64().unwrap() }
            assert!(t0.elapsed().as_secs_f64() < secs * test_slack(), "scenario {}: no `{kind}` event within {secs} s", self.name);
            tokio::time::sleep(Duration::from_millis(40)).await;
        }
    }

    /// The common start of the Sun scenarios: camera, profile, optics, mount tracking, the Sun found and the tracker holding it.
    pub async fn sun_session_up_to_tracking(&self) {
        self.ok(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await;
        self.ok(Command::SetProfile { id: "sun_ha".into() }).await;
        // the optics that make the simulated disc (300 px) the size the engine expects
        self.ok(Command::SetOptics { focal_length_mm: Some(242.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await;
        self.connect_sim_mount().await;
        self.ok(Command::MountTracking { enabled: Some(true), rate: None }).await;
        self.until(15.0, "the Sun is found", |s| s.sun.is_some()).await;
        self.ok(Command::StartTracking { mode: "limb".into(), x: None, y: None, radius: None }).await;
        self.until(15.0, "the tracker runs", |s| s.tracking.as_ref().is_some_and(|t| !t.lost)).await;
        self.until(15.0, "the mount's own position is read", |s| s.mount.as_ref().and_then(|m| m.pointing.as_ref()).is_some()).await;
    }

    /// The golden of this scenario is the frame ledger (`frames.txt`) and nothing else; `finish` also asserts the two ledger properties.
    pub fn frames_golden(&mut self) { self.frames_only = true; }

    /// Records the shape of the status now under `name` (golden `status-<name>.json`).
    pub fn checkpoint(&mut self, name: &str) {
        let mut v = serde_json::to_value(&*self.h.status.borrow()).unwrap();
        host_free(&mut v);
        if let Some(o) = v.as_object_mut() { for k in &self.drop_status { o.remove(*k); } }
        self.checkpoints.push((name.to_string(), status_shape(&v, "")));
    }

    /// Ends a test that has no golden files of the engine's own (the API shapes, the refusal matrix): forgets the camera ledger and the folder.
    pub fn discard(self) {
        if let Some(m) = CAMERA_LEDGERS.lock().unwrap().as_mut() { m.retain(|_, l| !Arc::ptr_eq(l, &self.camera)) }
        ledger::unregister(&self.frames);
        let _ = std::fs::remove_dir_all(&self.dir);
    }

    /// Compares everything with the golden files (or records them with `RECORD_GOLDENS=1`), and fails with the differences of all of them.
    pub async fn finish(self) {
        // let the writer threads of the event log and the files finish what they hold: wait for the things they write, not for a time
        self.settle().await;
        let events = self.h.journal.since(0, 2000).events;
        let mut parts: Vec<(String, String)> = vec![
            ("events.txt".into(), event_skeleton(&events, self.scrub_flip_outcome)),
            ("mount.txt".into(), mount_trace(&self.mount.entries())),
            ("camera.txt".into(), camera_trace(&self.camera.entries())),
            ("files.txt".into(), file_tree(&self.dir.join("data"))),
        ];
        for (n, v) in &self.checkpoints { parts.push((format!("status-{n}.json"), serde_json::to_string_pretty(v).unwrap() + "\n")) }
        let rows = self.frames.rows();
        let broken = if self.frames_only { ledger::check(&rows) } else { vec![] };
        if self.frames_only { parts = vec![("frames.txt".into(), ledger::summary(&rows))] }
        if recording() { let _ = std::fs::remove_dir_all(golden_dir(self.name)); }
        let bad: Vec<String> = parts.iter().filter_map(|(f, t)| check_golden(self.name, f, t)).collect();
        // a golden of this scenario that this run did not produce is stale
        let stale: Vec<String> = std::fs::read_dir(golden_dir(self.name)).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| !parts.iter().any(|(f, _)| f == n)).collect();
        if let Some(m) = CAMERA_LEDGERS.lock().unwrap().as_mut() { m.retain(|_, l| !Arc::ptr_eq(l, &self.camera)) }
        ledger::unregister(&self.frames);
        let _ = std::fs::remove_dir_all(&self.dir);
        assert!(broken.is_empty(), "scenario {}: the frame ledger's properties do not hold:\n{}", self.name, broken.join("\n"));
        assert!(bad.is_empty() && stale.is_empty(), "scenario {}:\n{}\nstale golden files (not produced by this run): {stale:?}{}", self.name, bad.join("\n"), if bad.is_empty() { String::new() } else { hidden_events(&events) });
    }
}
