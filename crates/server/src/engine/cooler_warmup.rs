//! Warm up a cooled camera when the person asks (ADR 0099).
//!
//! The ramp lives here and uses only what the `Camera` trait has: `cooler()`, `temperature_c()` and `set_cooler()`. The target rises 1 degree at a time
//! from the sensor's temperature over 5, 10 or 20 minutes (a step waits while the sensor is more than 2 degrees below the target), and the cooler is
//! switched off, with the ordinary immediate off, when its power has stayed at 3 % or less for 30 s with the target at or above the sensor. A time cap of
//! twice the chosen length ends it too, with a warning. Off stays immediate everywhere else (ADR 0040): only the person, a plan the person wrote or the
//! person's own Shut down ever starts a warm-up.
//!
//! A step is the ordinary cooler request, so the history, the status and the QHY keep-alive see a normal target. A new target or Off from the person
//! cancels the warm-up; a service stop ends it where it is (it is not resumed, and starting one drops the camera's `cooler_saved` entry so the restore
//! after a restart never cools a camera the person was warming).
use super::*;
use crate::status::{WarmupEnd, WarmupView};

/// What follows the warm-up.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum WarmThen { Stay, Disconnect, Shutdown }

impl WarmThen {
    pub(crate) fn as_str(self) -> &'static str { match self { WarmThen::Stay => "stay", WarmThen::Disconnect => "disconnect", WarmThen::Shutdown => "shutdown" } }
    pub(crate) fn parse(s: &str) -> Option<WarmThen> { match s { "stay" => Some(WarmThen::Stay), "disconnect" => Some(WarmThen::Disconnect), "shutdown" => Some(WarmThen::Shutdown), _ => None } }
}

/// The lengths the person may choose, in minutes (the sheet offers 5, 10 and 20; the API takes anything from 5 to 30).
pub(crate) const MINUTES_MIN: u32 = 5;
pub(crate) const MINUTES_MAX: u32 = 30;
pub(crate) const MINUTES_DEFAULT: u32 = 10;
/// The power, in percent, at or under which the cooler has nothing left to do.
const END_POWER_PCT: f64 = 3.0;
/// How far below the target the sensor may lag before a step waits for it.
const LAG_C: f64 = 2.0;

pub(super) struct Warmup {
    key: String,
    started: Instant,
    started_unix_ms: u64,
    from_c: f64,
    end_estimate_c: f64,
    minutes: u32,
    then: WarmThen,
    by: &'static str,
    target_c: f64,
    max_c: f64,
    step: Duration,
    next_step: Instant,
    /// Since when the power has been low with the cooler regulating (or the ramp at its estimate).
    low_since: Option<Instant>,
    /// Since when the camera has not answered.
    lost_since: Option<Instant>,
    last_read: Instant,
    temp_c: Option<f64>,
}

fn env_ms(name: &str, test_ms: u64, real: Duration) -> Duration {
    if let Some(v) = std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok()) { return Duration::from_millis(v); }
    if cfg!(test) { Duration::from_millis(test_ms) } else { real }
}
/// How long the power must stay low (30 s; `SKYCTL_WARMUP_HOLD_MS` is for the tests).
fn hold() -> Duration { env_ms("SKYCTL_WARMUP_HOLD_MS", 1500, Duration::from_secs(30)) }
/// How often the cooler is read while a warm-up runs.
fn read_every() -> Duration { env_ms("SKYCTL_WARMUP_READ_MS", 150, Duration::from_secs(1)) }
/// How long a camera that does not answer is waited for.
fn lost_after() -> Duration { env_ms("SKYCTL_WARMUP_LOST_MS", 1500, Duration::from_secs(10)) }
/// The time of one step (`SKYCTL_WARMUP_STEP_MS` replaces the computed one, for the tests).
fn step_time(minutes: u32, degrees: f64) -> Duration {
    if let Some(v) = std::env::var("SKYCTL_WARMUP_STEP_MS").ok().and_then(|v| v.parse::<u64>().ok()) { return Duration::from_millis(v); }
    if cfg!(test) { return Duration::from_millis(150); }
    Duration::from_secs_f64((minutes as f64 * 60.0 / degrees.max(1.0)).clamp(10.0, 60.0))
}

fn unix_ms() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64) }

impl Engine {
    /// The running warm-up as the status shows it.
    pub(super) fn warmup_view(&self) -> Option<WarmupView> {
        let w = self.cam.warmup.as_ref()?;
        let now = self.now();
        let steps_left = (w.end_estimate_c - w.target_c).max(0.0).ceil();
        let remaining = steps_left * w.step.as_secs_f64() + hold().as_secs_f64();
        let cap_left = (self.warmup_cap(w).saturating_sub(now.duration_since(w.started))).as_secs_f64();
        Some(WarmupView {
            started_unix_ms: w.started_unix_ms, from_c: w.from_c, target_c: w.target_c, end_estimate_c: w.end_estimate_c, minutes: w.minutes,
            then: w.then.as_str(), by: w.by, remaining_s: remaining.min(cap_left).ceil() as u64,
        })
    }

