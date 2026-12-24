use super::*;

/// What the kernel's memory manager was doing, for a `frame_gap` event: pages waiting to be written (`dirty_mb`) and being written
/// (`writeback_mb`), how long tasks have waited for memory in the last 10 s (`psi_some_avg10`: some task stalled, `psi_full_avg10`:
/// all of them), and the count of times a task had to free memory itself instead of getting it (`allocstall`, rising during a gap
/// means direct reclaim, which is a stall inside whatever thread needed the memory). Issue #86.
/// Is the picture far darker than it has been for the last minute (a shadow over the telescope, thick cloud), with the exposure unchanged?
/// Then the limb fit would only find edges in noise, so nothing is measured and the Sun is reported lost at once.
/// The mean light a picture of the usual scene gives at sensitivity `sens`, from the reference held per unit of sensitivity: proportional to it, but
/// no more than half of full scale (a picture saturates, and a Sun that fills the frame at a long exposure is not "dark" for being under 40 times the light).
pub(super) fn light_expected(per_sens: f64, sens: f64) -> f64 {
    (per_sens * sens).min(0.5)
}

/// The exposure raised to see the corona in totality (issue #134): the picture is then bright (the corona, 40 times the exposure) though the Sun is
/// still covered, and the light-level test cannot tell (it is capped, a saturating Sun is not dark). The picture stays dark while the sensitivity is
/// more than twice what it was when it turned dark; it is judged again when the exposure is brought back (then after the settling seconds). The
/// 2026-12-07 CI failures: the tracker fitted the corona (radius 316 for 298), and fitted noise the moment the exposure went down.
pub(super) fn hold_dark(was_dark: bool, sens: f64, sens_when_dark: f64) -> bool {
    was_dark && sens_when_dark > 0.0 && sens > 2.0 * sens_when_dark
}

/// The share (0 to 1) of a `w` x `h` frame that a disc of radius `r` at (`x`, `y`) covers, on a coarse grid; 1 when nothing is known (no model of the
/// target yet), so the light test stays what it was.
pub(super) fn disc_coverage(disc: Option<(f64, f64, f64)>, w: f64, h: f64) -> f64 {
    let Some((x, y, r)) = disc.filter(|d| d.2 > 0.0 && w > 0.0 && h > 0.0) else { return 1.0 };
    const NX: usize = 32;
    const NY: usize = 24;
    let mut n = 0usize;
    for j in 0..NY {
        let py = (j as f64 + 0.5) * h / NY as f64;
        for i in 0..NX {
            let px = (i as f64 + 0.5) * w / NX as f64;
            if (px - x).powi(2) + (py - y).powi(2) <= r * r { n += 1; }
        }
    }
    n as f64 / (NX * NY) as f64
}

pub(super) fn picture_is_dark(settled: bool, reference: f64, mean: f64, was_dark: bool) -> bool {
    picture_is_dark_at(settled, reference, mean, was_dark, Profile::SunHa.dark_shares())
}

pub(super) fn picture_is_dark_at(settled: bool, reference: f64, mean: f64, was_dark: bool, shares: (f64, f64)) -> bool {
    // Under a quarter of the usual light the tracker is handed over to dead reckoning on the drift learned before; it takes a bit more (30 percent) to
    // come back. Cloud, a shadow, a tree and an eclipse all take light away, and below this the target is either gone or too thin to fit: in the end-to-end
    // simulation a tracker kept on a bright crescent was 36 px off at 8 percent lit and 66 px at 15 percent, and the guider followed it. (Letting a bright
    // crescent be tracked down to a tenth of the light, as the first review of the tracking page proposed, was tried and made it worse.) The crescent
    // that returns after totality is as thin as the one that left, hence the hysteresis.
    // Just after an exposure change the level says nothing about the light, so the last judgement stands: a picture that was dark (the Sun covered)
    // is still dark when the exposure is lowered again at the end of a corona exposure (before, it was called lit for five seconds, the tracker fitted
    // the faint corona and the Sun model took the fit: 17 to 35 px off the Sun, seen only on a loaded CI runner).
    if !settled { return was_dark; }
    let thr = if was_dark { shares.1 } else { shares.0 };
    reference > 0.01 && mean < thr * reference
}

