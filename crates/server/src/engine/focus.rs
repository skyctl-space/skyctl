use super::*;

/// An open focuser and what is known of it between two polls.
/// One autofocus sweep: positions to visit (rising, so every measurement is approached from the same side), a score for each, then the move to the peak.
pub(super) struct AutoFocus {
    pub(super) start: u32,
    pub(super) plan: Vec<u32>,
    pub(super) idx: usize,
    pub(super) phase: AfPhase,
    /// Moves still to make before the phase ends (the first goes a little past, then to the target, so the last move is always upward).
    pub(super) moves: std::collections::VecDeque<u32>,
    pub(super) points: Vec<[f64; 3]>,
    /// When the focus bursts that count began (seconds on the focus session's clock).
    pub(super) t0: f64,
    pub(super) phase_since: Instant,
    pub(super) best: Option<u32>,
    pub(super) message: String,
    /// The key and parameters of `message` (ADR 0053), sent next to it.
    pub(super) message_key: Option<String>,
    pub(super) message_params: Option<serde_json::Map<String, serde_json::Value>>,
    /// Set once the run is on its way back to where it started (a Stop or a failure): how it ends there.
    pub(super) home: Option<Home>,
    /// The exposure and gain the camera had before the run set the reference lane's (a lane recording is paused or waiting): put back at the end.
    pub(super) restore: Option<(f64, Option<f64>)>,
    /// No frame counts before this: the exposure was changed, and frames already in flight carry the old one.
    pub(super) hold_until: Option<Instant>,
    pub(super) mode: AfMode,
    /// The pass it is in, of how many (a Find focus: wide, then fine round the result), and where in `points` the pass began.
    pub(super) pass: u8,
    pub(super) passes: u8,
    pub(super) pass_from: usize,
    /// Started by the automatic focus after a meridian flip (not by the person).
    pub(super) from_flip: bool,
    /// The fine pass of a Find focus: steps either side of the wide pass's result, and the bursts averaged at each point.
    pub(super) fine_span: u32,
    pub(super) fine_bursts: usize,
    /// The score where the focuser started and at the place it chose.
    pub(super) score_before: Option<f64>,
    pub(super) score_after: Option<f64>,
    /// Focus bursts averaged at each point (more of them for a finer pass: seeing averages out).
    pub(super) bursts: usize,
    /// Set for the sweep started by itself after a meridian flip: what it adds to the person's sweep (`AfGate`).
    pub(super) gate: Option<AfGate>,
}

/// What a run does: one plain sweep (the API's old behaviour), Find focus (a wide pass, a fine pass round its result, a check against the start) or
/// Refocus (the careful run: measure here, sweep a narrow range, check, keep only a place that is no worse).
#[derive(Copy, Clone, PartialEq, Debug)]
pub(super) enum AfMode { Sweep, Find, Refocus }

impl AfMode {
    pub(super) fn name(self) -> &'static str {
        match self { AfMode::Sweep => "sweep", AfMode::Find => "find", AfMode::Refocus => "refocus" }
    }
}

/// A message with its key and parameters (the English text, the key, the parameters).
pub(super) type Say = (String, Option<String>, Option<serde_json::Map<String, serde_json::Value>>);

/// How a run that goes back to where it started ends there: its state (`stopped`, `failed`) and its last message.
pub(super) struct Home {
    pub(super) state: &'static str,
    pub(super) done: Say,
}

impl AutoFocus {
    pub(super) fn set(&mut self, m: Say) {
        (self.message, self.message_key, self.message_params) = m;
    }
}

/// What the automatic sweep after a meridian flip adds to the person's sweep, so that it never acts on one measurement: the score where the focuser
/// starts (the baseline), compared with the sweep's own point there (seeing or cloud that changed during the sweep) and with the score at the
/// chosen position once it is there; in doubt, or when anything fails, it goes back to where it started and says why.
pub(super) struct AfGate {
    pub(super) stage: AfStage,
    pub(super) baseline: Option<[f64; 3]>,
    /// The moves to the start of the sweep, made once the baseline is measured.
    pub(super) sweep_moves: std::collections::VecDeque<u32>,
    /// The whole run must end by then (`FLIP_AF_LIMIT`); past it, it goes back to the start.
    pub(super) deadline: Instant,
    /// Why it went back to the start (the key of the notice), once it does.
    pub(super) back: Option<&'static str>,
}

#[derive(Copy, Clone, PartialEq, Debug)]
pub(super) enum AfStage { Baseline, Sweep, Verify, Back }

/// Find focus: a wide pass (steps either side, points, bursts averaged at each), then a fine pass round its result.
pub(super) const FIND_SPAN: u32 = 400;
pub(super) const FIND_POINTS: usize = 9;
pub(super) const FIND_BURSTS: usize = 2;
pub(super) const FIND_FINE_POINTS: usize = 9;
pub(super) const FIND_FINE_BURSTS: usize = 3;
/// Refocus: the range before a Find focus has measured the bell's width, the points and the bursts (more of them: seeing averages out).
pub(super) const REFOCUS_SPAN: u32 = 100;
pub(super) const REFOCUS_POINTS: usize = 7;
pub(super) const REFOCUS_BURSTS: usize = 4;
/// The width a Refocus learns from a Find focus stays between these (steps either side).
pub(super) const REFOCUS_MIN: u32 = 30;
pub(super) const REFOCUS_MAX: u32 = 200;
/// The most time a whole gated run may take (the recording waits for a Refocus after a flip); past it the focuser goes back to where it started.
pub(super) const REFOCUS_LIMIT: Duration = Duration::from_secs(300);
pub(super) const FIND_LIMIT: Duration = Duration::from_secs(900);

