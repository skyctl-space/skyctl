//! What a plan run watches between frames besides its own limits (the Moon, the unguided time, drift, the focus and the clouds). Everything here is
//! opt-in per plan (`Form::rules`, the target's `autofocus` and `on_error`) except the hold on frames without stars. The only things that move are
//! the focuser (autofocus, focus offsets) and, for the drift check, the server's own Go to and centre; a hold never moves anything.

use crate::api::AppState;
use crate::engine::{Command, Handle};
use crate::night::{say, unix_now, EndWhy, Night, PlanRequest, POLL};
use crate::nightnodes::AutofocusTrigger;
use crate::status::Status;
use serde_json::{json, Map, Value};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// The run's rules that only a plan run has (never read from a request: `POST /api/night/plan` has none of them).
#[derive(Clone, Debug, Default)]
pub struct RunRules {
    pub guide: bool,
    /// Degrees; the target's position is `target`.
    pub moon_min_sep_deg: Option<f64>,
    pub moon_max_illumination_pct: Option<f64>,
    pub moon_down_only: bool,
    pub max_alt_deg: Option<f64>,
    /// The star-size alert: (rise in percent over the step's best frames, frames in a row). None: off.
    pub hfr: Option<(f64, u32)>,
    /// The frame's centre from the object: every Go to of the run uses it (`night::PlanRequest::aim`).
    pub offset: crate::aim::Offset,
    /// Right ascension (hours) and declination (degrees) of the frame's centre (the object plus `offset`).
    pub target: Option<(f64, f64)>,
    pub unguided_after_s: Option<f64>,
    pub cloud_hold: bool,
    pub cloud_check_s: f64,
    /// Seconds between drift checks, and the drift in arcminutes that centres again.
    pub recentre: Option<(f64, f64)>,
    pub af_after_flip: bool,
}

/// The longest picture a sweep made by a rule takes (a sweep at the step's own two minutes would cost half an hour).
pub const SWEEP_EXPOSURE_CAP_S: f64 = 10.0;

/// After the flip's Go to and centre: the tube has turned over and the mirror or focuser may have shifted. Autofocus before guiding starts again, so
/// that no pulse is judged on a sweep's pictures and the calibration is made at the focus the frames are taken at. A sweep that fails leaves the
/// focuser where it was, says so, and the run goes on. `false`: the run was stopped.
pub async fn focus_after_flip(engine: &Handle, st: &AppState, night: &Night, filter: Option<&str>, exposure_s: Option<f64>) -> bool {
    let Some(before) = engine.status_now().focuser.map(|f| f.position) else { return true };
    if let Some(f) = filter {
        if crate::nightnodes::select_filter(engine, night, f).await.is_err() {
            crate::nightrun::note(night, "autofocus_after_flip_skipped", json!({"why": "filter"}));
            return !night.stop.load(Ordering::Relaxed);
        }
    }
    let exposure_before = crate::nightnodes::snapshot(&engine.status_now()).exposure_us;
    let a = AutofocusTrigger { every_frames: 1, every_min: None, on_filter_change: false, on_temp_c: None, span: None, points: None, exposure_s: exposure_s.map(|e| e.min(SWEEP_EXPOSURE_CAP_S)), then_finer: None };
    let mid = crate::nightrun::motion_intent(night, "focuser");
    let r = crate::nightnodes::autofocus(st, night, &a).await;
    crate::nightrun::motion_done(night, mid, "focuser", match &r { crate::nightnodes::Focused::Done => "done", crate::nightnodes::Focused::Stopped => "stopped", _ => "failed" });
    if let Some(us) = exposure_before {
        let _ = engine.call(Command::SetControl { id: skyctl_core::camera::CTRL_EXPOSURE_US.into(), value: us }).await;
    }
    if matches!(r, crate::nightnodes::Focused::Failed) && engine.status_now().focuser.is_some_and(|f| f.position != before) {
        let _ = engine.call(Command::FocuserMove { to: Some(before), by: None }).await;
        let t0 = Instant::now();
        while engine.status_now().focuser.is_some_and(|f| f.moving || f.position != before) && t0.elapsed() < Duration::from_secs(120) && !night.stop.load(Ordering::Relaxed) {
            tokio::time::sleep(POLL).await;
        }
    }
    !night.stop.load(Ordering::Relaxed)
}