/// The smallest believable step of the one model of where the target is, in pixels: nothing for the Sun and the Moon (their gates
/// scale with a radius of hundreds of pixels), a floor for a planet a few tens of pixels across that the seeing moves by several.
/// How far the Moon's radius may be from the optics' (a fraction), as for the Sun eclipse's disc (#736).
pub(super) const MOON_RADIUS_TOLERANCE: f64 = 0.05;
/// A limb fit worse than this (pixels RMS) is not used to learn the disc radius.
pub(super) const MAX_LEARN_RMS_PX: f64 = 2.0;

pub(super) fn detect_target(profile: Profile, frame: &Frame, hint: Option<f64>, optics: Option<f64>, prev: Option<&SunLocation>) -> Option<SunLocation> {
    match profile {
        Profile::DeepSky | Profile::Other => None,
        Profile::Planet => locate_planet(frame, prev.map(|p| (p.pos, p.radius))),
        Profile::Moon => skyctl_tracking::tracker::locate_moon(frame, hint),
        _ => skyctl_tracking::tracker::locate_sun_with_optics(frame, hint, optics),
    }
}

impl Engine {
    /// How sensitive the camera is as set now: the exposure times the gain's amplitude (gain is in tenths of a decibel). The mean light of a picture of the
    /// same scene is about proportional to it, until the picture saturates.
    pub(super) fn sensitivity(&self) -> f64 {
        let v = |id: &str| self.out.status.camera.as_ref().and_then(|c| c.controls.iter().find(|d| d.id == id)).map(|d| d.value);
        (v(CTRL_EXPOSURE_US).unwrap_or(1000.0).max(1.0) * 10f64.powf(v("gain").unwrap_or(0.0) / 200.0)).max(1e-6)
    }

    pub(super) fn feed_sun_model(&mut self, meas: Option<SunLocation>, now: Instant, dims: (u32, u32)) -> Option<crate::sunmodel::Estimate> {
        // the image moves on purpose while slewing, calibrating or pulsing: follow the measurements then
        let free = self.mnt.state.slewing == Some(true) || self.goto.state.is_some() || self.flip.state.is_some() || now < self.pad.manual_slew_until
            || matches!(self.guide.state, GuideState::Calibrating(_)) || self.guide.pulse.running() || self.guide.pulse.settling(now);
        // learn what good light looks like, and do not measure in the dark
        let level = self.out.status.camera.as_ref().map_or(0.0, |c| c.mean);
        let sens = self.sensitivity();
        if !self.sun.held && meas.is_some() && level > 0.05 {
            let per = level / sens;
            self.sun.good_level = Some(self.sun.good_level.map_or(per, |g| 0.995 * g + 0.005 * per));
        }
        let dark = self.profile != Profile::Planet && crate::sunmodel::too_dark(self.sun.good_level.map(|g| light_expected(g, sens)), level);
        let meas = if dark { None } else { meas };
        // dim light (not dark): a circle may confirm the model but never re-lock it (not for a planet, whose light does not follow the Sun's rules)
        self.sun.model.set_dim(self.profile != Profile::Planet && crate::sunmodel::too_dim_to_relock(self.sun.good_level.map(|g| light_expected(g, sens)), level));
        // an eclipse possible or seen: the model's radius guard is off (outside it the Sun's radius is a constant)
        self.sun.model.set_eclipse(self.eclipse.mode != "off" && (self.eclipse.mode == "force" || self.out.status.eclipse.is_some()));
        let est = self.sun.model.update(meas, now, dims, free, None);
        let was_held = self.sun.held;
        self.sun.held = est.is_some_and(|e| e.predicted && e.since_measured_s > 1.0);
        if self.sun.held != was_held && self.sun.last_event.elapsed() > Duration::from_secs(5) {
            self.sun.last_event = self.now();
            self.event(if self.sun.held { "sun_predicted" } else { "sun_measured_again" }, json!({ "estimate": est.map(|e| json!({ "x": e.sun.pos.x, "y": e.sun.pos.y, "r": e.sun.radius, "since_measured_s": e.since_measured_s })), "measurement": meas.map(|f| json!({ "x": f.pos.x, "y": f.pos.y, "r": f.radius })) }));
        }
        // The Moon's edge is often out of the frame (a long lens: the disc is bigger than the picture), and the scope is slewed over it:
        // a prediction from a measurement of long ago would draw a circle that is nowhere near the Moon. Show only what was measured lately.
        // (not while the picture is too dark to measure: the Moon in the Earth's shadow is dim, not gone, and the model goes on predicting)
        let stale = self.profile == Profile::Moon && !dark && !self.sun.dark_now && est.is_some_and(|e| e.predicted && e.since_measured_s > 10.0);
        let sun = if stale { None } else { est.map(|e| e.sun) };
        self.out.corona.lock().unwrap().sun = sun.as_ref().map(|s| (s.pos.x, s.pos.y, s.radius));
        self.out.status.sun = sun;
        self.refresh_occluder_status(now);
        self.refresh_eclipse_status(now);
        est
    }

