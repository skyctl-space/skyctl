use super::*;

// Refocus during a recording (decision D7 of docs/project/focus-tab-review-2026-12-27.md). Off by default. When it is due (every N minutes, or when the
// bursts get softer) and the recording is between two bursts with the last one saved, the recording is paused (the same pause as POST /api/capture/pause,
// its plan kept), the Refocus of the focus after a flip runs (measure, sweep, check, keep only a place that is no worse, else go back), and the recording
// is resumed. Never inside a burst, never a wide Find focus, never while frames are being saved.

/// How long to wait before trying again after a hold-back or a failure (in minutes): short, not a full interval.
pub(super) const RETRY_MIN: f64 = 10.0;
/// No refocus in the minutes before the automatic flip is due: the focus after the flip does it.
const FLIP_MARGIN_MIN: f64 = 15.0;
/// Not when this many bursts or fewer remain.
const LAST_BURSTS: u32 = 2;
/// The bursts right after a focus that make the reference, and the bursts in a row that must all be softer.
const REF_BURSTS: usize = 3;
const SUSTAIN: usize = 3;
/// A burst with fewer scored frames than this is not judged.
const MIN_SAMPLES: usize = 8;
/// Failures in a row after which it stops for the recording.
const MAX_FAILURES: u32 = 2;

pub(super) const INTERVAL_DEFAULT: u32 = 60;
pub(super) const SOFTER_DEFAULT: u32 = 15;

/// One minute. Tests shorten it (`TEST_MINUTE_MS`), so that "every 1 min" can be played in a few seconds.
pub(super) fn minute() -> Duration {
    #[cfg(test)]
    { return Duration::from_millis(tests::TEST_MINUTE_MS.load(std::sync::atomic::Ordering::Relaxed)); }
    #[cfg(not(test))]
    { Duration::from_secs(60) }
}

/// The points and bursts of the run: the Refocus's own, shorter in tests.
fn run_shape() -> (Option<u32>, Option<u32>) {
    #[cfg(test)]
    { return (Some(tests::TEST_POINTS.load(std::sync::atomic::Ordering::Relaxed)).filter(|v| *v > 0), Some(tests::TEST_BURSTS.load(std::sync::atomic::Ordering::Relaxed)).filter(|v| *v > 0)); }
    #[cfg(not(test))]
    { (None, None) }
}

#[derive(Copy, Clone, PartialEq, Debug)]
pub(super) enum Trigger { Interval, Softer }

#[derive(Clone, Debug)]
pub(super) struct RefocusSettings {
    pub(super) enabled: bool,
    pub(super) trigger: Trigger,
    pub(super) interval_min: u32,
    pub(super) softer_pct: u32,
}

impl Default for RefocusSettings {
    fn default() -> Self { RefocusSettings { enabled: false, trigger: Trigger::Interval, interval_min: INTERVAL_DEFAULT, softer_pct: SOFTER_DEFAULT } }
}