/// The distance (steps) from the best position at which the score falls to 75 % of its peak, from the points of a Find focus: the mean of the
/// two sides, or the one side that crosses. None when neither side falls that far.
pub(super) fn bell_width(points: &[[f64; 3]], best: f64) -> Option<u32> {
    let mut p: Vec<[f64; 3]> = without_outliers(points);
    p.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let peak = p.iter().map(|q| q[1]).fold(f64::MIN, f64::max);
    if !(peak > 0.0) { return None; }
    let level = 0.75 * peak;
    let cross = |side: i32| -> Option<f64> {
        let idx: Vec<usize> = (0..p.len()).filter(|&i| if side < 0 { p[i][0] < best } else { p[i][0] > best }).collect();
        let order: Vec<usize> = if side < 0 { idx.into_iter().rev().collect() } else { idx };
        let mut prev = (best, peak);
        for i in order {
            let q = p[i];
            if q[1] <= level {
                let t = (prev.1 - level) / (prev.1 - q[1]).max(1e-12);
                return Some(((prev.0 + (q[0] - prev.0) * t) - best).abs());
            }
            prev = (q[0], q[1]);
        }
        None
    };
    let sides: Vec<f64> = [cross(-1), cross(1)].into_iter().flatten().collect();
    if sides.is_empty() { return None; }
    Some((sides.iter().sum::<f64>() / sides.len() as f64).round().max(1.0) as u32)
}

/// The reasons a gated run goes back, as the notice keys of the focus after a flip, in the words of any run (`autofocus.kept_*`).
pub(super) fn kept_key(flip_key: &str) -> &'static str {
    if flip_key.ends_with("_edge") { "autofocus.kept_edge" }
    else if flip_key.ends_with("_noise") { "autofocus.kept_noise" }
    else if flip_key.ends_with("_changed") { "autofocus.kept_changed" }
    else if flip_key.ends_with("_worse") { "autofocus.kept_worse" }
    else if flip_key.ends_with("_timeout") { "autofocus.kept_timeout" }
    else { "autofocus.kept_no_peak" }
}
/// The points of a sweep without a single point that stands out from its neighbours: more than twice as high as both of them, measured with
/// a very different noise (a frame taken at another exposure, a cloud edge). Such a point is never taken as the best.
pub(super) fn without_outliers(points: &[[f64; 3]]) -> Vec<[f64; 3]> {
    let n = points.len();
    if n < 4 { return points.to_vec(); }
    let neighbours = |i: usize| -> Vec<[f64; 3]> { let mut v = vec![]; if i > 0 { v.push(points[i - 1]); } if i + 1 < n { v.push(points[i + 1]); } v };
    let mut out = vec![];
    for (i, p) in points.iter().enumerate() {
        let nb = neighbours(i);
        let top = nb.iter().map(|q| q[1]).fold(f64::MIN, f64::max);
        let noise = nb.iter().map(|q| q[2]).sum::<f64>() / nb.len() as f64;
        let lonely = p[1] > 2.0 * top.max(1e-9) && (p[2] > 2.0 * noise || p[2] < 0.5 * noise);
        if !lonely { out.push(*p); }
    }
    if out.len() < 3 { points.to_vec() } else { out }
}

/// The verdict on an automatic sweep, before the focuser goes anywhere: the position to try, or the key of why it stays where it started.
/// `baseline` is the score measured where it started (position `start`), before the sweep.
pub(super) fn judge_auto_sweep(points: &[[f64; 3]], start: u32, baseline: [f64; 3]) -> Result<u32, &'static str> {
    let kept = without_outliers(points);
    let points = &kept[..];
    let (target, _) = analyse_sweep(points, start);
    let Some(target) = target else { return Err("notice.flip_autofocus_kept_no_peak") };
    let n = points.len();
    let (mut bi, mut hi, mut lo) = (0usize, f64::MIN, f64::MAX);
    for (i, p) in points.iter().enumerate() {
        if p[1] > hi { hi = p[1]; bi = i; }
        lo = lo.min(p[1]);
    }
    if bi == 0 || bi == n - 1 { return Err("notice.flip_autofocus_kept_edge"); }
    if hi - lo < 2.0 * points[bi][2] { return Err("notice.flip_autofocus_kept_noise"); }
    // the sweep measured the starting position again: when that score and the baseline disagree, seeing or cloud changed during the sweep
    let step = if n > 1 { (points[n - 1][0] - points[0][0]).abs() / (n - 1) as f64 } else { 0.0 };
    if let Some(p) = points.iter().filter(|p| (p[0] - start as f64).abs() <= step / 2.0 + 0.5).min_by(|a, b| (a[0] - start as f64).abs().total_cmp(&(b[0] - start as f64).abs())) {
        let noise = p[2].hypot(baseline[2]);
        if (p[1] - baseline[1]).abs() > (3.0 * noise).max(0.15 * baseline[1].abs()) { return Err("notice.flip_autofocus_kept_changed"); }
    }
    Ok(target)
}

/// Whether the score at the chosen position (`verify`) is no worse than where the focuser started (`baseline`), allowing for the noise of both.
pub(super) fn verified(baseline: [f64; 3], verify: [f64; 3]) -> bool {
    let noise = baseline[2].hypot(verify[2]);
    !(verify[1] < baseline[1] - 2.0 * noise && verify[1] < 0.97 * baseline[1])
}

/// The moves that bring the focuser to `to` from `from`, the last one always upward (a little below first when it must come down): backlash.
pub(super) fn approach(from: u32, to: u32, backlash: u32) -> std::collections::VecDeque<u32> {
    let mut m = std::collections::VecDeque::new();
    if to < from { m.push_back(to.saturating_sub(backlash.max(100))); }
    m.push_back(to);
    m
}

#[derive(Copy, Clone, PartialEq)]
pub(super) enum AfPhase { Moving, Settling(Instant), Measuring, Returning }

/// Bursts averaged at each point, and the wait after a move for the picture to settle.
pub(super) const AF_BURSTS: usize = 2;

pub(super) const AF_SETTLE: Duration = Duration::from_millis(1200);

/// A phase that takes longer than this has failed (a focuser that does not arrive, a picture that gives no score).
pub(super) const AF_TIMEOUT: Duration = Duration::from_secs(90);