    pub(super) fn step_tracking(&mut self, frame: &Frame, now: Instant, detector: Option<SunLocation>, hint: Option<f64>, dark: bool) {
        let optics_r = self.sun.expected_radius;
        // checked on every frame, whatever the tracker says: it used to be looked at once, when the loss began, and never again
        if matches!(self.guide.state, GuideState::Calibrating(_)) && calibration_blind(self.guide.cal_fed, now) {
            self.end_calibration_lost(now);
        }
        let profile = self.profile;
        let prev = if self.sun.held || self.cam.analysis_n % 10 == 0 { None } else { self.out.status.sun }; // now and then look in the whole frame
        let Some(t) = self.sun.tracker.as_mut() else { return };
        // frames still in flight after an exposure change (or a lane switch) are over- or under-exposed: not a real loss
        let settling = self.sun.last_exposure_change.elapsed() < Duration::from_secs(3);
        if settling { t.light_changed(); }
        // a detection of the wrong size (a speck in a dark frame, for a planet) is no detection
        let detector = detector.filter(|d| t.compatible(d));
        let mut res = if dark { Err(TrackError::Dark) } else { t.update(frame) };
        // "held": the fit jumped by more than half a radius and was ignored. A flash of it is a shadow; seconds of it is a tracker that has lost
        // the target (the picture turned over, the scope moved, it locked on to something else) and reported nothing wrong for ever
        match &res {
            Ok(p) if p.held => {
                let since = *self.sun.held_since.get_or_insert(now);
                if now.duration_since(since) > Duration::from_secs(3) { res = Err(TrackError::NoLimb); }
            }
            _ => self.sun.held_since = None,
        }
        let mode = t.mode();
        let anchor = mode == "anchor";
        let dims = (frame.width, frame.height);
        // a pulse ends only when the guider is told the time: a frame the tracker cannot read must still tell it, or the mount runs on for as long as
        // the tracker fails (2 s before it says lost, 3 s after an exposure change: 20 px in the simulated eclipse)
        if res.is_err() && matches!(self.guide.state, GuideState::Guiding(_)) { self.step_guide(now, GuideInput::Tick); }
        match res {
            Err(_) if settling && !self.sun.lost => {
                if !anchor && !dark { let d = detector.or_else(|| detect_target(profile, frame, hint, optics_r, prev.as_ref()).filter(|d| self.sun.tracker.as_ref().is_none_or(|t| t.compatible(d)))); self.feed_sun_model(d, now, dims); }
                else if !anchor { self.feed_sun_model(None, now, dims); }
            }
            Ok(p) => {
                self.sun.fail_since = None;
                self.sun.fail_saved = false;
                // the tracker's circle IS the model's circle: one estimate, shown once
                let est = if anchor { None } else {
                    let meas = if p.held { None } else { Some(SunLocation { pos: p.pos, radius: p.radius.unwrap_or(1000.0), partial: true, radius_from_optics: None, fit_rms: None }) };
                    self.feed_sun_model(meas, now, dims)
                };
                let (sx, sy, sr) = est.map(|e| (e.sun.pos.x, e.sun.pos.y, Some(e.sun.radius))).unwrap_or((p.pos.x, p.pos.y, p.radius));
                self.out.status.tracking = Some(TrackingStatus { mode, x: sx, y: sy, radius: sr, lost: false });
                let was_lost = self.sun.lost;
                self.sun.lost = false;
                self.guide.gdiag.tracking(now, true);
                if was_lost { self.event("tracking_found", json!({ "x": sx, "y": sy, "radius": sr, "resuming_guiding": self.guide.hold.is_some(), "dead_reckoned_s": self.guide.dead.as_ref().map(|d| d.age(now).as_secs_f64()) })); }
                if was_lost && matches!(self.guide.state, GuideState::Off) && self.mnt.tracking {
                    if let Some((target, cal)) = self.guide.hold.take() {
                        log::info!("tracking found again: guiding resumed");
                        self.event("guiding_resumed", json!({ "target": [target.x, target.y] }));
                        self.out.status.guiding.target = Some((target.x, target.y));
                        // the hold of a flip (its centring, or the wait after it) brings the target back with the large-error centring mode; routine guiding never does
                        let flip_hold = self.flip.afterwards.is_some() || self.flip.state.as_ref().is_some_and(|f| matches!(f.phase, "centring" | "re-centring"));
                        self.guide.centring_wrong_way = None;
                        self.guide.state = GuideState::Guiding(if flip_hold { SolarGuider::boxed_centring(target, cal, self.effective_guide_params(), super::flip::FLIP_FAST_CENTRE_ABOVE_PX) } else { SolarGuider::boxed(target, cal, self.effective_guide_params()) });
                        self.guide.drift_model.clear();
                        self.guide.dead = None;
                        self.out.status.error = None;
                    }
                }
                // What the guider sees must be a trustworthy position. When it is not, and the drift is known, the guider is
                // fed a dead-reckoned one so the framing holds.
                let trusted = if anchor { Some(p.pos) } else { est.filter(|e| !e.predicted).map(|e| e.sun.pos) };
                match trusted {
                    Some(gp) => {
                        if self.guide.dead.take().is_some() {
                            if let GuideState::Guiding(g) = &mut self.guide.state { g.reset_samples(); }
                            self.guide.gdiag.dead_reckoning(now, false);
                            self.event("dead_reckoning_end", json!({}));
                            self.out.status.error = None;
                        }
                        let applied = if let GuideState::Guiding(g) = &self.guide.state { g.applied() } else { Vec2::default() };
                        if matches!(self.guide.state, GuideState::Guiding(_)) { self.guide.drift_model.observe(now, gp, applied); }
                        self.guide.last_good = Some((now, gp, applied));
                        self.step_guide(now, GuideInput::Pos(gp));
                    }
                    None => self.dead_reckon(now),
                }
            }
            Err(e) => {
                if !anchor && !dark {
                    let d = detector.or_else(|| detect_target(profile, frame, hint, optics_r, prev.as_ref()).filter(|d| self.sun.tracker.as_ref().is_none_or(|t| t.compatible(d))));
                    if let Some(est) = self.feed_sun_model(d, now, dims) {
                        if let Some(ts) = self.out.status.tracking.as_mut() { ts.x = est.sun.pos.x; ts.y = est.sun.pos.y; ts.radius = Some(est.sun.radius); }
                        // the model believes a fresh detection: the tracker, which has failed or been held, starts again from it (it used to try again
                        // from its stale place for ever, and a Sun that had moved by more than half a radius was never found)
                        if !est.predicted {
                            if let Some(t) = self.sun.tracker.as_mut() { t.reseed(est.sun.pos, est.sun.radius); }
                        }
                    }
                } else if !anchor {
                    self.feed_sun_model(None, now, dims); // the model goes on predicting while the picture is too dark to measure
                }
                let since = *self.sun.fail_since.get_or_insert(now);
                // The target's edge as a thin arc at the picture's rim (its centre outside the frame, the flip's framing of a Sun larger than the picture):
                // that is what is wrong, not a shadow or a cloud.
                let arc_only = (!matches!(e, TrackError::Dark)).then(|| {
                    let sn = self.out.status.sun?;
                    let (w, h) = (frame.width as f64, frame.height as f64);
                    let outside = (-sn.pos.x).max(sn.pos.x - w).max(-sn.pos.y).max(sn.pos.y - h);
                    (outside > 0.0 && disc_coverage(Some((sn.pos.x, sn.pos.y, sn.radius)), w, h) < 0.15).then_some(outside)
                }).flatten();
                let why = match arc_only {
                    Some(px) => crate::msg::render("tracking.lost_arc_only", &[("noun", self.noun_term()), ("px", format!("{px:.0}"))]),
                    None => e.describe(self.noun()),
                };
                if !self.sun.fail_saved {
                    self.sun.fail_saved = true;
                    self.save_lost_frame(frame, &why); // keep the first bad frame even if it turns out to be a blink
                }
                if !self.sun.lost && now.duration_since(since) < Duration::from_secs(2) {
                    return;
                }
                let first = !self.sun.lost;
                self.sun.lost = true;
                if let Some(ts) = self.out.status.tracking.as_mut() {
                    ts.lost = true;
                }
                if first {
                    let held = match (&self.guide.state, self.guide.calibration) { (GuideState::Guiding(g), Some(c)) => Some((g.target(), c)), _ => None };
                    let drift = self.guide.drift_model.drift();
                    log::warn!("tracking lost: {why}");
                    self.guide.gdiag.tracking(now, false);
                    self.event("tracking_lost", json!({ "why": why, "was_guiding": held.is_some(), "drift_px_s": drift.map(|d| [d.x, d.y]), "seconds_since_exposure_change": self.sun.last_exposure_change.elapsed().as_secs_f64() }));
                    match (&self.guide.state, drift, self.guide.last_good) {
                        (GuideState::Guiding(_), Some(d), Some((t0, p0, a0))) => {
                            // keep guiding on the learned drift: the framing is what matters
                            self.guide.dead = Some(DeadReckoning::new(t0, p0, a0, d));
                            self.guide.gdiag.dead_reckoning(now, true);
                            self.event("dead_reckoning_start", json!({ "drift_px_s": [d.x, d.y] }));
                            self.out.status.error = Some(crate::msg::keyed("error.tracking_lost_guiding_goes_on_from", &[("why", why.to_string())]));
                        }
                        // a calibration rides out blinks of the tracker (it works from medians); only a long loss ends it
                        (GuideState::Calibrating(_), _, _) if now.duration_since(since) < Duration::from_secs(30) => {}
                        _ => {
                            self.out.status.error = Some(crate::msg::keyed("error.tracking_lost", &[("why", why.to_string())]));
                            self.stop_guiding_quietly();
                            self.guide.hold = held; // pulses stop while blind; the mount keeps tracking on its own
                        }
                    }
                }
                self.dead_reckon(now);
            }
        }
    }

