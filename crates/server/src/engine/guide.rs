use super::*;

/// A calibration rides out blinks of the target (it works from medians); once it has had no measurement for this long it is over (#434).
pub(super) const CAL_LOST_LIMIT: Duration = Duration::from_secs(30);

/// True when a calibration has been fed nothing for `CAL_LOST_LIMIT`: counted from the last measurement it was given, so a loss that
/// flickers (found for a frame, lost again) neither resets the count nor adds up, and a target that is only predicted does not count as seen.
pub(super) fn calibration_blind(last_fed: Instant, now: Instant) -> bool {
    now.saturating_duration_since(last_fed) >= CAL_LOST_LIMIT
}

/// What the guider is given on a frame: a measured position, only the time (a pulse may need to end), or the order to
/// judge what was collected (the end of a burst of measurements in a lane recording).
pub(super) enum GuideInput {
    Pos(Vec2),
    Tick,
    Judge,
}

/// A guide pulse running, and the settling that follows it: the unit's own record, written only by these methods (the engine never sets the fields).
/// "Running" means the image moves on purpose, so the gate must follow the measurements; the settle is how long the picture takes to be still again.
pub(super) struct Pulse { running: bool, settle_until: Instant }

/// How long the picture settles after a pulse ends.
const PULSE_SETTLE: Duration = Duration::from_millis(1500);

impl Pulse {
    pub(super) fn new() -> Pulse { Pulse { running: false, settle_until: Instant::now() } }
    /// A pulse is running (or just ended).
    pub(super) fn running(&self) -> bool { self.running }
    /// The picture is still settling after a pulse.
    pub(super) fn settling(&self, now: Instant) -> bool { now < self.settle_until }
    /// The guider gave a command: a pulse starts, or (the stop command) it ends and the picture settles.
    pub(super) fn command(&mut self, stop: bool, now: Instant) {
        self.running = !stop;
        if stop { self.settle_until = now + PULSE_SETTLE; }
    }
    /// A pulse that is running is over (stopped, refused or cut short): the picture settles. Nothing happens when none runs.
    pub(super) fn end_if_running(&mut self, now: Instant) {
        if self.running {
            self.running = false;
            self.settle_until = now + PULSE_SETTLE;
        }
    }
    /// The guiding was ended for good (a calibration lost): no pulse runs, whether or not one did, and the picture settles.
    pub(super) fn end(&mut self, now: Instant) {
        self.running = false;
        self.settle_until = now + PULSE_SETTLE;
    }
}

/// The guiding algorithm as the engine uses it (PR 22, the provisional trait of the plan's section 3.5; named `GuideAlgorithm` because `Guider` is
/// the solar guider's own type in `skyctl_tracking`). It is in the server crate and not frozen until a second implementation exists (a star guider,
/// stage 2). The engine asks only these questions and gives only these inputs: a measured position, the time, the order to judge, and the
/// context it reads from outside (hold, sparse, drift). `SolarGuider` is the one implementation, an adapter over `skyctl_tracking::Guider`.
pub(super) trait GuideAlgorithm {
    /// Where the guider keeps the target, and what it has applied so far.
    fn target(&self) -> Vec2;
    fn applied(&self) -> Vec2;
    fn filtered_error(&self) -> Option<Vec2>;
    fn divergence_state(&self) -> (u32, Option<f64>, usize);
    fn diverged(&self) -> bool;
    /// The inputs of one turn: a measured position, only the time, or the order to judge what was collected.
    fn step(&mut self, now: Instant, pos: Vec2) -> Option<GuideCommand>;
    fn tick(&mut self, now: Instant) -> Option<GuideCommand>;
    fn judge_now(&mut self, now: Instant) -> Option<GuideCommand>;
    /// What the engine says about the setting: holding for a burst (with a time budget), sparse measurements, the mount's own drift.
    fn set_hold(&mut self, hold: bool, budget: Option<Duration>);
    fn set_sparse(&mut self, sparse: bool);
    fn set_drift(&mut self, drift: Option<Vec2>);
    /// The learned drift along declination, px per minute (`Guider::dec_drift_px_per_min`): the readout and the polar alignment advice.
    fn dec_drift_px_per_min(&self) -> Option<f64>;
    /// `Guider::set_primary_gain` (alt-az; 1 otherwise).
    fn set_primary_gain(&mut self, gain: f64);
    fn reset_samples(&mut self);
    /// The rest of a pulse just started, for a mount that takes its length in the command.
    fn pulse_remaining(&self, now: Instant) -> Option<Duration>;
    /// What the guider did by itself, for the journal (taken once).
    fn take_boosts(&mut self) -> Vec<skyctl_tracking::guiding::GuideBoost>;
    fn take_backoffs(&mut self) -> Vec<skyctl_tracking::guiding::GuideBackoff>;
    /// New tuning while guiding; the next judgement uses it.
    fn set_params(&mut self, params: GuideParams);
    /// The large-error centring mode (the flip's): a move made the picture go the wrong way, the guider sends nothing more.
    fn wrong_way(&self) -> bool;
    /// The large-error centring mode is moving the target back now (it has not handed over).
    fn centring(&self) -> bool;
    /// What the centring mode did, for the journal (taken once).
    fn take_centre_events(&mut self) -> Vec<skyctl_tracking::guiding::CentreEvent>;
    /// The calibration the centring's moves measured (`Guider::centring_calibration`).
    fn centring_calibration(&self) -> Option<Calibration>;
}

/// The solar guider behind the trait: every method is the call the engine made on `skyctl_tracking::Guider`.
pub(super) struct SolarGuider(Guider);

impl SolarGuider {
    pub(super) fn boxed(target: Vec2, cal: Calibration, params: GuideParams) -> Box<dyn GuideAlgorithm + Send> { Box::new(SolarGuider(Guider::new(target, cal, params))) }
    /// As `boxed`, with the large-error centring mode above `above_px` (`Guider::with_centring`): the flip's centring only, never routine guiding.
    pub(super) fn boxed_centring(target: Vec2, cal: Calibration, params: GuideParams, above_px: f64) -> Box<dyn GuideAlgorithm + Send> { Box::new(SolarGuider(Guider::new(target, cal, params).with_centring(above_px))) }
}