pub(super) struct OpenFocuser {
    pub(super) driver: String,
    pub(super) id: String,
    pub(super) dev: Box<dyn skyctl_core::Focuser>,
    pub(super) target: Option<u32>,
    pub(super) settings: skyctl_core::FocuserSettings,
    pub(super) state: skyctl_core::FocuserState,
}

/// Picks the focus from a sweep of (position, score, error): the sharpest point, refined by a parabola through it and its neighbours.
/// Returns where to go (None when the scores show no peak at all) and what to tell the owner.
pub(super) fn analyse_sweep(points: &[[f64; 3]], start: u32) -> (Option<u32>, Say) {
    let kept = without_outliers(points);
    let points = &kept[..];
    let n = points.len();
    let (mut bi, mut hi, mut lo) = (0usize, f64::MIN, f64::MAX);
    for (i, p) in points.iter().enumerate() {
        if p[1] > hi { hi = p[1]; bi = i; }
        lo = lo.min(p[1]);
    }
    if n < 3 || !(hi > 0.0) || hi < 1.25 * lo.max(1e-9) {
        return (None, say("autofocus.no_peak", &[("start", start.to_string())]));
    }
    let noise = points[bi][2];
    let a = bi.saturating_sub(2);
    let b = (bi + 2).min(n - 1);
    let w = &points[a..=b];
    // least squares parabola y = c0 + c1 x + c2 x^2 on x centred on the best point
    let x0 = points[bi][0];
    let (mut s0, mut s1, mut s2, mut s3, mut s4, mut t0, mut t1, mut t2) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for p in w {
        let x = (p[0] - x0) / 100.0;
        s0 += 1.0; s1 += x; s2 += x * x; s3 += x * x * x; s4 += x * x * x * x;
        t0 += p[1]; t1 += x * p[1]; t2 += x * x * p[1];
    }
    // solve the 3x3 normal equations by Cramer's rule
    let det = |m: [[f64; 3]; 3]| m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    let m = [[s0, s1, s2], [s1, s2, s3], [s2, s3, s4]];
    let d = det(m);
    let mut best = x0;
    if w.len() >= 3 && d.abs() > 1e-9 {
        let c1 = det([[s0, t0, s2], [s1, t1, s3], [s2, t2, s4]]) / d;
        let c2 = det([[s0, s1, t0], [s1, s2, t1], [s2, s3, t2]]) / d;
        if c2 < 0.0 {
            let v = x0 + (-c1 / (2.0 * c2)) * 100.0;
            // the window's two ends in either order (a sweep may run downwards): `clamp` panics when its bounds cross
            let (a, b) = (w[0][0], w[w.len() - 1][0]);
            best = v.max(a.min(b)).min(a.max(b));
        }
    }
    let target = best.round().max(0.0) as u32;
    let edge = bi == 0 || bi == n - 1;
    let key = if edge { "autofocus.found_edge" } else if hi - lo < 2.0 * noise { "autofocus.found_noise" } else { "autofocus.found" };
    (Some(target), say(key, &[("target", target.to_string()), ("best", format!("{hi:.2}")), ("weakest", format!("{lo:.2}")), ("n", n.to_string())]))
}

impl Engine {
    pub(super) fn open_focuser(&mut self, driver: &str, id: &str) -> Result<(), String> {
        let d = self.focus.drivers.iter().find(|d| d.name() == driver).ok_or_else(|| format!("no focuser driver {driver}"))?;
        let dev = d.open(id).map_err(s)?;
        self.adopt_focuser(driver, id, dev)
    }

    /// Takes a focuser that was opened (by `open_focuser`, or by the search of `port_probe.rs` on a thread of its own) as the open one.
    pub(super) fn adopt_focuser(&mut self, driver: &str, id: &str, mut dev: Box<dyn skyctl_core::Focuser>) -> Result<(), String> {
        let settings = dev.settings().map_err(s)?;
        let state = dev.state().map_err(s)?;
        log::info!("focuser {driver}/{id} open: {} at {}", dev.name(), state.position);
        // the simulated focuser blurs the simulated picture of this engine's sky (never another engine's)
        if driver == "simulator" { self.cam.sky.set_focus(Some(state.position)); }
        self.event("focuser_open", json!({ "driver": driver, "id": id, "name": dev.name(), "position": state.position }));
        self.focus.focuser = Some(OpenFocuser { driver: driver.into(), id: id.into(), dev, target: None, settings, state });
        self.refresh_focuser_status();
        Ok(())
    }

    pub(super) fn close_focuser(&mut self) {
        if self.focus.focuser.as_ref().is_some_and(|f| f.driver == "simulator") { self.cam.sky.set_focus(None); }
        self.focus.focuser = None;
        self.out.status.focuser = None;
    }

    pub(super) fn refresh_focuser_status(&mut self) {
        self.out.status.focuser = self.focus.focuser.as_ref().map(|f| crate::status::FocuserStatus {
            driver: f.driver.clone(),
            id: f.id.clone(),
            name: f.dev.name(),
            firmware: f.dev.firmware(),
            position: f.state.position,
            target: f.target,
            moving: f.state.moving,
            hand_control: f.state.hand_control,
            temperature_c: f.state.temperature_c,
            max_step: f.settings.max_step,
            hardware_max_step: f.dev.hardware_max_step(),
            backlash: f.settings.backlash,
            reverse: f.settings.reverse,
            beep: f.settings.beep,
            setup: self.cam.setups.active.clone(),
            setup_position: self.cam.setups.active_setup().and_then(|s| s.focuser_position),
            autofocus: self.autofocus_status(),
            ranges: { let (r, src) = self.refocus_span(); crate::status::FocusRangesStatus { find: self.focus.range_find.unwrap_or(FIND_SPAN), find_set: self.focus.range_find.is_some(), refocus: r, refocus_set: src == "set", refocus_learned: src == "learned", star_span: self.star_span() } },
            found: self.current_found(),
            undo_to: self.focus.undo,
            refocus: self.refocus_status(),
        });
    }

