use super::*;

/// A rehearsed eclipse: the Moon moves at one pace from first to last contact (as the real one does), so a long totality has long partial phases around it
/// and `speed` shortens the whole of it.
pub(super) struct Rehearsal {
    pub(super) started: Instant,
    pub(super) mode: &'static str,
    pub(super) speed: f64,
    pub(super) totality_s: Option<f64>,
    pub(super) depth_pct: Option<f64>,
    /// First to last contact, in seconds of the eclipse (not of the wall clock).
    pub(super) scenario_s: f64,
    pub(super) last_progress: f64,
    pub(super) last_status: Instant,
}

/// Wall seconds before first contact and after the Moon has gone: the tracker settles, and the end of the eclipse is seen.
pub(super) const REH_LEAD_S: f64 = 20.0;

pub(super) const REH_TAIL_S: f64 = 40.0;

/// A partial eclipse rehearsed lasts this long from first to last contact (an hour or two for a real one).
pub(super) const REH_PARTIAL_S: f64 = 1800.0;

/// The Moon's radius over the Sun's in an annular rehearsal (the real ones range from about 0.93 to 0.99).
pub(super) const REH_ANNULAR_RATIO: f64 = 0.95;

impl Engine {
    /// In an eclipse, fits the Moon's edge across the Sun's disc (the bite) from this frame and feeds the model of where the Moon is against the Sun.
    /// Only for the Sun's profiles, with the whole disc in the frame (a disc cut by the frame has no bite), and only when the Moon's size is
    /// known: its apparent radius over the Sun's from the ephemeris (the simulator says its own).
    pub(super) fn update_occluder(&mut self, frame: &Frame, loc: Option<&SunLocation>, now: Instant) {
        if self.eclipse.mode == "off" { return; }
        if !matches!(self.out.status.profile, "sun_ha" | "sun_white") && !(self.eclipse.mode == "force" && self.out.status.profile != "planet") { return; }
        // The Sun's place and size for this: the model's (or the optics'), never the detector's own area radius, which for a thin crescent is
        // the radius of the crescent and puts the Moon at the wrong size. Without either there is nothing to compare the frame with.
        let sun = match (self.sun_model.current(), self.radius_hint()) {
            (Some(m), Some(r)) => Some((m.pos, r)),
            (None, Some(r)) => loc.map(|l| (l.pos, r)),
            _ => None,
        };
        let Some((pos, radius)) = sun else { return };
        let inside = pos.x - radius > 0.0 && pos.y - radius > 0.0 && pos.x + radius < frame.width as f64 && pos.y + radius < frame.height as f64;
        let meas = if !inside {
            None
        } else {
            let ratio = if self.out.status.camera.as_ref().is_some_and(|c| c.driver == "simulator") {
                self.sim_moon_ratio()
            } else {
                let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
                let day = chrono::Utc::now().format("%j").to_string().parse::<u32>().unwrap_or(1);
                // the Moon as the observer sees it (up to 1.7 percent larger than from the Earth's centre when it is high), when the site is known
                let moon = match self.site_time.site {
                    Some(st) => skyctl_tracking::bodies::moon_radius_arcsec_topocentric(unix, st.latitude, st.longitude),
                    None => skyctl_tracking::bodies::angular_radius_arcsec(skyctl_tracking::bodies::Body::Moon, unix),
                };
                moon / skyctl_tracking::solar::angular_radius_arcsec(day)
            };
            skyctl_tracking::tracker::fit_occluder(frame, pos, radius, Some(radius * ratio)).map(|(c, r, _)| (c - pos, r))
        };
        // The whole disc lit and nothing across it counts towards the end of the eclipse. The detector's area radius of a whole disc is a little under
        // the optics' (limb darkening, the threshold): a tenth under still counts; a crescent's (under 70 percent) does not
        // (each detection counts once, and only a recent one: the detector does not run on the frame of every Moon fit)
        if let Some(d) = self.eclipse.last_detect.as_mut() {
            if !d.3 && d.0.elapsed() < Duration::from_secs(3) && meas.is_none() && !d.1 && d.2 >= 0.9 * radius { self.eclipse.occluder.whole_sun_seen(); d.3 = true; }
        }
        self.eclipse.occluder.update(now, meas);
        // The model's own prediction says the Moon has left: further from the Sun than the two discs could touch (with a margin for its error).
        // Independent of the detector seeing the whole Sun three times, which a slow machine or a noisy frame can delay.
        if let Some((p, r)) = self.eclipse.occluder.predict(now) {
            if p.len() > 1.5 * (radius + r) { self.eclipse.occluder.reset(); }
        }
    }