    /// Guides on a dead-reckoned position while the Sun cannot be seen, and gives up (pausing guiding) if that goes on too long
    /// or the corrections add up to too much to trust.
    pub(super) fn dead_reckon(&mut self, now: Instant) {
        let Some(dr) = self.guide.dead.as_ref() else { return };
        let GuideState::Guiding(g) = &self.guide.state else { self.guide.dead = None; return };
        let (applied, target) = (g.applied(), g.target());
        // How long a guess may go on: the guider hands over below a quarter of the light, which in a total solar eclipse is about 12 minutes before
        // totality, then up to 7.5 minutes of totality and about 12 of egress: 45 minutes with a margin (it was 15). A total solar eclipse hides the
        // Sun for up to 7.5 minutes, and the guider must carry it through. The learned
        // drift is steady for that long (it is the mount's), and how far the pulses may have moved the picture is a fraction of the Sun's size
        // (the drift may be a pixel a second or more at a fine scale), not a fixed number of pixels.
        let moved_limit = self.out.status.sun.map_or(300.0, |s| (2.0 * s.radius).max(300.0));
        // the picture shows something of the wrong size for a minute (shade, a tree: 2026-12-15, #568): hold, and go on by itself when the Sun measures right again
        if crate::sunmodel::radius_hold(self.sun.model.radius_refused_s()) {
            let held = self.guide.calibration.map(|c| (target, c));
            self.event("guiding_held_wrong_radius", json!({ "refused_s": self.sun.model.radius_refused_s() }));
            self.stop_guiding_quietly();
            self.guide.hold = held;
            self.out.status.error = Some(crate::msg::keyed("error.the_sun_measures_the_wrong_size_guiding", &[("noun", self.noun_term())]));
            return;
        }
        if dr.age(now) > Duration::from_secs(45 * 60) || dr.moved_px(applied) > moved_limit || !self.mnt.tracking {
            let held = self.guide.calibration.map(|c| (target, c));
            self.event("dead_reckoning_gave_up", json!({ "age_s": dr.age(now).as_secs_f64(), "moved_px": dr.moved_px(applied) }));
            self.stop_guiding_quietly();
            self.guide.hold = held;
            self.out.status.error = Some(crate::msg::keyed("error.tracking_lost_for_too_long_guiding", &[("noun", self.noun_term())]));
            return;
        }
        let virt = dr.position(now, applied);
        // the outline follows the best guess too, not the place where the Sun was last seen
        self.sun.model.set_position(virt, now);
        if let Some(cur) = self.sun.model.current() {
            self.out.corona.lock().unwrap().sun = Some((cur.pos.x, cur.pos.y, cur.radius));
            self.out.status.sun = Some(cur);
            self.refresh_occluder_status(now);
        self.refresh_eclipse_status(now);
        }
        self.step_guide(now, GuideInput::Pos(virt));
    }