    pub(super) fn autofocus_status(&self) -> Option<AutofocusStatus> {
        match &self.focus.autofocus {
            Some(a) => Some(AutofocusStatus { state: "running".into(), message: a.message.clone(), message_key: a.message_key.clone(), message_params: a.message_params.clone(), step: a.idx.min(a.plan.len()), of: a.plan.len(), points: a.points.clone(), best: a.best, start: a.start, mode: a.mode.name().into(), pass: a.pass, passes: a.passes, pass_from: a.pass_from, score_before: a.score_before, score_after: a.score_after, after_flip: a.from_flip }),
            None => self.focus.autofocus_result.clone(),
        }
    }

    /// Ends the sweep with a state and a message that stay on the screen until the next one.
    pub(super) fn finish_autofocus(&mut self, state: &str, message: Say) {
        if let Some(a) = self.focus.autofocus.take() {
            if let Some((us, gain)) = a.restore { self.set_exposure(us); if let Some(g) = gain { self.set_gain(g); } }
            let after_flip = a.from_flip;
            let back = a.gate.as_ref().and_then(|g| g.back);
            if state == "done" { self.focus.undo = Some(a.start); self.record_found(&a); }
            self.event("autofocus_end", json!({ "state": state, "message": message.0, "message_key": message.1, "best": a.best, "points": a.points, "after_flip": after_flip, "mode": a.mode.name(), "baseline": a.gate.as_ref().and_then(|g| g.baseline), "kept_why": back }));
            self.focus.last_back = back;
            self.focus.autofocus_result = Some(AutofocusStatus { state: state.into(), message: message.0, message_key: message.1, message_params: message.2, step: a.points.len().saturating_sub(a.pass_from), of: a.plan.len(), points: a.points, best: a.best, start: a.start, mode: a.mode.name().into(), pass: a.pass, passes: a.passes, pass_from: a.pass_from, score_before: a.score_before, score_after: a.score_after, after_flip });
            self.refresh_focuser_status();
            self.publish();
        }
    }

    /// While a lane recording is paused or waits for the flip, the camera is left at its last lane's exposure (the prominence lane's, perhaps): a
    /// sweep takes the exposure of the lane the guider measures, the shortest one that is not masked, and puts back what it found when it ends.
    pub(super) fn take_reference_exposure(&mut self, a: &mut AutoFocus) {
        let spec = self.plan.paused.as_ref().or(self.flip.resume_after_flip.as_ref().map(|(s, _)| s));
        let Some(ResumeSpec::Lanes { lanes, .. }) = spec else { return };
        if lanes.is_empty() { return; }
        let lane = lanes[reference_lane(lanes)].clone();
        let (was, gain_was) = (self.exposure(), self.gain());
        if (was - lane.exposure_us).abs() <= 0.01 * lane.exposure_us && lane.gain.map_or(true, |g| gain_was == Some(g)) { return; }
        a.restore = Some((was, gain_was));
        self.set_exposure(lane.exposure_us);
        if let Some(g) = lane.gain { self.set_gain(g); }
        // two frames of the new exposure, and a second for the camera to take it
        let hold = self.now() + Duration::from_secs_f64(2.0 * lane.exposure_us / 1e6 + 1.0);
        a.hold_until = Some(hold);
        if let AfPhase::Settling(u) = a.phase { a.phase = AfPhase::Settling(u.max(hold)); }
        self.event("autofocus_exposure", json!({ "lane": lane.name, "exposure_us": lane.exposure_us, "was_us": was }));
    }

    /// A fresh focus session: its scoring window is placed on the target where it is framed now, not where it was when the score was switched on.
    pub(super) fn fresh_focus_session(&mut self) {
        let now = self.now();
        self.focus.state = Some(FocusState { started: now, last_scored: now - Duration::from_secs(1), burst_started: now, burst: vec![], live: None, history: vec![], window: None });
        self.out.status.focus = FocusStatus { enabled: true, ..Default::default() };
    }

    /// Sends a run back to where it started (a Stop or a failure): it ends there as `state` with `done` as its message, or at once when it is there.
    pub(super) fn go_home(&mut self, mut a: AutoFocus, state: &'static str, done: Say) {
        let (here, backlash, moving) = self.focus.focuser.as_ref().map_or((a.start, 0, false), |f| (f.state.position, f.settings.backlash, f.target.is_some() || f.state.moving));
        if let Some(f) = self.focus.focuser.as_mut() { let _ = f.dev.halt(); f.target = None; }
        if here == a.start && !moving {
            self.focus.autofocus = Some(a);
            self.finish_autofocus(state, done);
            return;
        }
        if let Some(g) = a.gate.as_mut() { g.stage = AfStage::Back; g.deadline = Instant::now() + AF_TIMEOUT; }
        a.moves = approach(here, a.start, backlash);
        a.phase = AfPhase::Returning;
        a.phase_since = self.now();
        a.best = None;
        a.home = Some(Home { state, done });
        a.set(say("autofocus.going_back", &[("start", a.start.to_string())]));
        self.focus.autofocus = Some(a);
        self.refresh_focuser_status();
        self.publish();
    }