    /// The duration this camera was warmed over last time (what the sheet offers first).
    pub(super) fn warmup_minutes_for_camera(&self) -> Option<u32> {
        let cam = self.out.status.camera.as_ref()?;
        self.cam.warm_minutes.get(&format!("{}/{}", cam.driver, cam.id)).and_then(|v| v.as_u64()).map(|m| m as u32)
    }

    fn warmup_cap(&self, w: &Warmup) -> Duration {
        let m = (w.minutes * 2).max(10) as u64;
        if cfg!(test) || std::env::var_os("SKYCTL_WARMUP_STEP_MS").is_some() { return step_time(w.minutes, 1.0) * 300 + Duration::from_secs(5); }
        Duration::from_secs(m * 60)
    }

    pub(super) fn cmd_warm_up(&mut self, minutes: Option<u32>, then: WarmThen, by: &'static str) -> Reply {
        self.cam.camera.ensure_open()?;
        let cooler = self.cam.camera.cooler().ok_or_else(|| crate::msg::keyed("error.the_camera_has_no_cooler", &[]))?;
        if self.cam.warmup.is_some() { return Err(crate::msg::keyed("error.warmup_running", &[])); }
        if !matches!(self.capture.job, Job::Idle) || self.capture.draining.is_some() { return Err(crate::msg::keyed("error.warmup_not_while_recording", &[])); }
        if !cooler.on { return Err(crate::msg::keyed("error.warmup_cooler_is_off", &[])); }
        let key = { let c = self.out.status.camera.as_ref().ok_or("no camera open")?; format!("{}/{}", c.driver, c.id) };
        let minutes = minutes.or_else(|| self.cam.warm_minutes.get(&key).and_then(|v| v.as_u64()).map(|m| m as u32)).unwrap_or(MINUTES_DEFAULT);
        if !(MINUTES_MIN..=MINUTES_MAX).contains(&minutes) { return Err(crate::msg::keyed("error.warmup_minutes_range", &[])); }
        let temp = self.cam.camera.temperature_c().or_else(|| self.out.status.camera.as_ref().and_then(|c| c.temperature_c)).ok_or_else(|| crate::msg::keyed("error.warmup_no_temperature", &[]))?;
        let (min_c, max_c) = (cooler.target_min_c.unwrap_or(-100.0), cooler.target_max_c.unwrap_or(60.0));
        let from = temp.ceil().clamp(min_c, max_c);
        let end_estimate = self.warmup_end_estimate(&key, temp).clamp(from, max_c.max(from));
        let step = step_time(minutes, end_estimate - from);
        let now = self.now();
        let w = Warmup {
            key: key.clone(), started: now, started_unix_ms: unix_ms(), from_c: from, end_estimate_c: end_estimate, minutes, then, by, target_c: from, max_c,
            step, next_step: now + step, low_since: None, lost_since: None, last_read: now, temp_c: Some(temp),
        };
        // the first target is the sensor's temperature now: a cooler pulling hard towards a low target drops at once to what holding it costs (ADR 0099)
        self.cam.warmup = Some(w);
        self.ack_notices_with_prefix("notice.cooler_warmup_cancelled"); // a new warm-up: the one that was cancelled is history
        // a QHY camera whose cooler the library switched on by itself is not "on in the app": the start sends the switch too, so the keep-alive follows the ramp
        let sent = self.apply_cooler(skyctl_core::CoolerRequest { on: Some(true), target_c: Some(from), fan: None, heater: None });
        if let Err(e) = sent { self.cam.warmup = None; return Err(e); }
        // the restore after a restart must never cool a camera the person was warming
        let _ = crate::config::update(self.storage.config_file(), |m| {
            if let Some(s) = m.get_mut("cooler_saved").and_then(|v| v.as_object_mut()) { s.remove(&key); }
            let mut mins = m.get("warmup_minutes").and_then(|v| v.as_object().cloned()).unwrap_or_default();
            mins.insert(key.clone(), json!(minutes));
            m.insert("warmup_minutes".into(), Value::Object(mins));
        });
        self.cam.warm_minutes.insert(key.clone(), json!(minutes));
        self.cam.warmup_last = None;
        self.event("cooler_warmup_started", json!({ "camera": key, "from_c": from, "end_estimate_c": end_estimate, "minutes": minutes, "then": then.as_str(), "by": by }));
        log::info!("cooler of {key}: warming up from {from} C towards about {end_estimate} C over {minutes} min ({}, then {})", by, then.as_str());
        self.refresh_cooler();
        self.publish();
        Ok(json!({ "from_c": from, "end_estimate_c": end_estimate, "minutes": minutes, "then": then.as_str() }))
    }