    /// Whether a limb fit may teach the disc radius: not from a dark picture (a frame with no Sun in it still gives "limb" fits of amplified noise, radius
    /// 340 to 420 px, centre anywhere) and only from a fit that follows its arc closely (a real limb arc: about 1 px RMS, noise: about 3.4 px).
    pub(super) fn may_learn_radius(dark: bool, s: Option<&SunLocation>) -> bool {
        !dark && s.is_none_or(|s| s.fit_rms.is_none_or(|r| r < MAX_LEARN_RMS_PX))
    }

    /// Tracks the radius measured from partial-disc limb fits that disagree with the optics.
    pub(super) fn learn_radius(&mut self, sun: Option<&SunLocation>) {
        // a free fit through the edge points of an eclipsed disc (the Sun's limb and the bite's) has the wrong radius: nothing is learned while the Moon
        // is across the Sun
        if self.out.status.occluder.is_some() { self.sun.radius_samples.clear(); return; }
        match sun {
            // the Moon's free fit of a short arc can drift far from the optics (6607 px against 4950, 2026-12-17): not learned
            Some(s) if s.partial && s.radius_from_optics == Some(false) && self.profile == Profile::Moon && !self.moon_radius_plausible(s.radius) => {}
            Some(s) if s.partial && s.radius_from_optics == Some(false) => {
                self.sun.radius_agree = 0;
                self.sun.radius_samples.push_back(s.radius);
                if self.sun.radius_samples.len() > 30 {
                    self.sun.radius_samples.pop_front();
                }
                if self.sun.radius_samples.len() >= 10 {
                    let mut v: Vec<f64> = self.sun.radius_samples.iter().copied().collect();
                    v.sort_by(|a, b| a.total_cmp(b));
                    self.sun.measured_radius = Some(v[v.len() / 2]);
                }
            }
            Some(s) if s.partial && s.radius_from_optics == Some(true) => {
                // the optics are consistent with the data: nothing to correct, once that has held for a while (one fit that
                // happens to agree must not make a suggestion vanish a few seconds after it appeared)
                self.sun.radius_agree += 1;
                if self.sun.radius_agree >= 20 {
                    self.sun.radius_samples.clear();
                    self.sun.measured_radius = None;
                }
            }
            _ => {}
        }
    }

    /// The radius to expect: measured from the data if the optics' value turned out wrong, else the whole disc the tracker was started on (an eclipse
    /// fit has only an arc, and cannot tell the radius itself), else the optics'.
    pub(super) fn radius_hint(&self) -> Option<f64> {
        let measured = if self.profile == Profile::Moon { self.moon_measured_radius() } else { self.sun.measured_radius };
        measured.or(self.sun.disc_radius.filter(|_| self.sun.tracker.is_some())).or(self.sun.expected_radius)
    }

    /// A radius the Moon may have: within `MOON_RADIUS_TOLERANCE` of the optics' (any, when the optics give none).
    pub(super) fn moon_radius_plausible(&self, r: f64) -> bool {
        self.sun.expected_radius.map_or(true, |e| (r / e - 1.0).abs() <= MOON_RADIUS_TOLERANCE)
    }

    /// The radius measured from the data, for the Moon only when it is near the optics' radius.
    pub(super) fn moon_measured_radius(&self) -> Option<f64> {
        self.sun.measured_radius.filter(|r| self.moon_radius_plausible(*r))
    }
}