    /// Where the sweep goes next. Called from the loop; cheap when nothing is due.
    pub(super) fn step_autofocus(&mut self) {
        let Some(mut a) = self.focus.autofocus.take() else { return };
        // the second: the focuser may still be moved (back to where it started); the third: the reason, as a key suffix
        // on its way back it needs no camera: the focuser only has to arrive
        let returning = a.home.is_some() || a.gate.as_ref().is_some_and(|g| g.stage == AfStage::Back);
        let fail: Option<(&str, bool)> = if self.focus.focuser.is_none() { Some(("focuser_silent", false)) }
            else if !returning && (!self.cam.camera.is_open() || self.focus.state.is_none()) { Some(("camera_off", true)) }
            else if self.require_no_recording("").is_err() { Some(("recording", false)) }
            else if self.focus.focuser.as_ref().map_or(false, |f| f.state.hand_control) { Some(("hand_control", false)) }
            else if a.phase_since.elapsed() > AF_TIMEOUT { Some(("timeout", true)) }
            else if a.gate.as_ref().is_some_and(|g| self.now() >= g.deadline) { Some(("timeout", true)) }
            else { None };
        if let Some((why, may_move)) = fail {
            let here = self.focus.focuser.as_ref().map_or(a.start, |f| f.state.position);
            let on_its_way_back = a.home.is_some() || a.gate.as_ref().is_some_and(|g| g.stage == AfStage::Back);
            if may_move && !on_its_way_back {
                if a.gate.is_some() {
                    // the automatic run goes back to where it started, and ends as `kept`
                    let backlash = self.focus.focuser.as_ref().map_or(0, |f| f.settings.backlash);
                    if let Some(f) = self.focus.focuser.as_mut() { let _ = f.dev.halt(); f.target = None; }
                    let g = a.gate.as_mut().unwrap();
                    g.stage = AfStage::Back;
                    g.back = Some("notice.flip_autofocus_kept_timeout");
                    g.deadline = self.now() + AF_TIMEOUT;
                    a.moves = approach(here, a.start, backlash);
                    a.phase = AfPhase::Returning;
                    a.phase_since = self.now();
                    a.best = None;
                    a.set(say("autofocus.kept_timeout", &[("start", a.start.to_string())]));
                    self.focus.autofocus = Some(a);
                    self.refresh_focuser_status();
                    self.publish();
                } else {
                    let done = say(&format!("autofocus.failed.{why}"), &[("start", a.start.to_string())]);
                    self.go_home(a, "failed", done);
                }
                return;
            }
            let state = a.home.as_ref().map_or("failed", |h| h.state);
            let m = say(&format!("autofocus.failed_stays.{why}"), &[("position", here.to_string())]);
            self.focus.autofocus = Some(a);
            self.finish_autofocus(state, m);
            return;
        }
        let moving = self.focus.focuser.as_ref().map_or(false, |f| f.target.is_some() || f.state.moving);
        let mut changed = false;
        match a.phase {
            AfPhase::Moving | AfPhase::Returning if !moving => {
                if let Some(t) = a.moves.pop_front() {
                    let f = self.focus.focuser.as_mut().unwrap();
                    match f.dev.move_to(t) {
                        Ok(()) => { f.target = Some(t); f.state.moving = true; self.focus.last_poll = self.now() - Duration::from_secs(10); }
                        Err(e) => { let here = f.state.position; let m = say("autofocus.failed_stays.refused", &[("e", e.to_string()), ("position", here.to_string())]); self.focus.autofocus = Some(a); self.finish_autofocus("failed", m); return; }
                    }
                } else if let Some(h) = a.home.take() {
                    // back where it started
                    self.focus.autofocus = Some(a);
                    self.finish_autofocus(h.state, h.done);
                    return;
                } else if a.phase == AfPhase::Moving {
                    a.phase = AfPhase::Settling((self.now() + AF_SETTLE).max(a.hold_until.unwrap_or(self.now())));
                    a.set(say("autofocus.point_settling", &[("n", (a.idx + 1).to_string()), ("of", a.plan.len().to_string())]));
                    changed = true;
                } else if a.gate.as_ref().is_some_and(|g| g.stage == AfStage::Verify) {
                    // at the chosen position: measure it again before keeping it
                    a.phase = AfPhase::Settling(self.now() + AF_SETTLE);
                    a.phase_since = self.now();
                    a.set(say("autofocus.checking", &[("position", a.best.unwrap_or(a.start).to_string())]));
                    changed = true;
                } else if a.gate.as_ref().is_some_and(|g| g.stage == AfStage::Back) {
                    let m = (a.message.clone(), a.message_key.clone(), a.message_params.clone());
                    self.focus.autofocus = Some(a);
                    self.finish_autofocus("kept", m);
                    return;
                } else {
                    let m = (a.message.clone(), a.message_key.clone(), a.message_params.clone());
                    let st = if a.best.is_some() { "done" } else { "failed" };
                    self.focus.autofocus = Some(a);
                    self.finish_autofocus(st, m);
                    return;
                }
            }
            AfPhase::Settling(until) if self.now() >= until => {
                let baseline = a.gate.as_ref().is_some_and(|g| g.stage == AfStage::Baseline);
                let f = self.focus.state.as_mut().unwrap();
                let now = Instant::now();
                f.burst.clear();
                f.burst_started = now;
                a.t0 = now.duration_since(f.started).as_secs_f64();
                a.phase = AfPhase::Measuring;
                a.phase_since = now;
                if baseline { a.set(say("autofocus.measuring_start", &[("position", a.start.to_string())])); }
                else if a.gate.as_ref().is_some_and(|g| g.stage == AfStage::Verify) { }
                else { a.set(say("autofocus.point_measuring", &[("n", (a.idx + 1).to_string()), ("of", a.plan.len().to_string())])); }
                changed = true;
            }
            AfPhase::Measuring => {
                let f = self.focus.state.as_ref().unwrap();
                let fresh: Vec<[f64; 3]> = f.history.iter().filter(|h| h[0] > a.t0).copied().collect();
                if fresh.len() >= a.bursts {
                    let k = fresh.len() as f64;
                    let score = fresh.iter().map(|h| h[1]).sum::<f64>() / k;
                    let err = fresh.iter().map(|h| h[2]).fold(0.0, f64::max) / k.sqrt();
                    let here = self.focus.focuser.as_ref().map_or(a.start, |f| f.state.position);
                    let backlash = self.focus.focuser.as_ref().map_or(0, |f| f.settings.backlash);
                    match a.gate.as_ref().map(|g| g.stage) {
                        Some(AfStage::Baseline) => {
                            // where it starts is measured: now the sweep
                            let g = a.gate.as_mut().unwrap();
                            g.baseline = Some([here as f64, score, err]);
                            a.score_before = Some(score);
                            g.stage = AfStage::Sweep;
                            a.moves = std::mem::take(&mut g.sweep_moves);
                            a.phase = AfPhase::Moving;
                            a.phase_since = self.now();
                            a.set(say("autofocus.moving_to_start", &[]));
                            self.event("autofocus_baseline", json!({ "position": here, "score": score, "error": err }));
                            self.focus.autofocus = Some(a);
                            self.refresh_focuser_status();
                            self.publish();
                            return;
                        }
                        Some(AfStage::Verify) => {
                            let base = a.gate.as_ref().and_then(|g| g.baseline).unwrap_or([a.start as f64, 0.0, 0.0]);
                            let v = [here as f64, score, err];
                            self.event("autofocus_verify", json!({ "position": here, "score": score, "error": err, "baseline": base }));
                            a.score_after = Some(score);
                            if verified(base, v) {
                                let (key, delta) = (if a.mode == AfMode::Find { "autofocus.find_done" } else { "autofocus.refocus_done" }, here as i64 - a.start as i64);
                                let m = say(key, &[("from", a.start.to_string()), ("to", here.to_string()), ("delta", format!("{delta:+}")), ("before", format!("{:.2}", base[1])), ("after", format!("{score:.2}"))]);
                                self.focus.autofocus = Some(a);
                                self.finish_autofocus("done", m);
                                return;
                            }
                            // sharper on the sweep than here now: in doubt, back to where it started
                            let g = a.gate.as_mut().unwrap();
                            g.stage = AfStage::Back;
                            g.back = Some("notice.flip_autofocus_kept_worse");
                            a.best = None;
                            a.moves = approach(here, a.start, backlash);
                            a.phase = AfPhase::Returning;
                            a.phase_since = self.now();
                            a.set(say("autofocus.kept_worse", &[("start", a.start.to_string())]));
                            self.focus.autofocus = Some(a);
                            self.refresh_focuser_status();
                            self.publish();
                            return;
                        }
                        _ => {}
                    }
                    let pos = self.focus.focuser.as_ref().map_or(a.plan[a.idx], |f| f.state.position);
                    a.points.push([pos as f64, score, err]);
                    a.idx += 1;
                    a.phase_since = self.now();
                    if a.idx < a.plan.len() {
                        a.moves.push_back(a.plan[a.idx]);
                        a.phase = AfPhase::Moving;
                        a.set(say("autofocus.point_moving", &[("n", (a.idx + 1).to_string()), ("of", a.plan.len().to_string())]));
                    } else {
                        // analysis: the sharpest point, refined by a parabola through it and its neighbours
                        let backlash = self.focus.focuser.as_ref().map_or(0, |f| f.settings.backlash);
                        let (target, msg) = analyse_sweep(&a.points[a.pass_from..], a.start);
                        let margin = backlash.max(100);
                        let from = self.focus.focuser.as_ref().map_or(0, |f| f.state.position);
                        if a.gate.is_some() {
                            // the automatic run moves only on a clear verdict, then checks it; else back to where it started
                            let base = a.gate.as_ref().and_then(|g| g.baseline).unwrap_or([a.start as f64, 0.0, 0.0]);
                            let verdict = judge_auto_sweep(&a.points[a.pass_from..], a.start, base);
                            if let (AfMode::Find, 1, Ok(t)) = (a.mode, a.pass, &verdict) {
                                // the wide pass found the neighbourhood: the fine pass sweeps round its result, with more averaging
                                let (max_step, _) = self.focus.focuser.as_ref().map_or((u32::MAX, 0), |f| (f.settings.max_step, 0));
                                let fs = a.fine_span;
                                let (lo, hi) = (t.saturating_sub(fs), (t + fs).min(max_step));
                                if hi > lo {
                                    let n = FIND_FINE_POINTS;
                                    let mut plan: Vec<u32> = (0..n).map(|i| lo + ((hi - lo) as f64 * i as f64 / (n - 1) as f64).round() as u32).collect();
                                    plan.dedup();
                                    a.moves = approach(from, plan[0], backlash);
                                    a.plan = plan;
                                    a.idx = 0;
                                    a.pass = 2;
                                    a.pass_from = a.points.len();
                                    a.bursts = a.fine_bursts;
                                    a.phase = AfPhase::Moving;
                                    a.phase_since = self.now();
                                    a.set(say("autofocus.fine_pass", &[("center", t.to_string())]));
                                    self.event("autofocus_pass", json!({ "pass": 2, "center": t, "lo": lo, "hi": hi }));
                                    self.focus.autofocus = Some(a);
                                    self.refresh_focuser_status();
                                    self.publish();
                                    return;
                                }
                            }
                            let g = a.gate.as_mut().unwrap();
                            match verdict {
                                Ok(t) => {
                                    g.stage = AfStage::Verify;
                                    a.best = Some(t);
                                    a.moves = approach(from, t, backlash);
                                    a.set(msg);
                                }
                                Err(why) => {
                                    g.stage = AfStage::Back;
                                    g.back = Some(why);
                                    a.best = None;
                                    a.moves = approach(from, a.start, backlash);
                                    a.set(say(kept_key(why), &[("start", a.start.to_string())]));
                                }
                            }
                            a.phase = AfPhase::Returning;
                            self.focus.autofocus = Some(a);
                            self.refresh_focuser_status();
                            self.publish();
                            return;
                        }
                        match target {
                            Some(t) => {
                                a.best = Some(t);
                                if t < from { a.moves.push_back(t.saturating_sub(margin)); }
                                a.moves.push_back(t);
                            }
                            None => { if a.start < from { a.moves.push_back(a.start.saturating_sub(margin)); } a.moves.push_back(a.start); }
                        }
                        a.set(msg);
                        a.phase = AfPhase::Returning;
                    }
                    changed = true;
                }
            }
            _ => {}
        }
        self.focus.autofocus = Some(a);
        if changed { self.refresh_focuser_status(); self.publish(); }
    }