/// What the run remembers between frames and targets.
#[derive(Default)]
pub struct Memory {
    /// When the focus was last set by an autofocus (or the run began), the temperature then, and the filter the last frames or sweep went through.
    pub focus_at: Option<Instant>,
    pub focus_temp: Option<f64>,
    pub focus_filter: Option<String>,
    /// The filter, position, temperature and time of the last good autofocus (what an offset is learned against).
    pub last_sweep: Option<(String, u32, Option<f64>, f64)>,
    pub drift_at: Option<Instant>,
    pub unguided_since: Option<Instant>,
}

fn memory(night: &Night) -> std::sync::MutexGuard<'_, Memory> {
    night.memory.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn reset(night: &Night) {
    *memory(night) = Memory::default();
    night.guided_by_run.store(false, Ordering::Relaxed);
}

fn filter_now(st: &Status) -> Option<String> {
    let w = st.filter_wheel.as_ref()?;
    w.filters.get(w.position? as usize).cloned()
}

fn temp_now(st: &Status) -> Option<f64> {
    st.focuser.as_ref().and_then(|f| f.temperature_c)
}

// ------------------------------------------------------------------ the Moon

/// The first of the target's limits that closes it at a moment (`limits.rs`): the maximum altitude, the horizon, the Moon.
pub fn closed_now(rules: &RunRules, horizon: &crate::limits::Horizon, site: Option<skyctl_sky::horizon::Site>, unix: f64) -> Option<crate::limits::Closed> {
    let ((ra, dec), site) = (rules.target?, site?);
    crate::limits::closed(&rules.sky(), horizon, skyctl_sky::target::Target::fixed(ra, dec), site, unix)
}

impl RunRules {
    pub fn sky(&self) -> crate::limits::Rules {
        crate::limits::Rules { moon_min_sep_deg: self.moon_min_sep_deg, moon_max_illumination_pct: self.moon_max_illumination_pct, moon_down_only: self.moon_down_only, max_alt_deg: self.max_alt_deg }
    }
}

pub fn site_of(st: &Status) -> Option<skyctl_sky::horizon::Site> {
    st.site.as_ref().filter(|x| x.latitude.is_finite() && x.longitude.is_finite()).map(|x| skyctl_sky::horizon::Site::new(x.latitude, x.longitude))
}

pub fn limits_end(night: &Night, req: &PlanRequest, st: &Status) -> Option<EndWhy> {
    use crate::limits::Closed;
    closed_now(&req.run, &night.horizon(), site_of(st), unix_now()).map(|c| match c {
        Closed::MoonNear { sep_deg } => EndWhy::Moon { sep_deg },
        Closed::MoonBright { pct, max_pct } => EndWhy::MoonBright { pct, max_pct },
        Closed::MoonUp => EndWhy::MoonUp,
        Closed::High { alt_deg, max_deg } => EndWhy::High { alt_deg, max_deg },
        Closed::Horizon { alt_deg, az_deg } => EndWhy::Horizon { alt_deg, az_deg },
    })
}

// ------------------------------------------------------------------ guiding

/// The run has been without guiding for longer than the plan accepts.
pub fn unguided_too_long(night: &Night, rules: &RunRules, st: &Status) -> bool {
    let Some(limit) = rules.unguided_after_s.filter(|_| rules.guide) else { return false };
    let mut m = memory(night);
    if !crate::runguide::unguided(st) {
        m.unguided_since = None;
        return false;
    }
    m.unguided_since.get_or_insert_with(Instant::now).elapsed().as_secs_f64() >= limit
}

pub fn guided_again(night: &Night) {
    memory(night).unguided_since = None;
}

// ------------------------------------------------------------------ focus

/// Which autofocus trigger is due, if one is (`count`: frames since the last autofocus).
pub fn focus_due(a: &AutofocusTrigger, m: &Memory, count: u32, step_filter: Option<&str>, temp: Option<f64>) -> Option<&'static str> {
    if a.on_filter_change && step_filter.is_some() && m.focus_filter.is_some() && m.focus_filter.as_deref() != step_filter {
        return Some("filter");
    }
    if a.every_frames > 0 && count >= a.every_frames {
        return Some("frames");
    }
    if a.every_min.is_some_and(|min| m.focus_at.is_some_and(|t| t.elapsed().as_secs_f64() >= min * 60.0)) {
        return Some("time");
    }
    if a.on_temp_c.is_some_and(|c| matches!((m.focus_temp, temp), (Some(x), Some(y)) if (x - y).abs() >= c)) {
        return Some("temperature");
    }
    None
}

