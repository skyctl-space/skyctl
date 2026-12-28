use super::*;

/// Focus assist session: scores frames, summarises one-second bursts, keeps the history for the graph.
pub(super) struct FocusState {
    pub(super) started: Instant,
    pub(super) last_scored: Instant,
    pub(super) burst_started: Instant,
    pub(super) burst: Vec<f64>,
    pub(super) live: Option<f64>,
    /// (seconds since start, lucky score, its error) per burst, oldest first.
    pub(super) history: Vec<[f64; 3]>,
    /// The scoring window, fixed in the frame when the session starts (and whether the Sun was known then).
    pub(super) window: Option<(skyctl_tracking::focus::Window, bool)>,
}

/// Length of a focus burst: long enough to hold some frames of good seeing, short enough to follow the focuser.
pub(super) const FOCUS_BURST: Duration = Duration::from_millis(2500);

/// Bins of the histogram sent to the screen: 256 is a bin per level of an 8-bit picture and a fine curve for a 16-bit one, small enough for the status stream.
pub(super) const HIST_BINS: usize = 256;

/// Looks for the target in a frame, by profile: the disc and limb detector for the Sun and the Moon, the brightest small blob for a
/// planet (the Sun detector on a planet frame returns a confident phantom disc: see `target_tests`), nothing for an unknown target.
/// The time between two analyses of a frame (statistics, Sun location, tracking): 10 a second, as long as one analysis is short. The engine thread does the analysis
/// between frames, so it must not spend more than a quarter of its time on it: a frame of 61 MP (a QHY600) takes about 250 ms to analyse on a fast computer and about a
/// second on a Pi, and 4 times that is the gap then (never more than 5 s). Frames of the cameras of 12 MP and less take a few milliseconds and see no change. Audit of
/// 2026-12-14, ADR 0055.
pub(super) fn analysis_gap(analysis_ms: f64, pixels: u64) -> Duration {
    // only frames above 16 MP (a debug build, a loaded computer or a slow Pi must not slow the analysis of a planetary camera's frames)
    let wanted = if pixels > 16_000_000 && analysis_ms.is_finite() && analysis_ms > 0.0 { analysis_ms * 4.0 } else { 0.0 };
    Duration::from_millis(100).max(Duration::from_secs_f64(wanted / 1000.0)).min(Duration::from_secs(5))
}

impl Engine {
    /// Focus assist: score about 25 frames a second, summarise each burst of a few seconds as a lucky score with its error, and
    /// publish the history and the peak of its smoothed curve.
    pub(super) fn step_focus(&mut self, frame: &Frame) {
        let noun = self.noun();
        let planet = self.profile == Profile::Planet;
        let Some(f) = self.focus.state.as_mut() else { return };
        let now = Instant::now();
        if now.duration_since(f.last_scored) < Duration::from_millis(40) {
            return;
        }
        f.last_scored = now;
        let sun = self.out.status.sun.as_ref().map(|s| (s.pos.x, s.pos.y, s.radius));
        // the window follows the one Sun model (`status.sun`), frame by frame: after a Go to, a flip or a drift it is where the Sun is; with no Sun
        // known it is the middle of the frame, and it is placed again once the Sun is known
        if sun.is_some() || f.window.is_none() {
            let first = f.window.is_none();
            f.window = Some((skyctl_tracking::focus::Window::new(sun, frame.width, frame.height), sun.is_some()));
            if first { f.burst.clear(); }
        }
        let win = f.window.unwrap().0;
        let mut note = None;
        // a planet is a few tens of pixels across and has no surface texture to score: its own measure finds it in the frame and scores its edge and bands
        let scored = if planet { skyctl_tracking::focus::planet_sharpness(frame) } else { skyctl_tracking::focus::sharpness(frame, win, sun) };
        match scored {
            Some(sc) => {
                f.burst.push(sc);
                f.live = Some(f.live.map_or(sc, |l| 0.7 * l + 0.3 * sc));
            }
            None if planet => note = Some("No planet found in the frame: is it in view, the cap off, and the exposure short enough not to clip it?".into()),
            None if sun.is_some() => note = Some(format!("The {noun} has nothing to judge in the scoring window: is it in view, the cap off and the exposure right?")),
            None => note = Some(format!("Nothing bright to judge: is the {noun} in view and the cap off?")),
        }
        if sun.is_none() && note.is_none() && !planet {
            note = Some(format!("The {noun} is not detected, so the score includes its edge and moves with the {noun}."));
        }
        if now.duration_since(f.burst_started) >= FOCUS_BURST {
            if let Some((l, e)) = skyctl_tracking::focus::lucky_score(&f.burst) {
                let t = now.duration_since(f.started).as_secs_f64();
                // the error of one burst leaves out the seeing between bursts, which is several times larger: show the larger of the two
                let mut scores: Vec<f64> = f.history.iter().map(|h| h[1]).collect();
                scores.push(l);
                f.history.push([t, l, e.max(skyctl_tracking::focus::between_burst_noise(&scores))]);
                if f.history.len() > 400 {
                    f.history.remove(0);
                }
            }
            f.burst.clear();
            f.burst_started = now;
        }
        let last = f.history.last().copied();
        let peak = skyctl_tracking::focus::peak(&f.history);
        let t_now = now.duration_since(f.started).as_secs_f64();
        let skip = f.history.len().saturating_sub(90);
        self.out.status.focus = FocusStatus {
            enabled: true,
            live: f.live,
            lucky: last.map(|h| h[1]),
            lucky_err: last.map(|h| h[2]),
            best: peak.map(|p| p.1),
            best_err: peak.map(|p| p.2),
            best_age_s: peak.map(|p| t_now - f.history[p.0][0]),
            history: f.history[skip..].to_vec(),
            note,
        };
    }