    /// The range of Refocus (steps either side) and where it comes from: the one the person set, else the width the last Find focus measured for this
    /// optical setup (between `REFOCUS_MIN` and `REFOCUS_MAX`), else `REFOCUS_SPAN`.
    pub(super) fn refocus_span(&self) -> (u32, &'static str) {
        if let Some(r) = self.focus.range_refocus { return (r, "set"); }
        match self.current_found().and_then(|f| f.width) {
            Some(w) => (w.clamp(REFOCUS_MIN, REFOCUS_MAX), "learned"),
            None => (REFOCUS_SPAN, "default"),
        }
    }

    /// The last focus found with the active optical setup, else since the app started.
    pub(super) fn current_found(&self) -> Option<crate::setups::FocusFound> {
        self.cam.setups.active_setup().map(|s| s.focus_found.clone()).unwrap_or_else(|| self.focus.found.clone())
    }

    /// Keeps what a successful Find focus or Refocus found: where, how sharp, and (a Find focus) the width of the bell.
    pub(super) fn record_found(&mut self, a: &AutoFocus) {
        let (Some(pos), true) = (self.focus.focuser.as_ref().map(|f| f.state.position), a.mode != AfMode::Sweep) else { return };
        let before = self.current_found();
        let width = if a.mode == AfMode::Find { bell_width(&a.points, a.best.map_or(pos as f64, |b| b as f64)) } else { None }.or(before.and_then(|f| f.width));
        let found = crate::setups::FocusFound { at_unix: unix_now() as u64, position: pos, score: a.score_after.unwrap_or(0.0), width, mode: a.mode.name().into() };
        self.event("autofocus_found", json!({ "position": found.position, "score": found.score, "width": found.width, "mode": found.mode }));
        match self.cam.setups.active.clone() {
            Some(name) => {
                let mut next = self.cam.setups.clone();
                if next.set_focus_found(&name, found).is_ok() && next.persist(self.storage.config_file()).is_ok() { self.cam.setups = next; }
            }
            None => self.focus.found = Some(found),
        }
    }