/// The step's frames start: the time and the temperature the triggers count from are taken now if nothing set them.
pub fn step_begins(night: &Night, st: &Status) {
    let mut m = memory(night);
    m.focus_at.get_or_insert_with(Instant::now);
    if m.focus_temp.is_none() {
        m.focus_temp = temp_now(st);
    }
    if m.drift_at.is_none() {
        m.drift_at = Some(Instant::now());
    }
}

pub fn frames_taken(night: &Night, filter: Option<&str>) {
    if let Some(f) = filter {
        memory(night).focus_filter = Some(f.to_string());
    }
}

/// How many frames of `exposure_s` fit before the next timed check (autofocus or drift), at least one.
pub fn frames_before_timer(night: &Night, a: Option<&AutofocusTrigger>, rules: &RunRules, exposure_s: Option<f64>) -> u32 {
    let m = memory(night);
    let left = [
        a.and_then(|a| a.every_min).zip(m.focus_at).map(|(min, t)| min * 60.0 - t.elapsed().as_secs_f64()),
        rules.recentre.zip(m.drift_at).map(|((every, _), t)| every - t.elapsed().as_secs_f64()),
    ]
    .into_iter()
    .flatten()
    .fold(f64::INFINITY, f64::min);
    match exposure_s.filter(|e| *e > 0.0) {
        Some(e) if left.is_finite() => (left / e).ceil().clamp(1.0, f64::from(u32::MAX)) as u32,
        _ => u32::MAX,
    }
}

/// After a sweep (failed or not): the triggers count from now, and a good one teaches the filter's offset.
pub fn swept(night: &Night, config: &Path, st: &Status, best: Option<u32>) {
    let (filter, temp) = (filter_now(st), temp_now(st));
    let mut m = memory(night);
    m.focus_at = Some(Instant::now());
    m.focus_temp = temp;
    m.focus_filter = filter.clone();
    let (Some(filter), Some(pos)) = (filter, best) else { return };
    let now = unix_now();
    let key = offsets_key(config, st);
    if !offsets_enabled(config, &key) {
        return;
    }
    let mut all = read_offsets(config, &key);
    if learn(&mut all, m.last_sweep.as_ref(), &filter, pos, temp, now) {
        write_offsets(config, &key, &all);
    }
    m.last_sweep = Some((filter, pos, temp, now));
}

// ------------------------------------------------------------------ focus offsets

/// A learned offset: steps from the first filter learned, when and at what temperature.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct Offset {
    pub steps: i64,
    pub at_unix: f64,
    pub temp_c: Option<f64>,
}

pub type Offsets = std::collections::BTreeMap<String, Offset>;

/// Two sweeps further apart than this (seconds, degrees) say nothing about the filters: the tube has moved.
const LEARN_WINDOW_S: f64 = 3600.0;
const LEARN_TEMP_C: f64 = 1.0;

/// The offsets are learned from two sweeps close in time and temperature: the newer filter is the older one's offset plus the difference of their
/// positions. The first filter learned is the zero. Returns whether something changed.
pub fn learn(all: &mut Offsets, last: Option<&(String, u32, Option<f64>, f64)>, filter: &str, pos: u32, temp: Option<f64>, now: f64) -> bool {
    let Some((other, other_pos, other_temp, at)) = last else { return false };
    if other == filter || now - at > LEARN_WINDOW_S || matches!((temp, other_temp), (Some(a), Some(b)) if (a - b).abs() > LEARN_TEMP_C) {
        return false;
    }
    let base = match all.get(other) {
        Some(o) => o.steps,
        None if all.is_empty() => {
            all.insert(other.clone(), Offset { steps: 0, at_unix: *at, temp_c: *other_temp });
            0
        }
        // the other filter is not known against the zero: only if this one is can it be tied in
        None => match all.get(filter) {
            Some(f) => {
                let steps = f.steps - (i64::from(pos) - i64::from(*other_pos));
                all.insert(other.clone(), Offset { steps, at_unix: *at, temp_c: *other_temp });
                return true;
            }
            None => return false,
        },
    };
    all.insert(filter.to_string(), Offset { steps: base + i64::from(pos) - i64::from(*other_pos), at_unix: now, temp_c: temp });
    true
}