    pub(super) fn on_frame(&mut self, frame: Frame) {
        let t = self.now();
        self.on_frame_inner(frame);
        self.cam.last_frame_work = t.elapsed();
    }

    pub(super) fn on_frame_inner(&mut self, frame: Frame) {
        // a frame that saw the filter wheel move is shown, but it is not recorded, saved or scored
        let spoiled = self.wheel_spoils(&frame, self.cam.expose_pending);
        self.wheel.spoiled = spoiled;
        if !spoiled {
            self.step_focus(&frame);
            self.step_collim(&frame);
            self.refocus_sample(&frame);
        } else if let Some(f) = self.focus.state.as_mut() {
            f.burst.clear(); // a burst holds one filter only
            f.burst_started = Instant::now();
        }
        let now = self.now();
        let t_frame = now;
        let ema = |old: f64, new: f64| if old == 0.0 { new } else { 0.95 * old + 0.05 * new };
        if let Some(prev) = self.cam.last_frame_at.replace(now) {
            let gap = now.duration_since(prev).as_secs_f64();
            // a stall: far longer than the frames usually take. Logged with what the machine was doing, so a stall can be traced to
            // a cause (memory, the disk writer, another program) afterwards; at most once a second
            if self.cam.fps_ema > 1.0 && gap > (8.0 / self.cam.fps_ema).max(0.25) && self.cam.last_gap_event.map_or(true, |t| t.elapsed() > Duration::from_secs(1)) {
                self.cam.last_gap_event = Some(now);
                let load1 = std::fs::read_to_string("/proc/loadavg").ok().and_then(|t| t.split_whitespace().next().and_then(|v| v.parse::<f64>().ok()));
                let c = &self.out.status.capture;
                self.event("frame_gap", json!({ "gap_s": (gap * 1000.0).round() / 1000.0, "usual_s": (1000.0 / self.cam.fps_ema).round() / 1000.0, "capture": c.state, "burst": c.burst,
                    "prev_frame_work_ms": (self.cam.last_frame_work.as_secs_f64() * 1000.0).round(), "waiting_for_camera_ms": ((gap - self.cam.last_frame_work.as_secs_f64()).max(0.0) * 1000.0).round(),
                    "buffer_queued": c.buffer_queued, "disk_mb_s": c.disk_mb_s, "ram_available_mb": mem_available_mb(), "memory": memory_state(), "load1": load1, "log_lines_dropped": self.hk.alog.dropped() }));
            }
        }
        // frames counted over a window of time, not an average of 1 / gap (ratemeter.rs, issue 429)
        self.cam.fps_ema = self.cam.rate_meter.frame(now);
        // Analysis (statistics, histogram, Sun location, tracking) runs at ~10 Hz regardless of the camera's
        // frame rate: it is far more than guiding needs, and it keeps fast cameras free for recording.
        let mut mean = self.cam.last_mean;
        // A triggered exposure is always analysed: there is no next frame, and this block is what keeps it (Save, Plate solve) and measures it.
        let triggered = self.cam.expose_pending && !spoiled;
        if triggered || now.duration_since(self.cam.last_analysis) >= analysis_gap(self.out.status.perf.analysis_ms, frame.width as u64 * frame.height as u64) {
            self.cam.last_analysis = now;
            let t_an = self.now();
            let t_st = self.now();
            let fs = frame.stats(HIST_BINS);
            self.out.status.perf.stats_ms = ema(self.out.status.perf.stats_ms, t_st.elapsed().as_secs_f64() * 1000.0);
            mean = fs.mean;
            self.cam.last_mean = mean;
            let refresh_temp = self.cam.last_temp.elapsed() > Duration::from_secs(3);
            if refresh_temp {
                self.cam.last_temp = now;
            }
            let temp = if refresh_temp { self.cam.camera.temperature_c() } else { None };
            if let Some(c) = self.out.status.camera.as_mut() {
                c.width = frame.width;
                c.height = frame.height;
                c.frames += 1;
                c.bits = (frame.format.bytes_per_pixel() * 8) as u32;
                c.mean = mean;
                c.saturated = fs.channels.as_ref().map_or(fs.saturated, |ch| ch.saturated.iter().cloned().fold(fs.saturated, f64::max));
                c.peak = fs.peak;
                c.histogram = fs.histogram;
                c.histogram_rgb = fs.channels.as_ref().map(|ch| ch.histogram.clone());
                c.saturated_rgb = fs.channels.as_ref().map(|ch| ch.saturated);
                if refresh_temp {
                    c.temperature_c = temp;
                }
            }
            if refresh_temp {
                self.refresh_cooler();
            }
            // In a lane recording only the reference lane (the shortest exposure that is not coronagraph-masked) shows the
            // disc properly. The long prominence frames are saturated: measuring the Sun on them gives a wrong circle, which
            // then drives the mask and a false "tracking lost". Other lanes keep the last measurement and are not analysed.
            let sparse = matches!(&self.capture.job, Job::Capture(j) if j.lanes.is_some());
            let drift = self.guide.drift_model.drift();
            if let GuideState::Guiding(g) = &mut self.guide.state { g.set_sparse(sparse); g.set_drift(drift); }
            let analyse = match &self.capture.job {
                Job::Capture(j) => j.turn_began.is_none() && j.turn_skip == 0 && j.lanes.as_ref().map_or(true, |l| l.skip == 0 && l.current == reference_lane(&l.specs)),
                _ => true,
            };
            if !analyse {
                self.out.status.perf.analysis_ms = ema(self.out.status.perf.analysis_ms, t_an.elapsed().as_secs_f64() * 1000.0);
            }
            // The tracker measures the Sun on every analysis once it runs; the detector is then only needed when the tracker fails (it is
            // asked for then, see `step_tracking`) and now and then to keep the radius estimate current. Running both every time
            // doubled the work of the engine thread.
            let tracker_on = self.sun.tracker.as_ref().is_some_and(|t| t.mode() != "anchor");
            self.cam.analysis_n = self.cam.analysis_n.wrapping_add(1);
            self.observe_guide_cadence();
            let need_detect = analyse && !matches!(self.profile, Profile::DeepSky | Profile::Other) && (!tracker_on || self.cam.analysis_n % 20 == 0);
            let hint = self.radius_hint();
            let t_loc = self.now();
            let sun = if need_detect { detect_target(self.profile, &frame, hint, self.sun.expected_radius, if self.sun.held || self.cam.analysis_n % 10 == 0 { None } else { self.out.status.sun.as_ref() }) } else { None };
            if let Some(l) = sun.as_ref() { self.eclipse.last_detect = Some((self.now(), l.partial, l.radius, false)); }
            if need_detect {
                self.out.status.perf.locate_ms = ema(self.out.status.perf.locate_ms, t_loc.elapsed().as_secs_f64() * 1000.0);
            }
            // the detector's fit of a disc the frame does not cut (the Moon across the Sun, the Moon's phase) corrects a tracker that has been drawn
            // to the bite or the terminator instead (the tracker fits one circle to all the edge points and the bite's can win once it is deep)
            if let (true, Some(l)) = (tracker_on, sun.as_ref()) {
                let inside = l.pos.x - l.radius > 0.0 && l.pos.y - l.radius > 0.0 && l.pos.x + l.radius < frame.width as f64 && l.pos.y + l.radius < frame.height as f64;
                if l.partial && l.radius_from_optics == Some(true) && inside {
                    let off = self.sun.tracker.as_ref().filter(|t| matches!(t.mode(), "limb" | "sun_disc")).map(|t| (t.position().pos - l.pos).len());
                    if off.is_some_and(|o| o > 0.04 * l.radius) {
                        if let Some(t) = self.sun.tracker.as_mut() { t.reseed(l.pos, l.radius); }
                        self.event("tracker_reseeded", json!({ "off_px": off, "to": [l.pos.x, l.pos.y] }));
                    }
                }
            }
            // the Moon's disc across the Sun: fitted twice a second, whether or not the detector ran
            if analyse && self.eclipse.last_occluder_fit.elapsed() >= Duration::from_millis(500) {
                self.eclipse.last_occluder_fit = self.now();
                self.update_occluder(&frame, sun.as_ref(), now);
            }
            if analyse {
                if need_detect {
                    // a picture with no Sun in it gives limb fits of noise: nothing is learned from them, and the ones already kept are dropped
                    if self.sun.dark_now { self.sun.radius_samples.clear(); }
                    if Self::may_learn_radius(self.sun.dark_now, sun.as_ref()) { self.learn_radius(sun.as_ref()); }
                }
                // ONE model of where the Sun is: the tracker's measurement feeds it while tracking (known radius, robust fit),
                // the detector otherwise. The Sun outline, the tracking circle, the coronagraph mask and the guider all use it.
                if !tracker_on {
                    self.feed_sun_model(sun, now, (frame.width, frame.height));
                }
                // darkness: much less light than the last minute or so, with the exposure unchanged
                // (a few seconds after an exposure change are not judged: the frames in flight were taken with the old setting)
                let settled = self.sun.last_exposure_change.elapsed() > Duration::from_secs(5);
                let sens = self.sensitivity();
                // A planet is a few tens of pixels in a dark sky: the mean of the frame is the sky, not the planet, and does not follow the exposure
                // (the black level and the noise do not scale with it), so the light-level test called a planet frame dark whenever the exposure
                // had changed (the 2026-12-06 Saturn session). The locator's own gate (8 sigma above the sky) is the judge there.
                // How much of the frame the target's disc covers now against when the reference light was learned: with only a limb arc in view (the
                // flip's framing of a Sun larger than the frame, centre outside the picture) the frame is dim without being dark (2026-12-18).
                let cov = disc_coverage(self.out.status.sun.map(|s| (s.pos.x, s.pos.y, s.radius)), frame.width as f64, frame.height as f64);
                let cov_ratio = if self.sun.bright_cov > 0.0 { (cov / self.sun.bright_cov).clamp(0.02, 1.0) } else { 1.0 };
                let dark = self.profile != Profile::Planet
                    && (picture_is_dark_at(settled, light_expected(self.sun.bright_ref, sens) * cov_ratio, mean, self.sun.dark_now, self.profile.dark_shares()) || hold_dark(self.sun.dark_now, sens, self.sun.dark_sens));
                if dark && !self.sun.dark_now { self.sun.dark_sens = sens; }
                self.sun.dark_now = dark;
                if settled && !dark {
                    // analysis runs at 10 Hz: 0.998 per analysis is about a minute; held per unit of sensitivity
                    let per = mean / sens;
                    self.sun.bright_ref = if self.sun.bright_ref == 0.0 { per } else { 0.998 * self.sun.bright_ref + 0.002 * per };
                    self.sun.bright_cov = if self.sun.bright_cov == 0.0 { cov } else { 0.998 * self.sun.bright_cov + 0.002 * cov };
                }
                let t_tr = self.now();
                self.step_tracking(&frame, now, if tracker_on { None } else { sun }, hint, dark);
                self.out.status.perf.track_ms = ema(self.out.status.perf.track_ms, t_tr.elapsed().as_secs_f64() * 1000.0);
                self.sun.was_analysing = true;
                self.guide.lane_prev = None;
            } else if sparse && matches!(&self.capture.job, Job::Capture(j) if j.lanes.as_ref().is_some_and(|l| l.skip == 0)) && self.sun.model.current().is_some() {
                // A long-exposure lane frame: its disc is saturated, so its position is biased, but it moves with the Sun. Compare it
                // with the previous long-exposure frame and move the Sun model by the difference, so the outline and the coronagraph
                // mask stay on the image between the disc bursts (the scope can slide hundreds of pixels meanwhile).
                if let Some(m) = locate_sun(&frame, self.radius_hint()) {
                    if let Some((t0, p0)) = self.guide.lane_prev {
                        let d = m.pos - p0;
                        if now.duration_since(t0) < Duration::from_millis(1500) && d.len() < 80.0 {
                            self.sun.model.shift(d);
                            if let Some(cur) = self.sun.model.current() {
                                self.out.corona.lock().unwrap().sun = Some((cur.pos.x, cur.pos.y, cur.radius));
                                self.out.status.sun = Some(cur);
                            }
                        }
                    }
                    self.guide.lane_prev = Some((now, m.pos));
                } else {
                    self.guide.lane_prev = None;
                }
                if matches!(self.guide.state, GuideState::Guiding(_)) {
                    if self.sun.was_analysing { self.step_guide(now, GuideInput::Judge); } else { self.step_guide(now, GuideInput::Tick); }
                }
                self.sun.was_analysing = false;
            } else if matches!(self.guide.state, GuideState::Guiding(_)) {
                // Lane recordings measure only the reference lane, in bursts with long gaps. Pulses must still end on time, and
                // the corrections are judged when a burst of measurements ends (their frames then carry the long exposures).
                if self.sun.was_analysing { self.step_guide(now, GuideInput::Judge); } else { self.step_guide(now, GuideInput::Tick); }
                self.sun.was_analysing = false;
            } else {
                self.sun.was_analysing = false;
            }
            self.log_session(&frame, now);
            let t_cl = self.now();
            if !spoiled && (self.cam.last_frame.is_none() || self.cam.manual_exposure || self.cam.last_frame_saved.elapsed() >= Duration::from_millis(500)) { // every exposure in Still mode: Save and Plate solve use the last one
                self.cam.last_frame = Some(frame.clone());
                self.cam.last_frame_saved = self.now();
            }
            self.out.status.perf.clone_ms = ema(self.out.status.perf.clone_ms, t_cl.elapsed().as_secs_f64() * 1000.0);
            self.out.status.perf.analysis_ms = ema(self.out.status.perf.analysis_ms, t_an.elapsed().as_secs_f64() * 1000.0);
        }
        if let Some(c) = self.out.status.camera.as_mut() {
            c.fps = self.cam.fps_ema;
        }
        // A single exposure is shown whether or not anybody watches now: there is no next frame, and whoever looks later (the picture, /snapshot.jpg,
        // the star zoom) would otherwise see the picture before it
        if self.cam.manual_exposure || (self.cam.last_preview.elapsed() >= Duration::from_millis(66) && self.out.demand.wanted()) {
            self.cam.last_preview = now;
            let _ = self.out.preview_tx.try_send(frame.clone());
        }
        // The frame is moved (not copied) into the recording path.
        let t_job = self.now();
        // a recording judges a spoiled frame itself (it waits for the wheel there); everything else waits for the next frame
        if !spoiled || matches!(self.capture.job, Job::Capture(_)) {
            self.step_job(frame, mean);
        }
        self.out.status.perf.job_ms = ema(self.out.status.perf.job_ms, t_job.elapsed().as_secs_f64() * 1000.0);
        if self.hk.last_publish.elapsed() >= Duration::from_millis(150) {
            let t_pub = self.now();
            self.publish();
            self.out.status.perf.publish_ms = ema(self.out.status.perf.publish_ms, t_pub.elapsed().as_secs_f64() * 1000.0);
        }
        self.out.status.perf.frame_ms = ema(self.out.status.perf.frame_ms, t_frame.elapsed().as_secs_f64() * 1000.0);
    }
}