    /// Starts a gated run (Find focus or Refocus): measure where the focuser is, sweep (Find focus: a wide pass, then a fine one round its result),
    /// check the chosen position and keep it only when it is no worse, else go back to where it started. Never during a recording; it moves the
    /// focuser only. `span`, `points` and `bursts` override the mode's own; `from_flip` marks the focus after a meridian flip.
    pub(super) fn start_gated_autofocus(&mut self, mode: AfMode, span: Option<u32>, points: Option<u32>, bursts: Option<u32>, from_flip: bool) -> Result<(), String> {
        self.require_no_recording("autofocus does not start")?;
        if self.focus.autofocus.is_some() { return Err(crate::msg::keyed("error.autofocus_is_already_running", &[])); }
        if !self.cam.camera.is_open() { return Err(crate::msg::keyed("error.no_camera_open_autofocus_judges_the", &[])); }
        let span = span.unwrap_or(if mode == AfMode::Find { self.focus.range_find.unwrap_or(FIND_SPAN) } else { self.refocus_span().0 }).clamp(20, 5000);
        let f = self.focus.focuser.as_mut().ok_or("no focuser open")?;
        if f.state.hand_control { return Err(crate::msg::keyed("error.the_focuser_is_being_turned_by", &[])); }
        let pos = f.dev.state().map_err(s)?.position;
        let lo = pos.saturating_sub(span);
        let hi = (pos + span).min(f.settings.max_step);
        if hi <= lo { return Err(crate::msg::keyed("error.there_is_no_room_to_sweep", &[])); }
        let n = points.map_or(if mode == AfMode::Find { FIND_POINTS } else { REFOCUS_POINTS }, |p| p.clamp(5, 21) as usize);
        let mut plan: Vec<u32> = (0..n).map(|i| lo + ((hi - lo) as f64 * i as f64 / (n - 1) as f64).round() as u32).collect();
        plan.dedup();
        let sweep_moves = approach(pos, plan[0], f.settings.backlash);
        let first_bursts = bursts.map_or(if mode == AfMode::Find { FIND_BURSTS } else { REFOCUS_BURSTS }, |b| b.clamp(1, 12) as usize);
        let fine_bursts = bursts.map_or(FIND_FINE_BURSTS, |b| b.clamp(1, 12) as usize);
        // a fresh focus session: its scoring window is placed on the target where it is framed now (after a flip), not where it was before
        let now = self.now();
        self.fresh_focus_session();
        self.event("autofocus_start", json!({ "from": pos, "lo": plan[0], "hi": plan[plan.len() - 1], "points": plan.len(), "mode": mode.name(), "after_flip": from_flip }));
        let limit = if mode == AfMode::Find { FIND_LIMIT } else { REFOCUS_LIMIT };
        let gate = AfGate { stage: AfStage::Baseline, baseline: None, sweep_moves, deadline: now + limit, back: None };
        let mut a = AutoFocus { start: pos, plan, idx: 0, phase: AfPhase::Settling(now + AF_SETTLE), moves: Default::default(), points: vec![], t0: 0.0, phase_since: now,
            best: None, message: String::new(), message_key: None, message_params: None, home: None, restore: None, hold_until: None, mode,
            pass: 1, passes: if mode == AfMode::Find { 2 } else { 1 }, pass_from: 0, from_flip, fine_span: (span / 4).clamp(25, 200), fine_bursts, score_before: None, score_after: None,
            bursts: first_bursts, gate: Some(gate) };
        a.set(say("autofocus.measuring_start", &[("position", pos.to_string())]));
        self.take_reference_exposure(&mut a);
        self.focus.autofocus = Some(a);
        self.focus.autofocus_result = None;
        self.refresh_focuser_status();
        self.publish();
        Ok(())
    }