/// Offsets are per optical setup and filter wheel (its serial number, else its name).
pub fn offsets_key(config: &Path, st: &Status) -> String {
    let setup = crate::config::read(config).get("optical_setup").and_then(Value::as_str).unwrap_or("").to_string();
    let wheel = st.filter_wheel.as_ref().map(|w| w.identity.clone().unwrap_or_else(|| w.name.clone())).unwrap_or_default();
    format!("{setup}|{wheel}")
}

fn entry(config: &Path, key: &str) -> Value {
    crate::config::read(config).get("focus_offsets").and_then(|v| v.get(key)).cloned().unwrap_or(Value::Null)
}

/// Whether the person switched offsets on for this rig (Equipment, Focuser).
pub fn offsets_enabled(config: &Path, key: &str) -> bool {
    entry(config, key)["enabled"] == Value::Bool(true)
}

pub fn read_offsets(config: &Path, key: &str) -> Offsets {
    serde_json::from_value(entry(config, key)["filters"].clone()).unwrap_or_default()
}

fn write_entry(config: &Path, key: &str, enabled: bool, o: &Offsets) {
    let mut all: Map<String, Value> = crate::config::read(config).get("focus_offsets").and_then(|v| v.as_object().cloned()).unwrap_or_default();
    if o.is_empty() && !enabled {
        all.remove(key);
    } else {
        all.insert(key.to_string(), json!({ "enabled": enabled, "filters": o }));
    }
    if let Err(e) = crate::config::set(config, "focus_offsets", Value::Object(all)) {
        log::warn!("the focus offsets were not saved: {e}");
    }
}

pub fn write_offsets(config: &Path, key: &str, o: &Offsets) {
    write_entry(config, key, offsets_enabled(config, key), o);
}

pub fn offsets_on(st: &AppState) -> bool {
    let key = offsets_key(st.storage.config_file(), &st.engine.status_now());
    offsets_enabled(st.storage.config_file(), &key)
}

/// At a filter change with offsets on and learned for both filters: the focuser moves by the difference (relative, so what the temperature did since
/// stays in it) and the change needs no sweep. `true` when it moved (or had nothing to move).
pub async fn apply_offset(st: &AppState, night: &Night, filter: Option<&str>) -> Result<bool, String> {
    let status = st.engine.status_now();
    let (Some(to), Some(from), Some(f)) = (filter, memory(night).focus_filter.clone(), status.focuser.as_ref()) else { return Ok(false) };
    if to == from {
        return Ok(false);
    }
    let key = offsets_key(st.storage.config_file(), &status);
    if !offsets_enabled(st.storage.config_file(), &key) {
        return Ok(false);
    }
    let all = read_offsets(st.storage.config_file(), &key);
    let (Some(a), Some(b)) = (all.get(&from), all.get(to)) else { return Ok(false) };
    let delta = b.steps - a.steps;
    let target = (i64::from(f.position) + delta).clamp(0, i64::from(f.max_step)) as u32;
    if target != f.position {
        st.engine.call(Command::FocuserMove { to: Some(target), by: None }).await?;
        let t0 = Instant::now();
        while st.engine.status_now().focuser.as_ref().is_some_and(|f| f.moving || f.position != target) {
            if night.stop.load(Ordering::Relaxed) || t0.elapsed() > Duration::from_secs(120) {
                let _ = st.engine.call(Command::FocuserHalt).await;
                return Err(crate::msg::keyed("night.recentre_timeout", &[("what", "focuser".into())]));
            }
            tokio::time::sleep(POLL).await;
        }
    }
    memory(night).focus_filter = Some(to.to_string());
    crate::nightrun::note(night, "focus_offset", json!({"from": from, "to": to, "steps": delta}));
    Ok(true)
}

// ------------------------------------------------------------------ drift

pub fn drift_due(night: &Night, rules: &RunRules) -> bool {
    rules.recentre.is_some_and(|(every, _)| memory(night).drift_at.is_some_and(|t| t.elapsed().as_secs_f64() >= every))
}