    pub(super) fn cmd_cancel_warm_up(&mut self) -> Reply {
        if self.cam.warmup.is_none() { return Err(crate::msg::keyed("error.no_warmup_running", &[])); }
        self.cancel_warmup("person");
        Ok(json!({}))
    }

    /// What the sensor reads when nothing cools it: the temperature read when the cooler was last switched on with the power still at zero (kept per
    /// camera), else 15 degrees above the sensor now. The camera has no air sensor in the trait; a temperature alone is not trusted as the end.
    fn warmup_end_estimate(&self, key: &str, temp: f64) -> f64 {
        let cfg = crate::config::read(self.storage.config_file());
        cfg.get("cooler_ambient").and_then(|m| m.get(key)).and_then(|v| v.as_f64()).filter(|a| *a > temp).unwrap_or(temp + 15.0)
    }

    /// Called with the switch-on request's result: a cooler just switched on with its power still at zero says what the sensor reads uncooled.
    pub(super) fn remember_uncooled_temperature(&mut self, was_on: bool, temp_before: Option<f64>, power_before: Option<f64>) {
        if was_on || power_before.is_some_and(|p| p > END_POWER_PCT) { return; }
        let (Some(t), Some(c)) = (temp_before, self.out.status.camera.as_ref()) else { return };
        let key = format!("{}/{}", c.driver, c.id);
        let _ = crate::config::update(self.storage.config_file(), |m| {
            let mut a = m.get("cooler_ambient").and_then(|v| v.as_object().cloned()).unwrap_or_default();
            a.insert(key, json!((t * 10.0).round() / 10.0));
            m.insert("cooler_ambient".into(), Value::Object(a));
        });
    }

    /// The person (or a new target, or Off) ends the warm-up: the cooler holds the target it reached.
    pub(super) fn cancel_warmup(&mut self, by: &'static str) {
        let Some(w) = self.cam.warmup.take() else { return };
        let temp = self.out.status.camera.as_ref().and_then(|c| c.temperature_c);
        self.event("cooler_warmup_cancelled", json!({ "camera": w.key, "temp_c": temp, "target_c": w.target_c, "by": by }));
        log::info!("cooler of {}: the warm-up was cancelled ({by}) at {:?} C, target {} C", w.key, temp, w.target_c);
        self.cam.warmup_last = Some(WarmupEnd { ended_by: "cancelled", temp_c: temp, target_c: Some(w.target_c), at_unix_ms: unix_ms(), then: w.then.as_str() });
        if by == "person" { self.remember_cooler(); } // the target it reached is the person's again
        if by == "person" || by == "new_target" {
            self.notice_key("info", "notice.cooler_warmup_cancelled", &[("target", format!("{:.0}", w.target_c))]);
        }
        self.refresh_cooler();
        self.publish();
    }

    /// The warm-up ends without the cooler being switched off: the camera stopped answering or closed, or the service stops.
    pub(super) fn stop_warmup(&mut self, reason: &'static str) {
        let Some(w) = self.cam.warmup.take() else { return };
        let temp = w.temp_c;
        self.event("cooler_warmup_stopped", json!({ "camera": w.key, "temp_c": temp, "reason": reason }));
        log::warn!("cooler of {}: the warm-up stopped ({reason}) at {:?} C; the cooler may still be on", w.key, temp);
        self.cam.warmup_last = Some(WarmupEnd { ended_by: "stopped", temp_c: temp, target_c: Some(w.target_c), at_unix_ms: unix_ms(), then: w.then.as_str() });
        if reason == "camera_lost" {
            self.notice_key("warning", "notice.cooler_warmup_stopped", &[("temp", temp.map_or_else(|| "?".into(), |t| format!("{t:.1}")))]);
        }
        self.publish();
    }

