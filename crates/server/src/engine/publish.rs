use super::*;

impl Engine {
    /// Builds the status one fragment at a time (each `publish_*` below owns the fields it names and reads the state next to them), then sends it.
    /// The ORDER is kept as it always was: a fragment may read what an earlier one wrote (or, `publish_flip`, what the last publish wrote).
    pub(super) fn publish(&mut self) {
        #[cfg(test)]
        crate::power::ntp_test::IN_PUBLISH.with(|c| c.set(true));
        self.beat();
        self.tend_capture_folder();
        self.publish_error_keys();
        self.refresh_focuser_status(); // the active optical setup (and where it was in focus) may have changed
        self.refresh_optics();
        self.refresh_solver_status(false);
        self.adopt_sampled_ntp();
        self.publish_camera_flags();
        self.publish_calibration();
        self.publish_guide_params();
        self.publish_coronagraph_colour();
        self.publish_guiding();
        self.publish_session_log();
        self.publish_capture_flags();
        self.publish_flip();
        self.publish_sky();
        self.publish_goto();
        self.publish_startup();
        self.publish_capture_buffer();
        self.publish_after_burst();
        self.publish_collimation();
        self.out.status.seq += 1;
        self.hk.last_publish = self.now();
        self.publish_mount();
        self.out.status_tx.send_replace(self.out.status.clone());
        #[cfg(test)]
        crate::power::ntp_test::IN_PUBLISH.with(|c| c.set(false));
    }

    /// Status fragment: the keys of the error and of the plate solve message.
    fn publish_error_keys(&mut self) {
        // the key of the error shown (a string made by `msg::keyed` is remembered with its key)
        let k = self.out.status.error.as_deref().and_then(crate::msg::lookup);
        if let Some(s) = self.out.status.solve.as_mut() {
            (s.message_key, s.message_params) = match crate::msg::lookup(&s.message) { Some((k, p)) => (Some(k), Some(p)), None => (None, None) };
        }
        (self.out.status.error_key, self.out.status.error_params) = match k { Some((k, p)) => (Some(k), Some(p)), None => (None, None) };
    }

    /// Status fragment: what the engine knows of the exposure and the picture.
    fn publish_camera_flags(&mut self) {
        let (manual, exposing, ready) = (self.cam.manual_exposure, self.cam.expose_pending, self.cam.last_frame.is_some());
        let stalled = self.cam.camera.stalled_s();
        if let Some(c) = self.out.status.camera.as_mut() { c.manual_exposure = manual; c.exposing = exposing; c.picture_ready = ready; c.stalled_s = stalled; }
    }