/// The target was just centred (a Go to with a solve): the clock of the drift check starts again.
pub fn centred(night: &Night) {
    memory(night).drift_at = Some(Instant::now());
}

/// A picture and a plate solve between frames; when the field is further from the target than the plan allows, the server's own Go to and centre
/// (the Sun guard and the limits hold). A solve that fails changes nothing. Returns whether the mount was sent.
pub async fn drift_check(st: &AppState, night: &Night, req: &PlanRequest, exposure_s: f64) -> bool {
    centred(night);
    let (Some((_, over)), Some((ra, dec)), Some(aim)) = (req.run.recentre, req.run.target, req.aim()) else { return false };
    let status = st.engine.status_now();
    if !status.solver.ready || !status.mount.as_ref().is_some_and(|m| m.tracking && m.slewing != Some(true)) {
        crate::nightrun::note(night, "drift_check_skipped", json!({"why": if status.solver.ready { "mount" } else { "solver" }}));
        return false;
    }
    let exposure = exposure_s.clamp(1.0, 30.0);
    night.recentre_stop.store(false, Ordering::Relaxed);
    if let Err(e) = crate::recentre::prove_position(st, exposure).await {
        crate::nightrun::note(night, "drift_check_failed", json!({"why": e}));
        return false;
    }
    let Some((sra, sdec)) = st.engine.status_now().solve.as_ref().and_then(|v| v.ra_j2000_hours.zip(v.dec_j2000_deg)) else { return false };
    let arcmin = skyctl_sky::separation::separation_deg(sra, sdec, ra, dec) * 60.0;
    crate::nightrun::note(night, "drift_checked", json!({"arcmin": (arcmin * 100.0).round() / 100.0, "over": over}));
    if arcmin <= over || night.stop.load(Ordering::Relaxed) || crate::runcontrol::cut(night).is_some() {
        return false;
    }
    let m = say("run.recentring_drift", &[("arcmin", format!("{arcmin:.1}"))]);
    night.set(|p| (p.message, p.message_key, p.message_params) = m);
    let mid = crate::nightrun::motion_intent(night, "goto");
    let r = crate::recentre::run_within(st, &aim, req.allow_unsynced_clock, exposure, over).await;
    crate::nightrun::motion_done(night, mid, "goto", if r.is_ok() { "done" } else { "failed" });
    crate::nightrun::note(night, "recentred", json!({"ok": r.is_ok(), "why": r.err()}));
    true
}

// ------------------------------------------------------------------ clouds

/// How a hold on frames without stars ended.
pub enum Cloud {
    Clear,
    Stopped,
    Over(EndWhy),
    /// A person asked for something (skip, end, pause): the runner looks.
    Asked,
}

/// Two pictures in a row with a quarter of the stars the target showed before.
const GOOD_PROBES: u32 = 2;

async fn probe(engine: &Handle, st: &AppState, stopped: &(dyn Fn() -> bool + Sync)) -> Result<u32, String> {
    engine.call(Command::Expose).await?;
    let len = engine.status_now().camera.and_then(|c| c.controls.iter().find(|x| x.id == skyctl_core::camera::CTRL_EXPOSURE_US).map(|x| x.value / 1e6)).unwrap_or(10.0);
    let (t0, mut saw) = (Instant::now(), false);
    loop {
        if stopped() {
            return Err("stopped".into());
        }
        let s = engine.status_now();
        let exposing = s.camera.as_ref().is_some_and(|c| c.exposing);
        saw |= exposing;
        if !exposing && (saw || t0.elapsed() > Duration::from_secs(5)) && s.camera.as_ref().is_some_and(|c| c.picture_ready) {
            break;
        }
        if t0.elapsed() > Duration::from_secs_f64(len + 60.0) {
            return Err("the picture did not arrive".into());
        }
        tokio::time::sleep(POLL).await;
    }
    let r = engine.call(Command::SaveLastExposure { format: Some("fits".into()) }).await?;
    let rel = r["file"].as_str().ok_or("no file")?.to_string();
    let path = st.storage.dir().join(&rel);
    tokio::task::spawn_blocking(move || crate::imagehistory::measure_file(&path, "", "", "").map(|r| r.stars)).await.map_err(|e| e.to_string())?
}