/// A refocus in progress: the recording is paused for it.
pub(super) struct RefocusRun {
    pub(super) from: u32,
    pub(super) outcome: Option<Outcome>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Outcome {
    Moved,
    /// The new place was not better: it went back.
    KeptWorse,
    /// Nothing moved and the picture said why (a flat or noisy curve: low light, cloud, seeing): try again soon, not a failure.
    Held(&'static str),
    Failed(&'static str),
    /// The person stopped it.
    Stopped,
}

/// What a finished run was, from the state of its result and the reason it went back (the key of the flip notice, `focus.last_back`).
pub(super) fn classify(state: &str, why: Option<&str>) -> Outcome {
    match state {
        "done" => Outcome::Moved,
        "stopped" => Outcome::Stopped,
        "kept" => match why {
            Some(w) if w.ends_with("_worse") => Outcome::KeptWorse,
            Some(w) if w.ends_with("_noise") => Outcome::Held("noisy"),
            Some(w) if w.ends_with("_changed") => Outcome::Held("changed"),
            Some(w) if w.ends_with("_edge") => Outcome::Failed("edge"),
            Some(w) if w.ends_with("_timeout") => Outcome::Failed("timeout"),
            _ => Outcome::Held("flat"),
        },
        _ => Outcome::Failed("failed"),
    }
}

/// What the engine knows when a refocus is due, to decide whether to hold it back.
pub(super) struct Ctx {
    /// Bursts still to take after the one just saved (None: no total).
    pub(super) remaining: Option<u32>,
    /// Minutes until the automatic flip is due, when one is expected.
    pub(super) to_flip_min: Option<f64>,
    /// The target is lost (tracking), or guiding holds its pulses because it lost the target.
    pub(super) target_lost: bool,
    pub(super) focuser_ready: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Held {
    /// Not now, again after the retry delay.
    Soon(&'static str),
    /// Not in this recording (only the last bursts remain), or nothing to do it with (no focuser): said once, no retry.
    Rest(&'static str),
}

/// The hold-back rules, the same for both triggers. `None`: go ahead.
pub(super) fn hold_back(c: &Ctx) -> Option<Held> {
    if !c.focuser_ready { return Some(Held::Rest("focuser")); }
    if c.remaining.is_some_and(|r| r <= LAST_BURSTS) { return Some(Held::Rest("last_bursts")); }
    if c.to_flip_min.is_some_and(|m| m <= FLIP_MARGIN_MIN && m > -30.0) { return Some(Held::Soon("flip")); }
    if c.target_lost { return Some(Held::Soon("tracking")); }
    None
}

/// The softer trigger: the bursts right after a focus make the reference (their median); it is due when the last `SUSTAIN` bursts in a row are all softer
/// than it by more than `pct` percent. One soft burst never counts. `bursts` keeps the first `REF_BURSTS` and the last `SUSTAIN`.
pub(super) fn softer_due(bursts: &[f64], pct: u32) -> bool {
    let Some(reference) = reference(bursts) else { return false };
    if bursts.len() < REF_BURSTS + SUSTAIN { return false; }
    let limit = reference * (1.0 - pct as f64 / 100.0);
    bursts[bursts.len() - SUSTAIN..].iter().all(|b| *b < limit)
}

/// How much softer the last bursts are than the reference, in percent (negative: sharper), once there are enough of them.
pub(super) fn softer_now(bursts: &[f64]) -> Option<f64> {
    let reference = reference(bursts)?;
    if bursts.len() < REF_BURSTS + SUSTAIN || reference <= 0.0 { return None; }
    let last = &bursts[bursts.len() - SUSTAIN..];
    let mean = last.iter().sum::<f64>() / SUSTAIN as f64;
    Some(((1.0 - mean / reference) * 1000.0).round() / 10.0)
}

fn reference(bursts: &[f64]) -> Option<f64> {
    if bursts.len() < REF_BURSTS { return None; }
    let mut r: Vec<f64> = bursts[..REF_BURSTS].to_vec();
    r.sort_by(|a, b| a.total_cmp(b));
    Some(r[REF_BURSTS / 2])
}

pub(super) struct Periodic {
    pub(super) settings: RefocusSettings,
    /// A recording is being watched (its timer runs).
    watching: bool,
    /// The interval's start: the recording's start, then the end of each run and of each pause (a flip restarts it).
    since: Option<Instant>,
    retry_at: Option<Instant>,
    failures: u32,
    stopped: bool,
    /// Refocus at the next gap between bursts whatever the trigger says ("Try now").
    force: bool,
    /// Why the last one was held back or skipped, kept while the state says "held".
    hold: Option<&'static str>,
    /// Said once for this recording: only the last bursts remain, or there is no focuser.
    rest_said: bool,
    pub(super) run: Option<RefocusRun>,
    // the softer trigger
    cur: Vec<f64>,
    cur_burst: u32,
    last_sample: Option<Instant>,
    bursts: Vec<f64>,
    last: Option<crate::status::RefocusLast>,
    /// What the status said last: a change publishes.
    sig: String,
}

impl Periodic {
    pub(super) fn new(settings: RefocusSettings) -> Self {
        Periodic { settings, watching: false, since: None, retry_at: None, failures: 0, stopped: false, force: false, hold: None, rest_said: false, run: None, cur: vec![], cur_burst: 0, last_sample: None, bursts: vec![], last: None, sig: String::new() }
    }

    pub(super) fn load(file: &std::path::Path) -> Self {
        let c = crate::config::read(file);
        let v = c.get("refocus_recording");
        let mut s = RefocusSettings::default();
        if let Some(v) = v {
            s.enabled = v.get("enabled").and_then(|x| x.as_bool()).unwrap_or(false);
            if v.get("trigger").and_then(|x| x.as_str()) == Some("softer") { s.trigger = Trigger::Softer; }
            if let Some(m) = v.get("interval_min").and_then(|x| x.as_u64()) { s.interval_min = m as u32; }
            if let Some(p) = v.get("softer_pct").and_then(|x| x.as_u64()) { s.softer_pct = p as u32; }
        }
        Periodic::new(s)
    }

    /// A new interval and a new reference: from a recording's start, after a run, after a pause.
    fn restart(&mut self, now: Instant) {
        self.since = Some(now);
        self.retry_at = None;
        self.hold = None;
        self.bursts.clear();
        self.cur.clear();
    }

    /// The recording is over (or never was): everything about it is forgotten.
    fn forget(&mut self) {
        self.watching = false;
        self.since = None;
        self.retry_at = None;
        self.failures = 0;
        self.stopped = false;
        self.force = false;
        self.hold = None;
        self.rest_said = false;
        self.bursts.clear();
        self.cur.clear();
    }

    /// Takes the result of a run: what happens next (the next due time, the failures, the reference).
    pub(super) fn apply(&mut self, o: &Outcome, now: Instant) {
        let retry = now + minute().mul_f64(RETRY_MIN);
        match o {
            Outcome::Moved | Outcome::KeptWorse => { self.failures = 0; self.restart(now); }
            Outcome::Stopped => { self.restart(now); }
            Outcome::Held(why) => { self.retry_at = Some(retry); self.hold = Some(why); self.bursts.clear(); self.cur.clear(); }
            Outcome::Failed(why) => {
                self.failures += 1;
                self.hold = Some(why);
                self.bursts.clear();
                self.cur.clear();
                if self.failures >= MAX_FAILURES { self.stopped = true; self.retry_at = None; } else { self.retry_at = Some(retry); }
            }
        }
    }

    pub(super) fn stopped(&self) -> bool { self.stopped }
    pub(super) fn failures(&self) -> u32 { self.failures }

    fn interval(&self) -> Duration { minute().mul_f64(self.settings.interval_min as f64) }

    /// Whether the trigger says a refocus is due (the hold-backs are decided apart).
    fn due(&self, now: Instant) -> bool {
        match self.settings.trigger {
            Trigger::Interval => self.since.is_some_and(|s| now >= s + self.interval()),
            Trigger::Softer => softer_due(&self.bursts, self.settings.softer_pct),
        }
    }

    fn push_burst(&mut self, score: f64) {
        self.bursts.push(score);
        if self.bursts.len() > REF_BURSTS + SUSTAIN { self.bursts.remove(REF_BURSTS); }
    }
}

impl Engine {
    /// The setting and where it stands, for the status.
    pub(super) fn refocus_status(&self) -> crate::status::RefocusStatus {
        let p = &self.focus.periodic;
        let now = self.now();
        let recording = matches!(self.capture.job, Job::Capture(_)) || p.run.is_some();
        let state = if !p.settings.enabled && p.run.is_none() { "off" }
            else if p.run.is_some() { "running" }
            else if p.stopped { "stopped" }
            else if !recording { "idle" }
            else if p.retry_at.is_some_and(|t| t > now) { "held" }
            else { "waiting" };
        let at = |t: Instant| unix_now() as f64 + t.saturating_duration_since(now).as_secs_f64();
        let next_unix = match state {
            "held" => p.retry_at.map(at),
            "waiting" if p.settings.trigger == Trigger::Interval => p.since.map(|s| at(s + p.interval())),
            _ => None,
        };
        crate::status::RefocusStatus {
            enabled: p.settings.enabled,
            trigger: if p.settings.trigger == Trigger::Softer { "softer" } else { "interval" },
            interval_min: p.settings.interval_min,
            softer_pct: p.settings.softer_pct,
            state,
            next_unix: next_unix.map(|v| (v / 10.0).round() * 10.0),
            hold: p.hold.filter(|_| matches!(state, "held" | "stopped" | "waiting")),
            softer_now_pct: if p.settings.trigger == Trigger::Softer && recording { softer_now(&p.bursts) } else { None },
            failures: p.failures,
            last: p.last.clone(),
        }
    }

    pub(super) fn cmd_set_refocus_recording(&mut self, enabled: Option<bool>, trigger: Option<String>, interval_min: Option<u32>, softer_pct: Option<u32>, try_now: Option<bool>) -> Reply {
        let mut s = self.focus.periodic.settings.clone();
        if let Some(t) = trigger {
            s.trigger = match t.as_str() {
                "interval" => Trigger::Interval,
                "softer" => Trigger::Softer,
                _ => return Err(crate::msg::keyed("error.refocus_recording_trigger", &[])),
            };
        }
        if let Some(m) = interval_min {
            if !(5..=480).contains(&m) { return Err(crate::msg::keyed("error.refocus_recording_interval", &[])); }
            s.interval_min = m;
        }
        if let Some(p) = softer_pct {
            if !(5..=50).contains(&p) { return Err(crate::msg::keyed("error.refocus_recording_softer", &[])); }
            s.softer_pct = p;
        }
        if let Some(e) = enabled { s.enabled = e; }
        if try_now == Some(true) {
            // "Try now" after a stop: the failures are forgotten and the next gap between bursts refocuses (the hold-backs still apply)
            let p = &mut self.focus.periodic;
            p.stopped = false;
            p.failures = 0;
            p.retry_at = None;
            p.hold = None;
            p.rest_said = false;
            p.force = true;
        }
        crate::config::set(self.storage.config_file(), "refocus_recording", json!({ "enabled": s.enabled, "trigger": if s.trigger == Trigger::Softer { "softer" } else { "interval" }, "interval_min": s.interval_min, "softer_pct": s.softer_pct }))?;
        let changed = s.trigger != self.focus.periodic.settings.trigger || s.interval_min != self.focus.periodic.settings.interval_min || s.softer_pct != self.focus.periodic.settings.softer_pct || s.enabled != self.focus.periodic.settings.enabled;
        self.focus.periodic.settings = s.clone();
        if changed {
            // a new setting starts the interval and the reference again
            let now = self.now();
            if self.focus.periodic.watching { self.focus.periodic.restart(now); }
        }
        self.event("refocus_settings", json!({ "enabled": s.enabled, "trigger": if s.trigger == Trigger::Softer { "softer" } else { "interval" }, "interval_min": s.interval_min, "softer_pct": s.softer_pct }));
        self.refresh_focuser_status();
        self.publish();
        Ok(json!({ "enabled": s.enabled }))
    }

    /// Scores a frame of the burst being taken, a few times a second, for the softer trigger. Only the frames of the reference lane count (the lanes
    /// differ in exposure); frames in flight after a lane change carry the old exposure and are left out.
    pub(super) fn refocus_sample(&mut self, frame: &Frame) {
        let p = &self.focus.periodic;
        if !p.settings.enabled || p.settings.trigger != Trigger::Softer || !p.watching || p.run.is_some() { return; }
        if p.last_sample.is_some_and(|t| t.elapsed() < Duration::from_millis(250)) { return; }
        let Job::Capture(j) = &self.capture.job else { return };
        if !matches!(j.phase, CapPhase::Capturing { .. }) { return; }
        if let Some(l) = &j.lanes {
            if l.skip > 0 || l.current != reference_lane(&l.specs) { return; }
        }
        let burst = j.burst_no;
        let sun = self.out.status.sun.as_ref().map(|s| (s.pos.x, s.pos.y, s.radius));
        let planet = self.profile == Profile::Planet;
        let score = if planet { skyctl_tracking::focus::planet_sharpness(frame) }
            else { skyctl_tracking::focus::sharpness(frame, skyctl_tracking::focus::Window::new(sun, frame.width, frame.height), sun) };
        let p = &mut self.focus.periodic;
        p.last_sample = Some(Instant::now());
        if p.cur_burst != burst { p.cur.clear(); p.cur_burst = burst; }
        if let Some(sc) = score { p.cur.push(sc); }
    }

    /// Closes the burst that was being scored: its lucky score joins the history of bursts since the last focus.
    fn refocus_close_burst(&mut self, burst: u32, between: bool) {
        let p = &mut self.focus.periodic;
        if p.cur.is_empty() || (p.cur_burst == burst && !between) { return; }
        let scores = std::mem::take(&mut p.cur);
        if scores.len() >= MIN_SAMPLES {
            if let Some((l, _)) = skyctl_tracking::focus::lucky_score(&scores) { p.push_burst(l); }
        }
    }

    /// Minutes until the automatic flip is due (it fires that long after the meridian), when one is expected in this crossing.
    fn minutes_to_auto_flip(&self) -> Option<f64> {
        if !self.flip.auto.enabled || self.alt_az() || self.flip.auto_done { return None; }
        let mins = self.mount_meridian().map(|v| v.1).or_else(|| self.out.status.flip_target.as_ref().map(|k| k.minutes_to_meridian))?;
        Some(mins + self.flip.auto.flip_min)
    }

    fn target_lost(&self) -> bool {
        self.out.status.tracking.as_ref().is_some_and(|t| t.lost) || self.out.status.guiding.held
    }

    /// Called every turn of the engine.
    pub(super) fn step_refocus(&mut self) {
        if self.focus.periodic.run.is_some() {
            self.step_refocus_running();
        } else {
            self.step_refocus_watching();
        }
        // a change in what the status says is published (the next time, the state, the reading of the softer trigger)
        let st = self.refocus_status();
        let sig = format!("{}|{}|{:?}|{:?}|{:?}", st.state, st.failures, st.next_unix, st.hold, st.softer_now_pct);
        if sig != self.focus.periodic.sig {
            self.focus.periodic.sig = sig;
            self.refresh_focuser_status();
            self.publish();
        }
    }

    fn step_refocus_watching(&mut self) {
        let now = self.now();
        let recording = matches!(self.capture.job, Job::Capture(_));
        if !recording {
            // a recording that is only paused (a flip, a pause by hand) keeps its failures and its stop; the interval starts again when it goes on
            let paused = self.plan.paused.is_some() || self.flip.resume_after_flip.is_some() || self.flip.state.is_some() || self.flip.af_after.is_some() || self.plan.resume_at.is_some();
            let p = &mut self.focus.periodic;
            if p.watching {
                if paused { p.watching = false; p.since = None; p.retry_at = None; p.hold = None; p.bursts.clear(); p.cur.clear(); } else { p.forget(); }
            } else if !paused && (p.failures > 0 || p.stopped || p.rest_said) {
                p.forget();
            }
            return;
        }
        if !self.focus.periodic.settings.enabled {
            if self.focus.periodic.watching { self.focus.periodic.forget(); }
            return;
        }
        if !self.focus.periodic.watching {
            let p = &mut self.focus.periodic;
            p.watching = true;
            p.restart(now);
        }
        // the bursts of the softer trigger: one is closed when the next begins or when the recording waits between bursts
        let (burst_no, between, total, queued, waiting_between) = match &self.capture.job {
            Job::Capture(j) => (j.burst_no, matches!(j.phase, CapPhase::Waiting { .. }), j.total_bursts, j.sink.queued(), matches!(j.phase, CapPhase::Waiting { .. })),
            _ => return,
        };
        self.refocus_close_burst(burst_no, between);
        let p = &self.focus.periodic;
        if p.stopped || !(p.due(now) || p.force) || p.retry_at.is_some_and(|t| now < t) || p.rest_said { return; }
        // never inside a burst, never while its frames are being saved
        if !waiting_between || queued > 0 { return; }
        self.focus.periodic.force = false;
        let ctx = Ctx {
            remaining: total.map(|t| t.saturating_sub(burst_no)),
            to_flip_min: self.minutes_to_auto_flip(),
            target_lost: self.target_lost(),
            focuser_ready: self.focus.focuser.as_ref().is_some_and(|f| !f.state.hand_control) && self.focus.autofocus.is_none() && self.cam.camera.is_open(),
        };
        match hold_back(&ctx) {
            Some(Held::Rest(why)) => {
                self.focus.periodic.rest_said = true;
                self.focus.periodic.hold = Some(why);
                self.event("refocus_skipped", json!({ "why": why, "remaining": ctx.remaining }));
                if why == "last_bursts" { self.notice_key("info", "notice.refocus_recording_skipped_last", &[]); }
            }
            Some(Held::Soon(why)) => {
                let retry = now + minute().mul_f64(RETRY_MIN);
                let first = self.focus.periodic.hold != Some(why);
                self.focus.periodic.retry_at = Some(retry);
                self.focus.periodic.hold = Some(why);
                self.event("refocus_held", json!({ "why": why, "to_flip_min": ctx.to_flip_min, "target_lost": ctx.target_lost }));
                if first {
                    let key = if why == "flip" { "notice.refocus_recording_held_flip" } else { "notice.refocus_recording_held_tracking" };
                    self.notice_key("info", key, &[("time", local_time_in(minute().mul_f64(RETRY_MIN)))]);
                }
            }
            None => self.begin_refocus(),
        }
    }

    /// Pauses the recording (its plan kept) and starts the Refocus.
    fn begin_refocus(&mut self) {
        let now = self.now();
        let from = self.focus.focuser.as_ref().map_or(0, |f| f.state.position);
        if let Err(e) = self.cmd_capture_pause() {
            self.event("refocus_skipped", json!({ "why": "pause_failed", "e": e }));
            self.focus.periodic.retry_at = Some(now + minute().mul_f64(RETRY_MIN));
            return;
        }
        let (points, bursts) = run_shape();
        match self.start_gated_autofocus(AfMode::Refocus, None, points, bursts, false) {
            Ok(()) => {
                self.focus.periodic.run = Some(RefocusRun { from, outcome: None });
                self.focus.periodic.hold = None;
                self.event("refocus_start", json!({ "from": from, "trigger": if self.focus.periodic.settings.trigger == Trigger::Softer { "softer" } else { "interval" }, "softer_now_pct": softer_now(&self.focus.periodic.bursts) }));
            }
            Err(e) => {
                // nothing moved: the recording goes on
                self.event("refocus_skipped", json!({ "why": "not_started", "e": e }));
                self.focus.periodic.run = Some(RefocusRun { from, outcome: Some(Outcome::Failed("failed")) });
            }
        }
        self.publish();
    }

    /// While the run is on, and when it ends: say what it did, take the result into the schedule and resume the recording.
    fn step_refocus_running(&mut self) {
        if self.focus.autofocus.is_some() { return; }
        let now = self.now();
        // the person stopped the recording, or resumed it by hand: the run is over for the schedule
        if matches!(self.capture.job, Job::Capture(_)) || self.plan.paused.is_none() {
            self.event("refocus_end", json!({ "outcome": "interrupted" }));
            let p = &mut self.focus.periodic;
            p.run = None;
            if matches!(self.capture.job, Job::Capture(_)) { p.restart(now); p.watching = true; } else { p.forget(); }
            return;
        }
        let from = self.focus.periodic.run.as_ref().map_or(0, |r| r.from);
        if self.focus.periodic.run.as_ref().is_some_and(|r| r.outcome.is_none()) {
            let r = self.focus.autofocus_result.clone();
            let state = r.as_ref().map_or("failed".to_string(), |r| r.state.clone());
            let why = self.focus.last_back.filter(|_| state == "kept");
            let o = classify(&state, why);
            let to = self.focus.focuser.as_ref().map_or(from, |f| f.state.position);
            let (before, after) = r.as_ref().map_or((None, None), |r| (r.score_before, r.score_after));
            let f2 = |v: Option<f64>| v.map_or("?".to_string(), |v| format!("{v:.2}"));
            let (before_s, after_s) = (f2(before), f2(after));
            let retry_time = local_time_in(minute().mul_f64(RETRY_MIN));
            self.focus.periodic.apply(&o, now);
            let stopped_now = self.focus.periodic.stopped;
            match &o {
                Outcome::Moved => self.notice_key("info", "notice.refocus_recording_moved", &[("from", from.to_string()), ("to", to.to_string()), ("before", before_s), ("after", after_s)]),
                Outcome::KeptWorse => self.notice_key("info", "notice.refocus_recording_kept", &[("position", to.to_string()), ("before", before_s), ("after", after_s)]),
                Outcome::Held(_) => self.notice_key("info", "notice.refocus_recording_held_picture", &[("position", to.to_string()), ("time", retry_time)]),
                Outcome::Failed(_) if stopped_now => self.notice_key("warning", "notice.refocus_recording_stopped", &[("position", to.to_string())]),
                Outcome::Failed(_) => self.notice_key("warning", "notice.refocus_recording_failed", &[("position", to.to_string()), ("time", retry_time)]),
                Outcome::Stopped => self.notice_key("info", "notice.refocus_recording_stopped_by_you", &[("position", to.to_string())]),
            }
            let name = match &o { Outcome::Moved => "moved", Outcome::KeptWorse => "kept", Outcome::Held(_) => "held", Outcome::Failed(_) => "failed", Outcome::Stopped => "stopped" };
            self.focus.periodic.last = Some(crate::status::RefocusLast { at_unix: unix_now() as u64, outcome: name, from, to });
            self.event("refocus_end", json!({ "outcome": name, "from": from, "to": to, "before": before, "after": after, "failures": self.focus.periodic.failures, "stopped_for_recording": stopped_now }));
            if let Some(r) = self.focus.periodic.run.as_mut() { r.outcome = Some(o); }
        }
        // the recording goes on once the camera and the writer are free again (the same wait as after a flip)
        if self.require_idle().is_err() { return; }
        self.focus.periodic.run = None;
        match self.cmd_capture_resume() {
            Ok(_) => {
                self.event("refocus_resumed", json!({}));
                // the interval starts again from the resumed recording
                self.focus.periodic.watching = false;
            }
            Err(e) => {
                self.focus.periodic.forget();
                self.out.status.error = Some(crate::msg::keyed("error.could_not_resume_the_recording_after", &[("e", e.to_string())]));
            }
        }
        self.refresh_focuser_status();
        self.publish();
    }
}

/// The local clock time (HH:MM) a while from now.
fn local_time_in(d: Duration) -> String {
    (chrono::Local::now() + chrono::Duration::milliseconds(d.as_millis() as i64)).format("%H:%M").to_string()
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, AtomicU64};
    pub(crate) static TEST_MINUTE_MS: AtomicU64 = AtomicU64::new(60_000);
    pub(crate) static TEST_POINTS: AtomicU32 = AtomicU32::new(0);
    pub(crate) static TEST_BURSTS: AtomicU32 = AtomicU32::new(0);

    fn ctx() -> Ctx { Ctx { remaining: Some(10), to_flip_min: None, target_lost: false, focuser_ready: true } }

    #[test]
    fn the_hold_back_rules_are_the_same_for_both_triggers() {
        assert_eq!(hold_back(&ctx()), None);
        assert_eq!(hold_back(&Ctx { remaining: Some(2), ..ctx() }), Some(Held::Rest("last_bursts")), "only the last two bursts remain");
        assert_eq!(hold_back(&Ctx { remaining: Some(3), ..ctx() }), None);
        assert_eq!(hold_back(&Ctx { remaining: None, ..ctx() }), None, "a recording with no total is not near its end");
        assert_eq!(hold_back(&Ctx { to_flip_min: Some(12.0), ..ctx() }), Some(Held::Soon("flip")), "the flip is near: the focus after it will do it");
        assert_eq!(hold_back(&Ctx { to_flip_min: Some(40.0), ..ctx() }), None);
        assert_eq!(hold_back(&Ctx { target_lost: true, ..ctx() }), Some(Held::Soon("tracking")));
        assert_eq!(hold_back(&Ctx { focuser_ready: false, ..ctx() }), Some(Held::Rest("focuser")));
    }

    #[test]
    fn the_softer_trigger_needs_a_sustained_drop_never_one_burst() {
        let pct = 15;
        // too few bursts: nothing yet
        assert!(!softer_due(&[1.0, 1.0, 1.0], pct));
        // one soft burst among good ones is seeing or a cloud
        assert!(!softer_due(&[1.0, 1.02, 0.98, 1.0, 0.5, 1.0], pct));
        // two soft bursts in a row are not enough
        assert!(!softer_due(&[1.0, 1.02, 0.98, 1.0, 0.7, 0.7], pct));
        // a small drop (10 %) is not enough for 15 %
        assert!(!softer_due(&[1.0, 1.02, 0.98, 0.9, 0.9, 0.9], pct));
        // three in a row, all more than 15 % below the reference (the median of the first three: 1.0)
        assert!(softer_due(&[1.0, 1.02, 0.98, 0.8, 0.82, 0.78], pct));
        assert!(softer_due(&[1.0, 1.02, 0.98, 0.8, 0.82, 0.78], 10));
        assert!(!softer_due(&[1.0, 1.02, 0.98, 0.8, 0.82, 0.78], 25));
        assert_eq!(softer_now(&[1.0, 1.02, 0.98, 0.8, 0.82, 0.78]), Some(20.0));
        assert_eq!(softer_now(&[1.0, 1.0]), None);
    }

    #[test]
    fn a_hold_retries_soon_a_second_failure_in_a_row_stops_the_recording_and_a_good_run_restarts_the_timer() {
        let mut p = Periodic::new(RefocusSettings { enabled: true, ..Default::default() });
        let t0 = Instant::now();
        p.restart(t0);
        // a flat curve: held, the retry is in minutes, not a full interval, and it is not a failure
        p.apply(&Outcome::Held("flat"), t0);
        assert_eq!(p.failures(), 0);
        let retry = p.retry_at.unwrap();
        assert!(retry < t0 + minute() * 11 && retry > t0 + minute() * 9, "ten minutes");
        assert!(p.interval() > retry.duration_since(t0), "shorter than the interval");
        // two failures in a row: stopped for the recording
        p.apply(&Outcome::Failed("failed"), t0);
        assert!(!p.stopped());
        p.apply(&Outcome::Failed("timeout"), t0);
        assert!(p.stopped() && p.retry_at.is_none());
        // a run that moved restarts the interval and clears the failures
        let mut q = Periodic::new(RefocusSettings { enabled: true, ..Default::default() });
        q.restart(t0);
        q.apply(&Outcome::Failed("failed"), t0);
        let later = t0 + minute() * 30;
        q.apply(&Outcome::Moved, later);
        assert_eq!((q.failures(), q.since, q.retry_at), (0, Some(later), None));
        assert!(!q.due(later + minute() * 59) && q.due(later + minute() * 60), "due again a full interval after the run");
    }

    #[test]
    fn results_are_classified_from_the_state_and_the_reason_it_went_back() {
        assert_eq!(classify("done", None), Outcome::Moved);
        assert_eq!(classify("stopped", None), Outcome::Stopped);
        assert_eq!(classify("failed", None), Outcome::Failed("failed"));
        assert_eq!(classify("kept", Some("notice.flip_autofocus_kept_worse")), Outcome::KeptWorse);
        assert_eq!(classify("kept", Some("notice.flip_autofocus_kept_no_peak")), Outcome::Held("flat"));
        assert_eq!(classify("kept", Some("notice.flip_autofocus_kept_noise")), Outcome::Held("noisy"));
        assert_eq!(classify("kept", Some("notice.flip_autofocus_kept_changed")), Outcome::Held("changed"));
        assert_eq!(classify("kept", Some("notice.flip_autofocus_kept_edge")), Outcome::Failed("edge"));
        assert_eq!(classify("kept", Some("notice.flip_autofocus_kept_timeout")), Outcome::Failed("timeout"));
    }
}