    /// Status fragment: darks and flats, and whether they match the camera now.
    fn publish_calibration(&mut self) {
        {
            let (dark_name, flat_name) = { let s = self.cal.flat.lock().unwrap(); (s.dark_name.clone(), s.name.clone()) };
            let now = self.cal_key();
            let dark_taken = dark_name.as_deref().and_then(|n| self.master_key(n));
            let flat_taken = flat_name.as_deref().and_then(|n| self.master_key(n));
            let s = self.cal.flat.lock().unwrap();
            let cur_exp = self.out.status.camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == CTRL_EXPOSURE_US)).map(|c| c.value);
            let cur_gain = self.out.status.camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == "gain")).map(|c| c.value);
            let close = |a: Option<f64>, b: Option<f64>| match (a, b) { (Some(a), Some(b)) => (a - b).abs() <= 0.01 * a.abs().max(b.abs()).max(1.0), _ => false };
            // a master taken after the key was introduced says what differs; an older one is judged by exposure and gain, as before
            let dark_differs: Vec<&'static str> = match (&dark_taken, &now) {
                (Some(t), Some(n)) => {
                    let mut d = crate::calkey::differences(t, n, crate::calkey::Kind::Dark);
                    // under 2 ms the nearest dark is applied: the live one is not a mismatch for its exposure
                    if crate::calkey::short_dark(&d, t.exposure_us, n.exposure_us) {
                        d.retain(|x| *x != "exposure");
                    }
                    d
                }
                _ => { let mut d = Vec::new(); if !close(s.dark_exposure_us, cur_exp) { d.push("exposure") } if !close(s.dark_gain, cur_gain) { d.push("gain") } d }
            };
            let flat_differs: Vec<&'static str> = match (&flat_taken, &now) {
                (Some(t), Some(n)) => crate::calkey::differences(t, n, crate::calkey::Kind::Flat),
                _ => Vec::new(),
            };
            self.out.status.darks = DarksStatus { available: s.dark.is_some(), applied: s.dark_enabled && s.dark.is_some(), name: s.dark_name.clone(), exposure_us: s.dark_exposure_us, gain: s.dark_gain, matches_camera: dark_differs.is_empty(), differs: dark_differs, temp_c: dark_taken.as_ref().and_then(|k| k.temp_c), load_error: self.cal.pending.iter().find(|p| p.kind == "dark").map(|p| p.why.clone()), not_on_drive: self.cal.pending.iter().any(|p| p.kind == "dark" && p.absent) };
            self.out.status.flats = FlatsStatus { available: s.field.is_some(), applied: s.enabled && s.field.is_some(), name: s.name.clone(), differs: flat_differs, flat_dark: s.flat_dark_name.clone(), load_error: self.cal.pending.iter().find(|p| p.kind == "flat").map(|p| p.why.clone()), not_on_drive: self.cal.pending.iter().any(|p| p.kind == "flat" && p.absent) };
        }
    }

    /// Status fragment: the guider's parameters.
    fn publish_guide_params(&mut self) {
        let gp = self.guide.params;
        // the steady Dec drift (issue #541): a readout while guiding, and after five minutes over the threshold one line of advice. Not for the Moon
        // (it moves in declination by itself, arcminutes an hour) or when no guider runs; the threshold is in arcseconds when the scale is known.
        let dec = if let GuideState::Guiding(g) = &self.guide.state { g.dec_drift_px_per_min() } else { None };
        let threshold = self.out.status.optics.scale_arcsec_per_px.filter(|s| *s > 0.0).map_or(skyctl_tracking::guiding::POLAR_DRIFT_MIN_PX_PER_MIN, |s| skyctl_tracking::guiding::POLAR_DRIFT_MIN_ARCSEC_PER_MIN / s);
        let advice_wanted = dec.filter(|_| matches!(self.profile, Profile::SunWhite | Profile::SunHa | Profile::Planet | Profile::Other));
        let now = self.now();
        self.out.status.guiding.polar_advice = self.guide.polar.observe(now, advice_wanted, threshold);
        self.out.status.guiding.dec_drift_px_min = dec.map(|v| (v * 10.0).round() / 10.0);
        self.out.status.guide_params = GuideParamsStatus { window_s: gp.window.as_secs_f64(), deadband_px: gp.deadband_px, gain: gp.gain, speed: gp.speed, fast_speed: gp.fast_speed, fast_above_px: gp.fast_above_px, pause_while_recording: self.guide.pause_while_recording, real_pulses: gp.real_pulses };
    }

    /// Status fragment: the coronagraph and the colour.
    fn publish_coronagraph_colour(&mut self) {
        {
            let c = self.out.corona.lock().unwrap();
            self.out.status.coronagraph = CoronagraphStatus { enabled: c.enabled, scale: c.scale };
            self.out.status.capture.direct_io.wanted = self.capture.direct_io;
            let mut col = self.out.colour.lock().unwrap();
            let cam = self.out.status.camera.as_ref().map(|c| c.name.clone());
            if let (Some(cam), Some((was, g))) = (cam.as_ref(), col.pending.clone()) {
                // the saved automatic gains go back once, to the camera they belong to, until a live frame measures its own
                if col.mode == "auto" && *cam == was && col.applied == [1.0; 3] { col.applied = g; }
                col.pending = None;
            }
            if let (Some(cam), "auto") = (cam, col.mode) {
                let (a, s) = (col.applied, col.saved);
                if a != [1.0; 3] && (0..3).any(|i| (a[i] - s[i]).abs() > 0.03 * s[i]) {
                    col.saved = a;
                    let v = json!({ "mode": col.mode, "r": col.r, "b": col.b, "applied": a, "camera": cam });
                    let _ = crate::config::set(self.storage.config_file(), "colour", v);
                }
            }
            self.out.status.colour = ColourStatus { mode: col.mode, r: col.r, b: col.b, applied: col.applied };
        }
    }

    /// Status fragment: the guiding fields the engine owns.
    fn publish_guiding(&mut self) {
        self.out.status.guiding.held = self.guide.hold.is_some();
        self.out.status.guiding.dead_reckoning = self.guide.dead.is_some();
        self.out.status.guiding.calibration_from = if self.guide.calibration.is_some() { self.guide.cal_restored_from.clone() } else { None };
        self.out.status.guiding.calibration_unchecked = self.guide.calibration.is_some() && self.guide.cal_check.is_some();
        // the picture's east and north axes from the calibration, for the live overlay (display only; the overlay route does the sky maths)
        self.out.status.picture_axes = self.guide.calibration.as_ref().and_then(|cal| {
            let signs = self.mnt.mount.guide_sky_signs()?;
            let (east, north) = crate::pointing::picture_axes(cal, signs, self.mnt.mount.dec_guide_follows_pier(), self.guide.cal_side)?;
            Some(PictureAxes { east, north, side: self.guide.cal_side.map(|s| s.word()), unchecked: self.guide.cal_check.is_some() })
        });
        self.out.status.guiding.calibration_refused = if self.guide.calibration.is_none() { self.guide.cal_refused_from.clone() } else { None };
        self.out.status.guiding.state = match self.guide.state {
            GuideState::Off => "off",
            GuideState::Calibrating(_) => "calibrating",
            GuideState::Guiding(_) => "guiding",
        };
        self.out.status.guiding.calibration = self.guide.calibration;
    }

    /// Status fragment: the session log.
    fn publish_session_log(&mut self) {
        self.out.status.session_log = SessionLogStatus { lost_frames: self.sun.save_lost, lost_saved: self.sun.lost_saved, enabled: self.hk.slog.enabled(), lines: self.hk.slog.lines, frames: self.hk.slog.frames, bytes: self.hk.slog.bytes, file: self.hk.slog.file_name() };
    }

    /// Status fragment: the capture's ETA, the pause and the plan.
    fn publish_capture_flags(&mut self) {
        self.out.status.capture.eta_s = self.capture_eta();
        self.out.status.capture.home_when_done = matches!(&self.capture.job, Job::Capture(j) if j.home_when_done);
        self.publish_plan_status();
        self.out.status.capture.lanes = match &self.capture.job {
            Job::Capture(j) => j.lanes.as_ref().map(|l| l.specs.iter().map(|s| crate::status::RunningLane { name: s.name.clone(), exposure_us: s.exposure_us, gain: s.gain, filter: s.filter.clone() }).collect()),
            _ => None,
        };
        self.out.status.capture.paused = self.plan.paused.is_some() || self.flip.resume_after_flip.is_some();
        self.out.status.capture.paused_reason = if self.plan.paused.is_some() { Some(if self.flip.paused_for_flip { "paused for the meridian flip" } else if self.focus.periodic.run.is_some() { "paused for refocus" } else { "paused by you" }.into()) } else if self.flip.resume_after_flip.is_some() { Some("paused for the meridian flip".into()) } else { None };
    }

    /// Status fragment: the last flip, the automatic flip and the flip rotation (reads `flip_target` of the previous publish, so it comes before `publish_sky`).
    fn publish_flip(&mut self) {
        self.out.status.last_flip = self.flip.last_flip.clone();
        self.refresh_flip_jump();
        self.out.status.flip_ask = self.flip.ask.as_ref().map(|a| crate::status::FlipAskStatus { px: a.px, dx: a.dx, dy: a.dy, tolerance_px: self.flip.framing_limits.2, remaining_s: (self.flip.framing_limits.1.as_secs_f64() - a.since.elapsed().as_secs_f64()).max(0.0), deadline_unix: chrono::Utc::now().timestamp() as f64 + (self.flip.framing_limits.1.as_secs_f64() - a.since.elapsed().as_secs_f64()).max(0.0), reason: "framing_not_reached", allowed: vec!["resume", "recentre"] });
        self.out.status.flip_help = self.flip.help.as_ref().map(|h| crate::status::FlipHelpStatus {
            reason: h.reason, since_unix: h.since_unix, deadline_unix: h.deadline_unix, recording_paused: self.plan.paused.is_some(),
            actions: if h.turned == Some(false) { vec!["flip_again", "resume", "abort"] } else { vec!["resume", "search_again", "keep_waiting", "abort"] },
        });
        self.out.status.flip_abortable = self.flip.state.is_some() || self.flip.auto.enabled && !self.flip.auto_done && !self.alt_az();
        let flip_stage = if !self.flip.auto.enabled || self.alt_az() { "off" } else if self.flip.state.is_some() { "flipping" } else if self.flip.auto_late { "late" } else if self.flip.auto_done { "done" } else if self.flip.auto_pre.is_some() { "recorded" } else { "waiting" };
        // The flip is decided by the MOUNT's own hour angle (`step_auto_flip`), so the timeline and the sentences follow it when it is known; with a Sun
        // larger than the frame, framed by its limb, the two clocks differ by minutes (2026-12-15: 2.8), and when they differ by more than one minute the
        // message says so.
        let sun_min = self.out.status.flip_target.as_ref().map(|k| k.minutes_to_meridian);
        let mount_min = self.mount_meridian().map(|v| v.1);
        let mins = mount_min.or(sun_min);
        let clock_note = match (sun_min, mount_min) {
            (Some(a), Some(b)) if (a - b).abs() > 1.0 => format!(" {}", crate::msg::render("flip.status_clock_differs", &[("noun", self.noun_term()), ("sun_min", format!("{a:.0}")), ("mount_min", format!("{b:.0}"))])),
            _ => String::new(),
        };
        let resume = self.flip.resume_after_flip.is_some();
        let message = match (flip_stage, mins) {
            ("flipping", _) => {
                let (phase, secs) = self.flip.state.as_ref().map(|f| (f.phase, f.started.elapsed().as_secs())).unwrap_or(("", 0));
                let what = match phase {
                    "slewing" => "the mount is turning over".to_string(),
                    "settling" => format!("settling, looking for the {}", self.noun()),
                    "searching" => {
                        let (i, n) = self.flip.state.as_ref().and_then(|f| f.search.as_ref()).map(|s| (s.i.map_or(0, |i| i + 1), s.steps.len())).unwrap_or((0, 0));
                        format!("the {} is not where the mount was sent: looking around it, step {i} of {n}", self.noun())
                    }
                    "centring" => format!("centring the {} where it was", self.noun()),
                    "recalibrating" => "recalibrating the guider".to_string(),
                    "re-centring" => format!("bringing the {} back to its place", self.noun()),
                    _ => "working".to_string(),
                };
                format!("Meridian flip, {secs} s: {what}.{}", if resume { " The recording is paused and resumes afterwards." } else { "" })
            }
            ("late", Some(m)) => format!("Switched on {:.0} min after the meridian with no position recorded before it, so there is no flip this time: the mount may already be flipped, and flipping it back would lose the {}. It acts at the next crossing.", -m, self.noun()),
            ("done", _) if self.flip.af_after.is_some() => crate::msg::render("flip.status_focusing", &[("summary", self.flip.summary.clone().unwrap_or_default())]),
            ("done", _) if resume && self.plan.resume_at.is_some() => format!("Meridian flip done: {}. Resuming the recording in a moment.", self.flip.summary.clone().unwrap_or_default()),
            ("done", _) if self.flip.summary.is_some() => format!("Meridian flip done: {}.", self.flip.summary.clone().unwrap_or_default()),
            ("recorded" | "waiting", _) if self.flip.auto_not_before.is_some_and(|t| self.now() < t) => format!("The mount did not turn over at the flip (try {} of {FLIP_ATTEMPTS}): trying again in {:.0} s.", self.flip.auto_attempts, self.flip.auto_not_before.map_or(0.0, |t| t.saturating_duration_since(self.now()).as_secs_f64())),
            ("recorded", Some(m)) => {
                let when = if m + self.flip.auto.flip_min > 0.5 { format!("in {:.0} min", m + self.flip.auto.flip_min) } else { "any moment".to_string() };
                format!("Meridian flip {when}: position recorded{}.{clock_note}", if resume || matches!(self.capture.job, Job::Capture(_)) { "; the recording pauses and resumes by itself" } else { "" })
            }
            ("recorded", None) => format!("Meridian flip: position recorded; waiting for the mount's own meridian{}.", if resume || matches!(self.capture.job, Job::Capture(_)) { "; the recording pauses and resumes by itself" } else { "" }),
            ("waiting", Some(m)) if m <= 15.0 && m > 0.0 => format!("Meridian flip in {m:.0} min (automatic; the position is recorded {:.0} min before).{clock_note}", self.flip.auto.record_min),
            // past the meridian and not yet recorded or started: never empty (2026-12-15: the panel vanished for 40 s right before the flip)
            ("waiting", Some(m)) if m <= 0.0 => {
                // "about 0 min" is never printed: when the mount's own meridian is here the flip is due now
                let left = (m + self.flip.auto.flip_min).max(0.0).ceil();
                let key = if left < 1.0 { "flip.status_past_meridian_now" } else { "flip.status_past_meridian" };
                format!("{}{clock_note}", crate::msg::render(key, &[("noun", self.noun_term()), ("minutes", format!("{left:.0}"))]))
            }
            ("waiting", None) => "Meridian flip: waiting for the mount's position.".to_string(),
            ("done", _) => "Meridian flip done.".to_string(),
            ("late", None) => "Switched on after the meridian with no position recorded before it, so there is no flip this time. It acts at the next crossing.".to_string(),
            _ => String::new(),
        };
        // at home or parked there is no side of the pier to be past or late for (ADR 0037): no sentence, so no warning
        let message = if matches!(flip_stage, "late" | "waiting") && mins.is_some_and(|m| m <= 0.0) && (self.out.status.mount.is_none() || !self.mount_side_can_be_judged()) { String::new() } else { message };
        self.out.status.auto_flip = AutoFlipStatus {
            enabled: self.flip.auto.enabled, record_min: self.flip.auto.record_min, flip_min: self.flip.auto.flip_min,
            stage: flip_stage, message, clock: if self.flip.auto.enabled && mount_min.is_some() { "mount" } else { "sun" }, sun_min: if self.flip.auto.enabled { sun_min } else { None }, mount_min: if self.flip.auto.enabled { mount_min } else { None }, resume_pending: resume,
        };
        self.out.status.flip_autofocus = crate::status::FlipAutofocusStatus { enabled: self.flip.af_enabled, span: self.flip.af_span.unwrap_or_else(|| self.refocus_span().0), span_set: self.flip.af_span.is_some(), focuser: self.focus.focuser.is_some(), running: self.flip.af_after.is_some() };
        self.out.status.flip_rotation = FlipRotationStatus {
            rotate_recordings: self.flip.rotate_recordings, rotate_live: self.flip.rotate_live,
            active: self.flip.rotation.is_some(), flip_unix: self.flip.rotation.map(|r| r.flip_unix),
            turned_over_from: self.flip.rotation.map(|r| r.turned_over_from),
        };
    }

    /// Status fragment: the clock, the site and where the Sun, the target and the bodies are.
    fn publish_sky(&mut self) {
        self.out.status.clock = ClockStatus { ntp_synchronized: self.site_time.ntp_sync };
        self.out.status.site = self.site_time.site.map(|s| {
            let now = skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            SiteStatus { latitude: s.latitude, longitude: s.longitude, magnetic_declination_deg: skyctl_sky::magnetic::declination_deg(s.latitude, s.longitude, now).map(|d| skyctl_sky::magnetic::Declination::new(d).deg) }
        });
        self.out.status.sky_sun = self.site_time.site.map(|s| {
            let now = skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            let (ra, dec) = skyctl_tracking::solar::sun_equatorial(now);
            let (alt, az) = skyctl_tracking::solar::alt_az(ra, dec, now, s.latitude, s.longitude);
            let (ha, mins) = skyctl_tracking::flip::meridian_timing(ra, skyctl_tracking::solar::local_sidereal_hours(now, s.longitude));
            SkySun { altitude_deg: alt, azimuth_deg: az, ra_hours: ra, dec_deg: dec, hour_angle_h: ha, minutes_to_meridian: mins }
        });
        let target = self.target_body();
        self.out.status.target = target.map(|t| match t { None => TargetStatus { id: "sun", name: "Sun" }, Some(b) => TargetStatus { id: b.id(), name: b.name() } });
        self.out.status.flip_target = self.site_time.site.zip(target).map(|(st, t)| {
            let now = skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            let (ra, dec) = self.target_equatorial(Some(t), now).unwrap_or((0.0, 0.0));
            let lst = skyctl_tracking::solar::local_sidereal_hours(now, st.longitude);
            match t {
                // the Sun: exactly the numbers of status.sky_sun
                None => { let (ha, mins) = skyctl_tracking::flip::meridian_timing(ra, lst); FlipTargetStatus { id: "sun", name: "Sun", ra_hours: ra, dec_deg: dec, hour_angle_h: ha, minutes_to_meridian: mins, rate: TrackingRate::Solar } }
                Some(b) => {
                    let (ha, mins) = skyctl_tracking::flip::meridian_timing_at_rate(ra, lst, skyctl_tracking::bodies::hour_angle_rate(b, now, st.latitude, st.longitude));
                    FlipTargetStatus { id: b.id(), name: b.name(), ra_hours: ra, dec_deg: dec, hour_angle_h: ha, minutes_to_meridian: mins, rate: rate_of_body(Some(b)) }
                }
            }
        });
        self.out.status.sky_targets = self.site_time.site.map(|st| {
            let now = skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            skyctl_tracking::bodies::Body::ALL.iter().map(|&b| {
                let (ra, dec, alt, az) = skyctl_tracking::bodies::altitude_azimuth(b, now, st.latitude, st.longitude);
                SkyTarget { id: b.id(), name: b.name(), altitude_deg: alt, azimuth_deg: az, ra_hours: ra, dec_deg: dec }
            }).collect()
        }).unwrap_or_default();
        // the Sync's meridian rule, told before the person tries (`cmd_mount_sync` refuses the same way)
        self.out.status.sync_crossed = match (self.site_time.site, self.mnt.sync_ha_ref) {
            (Some(st), Some(then)) => {
                let now = skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
                let lst = skyctl_tracking::solar::local_sidereal_hours(now, st.longitude);
                let sun_ra = skyctl_tracking::solar::sun_equatorial(now).0;
                std::iter::once(("sun", sun_ra)).chain(self.out.status.sky_targets.iter().map(|t| (t.id, t.ra_hours)))
                    .filter_map(|(id, ra)| { let h = super::hour_angle_wrapped(lst, ra); super::crossed_meridian(then, h).then_some(SyncCrossed { target: id, then_h: then, now_h: h }) })
                    .collect()
            }
            _ => Vec::new(),
        };
    }

    /// Status fragment: the Go to.
    fn publish_goto(&mut self) {
        self.out.status.goto = self.goto.state.as_ref().map(|g| GotoStatus {
            target: g.target,
            phase: if g.moved { "slewing" } else { "starting" },
            ra_hours: g.to.0,
            dec_deg: g.to.1,
            from_ra_hours: g.from.map(|f| f.0),
            from_dec_deg: g.from.map(|f| f.1),
            distance_deg: self.mnt.pointing.map(|((ra, dec), _)| skyctl_tracking::solar::angular_separation_deg(ra, dec, g.to.0, g.to.1)),
            attempt: g.attempt,
            name: g.name.clone(),
        });
    }

    /// Status fragment: the start-up connections.
    fn publish_startup(&mut self) {
        self.out.status.startup = StartupStatus {
            enabled: self.cam.startup.enabled,
            camera: self.cam.startup.camera.as_ref().map(|(d, id)| format!("{d} {id}")),
            mount: self.cam.startup.mount.as_ref().map(|(d, dev)| format!("{d} {}", dev.clone().unwrap_or_default())),
            retrying: self.cam.auto_until.is_some() && self.cam.startup.enabled && ((!self.cam.camera.is_open() && self.cam.startup.camera.is_some()) || (!self.mnt.mount.connected() && self.cam.startup.mount.is_some())),
        };
    }

    /// Status fragment: the recorder's buffer, the drive and the flush.
    fn publish_capture_buffer(&mut self) {
        let (queued, rate) = match (&self.capture.job, &self.capture.draining) {
            (Job::Capture(j), _) => (j.sink.queued(), j.sink.rate_bytes_per_s()),
            (_, Some(d)) => (d.queued(), d.rate_bytes_per_s()),
            _ => (0, 0.0),
        };
        let dropped_now = match (&self.capture.job, &self.capture.draining) {
            (Job::Capture(j), _) => Some(j.sink.dropped()),
            (_, Some(d)) => Some(d.dropped()),
            _ => None,
        };
        self.watch_memory();
        let c = &mut self.out.status.capture;
        if let Some(d) = dropped_now {
            c.dropped = d;
        }
        c.buffer_queued = queued;
        c.buffer_capacity = self.capture.buffer_cap;
        c.buffer_mb = self.capture.buffer_mb;
        if self.hk.drive_link.map_or(true, |(t, _)| t.elapsed() > Duration::from_secs(30)) {
            self.hk.drive_link = Some((Instant::now(), self.storage.info().link_mbps));
        }
        let link = self.hk.drive_link.and_then(|(_, l)| l);
        c.drive_link_mbps = link;
        c.drive_mb_s = crate::storage::write_estimate_mb_s(link);
        c.ram_available_mb = mem_available_mb();
        c.disk_mb_s = if rate > 0.0 { rate / 1e6 } else { self.capture.last_disk_mb_s };
        if matches!(self.capture.job, Job::Idle) && self.capture.draining.is_some() {
            c.state = "flushing";
            c.phase = if queued > 0 { format!("writing {queued} buffered frames to disk") } else { "flushing to the storage medium (safe to unplug when done)".into() };
        }
    }

    /// One analysed frame arrived: are guiding frames late while a burst is flushed or stacked? Counts, asks the stacker to yield, logs one event per spell.
    pub(super) fn observe_guide_cadence(&mut self) {
        let busy = !self.after.jobs.is_empty() || self.capture.draining.is_some();
        for a in self.after.cadence.observe(self.now(), busy) { self.apply_cadence(a); }
    }

    fn apply_cadence(&mut self, a: crate::guidecadence::Action) {
        use crate::guidecadence::Action;
        match a {
            Action::Yield(p) => { self.capture.bridge.send_yield(p); }
            Action::Event(v) => self.event("guide_frames_late_during_stack", v),
        }
    }

    /// Status fragment: the after-burst work and the stacker.
    fn publish_after_burst(&mut self) {
        if self.after.cadence.stalled(self.now()) { for a in self.after.cadence.idle() { self.apply_cadence(a); } }
        self.out.status.after_burst = AfterBurstStatus {
            mode: self.after.state.mode.id().into(),
            stack_keep_percent: self.after.state.stack_keep_percent,
            raw_keep_percent: self.after.state.raw_keep_percent,
            margin: self.after.state.margin,
            stacker_connected: self.capture.bridge.connected(),
            stacking: self.after.jobs.len() + self.after.behind.len(),
            stacked: self.after.stacked,
            last: self.after.last_note.clone(),
            stack_s_per_frame: self.after.s_per_frame,
            stack_left_s: self.stack_left_s(),
            stacker_yielding: self.after.cadence.yielding(),
            guide_late_frames: self.after.cadence.late_total,
            guide_worst_gap_s: (self.after.cadence.late_total > 0).then_some(self.after.cadence.worst_gap_s),
            guiding_priority: crate::threadprio::current(),
            stack_frames: if self.after.jobs.is_empty() && self.after.behind.is_empty() { None } else { Some(self.after.jobs.values().map(|j| j.count).chain(self.after.behind.values().map(|b| b.0)).sum()) },
        };
        if matches!(self.capture.job, Job::Idle) && self.capture.draining.is_some() && self.capture.close_when_stacked {
            self.out.status.capture.phase = format!("stacking {} burst(s) from memory", self.after.jobs.len());
        }
    }

    /// Status fragment: the mount.
    fn publish_mount(&mut self) {
        let ms = self.mnt.state;
        self.out.status.mount = self.mnt.mount.reader().map(|m| MountStatus { auto_sync_site_time: self.site_time.auto_sync_pref, info: crate::status::shown_device_name(&m.info()), tracking: self.mnt.tracking, slewing: ms.slewing, at_home: self.mount_at_home(), park: ms.park, park_info: self.park_status(), alt_az: ms.alt_az, link: m.link().map(|l| l.kind), link_up: m.link().map_or(true, |l| l.up), guide_pulses_stuck: m.pulses_stuck(), power_on_doubt: match self.mnt.power_on_doubt { PowerOnDoubt::None => None, PowerOnDoubt::Position => Some("position"), PowerOnDoubt::HomeOnly => Some("home") }, rate: self.default_rate().unwrap_or(self.mnt.rate), rate_source: if self.default_rate().is_some() { RateSource::Set.word() } else { self.mnt.rate_source.word() }, rate_record_unix: self.mnt.rate_record.filter(|_| self.default_rate().is_none()).map(|(_, at)| at), pointing_offset: self.pointing_status(), flip_jump: self.flip_jump_status(), pointing_prompt: self.pointing_prompt(), slew_speeds: m.slew_speeds(), goto_speed: m.goto_speed(), can_search_home: m.can_search_home(), pier_pose: m.pier_pose(), can_sync: m.can_sync(), can_set_site_time: m.can_set_site_time(), no_guide_pulses: m.guide_refused(), rate_on_hand_control: m.tracking_rate_on_hand_control(), site_time_sent_unix: self.site_time.sent, site_time: self.site_time.mount.map(|(mst, pi_unix, read_at)| crate::sitetime::compare(mst, self.site_time.site.map(|s| (s.latitude, s.longitude)), pi_unix, local_offset_minutes(), read_at)), pointing: self.mnt.pointing.map(|((ra, dec), at)| {
            let now = skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            let sky = self.site_time.site.map(|s| {
                let (alt, az) = skyctl_tracking::solar::alt_az(ra, dec, now, s.latitude, s.longitude);
                let (ha, mins) = skyctl_tracking::flip::meridian_timing(ra, skyctl_tracking::solar::local_sidereal_hours(now, s.longitude));
                (alt, az, ha, mins)
            });
            crate::status::PointingStatus { ra_hours: ra, dec_deg: dec, altitude_deg: sky.map(|v| v.0), azimuth_deg: sky.map(|v| v.1), hour_angle_h: sky.map(|v| v.2), minutes_to_meridian: sky.map(|v| v.3), age_s: at.elapsed().as_secs_f64() }
        }) });
    }
}