/// Holds the run while the frames show no stars: takes no frame of the plan, says it (and the alert goes with the run's state `holding`), and looks
/// with a test picture every `cloud_check_s`. Nothing here moves or parks the mount; past the flip limit tracking is switched off (a stop), and the
/// plan's own flip is made after the stars are back. The night's own limits and a person's requests end the hold.
pub async fn hold_for_stars(engine: &Handle, night: &Night, st: Option<&AppState>, req: &PlanRequest, earlier: u32) -> Cloud {
    let was = crate::runcontrol::show(night, "holding", say("run.holding_no_stars", &[]));
    crate::nightrun::note(night, "cloud_hold", json!({"earlier_stars": earlier}));
    let stopped = || night.stop.load(Ordering::Relaxed);
    let (mut good, mut off) = (0u32, false);
    let mut next = Instant::now() + Duration::from_secs_f64(req.run.cloud_check_s);
    let how = loop {
        if stopped() {
            break Cloud::Stopped;
        }
        if crate::runcontrol::cut(night).is_some() {
            break Cloud::Asked;
        }
        let s = engine.status_now();
        let (sun, alt) = crate::night::sky_now(&s);
        if let Some(why) = crate::night::must_end(req, sun, alt, unix_now()).or_else(|| limits_end(night, req, &s)) {
            break Cloud::Over(why);
        }
        if !off && req.flip_after_min.is_some_and(|l| crate::trackguard::past_the_limit(&s, l)) {
            off = true;
            let r = engine.call(Command::MountTracking { enabled: Some(false), rate: None }).await;
            crate::nightrun::note(night, "tracking_off_at_flip_limit", json!({"ok": r.is_ok(), "why": "no_stars"}));
        }
        if let Some(st) = st.filter(|_| Instant::now() >= next) {
            let halt = || stopped() || crate::runcontrol::cut(night).is_some();
            match probe(engine, st, &halt).await {
                Ok(stars) => {
                    good = if u64::from(stars) * 4 >= u64::from(earlier) && stars > 0 { good + 1 } else { 0 };
                    crate::nightrun::note(night, "cloud_probe", json!({"stars": stars}));
                }
                Err(e) => {
                    good = 0;
                    crate::nightrun::note(night, "cloud_probe_failed", json!({"why": e}));
                }
            }
            if good >= GOOD_PROBES {
                break Cloud::Clear;
            }
            // the second look comes soon after a good first one
            next = Instant::now() + Duration::from_secs_f64(if good > 0 { 1.0 } else { req.run.cloud_check_s });
        }
        tokio::time::sleep(POLL).await;
    };
    crate::night::forgive_no_stars(night, earlier);
    guided_again(night);
    if matches!(how, Cloud::Clear) {
        crate::nightrun::note(night, "cloud_cleared", json!({}));
        if let Some(was) = was {
            crate::runcontrol::show(night, was, say("run.stars_back", &[]));
        }
    }
    how
}

// ------------------------------------------------------------------ the offsets' routes

use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::Json;