impl GuideAlgorithm for SolarGuider {
    fn target(&self) -> Vec2 { self.0.target }
    fn applied(&self) -> Vec2 { self.0.applied() }
    fn filtered_error(&self) -> Option<Vec2> { self.0.filtered_error() }
    fn divergence_state(&self) -> (u32, Option<f64>, usize) { self.0.divergence_state() }
    fn diverged(&self) -> bool { self.0.diverged() }
    fn step(&mut self, now: Instant, pos: Vec2) -> Option<GuideCommand> { self.0.step(now, pos) }
    fn tick(&mut self, now: Instant) -> Option<GuideCommand> { self.0.tick(now) }
    fn judge_now(&mut self, now: Instant) -> Option<GuideCommand> { self.0.judge_now(now) }
    fn set_hold(&mut self, hold: bool, budget: Option<Duration>) { self.0.set_hold(hold, budget) }
    fn set_sparse(&mut self, sparse: bool) { self.0.set_sparse(sparse) }
    fn set_drift(&mut self, drift: Option<Vec2>) { self.0.set_drift(drift) }
    fn dec_drift_px_per_min(&self) -> Option<f64> { self.0.dec_drift_px_per_min() }
    fn set_primary_gain(&mut self, gain: f64) { self.0.set_primary_gain(gain) }
    fn reset_samples(&mut self) { self.0.reset_samples() }
    fn pulse_remaining(&self, now: Instant) -> Option<Duration> { self.0.pulse_remaining(now) }
    fn take_boosts(&mut self) -> Vec<skyctl_tracking::guiding::GuideBoost> { self.0.take_boosts() }
    fn take_backoffs(&mut self) -> Vec<skyctl_tracking::guiding::GuideBackoff> { self.0.take_backoffs() }
    fn set_params(&mut self, params: GuideParams) { self.0.set_params(params) }
    fn wrong_way(&self) -> bool { self.0.wrong_way() }
    fn centring(&self) -> bool { self.0.centring() }
    fn take_centre_events(&mut self) -> Vec<skyctl_tracking::guiding::CentreEvent> { self.0.take_centre_events() }
    fn centring_calibration(&self) -> Option<Calibration> { self.0.centring_calibration() }
}

pub(super) enum GuideState {
    Off,
    Calibrating(Calibrator),
    Guiding(Box<dyn GuideAlgorithm + Send>),
}

/// The guider's dead band floor on the Planets profile, in arcseconds (the Sun's is 2.5): offsets below it are left alone.
pub(super) const PLANET_DEADBAND_ARCSEC: f64 = 1.5;

impl Engine {
    /// Starts a calibration; with only a short arc of the Sun's or Moon's edge in view it says the result will be poorer (a warning, not a refusal).
    pub(super) fn begin_calibration(&mut self) {
        self.halt_guide_pulse(); // a calibration that takes over from a guider (the flip's) must measure a still picture
        let short_arc = self.out.status.sun.as_ref().is_some_and(|s| s.partial && s.radius_from_optics == Some(true));
        let partial = self.out.status.sun.as_ref().is_some_and(|s| s.partial);
        self.event("calibration_started", json!({ "partial": partial, "short_arc": short_arc, "quality": self.guide_quality(), "mount": self.guide_mount_context() }));
        if short_arc {
            if self.profile == Profile::Moon {
                self.notice_key("warning", "notice.calibrating_with_only_part_of_the_moon", &[]);
            } else {
                self.notice_key("warning", "notice.calibrating_with_only_part_of_the", &[]);
            }
        }
        self.guide.state = GuideState::Calibrating(self.new_calibrator());
        self.guide.cal_fed = self.now();
    }

    /// Stops a guide pulse of a guider that is about to be replaced: nothing else would end it, and a mount that keeps moving under the next
    /// calibration's still window is measured as drift (2026-12-23: the axes came out 28 degrees apart and the post-flip calibration failed).
    pub(super) fn halt_guide_pulse(&mut self) {
        if !self.guide.pulse.running() { return; }
        if let Some(mut m) = self.mnt.mount.port() {
            let _ = m.guide(RadPerSec(0.0), RadPerSec(0.0));
        }
        self.end_pulse();
    }

    /// A calibration that has had no measurement for `CAL_LOST_LIMIT` ends here (#434): the mount is stopped (a pulse in progress too), the
    /// calibration in use is kept, and the message says whether the target may be displaced. The calibrator cannot bring the target back
    /// by itself: it works from measurements, and there are none.
    pub(super) fn end_calibration_lost(&mut self, now: Instant) {
        let GuideState::Calibrating(c) = &self.guide.state else { return };
        let report = c.report();
        let moved = report.secs.iter().any(|s| *s > 0.0) || c.pulse_for().is_some();
        let kept = self.guide.calibration.is_some();
        let blind = now.saturating_duration_since(self.guide.cal_fed).as_secs();
        let key = match (moved, kept) {
            (false, false) => "notice.calibration_lost_blind",
            (false, true) => "notice.calibration_lost_blind_kept",
            (true, false) => "notice.calibration_lost_moved",
            (true, true) => "notice.calibration_lost_moved_kept",
        };
        let msg = crate::msg::keyed(key, &[("noun", self.noun_term()), ("blind", blind.to_string())]);
        let trace = self.guide.gdiag.cal_take();
        self.event("calibration_failed", json!({ "why": msg, "lost_s": blind, "target_back": false, "moved_mount": moved, "moved_px": report.moved_px, "secs": report.secs, "returned": false,
            "kept_calibration": kept, "trace": trace, "quality": self.guide_quality(), "mount": self.guide_mount_context() }));
        self.stop_guiding_quietly(); // ends the pulse in progress too
        self.guide.pulse.end(now);
        self.out.status.error = Some(crate::msg::keyed("error.calibration_failed", &[("msg", msg.to_string())]));
        self.notice("warning", msg);
    }

    /// The failure of a calibration that moved too little or came back too far, said with the body, the numbers and what to do (a keyed
    /// text, so the page shows it in its language); a notice says why no longer move was tried when the picture had no room for one.
    pub(super) fn calibration_failure_text(&mut self, detail: Option<CalFailure>) -> Option<String> {
        let d = detail?;
        let no_retry = match d { CalFailure::Residual { no_retry, .. } | CalFailure::TooLittle { no_retry, .. } => no_retry };
        if let Some(CalNoRetry::NoRoom { moved_px, limit_px }) = no_retry {
            self.notice_key("info", "notice.calibration_no_longer_move", &[("noun", self.noun_term()), ("moved", format!("{moved_px:.0}")), ("limit", format!("{limit_px:.0}"))]);
        }
        Some(crate::calmsg::failure_text(d, self.profile == Profile::Moon, self.noun_term()))
    }

    /// A calibrator sized to the picture: the frame, the tracked radius and the optics' expected image speed (issue #246).
    pub(super) fn new_calibrator(&self) -> Calibrator {
        let Some(f) = self.cam.last_frame.as_ref() else { return Calibrator::new() };
        let (w, h) = (f.width as f64, f.height as f64);
        let radius = self.sun.tracker.as_ref().and_then(|t| t.position().radius).filter(|r| *r > 0.0).or_else(|| self.radius_hint());
        // the sidereal rate is 15.04 arcsec/s; the plate scale says how many pixels that is
        let px_per_sec_1x = self.out.status.optics.scale_arcsec_per_px.filter(|s| *s > 0.0).map(|s| 15.041 / s);
        let min_dim = w.min(h);
        // a Sun (or Moon) disc is larger than the frame: the edge is not where the target is lost, and a partial disc has its centre only estimated
        let margin = if self.profile.is_sun() { 0.0 } else if self.profile == Profile::Planet { radius.map_or(0.08 * min_dim, |r| (r * 1.15).clamp(0.08 * min_dim, 0.3 * min_dim)) } else { 0.08 * min_dim };
        let mut c = Calibrator::for_field(CalField { width: w, height: h, radius, px_per_sec_1x, edge_margin: margin });
        c.moon = self.profile == Profile::Moon;
        c.alt_az = self.alt_az();
        c
    }