    /// The ramp is over: the cooler is switched off at once and what follows is done.
    fn finish_warmup(&mut self, ended_by: &'static str) {
        let Some(w) = self.cam.warmup.take() else { return };
        let seconds = self.now().duration_since(w.started).as_secs();
        let power = self.out.status.camera.as_ref().and_then(|c| c.cooler.power_pct);
        let temp = w.temp_c;
        let off = self.apply_cooler(skyctl_core::CoolerRequest { on: Some(false), target_c: None, fan: None, heater: None });
        if let Err(e) = &off { log::warn!("cooler of {}: the warm-up's switch-off failed: {e}", w.key); }
        self.event("cooler_warmup_done", json!({ "camera": w.key, "temp_c": temp, "seconds": seconds, "ended_by": ended_by }));
        log::info!("cooler of {}: warmed up in {seconds} s ({ended_by}) at {:?} C, cooler off", w.key, temp);
        self.cam.warmup_last = Some(WarmupEnd { ended_by: "done", temp_c: temp, target_c: Some(w.target_c), at_unix_ms: unix_ms(), then: w.then.as_str() });
        let t = temp.map_or_else(|| "?".to_string(), |t| format!("{t:.1}"));
        if ended_by == "time_cap" {
            self.notice_key("warning", "notice.cooler_warmup_time_cap", &[("minutes", (w.minutes * 2).max(10).to_string()), ("temp", t.clone()), ("power", power.map_or_else(|| "?".into(), |p| format!("{p:.0}")))]);
        }
        match w.then {
            WarmThen::Disconnect => {
                match self.cmd_close_camera() {
                    Ok(_) => self.notice_key("ok", "notice.cooler_warmup_done_disconnected", &[("temp", t)]),
                    Err(e) => { log::warn!("cooler of {}: not disconnected after the warm-up: {e}", w.key); self.notice_key("ok", "notice.cooler_warmup_done", &[("temp", t)]) }
                }
            }
            _ => self.notice_key("ok", "notice.cooler_warmup_done", &[("temp", t)]),
        }
        self.refresh_cooler();
        self.publish();
    }

    /// Every turn: reads the cooler once a second while a warm-up runs, raises the target one step when it is time and ends the ramp when the cooler has nothing left to do.
    pub(super) fn step_warmup(&mut self) {
        let now = self.now();
        let Some(w) = self.cam.warmup.as_ref() else { return };
        if now.duration_since(w.last_read) < read_every() { return; }
        if self.out.status.camera.is_none() { return self.stop_warmup("camera_lost"); }
        let st = self.cam.camera.cooler();
        let temp = self.cam.camera.temperature_c();
        let Some(w) = self.cam.warmup.as_mut() else { return };
        w.last_read = now;
        let (Some(st), Some(temp)) = (st, temp) else {
            let since = *w.lost_since.get_or_insert(now);
            if now.duration_since(since) >= lost_after() { self.stop_warmup("camera_lost"); }
            return;
        };
        w.lost_since = None;
        w.temp_c = Some(temp);
        if let Some(c) = self.out.status.camera.as_mut() { c.temperature_c = Some(temp); }
        if !st.on { // someone switched it off by another way (the camera itself, a program): nothing left to ramp
            self.cam.warmup = None; // the cooler is already off: no second switch-off
            let w_key = self.out.status.camera.as_ref().map(|c| format!("{}/{}", c.driver, c.id)).unwrap_or_default();
            self.event("cooler_warmup_stopped", json!({ "camera": w_key, "temp_c": temp, "reason": "cooler_off" }));
            self.cam.warmup_last = Some(WarmupEnd { ended_by: "stopped", temp_c: Some(temp), target_c: None, at_unix_ms: unix_ms(), then: "stay" });
            self.refresh_cooler();
            self.publish();
            return;
        }
        let cap = self.warmup_cap(self.cam.warmup.as_ref().unwrap());
        let Some(w) = self.cam.warmup.as_mut() else { return };
        // the cooler is idle only when it is regulating (the sensor has followed the target) or the ramp is at its estimate
        let regulating = temp >= w.target_c - LAG_C || w.target_c >= w.end_estimate_c;
        let idle = st.power_pct.is_some_and(|p| p <= END_POWER_PCT) && w.target_c >= temp - 0.5 && regulating;
        let done = if idle {
            let since = *w.low_since.get_or_insert(now);
            now.duration_since(since) >= hold()
        } else { w.low_since = None; false };
        if done { return self.finish_warmup("power"); }
        if now.duration_since(w.started) >= cap { return self.finish_warmup("time_cap"); }
        // a camera that reports no power ends when the ramp has reached its estimate and the sensor is within 1 degree of it
        if st.power_pct.is_none() && w.target_c >= w.end_estimate_c && temp >= w.end_estimate_c - 1.0 { return self.finish_warmup("estimate"); }
        if now >= w.next_step && temp >= w.target_c - LAG_C && w.target_c < w.max_c {
            w.target_c = (w.target_c + 1.0).min(w.max_c);
            w.next_step = now + w.step;
            let target = w.target_c;
            if let Err(e) = self.apply_cooler(skyctl_core::CoolerRequest { on: None, target_c: Some(target), fan: None, heater: None }) {
                log::warn!("cooler warm-up: a step to {target} C failed: {e}");
            }
            self.refresh_cooler();
            self.publish();
        }
        self.refresh_cooler(); // the status follows the reading while a step waits
    }
}