/// `GET /api/focus-offsets`: the offsets learned for the optical setup and the filter wheel in use (`{setup, wheel, offsets: {filter: {steps, at_unix,
/// temp_c}}}`).
pub async fn offsets_get(State(st): State<AppState>) -> Response {
    let key = offsets_key(st.storage.config_file(), &st.engine.status_now());
    let (setup, wheel) = key.split_once('|').unwrap_or(("", ""));
    Json(json!({ "setup": setup, "wheel": wheel, "enabled": offsets_enabled(st.storage.config_file(), &key), "offsets": read_offsets(st.storage.config_file(), &key) })).into_response()
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
pub struct OffsetsBody {
    /// Learn and use offsets for this optical setup and filter wheel.
    pub enabled: bool,
}

/// `PUT /api/focus-offsets`: switches the offsets on or off for this rig. Moves nothing and forgets nothing.
pub async fn offsets_put(State(st): State<AppState>, Json(b): Json<OffsetsBody>) -> Response {
    let key = offsets_key(st.storage.config_file(), &st.engine.status_now());
    write_entry(st.storage.config_file(), &key, b.enabled, &read_offsets(st.storage.config_file(), &key));
    Json(json!({ "enabled": b.enabled })).into_response()
}

#[derive(serde::Deserialize, Default, schemars::JsonSchema)]
pub struct ForgetBody {
    /// The filter to forget; left out: every filter of this setup and wheel.
    pub filter: Option<String>,
}

/// `POST /api/focus-offsets/forget`: forgets learned offsets. Moves nothing.
pub async fn offsets_forget(State(st): State<AppState>, body: Option<Json<ForgetBody>>) -> Response {
    let filter = body.map(|b| b.0.filter).unwrap_or_default();
    let key = offsets_key(st.storage.config_file(), &st.engine.status_now());
    let mut all = read_offsets(st.storage.config_file(), &key);
    match &filter {
        Some(f) => {
            all.remove(f);
        }
        None => all.clear(),
    }
    write_offsets(st.storage.config_file(), &key, &all);
    memory(&st.opts.night).last_sweep = None;
    Json(json!({ "offsets": all })).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trigger() -> AutofocusTrigger {
        AutofocusTrigger { every_frames: 0, every_min: None, on_filter_change: false, on_temp_c: None, span: None, points: None, exposure_s: None, then_finer: None }
    }

    #[test]
    fn each_autofocus_trigger_fires_on_its_own_terms_and_no_other() {
        let mut m = Memory { focus_at: Some(Instant::now() - Duration::from_secs(20 * 60)), focus_temp: Some(10.0), focus_filter: Some("L".into()), ..Memory::default() };
        assert_eq!(focus_due(&trigger(), &m, 100, Some("Ha"), Some(0.0)), None, "nothing is asked, nothing runs");
        let a = AutofocusTrigger { every_min: Some(30.0), ..trigger() };
        assert_eq!(focus_due(&a, &m, 0, Some("L"), Some(10.0)), None);
        let a = AutofocusTrigger { every_min: Some(15.0), ..trigger() };
        assert_eq!(focus_due(&a, &m, 0, Some("L"), Some(10.0)), Some("time"));
        let a = AutofocusTrigger { on_filter_change: true, ..trigger() };
        assert_eq!(focus_due(&a, &m, 0, Some("L"), None), None);
        assert_eq!(focus_due(&a, &m, 0, Some("Ha"), None), Some("filter"));
        let a = AutofocusTrigger { on_temp_c: Some(1.0), ..trigger() };
        assert_eq!(focus_due(&a, &m, 0, Some("L"), Some(9.5)), None);
        assert_eq!(focus_due(&a, &m, 0, Some("L"), Some(8.9)), Some("temperature"));
        assert_eq!(focus_due(&a, &m, 0, Some("L"), None), None, "no sensor, no trigger");
        m.focus_temp = None;
        assert_eq!(focus_due(&a, &m, 0, Some("L"), Some(8.9)), None);
    }

    #[test]
    fn offsets_are_learned_from_sweeps_close_together_and_not_from_drift() {
        let mut o = Offsets::new();
        let sweep = |f: &str, p: u32, t: f64, at: f64| (f.to_string(), p, Some(t), at);
        assert!(!learn(&mut o, None, "L", 4000, Some(10.0), 0.0), "one sweep says nothing");
        assert!(learn(&mut o, Some(&sweep("L", 4000, 10.0, 0.0)), "Ha", 4120, Some(10.2), 600.0));
        assert_eq!((o["L"].steps, o["Ha"].steps), (0, 120));
        // the same filter again (drift with the temperature) changes nothing
        assert!(!learn(&mut o, Some(&sweep("Ha", 4120, 10.0, 600.0)), "Ha", 4090, Some(8.0), 700.0));
        // a third filter is tied to the zero through the one before it
        assert!(learn(&mut o, Some(&sweep("Ha", 4090, 8.0, 700.0)), "OIII", 4070, Some(8.0), 900.0));
        assert_eq!(o["OIII"].steps, 100);
        // too long, or too much temperature between them: not learned
        assert!(!learn(&mut o, Some(&sweep("L", 4000, 8.0, 0.0)), "R", 4200, Some(8.0), 4000.0));
        assert!(!learn(&mut o, Some(&sweep("L", 4000, 8.0, 0.0)), "R", 4200, Some(5.0), 10.0));
    }
}