    /// The Moon's disc in picture coordinates: the Sun model's place plus the Moon's place against the Sun.
    pub(super) fn refresh_occluder_status(&mut self, now: Instant) {
        self.out.status.occluder = match (self.out.status.sun, self.eclipse.occluder.current(now)) {
            (Some(s), Some(o)) if self.eclipse.mode != "off" && (matches!(self.out.status.profile, "sun_ha" | "sun_white") || (self.eclipse.mode == "force" && self.out.status.profile != "planet")) => Some(crate::status::OccluderStatus { x: s.pos.x + o.offset.x, y: s.pos.y + o.offset.y, r: o.radius, predicted: o.predicted }),
            _ => None,
        };
    }

    /// What we believe about an eclipse, shown on the picture and written to the log when it changes: the ephemeris says whether one can be going
    /// on (when the site is known), the picture says whether the Moon is across the Sun. The ephemeris never switches the Moon model off (a wrong
    /// clock or site must not hide a real eclipse); it adds a warning when the two disagree.
    pub(super) fn refresh_eclipse_status(&mut self, now: Instant) {
        if self.eclipse.mode == "off" {
            self.out.status.eclipse = None;
            self.eclipse_trace_tick(now, "none");
            return;
        }
        let sun_profile = matches!(self.out.status.profile, "sun_ha" | "sun_white");
        let fc = if sun_profile {
            let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            self.site_time.site.map(|s| skyctl_tracking::eclipse::forecast(unix, s.latitude, s.longitude))
        } else { None };
        let seen = self.out.status.occluder.zip(self.out.status.sun);
        let since = self.eclipse.occluder.since_measured(now).map(|d| d.as_secs_f64());
        let measured = seen.map(|(o, s)| skyctl_tracking::eclipse::overlap_fraction((o.x - s.pos.x).hypot(o.y - s.pos.y), s.radius, o.r));
        let state = match (seen, fc) {
            (Some(_), _) if since.is_some_and(|t| t > 5.0) => "carried",
            // the Moon wholly inside the Sun's outline: a ring is left (an annular eclipse; the Moon is the smaller of the two)
            (Some((o, s)), _) if o.r < s.radius && (o.x - s.pos.x).hypot(o.y - s.pos.y) + o.r <= s.radius => "annular",
            (Some(_), _) => "partial",
            (None, Some(f)) if f.possible => "possible",
            _ => "none",
        };
        let warning = match (state, fc) {
            ("partial" | "annular" | "carried", Some(f)) if !f.possible => Some(format!("The picture shows the Moon across the Sun, but the ephemeris says no eclipse is possible now (the Moon is {:.1} degrees from the Sun). Is the Pi's clock and the site right? The Moon is drawn anyway.", f.separation_deg)),
            _ => None,
        };
        self.out.status.eclipse = if state == "none" { None } else {
            Some(EclipseStatus { state, separation_deg: fc.map(|f| f.separation_deg), expected_obscuration: fc.map(|f| f.obscuration), measured_obscuration: measured, carried_s: if state == "carried" { since } else { None }, warning: warning.clone() })
        };
        self.eclipse_trace_tick(now, state);
        let logged = (state, warning.is_some());
        if logged != self.eclipse.logged {
            let from = self.eclipse.logged.0;
            self.eclipse.logged = logged;
            if state != "none" { self.eclipse.keyframe_due = Some(match (from, state) { ("none" | "possible", "partial") => "first contact seen", (_, "annular") => "the ring: the Moon is inside the Sun", (_, "carried") => "the Moon is carried on", ("carried", _) => "the Moon is measured again", _ => "the state changed" }); }
            self.event("eclipse_state", json!({ "from": from, "to": state, "separation_deg": fc.map(|f| f.separation_deg), "expected_obscuration": fc.map(|f| f.obscuration), "measured_obscuration": measured, "carried_s": since, "warning": warning, "site_known": self.site_time.site.is_some() }));
        }
    }

    /// Starts the eclipse trace (a session log with a picture every 5 s) when an eclipse is possible, and ends it a few minutes after the eclipse is
    /// over. A session log the owner started is left alone. The trace is a post-mortem for a unique event, so it is on unless switched off.
    pub(super) fn eclipse_trace_tick(&mut self, now: Instant, state: &str) {
        if state != "none" {
            self.eclipse.trace_idle_since = None;
            if self.eclipse.trace && !self.hk.slog.enabled() && !self.eclipse.trace_failed {
                let dir = self.storage.dir().join("logs");
                match self.hk.slog.start(&dir, Some(5.0)) {
                    Ok(()) => {
                        self.eclipse.trace_by_us = true;
                        self.event("eclipse_trace_started", json!({ "state": state, "file": self.hk.slog.file_name() }));
                        self.notice_key("info", "notice.an_eclipse_is_possible_collecting_a", &[]);
                    }
                    Err(e) => {
                        self.eclipse.trace_failed = true;
                        self.notice_key("warning", "notice.the_eclipse_trace_could_not_start", &[("e", e.to_string())]);
                    }
                }
            }
        } else {
            self.eclipse.trace_failed = false;
            if self.eclipse.trace_by_us {
                let since = *self.eclipse.trace_idle_since.get_or_insert(now);
                if now.duration_since(since) > Duration::from_secs(300) {
                    self.hk.slog.stop();
                    self.eclipse.trace_by_us = false;
                    self.eclipse.trace_idle_since = None;
                    self.event("eclipse_trace_stopped", json!({ "keyframes": self.eclipse.keyframes }));
                }
            }
        }
        self.refresh_eclipse_settings();
    }