    /// Whether guiding waits because an alt-az mount's target is too close to the zenith, said once each way (journal and status bar).
    fn zenith_pause(&mut self, altitude: Option<f64>) -> bool {
        use skyctl_tracking::{ALTAZ_ZENITH_DEG, ALTAZ_ZENITH_RESUME_DEG};
        let guiding = matches!(self.guide.state, GuideState::Guiding(_));
        let limit = if self.guide.zenith_held { ALTAZ_ZENITH_RESUME_DEG } else { ALTAZ_ZENITH_DEG };
        let held = guiding && altitude.is_some_and(|a| a > limit);
        if held != self.guide.zenith_held {
            self.guide.zenith_held = held;
            if guiding {
                self.event(if held { "guiding_zenith_pause" } else { "guiding_zenith_resume" }, json!({ "altitude_deg": altitude }));
                self.notice_key(if held { "warning" } else { "info" }, if held { "notice.guide.zenith_paused" } else { "notice.guide.zenith_resumed" }, &[("limit", format!("{ALTAZ_ZENITH_DEG:.0}"))]);
            }
        }
        held
    }

    /// Feeds the one Sun model with a measurement (or `None`) and publishes its estimate. A cloud, a shadow or an eclipse makes
    /// a measurement jump or vanish, and nothing downstream may follow that: it gets the model's prediction, corrected only by
    /// measurements that agree with it.
    /// The guide parameters in use. The dead band and the fast-correction threshold are set in pixels, which suited the Sun at about 1
    /// arcsecond a pixel; at 0.28 arcsec a pixel the same numbers are ordinary seeing (a wobble of 2 arcseconds is 7 px), and the
    /// guider chased it with fast pulses and went into a swing. Each has a floor in arcseconds, so a longer focal length does not
    /// need them set by hand (an optical setup with a known scale is needed; without one the pixel values stand).
    pub(super) fn effective_guide_params(&self) -> GuideParams {
        let mut p = self.guide.params;
        if self.profile == Profile::Planet { p = p.planet(); }
        if self.profile == Profile::Moon { p = p.moon(); }
        // real-length pulses (issue #540): only when the setting is on and the mount is on a USB link; over Bluetooth (stuck pulses come with that
        // link, issue #1276), a link that is not known or the simulator the capped pulses stay
        if p.real_pulses && self.mnt.mount.link().is_some_and(|l| l.kind == "usb") { p = p.real_length(); }
        if let Some(scale) = self.out.status.optics.scale_arcsec_per_px.filter(|s| *s > 0.0) {
            // a planet's centre is measured far more exactly than the Sun's edge, so its floor is lower (issue #154)
            let floor_arcsec = if self.profile == Profile::Planet { PLANET_DEADBAND_ARCSEC } else { 2.5 };
            p.deadband_px = p.deadband_px.max(floor_arcsec / scale);
            p.fast_above_px = p.fast_above_px.max(12.0 / scale);
        }
        p
    }

    pub(super) fn stop_guiding_quietly(&mut self) {
        self.star_stop("stopped"); // the star guider ends with every stop of the guiding (Stop motion, a Go to, tracking off, a lost mount, a shutdown)
        self.guide.hold = None;
        self.guide.dead = None;
        let was_active = !matches!(self.guide.state, GuideState::Off);
        if was_active { self.event("guiding_stop", json!({})); }
        self.guide.state = GuideState::Off;
        self.out.status.guiding.target = None;
        self.out.status.guiding.error_px = None;
        if was_active {
            if let Some(mut m) = self.mnt.mount.port() {
                let _ = m.guide(RadPerSec(0.0), RadPerSec(0.0));
            }
            // the pulse that was in flight is cut short: it is not running any more, and the picture settles as after any pulse (a pulse left
            // marked as running kept the pad's lease, the stop confirmation and every "something of ours moves it" predicate wrong for good)
            self.end_pulse();
        }
    }

    /// A pulse of ours is over (stopped, refused or cut short): the image settles for 1.5 s, as after any pulse.
    pub(super) fn end_pulse(&mut self) {
        let now = self.now();
        self.guide.pulse.end_if_running(now);
    }

    /// While guiding: `Some(true)` when it holds the middle of the frame, `Some(false)` when it holds another place (what a resume puts back); `None` when not guiding.
    pub(super) fn guide_was_centred(&self) -> Option<bool> {
        matches!(self.guide.state, GuideState::Guiding(_)).then(|| match (self.out.status.guiding.target, self.cam.last_frame.as_ref()) {
            (Some((x, y)), Some(f)) => (x - f.width as f64 / 2.0).abs() < f.width as f64 * 0.08 && (y - f.height as f64 / 2.0).abs() < f.height as f64 * 0.08,
            _ => true,
        })
    }

    pub(super) fn reset_pulse_counts(&mut self) {
        let g = &mut self.out.status.guiding;
        g.pulses_capturing = 0;
        g.pulses_between = 0;
        g.pulses_held = 0;
        g.pulses_forced = 0;
        g.correction_held = false;
        g.last_forced = None;
        self.guide.held_since = None;
        self.guide.forced = false;
    }