    /// Goes back to where the focuser was before the last successful run.
    pub(super) fn cmd_autofocus_undo(&mut self) -> Reply {
        self.require_no_recording("the focuser does not move")?;
        if self.focus.autofocus.is_some() { return Err(crate::msg::keyed("error.autofocus_is_running_stop_it_first", &[])); }
        let to = self.focus.undo.ok_or_else(|| crate::msg::keyed("error.autofocus_nothing_to_undo", &[]))?;
        let f = self.focus.focuser.as_mut().ok_or("no focuser open")?;
        if f.state.hand_control { return Err(crate::msg::keyed("error.the_focuser_is_being_turned_by", &[])); }
        let from = f.dev.state().map_err(s)?.position;
        f.dev.move_to(to).map_err(s)?;
        f.target = Some(to);
        f.state.moving = true;
        self.focus.undo = None;
        self.event("autofocus_undo", json!({ "from": from, "to": to }));
        self.focus.last_poll = self.now() - Duration::from_secs(10);
        self.refresh_focuser_status();
        self.publish();
        Ok(json!({ "from": from, "target": to }))
    }

    /// The width the star autofocus learned for the active optical setup, else since the app started.
    pub(super) fn star_span(&self) -> Option<u32> {
        self.cam.setups.active_setup().map(|s| s.star_focus_span).unwrap_or(self.focus.star_span)
    }

    /// Keeps the width of a star sweep that worked (smoothed with the one before: half and half, so a noisy night does not swing it) for the active setup.
    pub(super) fn cmd_star_focus_span(&mut self, span: u32) -> Reply {
        let span = span.clamp(50, 200_000);
        let kept = match self.star_span() { Some(old) => ((f64::from(old) + f64::from(span)) / 2.0).round() as u32, None => span };
        match self.cam.setups.active.clone() {
            Some(name) => {
                let mut next = self.cam.setups.clone();
                next.set_star_focus_span(&name, kept)?;
                next.persist(self.storage.config_file())?;
                self.cam.setups = next;
            }
            None => self.focus.star_span = Some(kept),
        }
        self.event("star_focus_span", json!({ "learned": span, "kept": kept }));
        self.refresh_focuser_status();
        self.publish();
        Ok(json!({ "star_span": kept }))
    }

    /// The ranges of Find focus and Refocus (steps either side of where the focuser is); 0 clears one.
    pub(super) fn cmd_set_focus_ranges(&mut self, find: Option<u32>, refocus: Option<u32>) -> Reply {
        let check = |v: u32, lo: u32, hi: u32| -> Result<Option<u32>, String> {
            if v == 0 { Ok(None) } else if (lo..=hi).contains(&v) { Ok(Some(v)) } else { Err(crate::msg::keyed("error.focus_range", &[("lo", lo.to_string()), ("hi", hi.to_string())])) }
        };
        let (mut f, mut r) = (self.focus.range_find, self.focus.range_refocus);
        if let Some(v) = find { f = check(v, 50, 2000)?; }
        if let Some(v) = refocus { r = check(v, 20, 500)?; }
        crate::config::set(self.storage.config_file(), "focus_ranges", json!({ "find": f, "refocus": r }))?;
        (self.focus.range_find, self.focus.range_refocus) = (f, r);
        self.event("focus_ranges", json!({ "find": f, "refocus": r }));
        self.refresh_focuser_status();
        self.publish();
        Ok(json!({ "find": f.unwrap_or(FIND_SPAN), "refocus": self.refocus_span().0 }))
    }

    /// Reads the focuser (four times a second while it moves, every two seconds otherwise) and publishes what changed. A focuser that stops
    /// answering is dropped with a notice, and the remembered one is tried again every few seconds.
    pub(super) fn poll_focuser(&mut self) {
        let Some(f) = self.focus.focuser.as_mut() else {
            if self.cam.startup.enabled && self.focus.last_try.elapsed() >= Duration::from_secs(5) {
                self.focus.last_try = self.now();
                if let Some((driver, id)) = self.cam.startup.focuser.clone() {
                    // a Gemini focuser sits on an adapter with no serial number: it is found by what it answers, also on another port (`port_probe.rs`)
                    let opened = if driver == "gemini" { self.reconnect_gemini_focuser(&id) } else { self.open_focuser(&driver, &id).is_ok() };
                    if opened {
                        let name = self.focus.focuser.as_ref().map(|f| f.dev.name()).unwrap_or_default();
                        self.say_device_back("focuser", name);
                        self.publish();
                    }
                }
            }
            return;
        };
        let every = if f.state.moving || f.target.is_some() { Duration::from_millis(250) } else { Duration::from_secs(2) };
        if self.focus.last_poll.elapsed() < every { return; }
        self.focus.last_poll = Instant::now();
        match f.dev.state() {
            Ok(st) => {
                let changed = st.position != f.state.position || st.moving != f.state.moving || st.hand_control != f.state.hand_control || st.temperature_c.map(|t| (t * 10.0).round()) != f.state.temperature_c.map(|t| (t * 10.0).round());
                if f.target.is_some() && !st.moving {
                    f.target = None; // it is there
                }
                if f.driver == "simulator" { self.cam.sky.set_focus(Some(st.position)); }
                f.state = st;
                if changed {
                    self.refresh_focuser_status();
                    self.publish();
                }
            }
            Err(e) => {
                let name = f.dev.name();
                self.close_focuser();
                self.note_device_lost("focuser");
                self.notice_key("error", "notice.the_focuser_stopped_answering_it_is", &[("name", name.to_string()), ("e", e.to_string())]);
                self.publish();
            }
        }
    }
}

/// The message of a key and its parameters, with the key and parameters next to the English text (last in the file: the key scanner of `msg::tests` reads the
/// literals that follow a `keyed(` call).
pub(super) fn say(key: &str, params: &[(&str, String)]) -> Say {
    (crate::msg::keyed(key, params), Some(key.to_string()), Some(crate::msg::params_object(params)))
}