    pub(super) fn refresh_eclipse_settings(&mut self) {
        let s = EclipseSettings { mode: self.eclipse.mode, trace: self.eclipse.trace, trace_running: self.hk.slog.enabled() && (self.eclipse.trace_by_us || self.out.status.eclipse.is_some()), keyframes: self.eclipse.keyframes };
        if self.out.status.eclipse_settings != s { self.out.status.eclipse_settings = s; }
    }

    /// The Moon's radius over the Sun's in the simulated camera's scene (what it draws): 1.1 unless a test or a rehearsal made it an annular one.
    pub(super) fn sim_moon_ratio(&self) -> f64 {
        self.out.status.camera.as_ref().and_then(|c| c.controls.iter().find(|d| d.id == "sim_moon_ratio")).map_or(skyctl_camera::simulator::MOON_RADIUS_RATIO, |d| d.value)
    }

    /// Plays the rehearsed eclipse: sets the simulated Moon's place from the wall clock, and ends it when the Moon has gone.
    pub(super) fn step_rehearsal(&mut self) {
        let Some(r) = self.eclipse.rehearsal.as_ref() else { return };
        if !self.out.status.camera.as_ref().is_some_and(|c| c.driver == "simulator") || self.cam.camera.is_none() {
            self.end_rehearsal("the simulated camera was closed");
            return;
        }
        let t = r.started.elapsed().as_secs_f64();
        let play = r.scenario_s / r.speed;
        let progress = if t < REH_LEAD_S { 0.0 }
            else if t < REH_LEAD_S + play { (t - REH_LEAD_S) * r.speed / r.scenario_s }
            else { 1.0 + 0.2 * ((t - REH_LEAD_S - play) / 10.0).min(1.0) };
        if t > REH_LEAD_S + play + REH_TAIL_S {
            self.end_rehearsal("finished");
            return;
        }
        let ratio = self.sim_moon_ratio();
        let half = 0.5 * (ratio - 1.0).abs() / (ratio + 1.0);
        let phase = if t < REH_LEAD_S { "lead" } else if progress >= 1.0 { "tail" }
            else if r.mode == "total" && (progress - 0.5).abs() < half { "totality" }
            else if r.mode == "annular" && (progress - 0.5).abs() < half { "annular" }
            else if progress < 0.5 { "partial" } else { "partial_out" };
        let (mode, speed, totality_s, depth_pct) = (r.mode, r.speed, r.totality_s, r.depth_pct);
        let changed = (progress - r.last_progress).abs() >= 0.0004;
        if changed {
            if let Some(cam) = self.cam.camera.as_mut() { let _ = cam.set_control("sim_eclipse", progress); }
        }
        let want_status = self.eclipse.rehearsal.as_ref().is_some_and(|r| r.last_status.elapsed() >= Duration::from_secs(1));
        if let Some(r) = self.eclipse.rehearsal.as_mut() {
            if changed { r.last_progress = progress; }
            if want_status { r.last_status = Instant::now(); }
        }
        if want_status {
            self.out.status.rehearsal = Some(RehearsalStatus { mode, phase, progress: progress.min(1.2), wall_elapsed_s: t, wall_total_s: REH_LEAD_S + play + REH_TAIL_S, speed, totality_s, depth_pct });
            self.publish();
        }
    }

    pub(super) fn end_rehearsal(&mut self, why: &str) {
        if self.eclipse.rehearsal.take().is_some() {
            if let Some(cam) = self.cam.camera.as_mut() {
                let _ = cam.set_control("sim_eclipse", 0.0);
                let _ = cam.set_control("sim_eclipse_miss", 0.0);
                let _ = cam.set_control("sim_moon_ratio", skyctl_camera::simulator::MOON_RADIUS_RATIO);
                self.remember_sim_control("sim_moon_ratio", skyctl_camera::simulator::MOON_RADIUS_RATIO);
            }
            self.out.status.rehearsal = None;
            self.event("rehearsal_end", json!({ "why": why }));
            self.publish();
        }
    }
}