    /// "Pause corrections while recording": whether the routine guiding corrections wait now, and how long a correction started now
    /// may run (the time left before the next burst). Calibration, the meridian flip and the first centring are not recording corrections
    /// and never wait. The safety valve lets a correction through when the error is more than a fifth of the frame's short side or has
    /// been wanted for 10 minutes: `guiding_pulse_forced_during_capture`.
    pub(super) fn guide_hold_plan(&mut self, now: Instant) -> (bool, Option<Duration>) {
        let capturing = self.capturing_now();
        let on = self.guide.pause_while_recording && self.profile != Profile::Planet && self.flip.state.is_none();
        let centring_done = self.out.status.guiding.error_px.is_some_and(|e| e < (self.guide.params.deadband_px * 2.0).max(4.0));
        if self.guide.centring && centring_done { self.guide.centring = false; }
        if !on || self.guide.centring || !matches!(self.capture.job, Job::Capture(_)) {
            self.guide.held_since = None;
            self.guide.forced = false;
            self.out.status.guiding.correction_held = false;
            return (false, None);
        }
        if !capturing {
            self.guide.held_since = None;
            self.guide.forced = false;
            self.out.status.guiding.correction_held = false;
            let gap = match &self.capture.job {
                Job::Capture(j) => match j.phase { CapPhase::Waiting { next_at } => Some(next_at.saturating_duration_since(now).saturating_sub(Duration::from_millis(500))), _ => None },
                _ => None,
            };
            return (false, gap);
        }
        let err = self.out.status.guiding.error_px.unwrap_or(0.0);
        if err < self.effective_guide_params().deadband_px {
            self.guide.held_since = None;
            self.guide.forced = false;
            self.out.status.guiding.correction_held = false;
            return (true, None);
        }
        let newly = self.guide.held_since.is_none();
        let since = *self.guide.held_since.get_or_insert(now);
        let held_for = now.duration_since(since);
        let short = self.out.status.camera.as_ref().map_or(0.0, |c| c.width.min(c.height) as f64);
        let reason = if short > 0.0 && err > short / 5.0 {
            Some(format!("the error ({err:.0} px) is more than a fifth of the frame ({:.0} px)", short / 5.0))
        } else if held_for >= Duration::from_secs(600) {
            Some("a correction has been held back for 10 minutes".to_string())
        } else {
            None
        };
        if let Some(why) = reason {
            if !self.guide.forced {
                self.guide.forced = true;
                self.out.status.guiding.pulses_forced += 1;
                self.out.status.guiding.last_forced = Some(format!("{} UTC: {why}", chrono::Utc::now().format("%H:%M:%S")));
                let burst = match &self.capture.job { Job::Capture(j) => Some(j.burst_no), _ => None };
                self.event("guiding_pulse_forced_during_capture", json!({ "reason": why, "error_px": err, "held_s": held_for.as_secs_f64(), "burst": burst }));
            }
            if held_for >= Duration::from_secs(600) { self.guide.held_since = None; }
            self.out.status.guiding.correction_held = false;
            return (false, None);
        }
        if newly { self.out.status.guiding.pulses_held += 1; }
        self.out.status.guiding.correction_held = true;
        (true, None)
    }

    /// How good the measurement the guider works from is right now, for the guiding events (a partial limb, a dim picture, a dead-reckoned position).
    pub(super) fn guide_quality(&self) -> Value {
        let s = self.out.status.sun.as_ref();
        json!({ "partial": s.map(|s| s.partial), "fit_rms": s.and_then(|s| s.fit_rms), "radius": s.map(|s| s.radius), "dark": self.sun.dark_now, "tracker_lost": self.sun.lost,
            "radius_from_optics": s.and_then(|s| s.radius_from_optics), "dead_reckoning": self.guide.dead.is_some(), "tracker_mode": self.out.status.tracking.as_ref().map(|t| t.mode) })
    }

    /// Where the mount is and which side of the pier it is judged to be on, for the events that start and stop guiding and calibrating.
    pub(super) fn guide_mount_context(&self) -> Value {
        let ha = self.mount_meridian().map(|v| v.0);
        json!({ "hour_angle_h": ha, "side_judged": self.pointing_side().map(|s| s.word()), "sync_ha_ref_h": self.mnt.sync_ha_ref,
            "slewing": self.out.status.mount.as_ref().and_then(|m| m.slewing), "mount_tracking": self.mnt.tracking, "rate": format!("{:?}", self.mnt.rate),
            "calibration_from": self.guide.cal_restored_from, "calibration_generation": self.guide.cal_generation })
    }

    pub(super) fn step_guide(&mut self, now: Instant, input: GuideInput) {
        let mut cmd = None;
        let mut failure = None;
        let mut diverged = false;
        let mut wrong_way = false;
        let (hold, budget) = self.guide_hold_plan(now);
        // alt-az only (both are None / false on any other mount): the keyhole, and the azimuth rate at this altitude
        let altitude = self.altaz_altitude();
        let zenith = self.zenith_pause(altitude);
        let gain = self.guide.calibration.map_or(1.0, |c| c.primary_gain_at(altitude));
        if let GuideState::Guiding(g) = &mut self.guide.state { g.set_hold(hold || zenith, budget); g.set_primary_gain(gain); }
        // the other ways dead reckoning ends (guiding resumed, given up) are caught here
        self.guide.gdiag.dead_reckoning(now, self.guide.dead.is_some());
        let mut rejected = None;
        if let Some(ev) = self.guide.gdiag.poll(now) {
            rejected = self.check_calibration(&ev);
            self.event("guide_response", ev);
        }
        match &mut self.guide.state {
            GuideState::Off => {}
            GuideState::Guiding(g) if g.wrong_way() => {
                // the flip's centring mode moved the picture the wrong way (a calibration that does not fit this side of the pier): stop, do not drive on
                wrong_way = true;
            }
            GuideState::Guiding(g) if g.diverged() => {
                // the error grew after three corrections in a row: the mount is not moving the way the calibration says (axes reversed by a flip, a
                // calibration that does not fit). Stop pulsing instead of pushing the Sun out of the frame.
                diverged = true;
            }
            GuideState::Guiding(g) => {
                match input {
                    GuideInput::Pos(pos) => {
                        self.guide.gdiag.position(now, pos);
                        cmd = g.step(now, pos);
                        // show the averaged offset the guider acts on (the instantaneous one is mostly seeing)
                        self.out.status.guiding.error_px = Some(g.filtered_error().map_or((g.target() - pos).len(), |e| e.len()));
                    }
                    GuideInput::Tick => cmd = g.tick(now),
                    GuideInput::Judge => {
                        cmd = g.judge_now(now);
                        if let Some(e) = g.filtered_error() { self.out.status.guiding.error_px = Some(e.len()); }
                    }
                }
            }
            GuideState::Calibrating(c) => {
                let action = if let GuideInput::Pos(pos) = input { self.guide.cal_fed = now; self.guide.gdiag.cal_sample(now, pos); c.step(now, pos) } else { CalAction::None };
                let (cal_events, report, detail, cause) = (c.take_events(), c.report(), c.failure(), c.cause());
                for ev in cal_events {
                    match ev {
                        CalEvent::Returning { moved_px, secs, speed } => self.event("calibration_returning", json!({ "moved_px": moved_px, "secs": secs, "speed": speed })),
                        CalEvent::CutShort { axis, moved_px, secs, planned_secs, margin_px } => {
                            self.event("calibration_cut_short", json!({ "axis": axis + 1, "moved_px": moved_px, "secs": secs, "planned_secs": planned_secs, "margin_px": margin_px }));
                            self.notice("warning", format!("The field is too tight for the default calibration move: the target came within {margin_px:.0} px of the edge after {moved_px:.0} px on axis {}, so the move was stopped after {secs:.1} s (planned {planned_secs:.1} s) and is being brought back. The calibration uses the shorter move; a wider field (lower binning, a shorter focal length) gives a better one.", axis + 1));
                        }
                        CalEvent::Retry { attempt, of, secs, predicted_px, previous_moved_px, reason, moved, recovered } => {
                            // the whole calibration starts again with a longer move; the target is back and the mount is stopped
                            self.event("calibration_retry", json!({ "attempt": attempt, "of": of, "planned_secs": secs, "predicted_px": predicted_px, "previous_moved_px": previous_moved_px, "reason": reason.as_str(), "moved_px": moved, "recovered_px": recovered }));
                            self.notice_key("info", crate::calmsg::retry_key(reason), &[("secs", format!("{secs:.0}")), ("predicted", format!("{predicted_px:.0}")), ("attempt", attempt.to_string()), ("total", of.to_string())]);
                        }
                    }
                }
                match action {
                    CalAction::None => {}
                    CalAction::Guide(g) => cmd = Some(g),
                    CalAction::Done(mut cal) => {
                        // alt-az: the calibration keeps its frame and the altitude it was made at
                        cal.altaz = self.alt_az().then(|| skyctl_tracking::AltAzCal { altitude_deg: self.altaz_altitude() });
                        let mut ev = serde_json::to_value(cal).unwrap_or(json!({}));
                        if let (Some(o), Ok(Value::Object(r))) = (ev.as_object_mut(), serde_json::to_value(&report)) { o.extend(r); }
                        if let Some(o) = ev.as_object_mut() {
                            o.insert("drift_px_s".into(), json!(report.drift_px_s));
                            o.insert("residual_corrected_px".into(), json!(report.residual_corrected_px));
                            o.insert("trace".into(), json!(self.guide.gdiag.cal_take()));
                            o.insert("quality".into(), self.guide_quality());
                            o.insert("mount".into(), self.guide_mount_context());
                        }
                        self.event("calibration_done", ev);
                        self.guide.calibration = Some(cal);
                        self.guide.cal_restored_from = None;
                        self.guide.cal_check = None;
                        self.guide.cal_side = self.mount_meridian().filter(|_| !self.alt_az()).and_then(|v| crate::calstore::Side::from_hour_angle_checked(v.0));
                        self.guide.cal_generation += 1;
                        if let Some(ctx) = self.cal_context() {
                            let now = chrono::Utc::now().timestamp();
                            let side = self.mount_meridian().map(|v| crate::calstore::Side::from_hour_angle(v.0));
                            if let Err(e) = crate::calstore::save(self.storage.config_file(), &ctx, &cal, now, side) { log::warn!("the guiding calibration was not saved: {e}"); }
                            self.stamp_calibration();
                            self.guide.cal_restore_tried = Some(ctx);
                        }
                        self.guide.state = GuideState::Off;
                        cmd = Some(GuideCommand::STOP);
                    }
                    CalAction::Failed(msg) => {
                        let trace = self.guide.gdiag.cal_take();
                        // the numbers and the advice name the body and what was measured; the calibrator's own text stays for what it has no numbers for
                        let msg = match cause {
                            Some(c) => crate::calmsg::cause_text(c, self.noun_term()),
                            None => self.calibration_failure_text(detail).unwrap_or(msg),
                        };
                        let (drift_px_s, scatter_px) = match detail { Some(CalFailure::Residual { drift_px_s, scatter_px, .. }) => (drift_px_s, scatter_px), _ => (report.drift_px_s, None) };
                        self.event("calibration_failed", json!({ "why": msg.to_string(), "attempts": detail.map(|d| d.attempts()), "moved_px": report.moved_px, "secs": report.secs, "returned": report.returned, "residual_px": report.residual_px,
                            "recovered_px": report.recovered_px, "residual_fraction": report.residual_fraction, "residual_limit": report.residual_limit, "drift_px_s": drift_px_s, "residual_corrected_px": report.residual_corrected_px, "scatter_px": scatter_px, "kept_calibration": self.guide.calibration.is_some(),
                            "trace": trace, "quality": self.guide_quality(), "mount": self.guide_mount_context() }));
                        failure = Some(if detail.is_some() || cause.is_some() { msg } else { format!("calibration failed: {msg}") });
                        self.guide.state = GuideState::Off;
                        cmd = Some(GuideCommand::STOP);
                    }
                }
            }
        }
        // the guider raised or lowered the speed of an axis by itself (its pulses were cut short by the longest allowed): say so in the log
        let boosts = if let GuideState::Guiding(g) = &mut self.guide.state { g.take_boosts() } else { vec![] };
        for b in boosts {
            let why = if b.to_speed > b.from_speed { "the pulses needed were longer than the longest allowed, twice in a row" } else { "the pulses fit again at the lower speed" };
            self.event("guide_boost", json!({ "axis": b.axis, "from_speed": b.from_speed, "to_speed": b.to_speed, "offset_px": b.offset_px, "why": why, "user_speed": self.guide.params.speed, "quality": self.guide_quality() }));
        }
        // the guider backed off after a divergence (it pauses, then resumes cautiously): a journal event, not a notice
        let backoffs = if let GuideState::Guiding(g) = &mut self.guide.state { g.take_backoffs() } else { vec![] };
        for b in backoffs {
            self.event("guiding_backoff", json!({ "count": b.count, "pause_s": b.pause_s, "growing_judgements": b.growing_judgements, "last_offset_px": b.last_offset_px, "offset_px": b.offset_px,
                "resume_strength": b.resume_strength, "corrections_at_reduced_strength": b.corrections_at_reduced_strength, "stop_after": skyctl_tracking::guiding::BACKOFF_STOP_AFTER, "quality": self.guide_quality(), "recent_responses": self.guide.gdiag.recent() }));
        }
        // the large-error centring mode (the flip's): its moves, its hand-over and a wrong-way stop, in the journal
        let centre_events = if let GuideState::Guiding(g) = &mut self.guide.state { g.take_centre_events() } else { vec![] };
        for e in centre_events {
            use skyctl_tracking::guiding::CentreEvent as E;
            let v = match e {
                E::Started { offset_px } => json!({ "what": "started", "offset_px": offset_px }),
                E::Move { offset_px, planned_px, secs, probe } => json!({ "what": "move", "offset_px": offset_px, "planned_px": planned_px, "secs": secs, "probe": probe }),
                E::Done { offset_px, moves } => json!({ "what": "done", "offset_px": offset_px, "moves": moves }),
                E::Stalled { offset_px } => json!({ "what": "stalled", "offset_px": offset_px }),
                E::WrongWay { axis, expected_px, moved_px, offset_px } => json!({ "what": "wrong_way", "axis": axis, "expected_px": expected_px, "moved_px": moved_px, "offset_px": offset_px }),
            };
            if v["what"] == "wrong_way" { self.guide.centring_wrong_way = Some(v.clone()); }
            self.event("guide_centring", v);
        }
        if let Some(angle) = rejected {
            if matches!(self.guide.state, GuideState::Guiding(_)) {
                self.guide.state = GuideState::Off;
                self.guide.hold = None;
                self.out.status.guiding.target = None;
                self.out.status.guiding.error_px = None;
                cmd = Some(GuideCommand::STOP);
            }
            self.reject_calibration(angle);
        }
        if wrong_way {
            let cal = self.guide.calibration.map(|c| json!({ "primary_dir": [c.primary_dir.x, c.primary_dir.y], "secondary_dir": [c.secondary_dir.x, c.secondary_dir.y], "rate": c.rate }));
            self.event("guiding_stopped_wrong_way", json!({ "calibration": cal, "quality": self.guide_quality(), "mount": self.guide_mount_context(), "centring": self.guide.centring_wrong_way.clone() }));
            self.guide.state = GuideState::Off;
            self.guide.hold = None;
            self.out.status.guiding.target = None;
            self.out.status.guiding.error_px = None;
            cmd = Some(GuideCommand::STOP);
            let w = self.guide.centring_wrong_way.clone().unwrap_or_default();
            let n = |k: &str| w.get(k).and_then(|v| v.as_f64()).map(|v| format!("{v:.0}")).unwrap_or_default();
            self.notice_key("warning", "notice.centring_moved_the_wrong_way", &[("moved", n("moved_px")), ("expected", n("expected_px")), ("axis", n("axis"))]);
        }
        if diverged {
            let (growing, last_len, trend) = if let GuideState::Guiding(g) = &self.guide.state { g.divergence_state() } else { (0, None, 0) };
            let (target, offset) = if let GuideState::Guiding(g) = &self.guide.state { (Some([g.target().x, g.target().y]), g.filtered_error().map(|e| [e.x, e.y])) } else { (None, None) };
            let cal = self.guide.calibration.map(|c| json!({ "primary_dir": [c.primary_dir.x, c.primary_dir.y], "secondary_dir": [c.secondary_dir.x, c.secondary_dir.y], "rate": c.rate }));
            self.event("guiding_diverged", json!({ "growing_judgements": growing, "last_offset_px": last_len, "trend_corrections": trend, "target": target, "offset_px": offset,
                "last_position": self.out.status.tracking.as_ref().map(|t| [t.x, t.y]), "deadband_px": self.guide.params.deadband_px, "calibration": cal,
                "quality": self.guide_quality(), "mount": self.guide_mount_context(), "recent_responses": self.guide.gdiag.recent() }));
            self.guide.state = GuideState::Off;
            self.guide.hold = None;
            self.out.status.guiding.target = None;
            self.out.status.guiding.error_px = None;
            cmd = Some(GuideCommand::STOP);
            self.notice_key("warning", "notice.guiding_stopped_after_repeated_divergences", &[("count", skyctl_tracking::guiding::BACKOFF_STOP_AFTER.to_string()), ("minutes", (skyctl_tracking::guiding::BACKOFF_WINDOW.as_secs() / 60).to_string())]);
        }
        if let Some(c) = cmd {
            self.guide.pulse.command(c == GuideCommand::STOP, now);
            let capturing = self.capturing_now();
            let burst = match &self.capture.job { Job::Capture(j) => Some(j.burst_no), _ => None };
            self.hk.slog.note_pulse(c.primary, c.secondary, capturing, burst);
            if c != GuideCommand::STOP && matches!(self.guide.state, GuideState::Guiding(_)) {
                if capturing { self.out.status.guiding.pulses_capturing += 1 } else { self.out.status.guiding.pulses_between += 1 }
            }
            // a pulse the guider just started has a length: a mount that takes it in the command (the HAE69C) ends the pulse itself
            let pulse_for = if c != GuideCommand::STOP { match &self.guide.state { GuideState::Guiding(g) => g.pulse_remaining(now), GuideState::Calibrating(cal) => cal.pulse_for(), _ => None } } else { None };
            // the log of what this correction is expected to do (guidediag.rs): the calibration's own prediction, to be set against what the picture does
            if c != GuideCommand::STOP {
                if let (GuideState::Guiding(g), Some(cal), Some(d)) = (&self.guide.state, self.guide.calibration, pulse_for) {
                    let secs = d.as_secs_f64();
                    let expected = cal.primary_dir * (cal.rate[0] * c.primary * secs) + cal.secondary_dir * (cal.rate[1] * c.secondary * secs);
                    let (offset, target) = (g.filtered_error(), g.target());
                    let q = self.guide_quality();
                    let ev = self.guide.gdiag.correction(now, c.primary, c.secondary, d, expected, offset, target, q);
                    self.event("guide_correction", ev);
                }
            }
            let r = match self.mnt.mount.port() {
                Some(mut m) => match pulse_for {
                    Some(d) if d > Duration::ZERO => m.guide_for(RadPerSec(c.primary * SIDEREAL_RATE.0), RadPerSec(c.secondary * SIDEREAL_RATE.0), d).map_err(s),
                    _ => m.guide(RadPerSec(c.primary * SIDEREAL_RATE.0), RadPerSec(c.secondary * SIDEREAL_RATE.0)).map_err(s),
                },
                None => Err(crate::msg::keyed("error.mount_disconnected", &[])),
            };
            if let Err(e) = r {
                failure = Some(format!("guiding stopped: {e}"));
                self.guide.state = GuideState::Off;
                self.end_pulse(); // the pulse the mount refused is not running
            }
        }
        if let Some(f) = failure {
            log::warn!("{f}");
            self.out.status.error = Some(f);
        }
    }

    /// A guiding calibration saved for this camera, optics and mount comes back when none is in use (after a restart, or a mount that
    /// came back on USB), tried once for each such set-up. It cannot know whether the camera was turned in its holder since.
    pub(super) fn maybe_restore_calibration(&mut self) {
        if self.guide.calibration.is_some() || !matches!(self.guide.state, GuideState::Off) { return; }
        let Some(ctx) = self.cal_context() else { return };
        if self.guide.cal_restore_tried.as_ref() == Some(&ctx) { return; }
        // a mount at home or parked points at nothing: its hour angle says nothing about the side of the pier the picture was made on (a mount
        // sent home after a flip read "east" and refused the calibration of the west side); wait until it points somewhere, then judge once
        // (an alt-az mount has no side of the pier: nothing to wait for, and nothing to judge)
        let alt_az = self.alt_az();
        if !alt_az && !self.mount_side_can_be_judged() { return; }
        // the mount's side comes from its hour angle (issue #304): wait a little for its first position (the site is needed too)
        let waited = *self.guide.cal_restore_since.get_or_insert_with(Instant::now);
        let ha = self.mount_meridian().map(|v| v.0);
        let slewing = self.out.status.mount.as_ref().is_some_and(|m| m.slewing == Some(true));
        // the side the mount was SENT to by a Go to or a flip, else (at rest) its hour angle: a slewing mount's hour angle is on the way (judge_side)
        let side_now = match crate::calstore::judge_side(self.mnt.sync_ha_ref, ha, slewing) {
            _ if alt_az => None,
            crate::calstore::Judged::Wait => return,
            crate::calstore::Judged::Side(s) => s,
        };
        if !alt_az && side_now.is_none() && ha.is_none() && self.site_time.site.is_some() && waited.elapsed() < Duration::from_secs(20) { return; }
        // a mount that has not said yet which frame it is in is waited for when the saved calibration is an alt-az one
        if self.mnt.state.alt_az.is_none() && waited.elapsed() < Duration::from_secs(20)
            && crate::calstore::load(self.storage.config_file(), &ctx, chrono::Utc::now().timestamp()).is_some_and(|s| s.cal.altaz.is_some()) { return; }
        // a rotator may open a little after the mount: wait for it, to say whether it turned since the calibration
        if self.out.status.rotator.is_none() && waited.elapsed() < Duration::from_secs(20)
            && crate::calstore::load(self.storage.config_file(), &ctx, chrono::Utc::now().timestamp()).is_some_and(|s| s.stamp.rotator_deg.is_some()) { return; }
        self.guide.cal_restore_tried = Some(ctx.clone());
        self.guide.cal_restore_since = None;
        let now = chrono::Utc::now().timestamp();
        let flip_turned = crate::config::read(self.storage.config_file()).get("last_flip")
            .filter(|f| f.get("turned_over").and_then(Value::as_bool) == Some(true)).and_then(|f| f.get("finished_unix")?.as_i64());
        let dec_pier = self.mnt.mount.dec_guide_follows_pier();
        let Some(r) = crate::calstore::restore(self.storage.config_file(), &ctx, now, alt_az, side_now, flip_turned, dec_pier) else { return };
        let when = chrono::DateTime::from_timestamp(r.at, 0).map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default();
        let verdict = crate::calcheck::judge(&r.stamp, r.at, now, &super::cooler_restore::boot_id(), self.out.status.rotator.as_ref().map(|r| r.angle_deg));
        match (r.cal, r.plan) {
            (Some(_), _) if matches!(verdict, crate::calcheck::Verdict::Turned(_)) => {
                let crate::calcheck::Verdict::Turned(deg) = verdict else { return };
                self.event("calibration_not_restored", json!({ "at": r.at, "why": "the rotator turned", "degrees": deg }));
                self.notice_key("warning", "notice.calibration_rotator_turned", &[("when", when.clone()), ("degrees", format!("{deg:.0}"))]);
                self.guide.cal_refused_from = Some(when);
            }
            (Some(cal), plan) => {
                self.guide.calibration = Some(cal);
                self.guide.cal_side = side_now;
                let turned = plan == crate::calstore::Restore::TurnedOver;
                let doubt = match verdict { crate::calcheck::Verdict::Use(d) => d, _ => None };
                self.guide.cal_check = doubt.map(crate::calcheck::Check::new);
                self.event("calibration_restored", json!({ "at": r.at, "turned_over": turned, "doubt": doubt.map(|d| format!("{d:?}")) }));
                self.guide.cal_restored_from = Some(when.clone());
                match doubt {
                    Some(d) => self.notice_doubt(d, when),
                    None => {
                        let extra = if turned { " It was turned over because the mount is on the other side of the pier than when it was made (a meridian flip since)." } else { "" };
                        self.notice_key("info", "notice.the_guiding_calibration_from_is_in", &[("when", when.to_string()), ("extra", extra.to_string())]);
                    }
                }
            }
            (None, plan) => {
                let why = match plan { crate::calstore::Restore::Refuse(w) => w, _ => "it could not be used".into() };
                self.event("calibration_not_restored", json!({ "at": r.at, "why": why }));
                // a refusal at a new session is normal (ADR 0037): the journal has it and the guiding card says it; no warning
                self.guide.cal_refused_from = Some(when);
            }
        }
    }

    fn notice_doubt(&mut self, doubt: crate::calcheck::Doubt, when: String) {
        use crate::calcheck::Doubt;
        match doubt {
            Doubt::Rebooted => self.notice_key("warning", "notice.calibration_check_boot", &[("when", when)]),
            Doubt::Old { hours } => self.notice_key("warning", "notice.calibration_check_old", &[("when", when), ("hours", hours.to_string())]),
            Doubt::Away { minutes } => self.notice_key("warning", "notice.calibration_check_away", &[("when", when), ("minutes", minutes.to_string())]),
            Doubt::RotatorUnknown => self.notice_key("warning", "notice.calibration_check_rotator", &[("when", when)]),
        }
    }

    /// What is known of the set-up now, kept with the saved calibration (`calcheck`).
    pub(super) fn stamp_calibration(&mut self) {
        let boot = super::cooler_restore::boot_id();
        let stamp = crate::calstore::Stamp {
            boot: (!boot.is_empty()).then_some(boot),
            rotator_deg: self.out.status.rotator.as_ref().map(|r| r.angle_deg),
            checked: Some(chrono::Utc::now().timestamp()),
        };
        if let Err(e) = crate::calstore::stamp(self.storage.config_file(), &stamp) { log::warn!("the guiding calibration's stamp was not saved: {e}"); }
    }

    /// Compares a correction's answer with a doubted calibration (the `guide_response` body). Returns the angle when it is rejected.
    fn check_calibration(&mut self, ev: &Value) -> Option<f64> {
        let check = self.guide.cal_check.as_mut()?;
        let pair = |k: &str| Some(Vec2::new(ev.get(k)?.get(0)?.as_f64()?, ev.get(k)?.get(1)?.as_f64()?));
        // an answer cut short, or one with the tracker lost or dead reckoning inside it, says nothing about the calibration
        let trusted = ev["overlapped_by_next_correction"] == json!(false) && ev["flicker"]["lost_found_transitions"] == json!(0) && ev["flicker"]["dead_reckoning_s"].as_f64() == Some(0.0);
        let (Some(expected), Some(measured), true) = (pair("expected_px"), pair("moved_less_drift_px").or_else(|| pair("measured_px")), trusted) else { return None };
        match check.correction(expected, measured) {
            crate::calcheck::Judgement::Pending => None,
            crate::calcheck::Judgement::Verified { angle_deg } => {
                self.guide.cal_check = None;
                self.stamp_calibration();
                self.event("calibration_verified", json!({ "angle_off_deg": angle_deg }));
                self.notice_key("info", "notice.calibration_checked", &[("degrees", format!("{angle_deg:.0}"))]);
                None
            }
            crate::calcheck::Judgement::Rejected { angle_deg } => Some(angle_deg),
        }
    }

    /// The picture answered in another direction than the restored calibration says: it is not used again, and not restored next time.
    fn reject_calibration(&mut self, angle_deg: f64) {
        self.event("calibration_rejected", json!({ "angle_off_deg": angle_deg, "calibration_from": self.guide.cal_restored_from, "recent_responses": self.guide.gdiag.recent() }));
        self.guide.cal_check = None;
        self.guide.calibration = None;
        self.guide.cal_side = None;
        self.guide.cal_restored_from = None;
        if let Err(e) = crate::calstore::forget(self.storage.config_file()) { log::warn!("the rejected guiding calibration was not removed: {e}"); }
        self.notice_key("warning", "notice.calibration_rejected", &[("degrees", format!("{angle_deg:.0}"))]);
    }

    /// The camera away for long (unplugged, powered off) while a calibration stayed in use: the rig may have been rebuilt meanwhile.
    pub(super) fn step_camera_away(&mut self) {
        let now = self.now();
        if self.out.status.camera.is_none() {
            if self.guide.calibration.is_some() { self.guide.camera_gone_since.get_or_insert(now); }
            return;
        }
        let Some(since) = self.guide.camera_gone_since.take() else { return };
        let away = now.saturating_duration_since(since);
        if away < crate::calcheck::AWAY_AFTER || self.guide.calibration.is_none() { return; }
        let doubt = crate::calcheck::Doubt::Away { minutes: away.as_secs() / 60 };
        self.guide.cal_check = Some(crate::calcheck::Check::new(doubt));
        self.event("calibration_doubted", json!({ "doubt": format!("{doubt:?}") }));
        let when = self.guide.cal_restored_from.clone().unwrap_or_else(|| chrono::Local::now().format("%Y-%m-%d").to_string());
        self.notice_doubt(doubt, when);
        self.publish();
    }

    /// The camera, optics and mount a guiding calibration belongs to (None until there is a camera and a mount).
    pub(super) fn cal_context(&self) -> Option<crate::calstore::Context> {
        let cam = self.out.status.camera.as_ref()?;
        // a simulated camera is the same one every time and means nothing on the sky: nothing is saved for it or restored to it
        if cam.driver == "simulator" && !(cfg!(test) && crate::config::read(self.storage.config_file()).contains_key("test_keep_sim_calibration")) { return None; }
        let mount_info = self.mnt.mount.info()?;
        let o = &self.out.status.optics;
        Some(crate::calstore::Context::new(&cam.name, o.effective_focal_mm, o.pixel_size_um, o.binning, &mount_info))
    }

    /// Why an object off the optical axis cannot be used for the offset, or what to correct it by: (east, north) in degrees on the sky, the object
    /// minus the axis. Only the owner's button gets here, and only with a calibration for this side of the pier (see `pointing::object_off_axis`).
    pub(super) fn off_centre_correction(&self, d_frame: Vec2, off_px: f64, side: crate::calstore::Side, centre_it: &str) -> Result<(f64, f64), String> {
        let cal = self.guide.calibration.ok_or_else(|| format!("the object is {off_px:.0} px from the middle of the sensor and there is no guiding calibration to say which way the picture is turned: calibrate guiding, or {centre_it}"))?;
        if self.guide.cal_side != Some(side) {
            return Err(crate::msg::keyed("error.the_object_is_px_from_the_2", &[("off_px", format!("{:.0}", off_px)), ("word", crate::msg::term(side.word())), ("centre_it", centre_it.to_string())]));
        }
        let signs = self.mnt.mount.guide_sky_signs()
            .ok_or_else(|| format!("the object is {off_px:.0} px from the middle of the sensor and this mount's guide directions on the sky are not known: {centre_it}"))?;
        let scale = self.out.status.optics.measured_scale_arcsec_px.or(self.out.status.optics.scale_arcsec_per_px).filter(|s| *s > 0.0)
            .ok_or_else(|| format!("the object is {off_px:.0} px from the middle of the sensor and the picture's scale is not known (set the focal length and the pixel size, or plate solve): {centre_it}"))?;
        let dec_pier = self.mnt.mount.dec_guide_follows_pier();
        let (e, n) = crate::pointing::off_centre_correction(d_frame, &cal, scale, signs, dec_pier, side).ok_or("the guiding calibration could not be used")?;
        let deg = (e * e + n * n).sqrt();
        if deg > crate::pointing::OFF_CENTRE_MAX_DEG {
            return Err(format!("the object is {off_px:.0} px ({deg:.2} degrees) from the middle of the sensor: more than {} degrees is too far to correct for, {centre_it}", crate::pointing::OFF_CENTRE_MAX_DEG));
        }
        Ok((e, n))
    }

    pub(super) fn require_ready_to_guide(&self, need_cal: bool) -> Result<(), String> {
        self.require_not_parked()?;
        if self.sun.tracker.is_none() {
            return Err(crate::msg::keyed("error.start_tracking_first", &[]));
        }
        if self.sun.lost {
            return Err(crate::msg::keyed("error.target_is_lost", &[]));
        }
        if !self.mnt.mount.connected() {
            return Err(crate::msg::keyed("error.no_mount_connected", &[]));
        }
        if !self.mnt.tracking {
            return Err(crate::msg::keyed("error.enable_the_mount_s_sky_tracking", &[]));
        }
        self.require_guide_pulses()?;
        if need_cal && self.guide.calibration.is_none() {
            return Err(crate::msg::keyed("error.calibrate_first", &[]));
        }
        // alt-az: a calibration from the other frame says nothing about these axes, and none is made in the keyhole
        if need_cal && self.guide.calibration.is_some_and(|c| c.altaz.is_some() != self.alt_az()) {
            return Err(crate::msg::keyed("error.guide.calibration_other_frame", &[]));
        }
        if !need_cal && self.altaz_altitude().is_some_and(|a| a > skyctl_tracking::ALTAZ_ZENITH_DEG) {
            return Err(crate::msg::keyed("error.guide.zenith", &[("limit", format!("{:.0}", skyctl_tracking::ALTAZ_ZENITH_DEG))]));
        }
        if !matches!(self.guide.state, GuideState::Off) || self.star.active() {
            return Err(crate::msg::keyed("error.already_calibrating_guiding", &[]));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The trait is only a pipe: the same positions at the same times give the same pulses (and the same errors, targets and divergence) through
    /// `SolarGuider` as through `skyctl_tracking::Guider` itself.
    #[test]
    fn the_solar_guider_behind_the_trait_gives_the_pulses_of_the_guider_itself() {
        let cal = Calibration::from_motion(Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0), 4.0, 2.0).expect("a calibration");
        let target = Vec2::new(500.0, 400.0);
        let (mut bare, mut boxed) = (Guider::new(target, cal, GuideParams::default()), SolarGuider::boxed(target, cal, GuideParams::default()));
        assert_eq!(boxed.target(), bare.target);
        let t0 = Instant::now();
        let mut pulses = 0;
        for i in 0..400u32 {
            let now = t0 + Duration::from_millis(250 * i as u64);
            let pos = target + Vec2::new(6.0 * ((i as f64) * 0.05).sin() + 0.02 * i as f64, 4.0 * ((i as f64) * 0.03).cos() - 3.0);
            let (a, b) = if i % 5 == 4 { (bare.tick(now), boxed.tick(now)) } else { (bare.step(now, pos), boxed.step(now, pos)) };
            assert_eq!(a, b, "turn {i}");
            assert_eq!(bare.filtered_error(), boxed.filtered_error(), "turn {i}");
            assert_eq!((bare.diverged(), bare.pulse_remaining(now)), (boxed.diverged(), boxed.pulse_remaining(now)), "turn {i}");
            if a.is_some_and(|c| c != GuideCommand::STOP) { pulses += 1 }
        }
        assert!(pulses > 5, "the loop made corrections ({pulses})");
        assert_eq!(bare.applied(), boxed.applied());
    }
}
