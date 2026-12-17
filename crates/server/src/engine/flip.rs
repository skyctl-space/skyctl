use super::*;

/// A meridian flip assist in progress: GoTo to the recorded pointing, then re-centre the Sun where it was.
pub(super) struct FlipState {
    pub(super) started: Instant,
    pub(super) pre: Value,
    pub(super) moved: bool,
    pub(super) last_check: Instant,
    pub(super) slew_done_at: Option<Instant>,
    pub(super) slew_s: Option<f64>,
    pub(super) phase: &'static str,
    /// Image position to centre on and whether the image turned over, once known.
    pub(super) centre: Option<((f64, f64), bool)>,
    pub(super) good_since: Option<Instant>,
    /// Guiding was running when the flip started: calibrate again afterwards (the axes may now point the other way).
    pub(super) was_guiding: bool,
    pub(super) cal_gen: u32,
    /// The tracking rate to restore after the turn: the target's (solar for the Sun, lunar for the Moon, sidereal for a planet).
    pub(super) rate: TrackingRate,
    /// The mount's own hour angle (hours) when the GoTo was sent, if it reports where it points.
    pub(super) mount_ha_h: Option<f64>,
    /// Whether the mount turned over, and how that is known: "the picture" (the target was measured after the slew) or "assumed" (it could not be
    /// seen, and a mount past its meridian that is sent to where it already points turns over).
    pub(super) turned: Option<(bool, &'static str)>,
    /// The calibration generation when the flip started: a recalibration during the flip replaces the stored calibration, which then needs no turning.
    pub(super) cal_gen0: u32,
    /// Since when the target has not been in view (after the slew), to stop waiting for it.
    pub(super) not_in_view_since: Option<Instant>,
    pub(super) flags_before: Option<String>,
    /// Started by the automatic flip (which tries again when the mount did not turn over).
    pub(super) auto: bool,
    /// Where the flip sent the mount (RA hours, Dec degrees): the search goes round it and, when it finds nothing, the mount is sent back to it.
    pub(super) sent: (f64, f64),
    /// The search for the target when it is not in view after the slew (ADR 0047, point 6), while it runs.
    pub(super) search: Option<FlipSearch>,
    /// What the search did, for the record of the flip: steps looked at and where it found the target (offset from `sent`, degrees), if it did.
    pub(super) searched: Option<Value>,
}

pub(super) struct FlipSearch {
    pub(super) steps: Vec<(f64, f64)>,
    /// The step the mount is at or going to (None before the first look).
    pub(super) i: Option<usize>,
    /// Whether the mount is still slewing to that step (else it is waiting for the tracker).
    pub(super) slewing: bool,
    pub(super) moved: bool,
    pub(super) since: Instant,
    pub(super) seen_since: Option<Instant>,
    pub(super) state_errors: u32,
    /// When the search began (for `FLIP_SEARCH_TOTAL_S`).
    pub(super) started: Instant,
    /// Since when the picture has been dark without a break (for `FLIP_SEARCH_DARK_S`); None while it is lit.
    pub(super) dark_since: Option<Instant>,
    /// Set when the search has given up: the result to finish the flip with once the mount is back at the aim (it was sent there) and tracking again.
    pub(super) giving_up: Option<String>,
    /// The dark floor (the lowest frame mean at any look), the highest mean at the current look, the looks that showed light and whether any did
    /// (`flipsearch`: a sighting is light over 1.5 times the floor; before one, a dark picture never stops the search).
    pub(super) floor: Option<f64>,
    pub(super) look_max: f64,
    pub(super) evidence: Vec<((f64, f64), f64)>,
    pub(super) sighted: bool,
    /// The distance of the axis looks, for the status, and how far from the middle of the frame the Sun's centre can be and a look still sees its limb.
    pub(super) step_deg: f64,
    pub(super) reach_deg: f64,
}

pub(super) const FLIP_SEARCH_AFTER_S: u64 = 8;

/// How long after a flip that turned the mount over its new side's pointing offset is learned as soon as the target is steady in view (the same ten minutes as the prompt).
pub(super) const FLIP_LEARN_WINDOW_S: u64 = 600;

/// The most time the whole search for the target may take, from its first look (ADR 0047, addendum 2026-12-15). The spiral has about 80 looks, each a
/// short slew and `FLIP_SEARCH_WAIT_S`: about 10 minutes at the slowest; past it the search gives up and the mount goes back to the aim.
pub(super) const FLIP_SEARCH_TOTAL_S: u64 = 600;

/// The most time the picture may stay dark, without a break, AFTER the target was sighted before the search gives up: a cloud has covered it (a break
/// of light starts the count again). Before a sighting a dark picture is the normal state of the search and stops nothing (ADR 0047, addendum 2026-12-15).
pub(super) const FLIP_SEARCH_DARK_S: u64 = 180;

/// How long the search waits at each step for the tracker to find the target.
pub(super) const FLIP_SEARCH_WAIT_S: u64 = 3;

/// The target must stay in view this long at a step to count as found.
pub(super) const FLIP_SEARCH_CONFIRM_S: u64 = 2;

pub(super) const FLIP_NOT_IN_VIEW_S: u64 = 20;

/// An automatic flip that did not turn the mount over tries again this much later, up to `FLIP_ATTEMPTS` times in all.
pub(super) const FLIP_RETRY_S: u64 = 120;

pub(super) const FLIP_ATTEMPTS: u32 = 3;

impl Engine {
    /// False for a mount known to be at home or parked ([`crate::calstore::side_can_be_judged`]); true when it does not say.
    pub(super) fn mount_side_can_be_judged(&self) -> bool {
        self.out.status.mount.as_ref().is_none_or(|m| crate::calstore::side_can_be_judged(m.at_home, matches!(m.park, Some(ParkState::Parked))))
    }

    /// Unattended flip: shortly before the meridian record the pointing and the Sun's place, after it (or as soon as the
    /// mount stops tracking by itself) stop the capture, send the mount to the recorded position and re-centre.
    pub(super) fn step_auto_flip(&mut self) {
        if !self.flip.auto.enabled || self.flip.last_auto_check.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.flip.last_auto_check = self.now();
        // The MOUNT's own hour angle decides (a Sun larger than the frame is framed by its limb, so the mount can point minutes away from the Sun's
        // centre, and it is the mount that stops tracking and flips at its meridian); the Sun's, when the mount does not say where it points.
        // (a mount that has not been read yet is waited for: the position cannot be recorded without it either)
        if self.mnt.pointing.is_none() { return; }
        let Some(mins) = self.mount_meridian().map(|v| v.1).or_else(|| self.out.status.flip_target.as_ref().map(|k| k.minutes_to_meridian)) else { return };
        if self.flip.state.is_some() {
            self.flip.started_at = Some(self.flip.started_at.unwrap_or_else(Instant::now));
        }
        // while the mount turns over and for 10 minutes after, its hour angle is not trusted to say that a new crossing is coming or that the
        // flip is late (the retries of a flip that did not turn the mount over are not affected)
        let just_flipped = self.flip.state.is_some() || self.flip.started_at.is_some_and(|t| t.elapsed() < Duration::from_secs(600));
        if mins > self.flip.auto.record_min + 30.0 && !just_flipped {
            self.flip.auto_done = false; // a new crossing is coming
            self.flip.auto_late = false;
            self.flip.auto_pre = None;
            self.flip.auto_attempts = 0;
            self.flip.auto_not_before = None;
            return;
        }
        if self.flip.auto_not_before.is_some_and(|t| self.now() < t) {
            return; // waiting to try again after a flip that did not turn the mount over
        }
        // Switched on after the moment to flip, with no position recorded before it: the mount cannot be told which side of the pier it is on
        // (the same sky position reads the same either way), so a flip now could turn a mount that is already flipped back again.
        // A mount at home or parked is not judged (ADR 0037): its hour angle says nothing about the side, so there is nothing to be late for. It is
        // judged the moment it leaves, before anything below could record a position.
        if self.flip.auto_pre.is_none() && mins < -self.flip.auto.flip_min && !self.flip.auto_late && !self.flip.auto_done && !just_flipped && self.mount_side_can_be_judged() {
            self.flip.auto_late = true;
            self.event("auto_flip_late", json!({ "minutes_to_meridian": mins, "flip_min": self.flip.auto.flip_min }));
            log::info!("auto flip: switched on {:.0} min after the meridian with nothing recorded: no flip this crossing", -mins);
        }
        if self.flip.auto_late || self.flip.auto_done || !self.mnt.mount.connected() || self.flip.state.is_some() || self.goto.state.is_some() || mins < -90.0 {
            return;
        }
        let now_unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        if self.flip.auto_pre.is_none() && mins <= self.flip.auto.record_min && self.mnt.tracking && self.out.status.sun.is_some() {
            match self.snapshot_pre(now_unix) {
                Ok(pre) => {
                    log::info!("auto flip: recorded the position {mins:.1} min before the meridian");
                    self.event("auto_flip_recorded", json!({ "minutes_to_meridian": mins, "pre": pre }));
                    self.flip.auto_pre = Some(pre);
                }
                Err(e) => {
                    // say so (once in a while): this failing silently is what left the first real flip without a recorded position
                    if self.flip.last_auto_warn.map_or(true, |t| t.elapsed() > Duration::from_secs(30)) {
                        self.flip.last_auto_warn = Some(self.now());
                        log::warn!("auto flip: cannot record the position: {e}");
                        self.event("auto_flip_record_failed", json!({ "why": e, "minutes_to_meridian": mins }));
                        self.out.status.error = Some(crate::msg::keyed("error.automatic_meridian_flip_cannot_record_the", &[("e", e.to_string())]));
                    }
                }
            }
        }
        let stopped_by_mount = mins <= 0.0 && !self.mnt.tracking && self.flip.auto_pre.is_some();
        if !(mins <= -self.flip.auto.flip_min || stopped_by_mount) {
            return;
        }
        if !matches!(self.capture.job, Job::Idle) {
            // pause the recording: it starts again by itself once the flip is done
            if matches!(self.capture.job, Job::Capture(_)) && self.flip.resume_after_flip.is_none() {
                // the burst that is cut off stays as it is, the numbering carries on after it and the name does not change (no "-after-flip")
                if let Some((spec, mut start)) = self.continuation() {
                    start.after = "flip";
                    self.flip.resume_after_flip = Some((spec, start));
                }
            }
            self.abort_job("paused for the automatic meridian flip");
        }
        if self.require_idle().is_err() {
            return; // still writing the buffered frames: try again next second
        }
        let restore = self.flip.auto_pre.is_some();
        if let Some(pre) = self.flip.auto_pre.clone() {
            self.flip.last_flip = Some(json!({ "pre": pre }));
        }
        self.flip.is_auto = true;
        self.flip.started_at = Some(self.now());
        self.flip.auto_attempts += 1;
        let attempt = self.flip.auto_attempts;
        match self.handle(Command::StartFlip { record_only: false, restore }) {
            Ok(_) => {
                log::info!("auto flip: started {mins:.1} min past the mount's meridian (try {attempt})");
                self.event("auto_flip_started", json!({ "mount_min_to_meridian": mins, "attempt": attempt }));
            }
            Err(e) => self.out.status.error = Some(crate::msg::keyed("error.automatic_meridian_flip", &[("e", e.to_string())])),
        }
        self.flip.is_auto = false;
        self.flip.auto_done = true;
        self.publish();
    }

    pub(super) fn cancel_flip(&mut self, why: &str) {
        self.flip.resume_after_flip = None;
        self.plan.resume_at = None;
        if self.flip.state.take().is_some() {
            self.out.status.flip = None;
            if let Some(l) = self.flip.last_flip.as_mut() {
                l["result"] = json!(format!("cancelled: {why}"));
            }
        }
    }

    /// The flip whose turn-over a recording made now should undo (issue #81), while its option is on.
    pub(super) fn recording_flip_rotation(&self) -> Option<FlipRotation> {
        if self.flip.rotate_recordings { self.flip.rotation } else { None }
    }

    pub(super) fn finish_flip(&mut self, result: String, post_error_px: Option<f64>) {
        let mut retry = false;
        let mut gave_up = false;
        let dec_pier = self.mnt.mount.dec_guide_follows_pier();
        self.forget_search_radius();
        if let Some(f) = self.flip.state.take() {
            let total = f.started.elapsed().as_secs_f64();
            let turned = f.turned.or(f.centre.map(|c| (c.1, "the picture")));
            // The image turned with the mount: so did the long-term drift, the mask and the guiding calibration. The guider of this flip held a turned
            // copy; the stored one is turned here unless a recalibration during the flip replaced it.
            let mut cal_txt = "the guiding calibration is unchanged".to_string();
            if turned.is_some_and(|t| t.0) {
                self.sun.model.flipped();
                self.eclipse.occluder.flipped();
                if self.guide.cal_generation != f.cal_gen0 {
                    cal_txt = "the guiding calibration was measured again".into();
                } else if let Some(c) = self.guide.calibration.and_then(|c| skyctl_tracking::flip::flipped_calibration(&c, dec_pier)) {
                    self.guide.calibration = Some(c);
                    self.guide.cal_restored_from = None;
                    self.guide.cal_side = Some(if f.mount_ha_h.unwrap_or(0.0) > 0.0 { crate::calstore::Side::West } else { crate::calstore::Side::East });
                    cal_txt = if dec_pier { "the guiding calibration was turned over (the right ascension direction reversed; this mount's declination command already follows the pier)" } else { "the guiding calibration was turned over (both directions reversed)" }.into();
                    // saved over the file with the side the mount is on now: the flip is only ever started past the meridian to turn over, so after
                    // it the mount is on the west side (before it, east); a restart then finds this one and not the pre-flip one (issue #304)
                    if let Some(ctx) = self.cal_context() {
                        let side = if f.mount_ha_h.unwrap_or(0.0) > 0.0 { crate::calstore::Side::West } else { crate::calstore::Side::East };
                        if let Err(e) = crate::calstore::save(self.storage.config_file(), &ctx, &c, chrono::Utc::now().timestamp(), Some(side)) { log::warn!("the turned-over guiding calibration was not saved: {e}"); }
                        self.guide.cal_restore_tried = Some(ctx);
                    }
                } else {
                    cal_txt = "there is no guiding calibration: calibrate before guiding".into();
                }
            }
            let turned_txt = match turned {
                Some((true, "the picture")) => "the mount turned over (the picture rotated 180 degrees)",
                Some((true, _)) => "the mount turned over (assumed: it was past its meridian, and the picture could not be checked)",
                Some((false, _)) => "the mount did NOT turn over",
                None => "whether the mount turned over is not known",
            };
            let summary = format!("{turned_txt}; {cal_txt}");
            let flags_after = self.mnt.mount.raw_flags();
            let attempt = if f.auto { self.flip.auto_attempts.max(1) } else { 1 };
            let finished_unix = chrono::Utc::now().timestamp();
            // Issue #81: a flip that turned the mount over toggles whether what is recorded next is turned back
            // 180 degrees, so a session keeps one orientation. The options gate the turning, not the toggle: a
            // second turned-over flip puts the raw picture back as it was, rotation or not.
            if turned.is_some_and(|t| t.0) {
                self.flip.rotation = match self.flip.rotation {
                    Some(_) => None,
                    None => Some(FlipRotation { flip_unix: finished_unix, turned_over_from: turned.unwrap().1 }),
                };
            }
            // Where the object was framed before the flip, in picture coordinates: the mirror of the recorded place when the mount turned over
            // (the picture turned half a turn), else the same place. The page draws a ring there when the flip gave up.
            let framing = {
                let g = |k: &str| f.pre.get(k).and_then(|v| v.as_f64());
                match (g("sun_x"), g("sun_y"), g("frame_w"), g("frame_h")) {
                    (Some(x), Some(y), Some(w), Some(h)) => {
                        let over = turned.is_some_and(|t| t.0);
                        let (fx, fy) = match f.centre { Some((c, _)) => c, None if over => { let p = skyctl_tracking::flip::flipped_position(Vec2::new(x, y), w, h); (p.x, p.y) } None => (x, y) };
                        json!({ "x": fx, "y": fy, "frame_w": w, "frame_h": h, "turned_over": over })
                    }
                    _ => Value::Null,
                }
            };
            let rec = json!({ "finished_unix": finished_unix, "pre": f.pre, "slew_s": f.slew_s, "total_s": total, "image_turned_over": f.centre.map(|c| c.1), "turned_over": turned.map(|t| t.0), "turned_over_from": turned.map(|t| t.1),
                "flip_rotation": self.flip.rotation.map(|r| r.sidecar()),
                "calibration": cal_txt, "summary": summary, "target_px": f.centre.map(|c| c.0), "post_error_px": post_error_px, "result": result,
                "ended_in": f.phase, "framing": framing, "mount_flags_before": f.flags_before, "mount_flags_after": flags_after, "mount_hour_angle_h": f.mount_ha_h, "attempt": attempt, "search": f.searched });
            let _ = crate::config::set(self.storage.config_file(), "last_flip", rec.clone());
            self.event("flip_done", rec.clone());
            // the chip that asks the owner to centre the object is the LAST resort: a flip that centred it by itself ("done") is learned from
            // automatically within seconds, so the chip is only for a flip that did not
            if !result.starts_with("done") { self.arm_pointing_prompt(); }
            self.flip.last_flip = Some(rec);
            self.flip.summary = Some(summary.clone());
            if turned.is_some_and(|t| t.0) {
                self.flip.learn = self.pointing_side().map(|side| (self.now() + Duration::from_secs(FLIP_LEARN_WINDOW_S), side, finished_unix));
                self.flip.learn_since = None;
            }
            if f.auto && turned.is_some_and(|t| !t.0) {
                if self.flip.auto_attempts < FLIP_ATTEMPTS {
                    retry = true;
                    self.flip.auto_done = false;
                    self.flip.auto_not_before = Some(self.now() + Duration::from_secs(FLIP_RETRY_S));
                    self.notice_key("warning", "notice.meridian_flip_retry", &[("try", self.flip.auto_attempts.to_string()), ("tries", FLIP_ATTEMPTS.to_string()), ("minutes", (FLIP_RETRY_S / 60).to_string())]);
                } else {
                    gave_up = true;
                    self.notice_key("error", "notice.the_meridian_flip_did_not_turn", &[("FLIP_ATTEMPTS", FLIP_ATTEMPTS.to_string())]);
                }
            } else if result.starts_with("done") {
                self.notice_key("info", "notice.meridian_flip_done", &[("summary", summary.to_string())]);
            } else {
                self.notice_key("warning", "notice.meridian_flip_afterwards", &[("result", result.to_string()), ("summary", summary.to_string())]);
            }
        }
        self.out.status.flip = None;
        if retry { return; } // the recording stays paused until the flip works
        if self.flip.resume_after_flip.is_some() {
            if !gave_up && self.flip.last_flip.as_ref().and_then(|l| l.get("result")).and_then(|r| r.as_str()).is_some_and(|r| r.starts_with("done")) {
                self.plan.resume_at = Some(self.now() + Duration::from_secs(5)); // let the mount and guiding settle first
            } else {
                self.flip.resume_after_flip = None;
                self.out.status.error = Some(crate::msg::keyed("error.the_meridian_flip_did_not_finish", &[("noun", self.noun_term())]));
            }
        }
    }

    /// A look of a search can show only a sliver of limb, whose free fit has any radius (341 or 430 px for a 298 px disc). Learned, it stays the radius to
    /// expect once the search has found the target, and the whole disc is then taken for an occulted one and never fitted again. So what was learned during
    /// a search is forgotten when it ends; the looks themselves go on using it.
    pub(super) fn forget_search_radius(&mut self) {
        let Some(before) = self.flip.radius_before_search.take() else { return };
        self.sun.measured_radius = before;
        self.sun.radius_samples.clear();
        self.sun.radius_agree = 0;
    }

    /// Follows a flip assist: slew, solar tracking back on, then centre the Sun at its pre-flip place.
    pub(super) fn step_flip(&mut self) {
        let dec_pier = self.mnt.mount.dec_guide_follows_pier();
        let noun = self.noun();
        let gp = self.effective_guide_params();
        let in_view = self.target_in_view();
        let region = self.region_geometry();
        if let Some(v) = self.flip.sight_event.take() { self.event("flip_search_sighted", v); }
        let noun_term = self.noun_term();
        let plan_inputs = self.flip.state.as_ref().filter(|f| f.phase == "settling" && f.search.is_none()).map(|_| self.flip_search_plan());
        let test_level = self.flip.test_level;
        let level_now = test_level.unwrap_or(self.cam.last_mean);
        let hold_until_sighted = self.flip.test_hold_until_sighted;
        let Some(f) = self.flip.state.as_mut() else { return };
        if f.last_check.elapsed() < Duration::from_secs(1) {
            return;
        }
        f.last_check = Instant::now();
        let elapsed = f.started.elapsed();
        let detail = f.search.as_ref().map(|q| format!("step {} of {}", q.i.map_or(0, |i| i + 1), q.steps.len())).unwrap_or_default();
        let search = f.search.as_ref().map(|q| {
            let r = |v: f64| (v * 1000.0).round() / 1000.0;
            FlipSearchStatus {
                look: q.i.map_or(0, |i| i as u32 + 1), of: q.steps.len() as u32,
                step_deg: q.step_deg, radius_deg: crate::pointing::SEARCH_RADIUS_DEG,
                radius_deg_now: q.i.and_then(|i| q.steps.get(i)).map(|p| r((p.0 * p.0 + p.1 * p.1).sqrt())),
                offsets: q.steps.iter().map(|p| [r(p.0), r(p.1)]).collect(),
            }
        });
        self.out.status.flip = Some(FlipStatus { phase: f.phase, elapsed_s: elapsed.as_secs_f64(), detail, auto: f.auto, guiding_was_on: f.was_guiding, search });
        if elapsed > Duration::from_secs(1500) {
            let _ = self.send_our_stop(); // the move was ours: stop it, and confirm the stop, before the flip is forgotten
            self.finish_flip("gave up after 25 minutes".into(), None);
            self.out.status.error = Some(crate::msg::keyed("error.meridian_flip_assist_timed_out", &[]));
            return;
        }
        match f.phase {
            "slewing" => {
                let Some(mut m) = self.mnt.mount.port() else { return self.finish_flip("the mount disconnected".into(), None) };
                let Ok(st) = m.state() else { return };
                f.moved = f.moved || st.slewing == Some(true);
                if st.slewing == Some(false) && (f.moved || elapsed > Duration::from_secs(8)) {
                    f.slew_s = Some(elapsed.as_secs_f64());
                    f.slew_done_at = Some(Instant::now());
                    let rate = f.rate;
                    let r = m.set_tracking_rate(rate).and_then(|_| m.set_tracking(true));
                    match r {
                        Ok(()) => {
                            self.mnt.tracking = true;
                            self.mnt.rate = rate;
                            self.mnt.rate_source = RateSource::Set;
                            self.mnt.rate_persisted = None; // the record gets the time of now, the same rate or not (#437)
                        }
                        Err(e) => self.out.status.error = Some(format!("flip: arrived, but {} tracking could not be switched on: {e}", rate_word(rate))),
                    }
                    f.phase = "settling";
                }
            }
            "settling" => {
                // let the mount and the image settle, then look for the Sun
                if f.slew_done_at.is_some_and(|t| t.elapsed() >= Duration::from_secs(6)) {
                    let (w, h) = (self.out.status.camera.as_ref().map(|c| c.width as f64).unwrap_or(0.0), self.out.status.camera.as_ref().map(|c| c.height as f64).unwrap_or(0.0));
                    let g = |k: &str| f.pre.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let before = Vec2::new(g("sun_x"), g("sun_y"));
                    if !in_view {
                        // Never act on the model's position from before the slew: it is frozen where the Sun was. If the picture shows nothing
                        // (the pointing is off by more than the field, a dark frame, cloud), stop waiting and say so.
                        let since = *f.not_in_view_since.get_or_insert_with(Instant::now);
                        if f.searched.is_none() && since.elapsed() >= Duration::from_secs(FLIP_SEARCH_AFTER_S) {
                            let (steps, step_deg, reach_deg) = plan_inputs.unwrap_or_else(|| (Vec::new(), 0.0, 0.0));
                            let n = steps.len();
                            self.flip.radius_before_search = Some(self.sun.measured_radius);
                            f.searched = Some(json!({ "looks": 0, "of": n, "found": null }));
                            f.search = Some(FlipSearch { steps, i: None, slewing: false, moved: false, since: Instant::now(), seen_since: None, state_errors: 0, started: Instant::now(), dark_since: None, giving_up: None, floor: None, look_max: 0.0, evidence: Vec::new(), sighted: false, step_deg, reach_deg });
                            f.phase = "searching";
                            let sent = f.sent;
                            self.event("flip_search_started", json!({ "looks": n, "sent": sent }));
                        } else if since.elapsed() >= Duration::from_secs(FLIP_NOT_IN_VIEW_S) && (f.searched.is_some() || self.sun.dark_now) {
                            f.turned = Some((skyctl_tracking::flip::expect_turn_over(f.mount_ha_h.unwrap_or(0.0)), "assumed"));
                            self.finish_flip(format!("the {} is not in view after the flip: put it back in its framing by hand, then press Hold position (the recording was not resumed)", noun), None);
                        }
                    } else if let Some(sun) = self.out.status.sun.as_ref() {
                        f.not_in_view_since = None;
                        if (w - g("frame_w")).abs() > 1.0 || (h - g("frame_h")).abs() > 1.0 {
                            self.finish_flip("the frame size changed since the position was recorded".into(), None);
                        } else {
                            // the optics turn the picture about the middle of the SENSOR: with a region of interest that is not centred the Sun lands
                            // elsewhere than the region's mirror, and that is what it is judged against
                            let region = region.unwrap_or_else(|| skyctl_tracking::flip::RegionGeometry::whole_frame(w, h));
                            let (target, rotated) = skyctl_tracking::flip::choose_target_in_region(before, sun.pos, w, h, &region);
                            let cal = self.guide.calibration.and_then(|c| if rotated { skyctl_tracking::flip::flipped_calibration(&c, dec_pier) } else { Some(c) });
                            f.centre = Some(((target.x, target.y), rotated));
                            f.turned = Some((rotated, "the picture"));
                            match cal {
                                None => self.finish_flip(format!("the mount {} but there is no guiding calibration: frame the {} by hand and calibrate", if rotated { "turned over" } else { "did not turn over" }, noun), None),
                                Some(cal) => {
                                    self.out.status.guiding.target = Some((target.x, target.y));
                                    self.guide.state = GuideState::Guiding(SolarGuider::boxed(target, cal, gp));
                                    self.guide.drift_model.clear();
                                    self.guide.dead = None;
                                    f.phase = "centring";
                                }
                            }
                        }
                    }
                }
            }
            "searching" => {
                // ADR 0047, point 6: the target is not where the flip sent the mount. Look round that place, nearest first, a short slew and a few seconds
                // at each step, until the tracker finds it. STOP ends it (it ends the flip), and so does a mount that stops answering, a limit (the whole search, or
                // the picture dark for too long: `FLIP_SEARCH_TOTAL_S`, `FLIP_SEARCH_DARK_S`) or the radius being used up. A dark picture alone does not stop it.
                let Some(mut fs) = f.search.take() else { return self.finish_flip("the search lost its state".into(), None) };
                let sent = f.sent;
                let rate = f.rate;
                let n = fs.steps.len();
                // A dark picture does not stop a search that has not sighted the target (it is the usual picture when the target is out of the frame):
                // the whole search past `flip_search_limits.0` does, and the picture dark past `.1` once the target was sighted (a cloud).
                if self.sun.dark_now { fs.dark_since.get_or_insert_with(Instant::now); } else { fs.dark_since = None; }
                let (total_limit, dark_limit) = self.flip.search_limits;
                let looks_made = fs.i.map_or(0, |i| i + 1);
                let span = |d: Duration| if d.as_secs() >= 120 { format!("{} minutes", d.as_secs() / 60) } else { format!("{} seconds", d.as_secs()) };
                let why = if fs.giving_up.is_some() { None } else {
                    use crate::flipsearch::Stop;
                    crate::flipsearch::stop_reason(fs.started.elapsed(), total_limit, fs.sighted, fs.dark_since.map(|t| t.elapsed()), dark_limit).map(|r| match r {
                        Stop::Total => ("total", crate::msg::render("flip.search_took_too_long", &[("noun", noun_term.clone()), ("span", span(total_limit)), ("looks", looks_made.to_string()), ("n", n.to_string())])),
                        Stop::Cloud => ("dark", crate::msg::render("flip.search_cloud", &[("noun", noun_term.clone()), ("looks", looks_made.to_string()), ("n", n.to_string())])),
                    })
                };
                if let Some((kind, txt)) = why {
                    f.turned = Some((skyctl_tracking::flip::expect_turn_over(f.mount_ha_h.unwrap_or(0.0)), "assumed"));
                    let looks = fs.i.map_or(0, |i| i + 1);
                    let elapsed_s = fs.started.elapsed().as_secs_f64();
                    fs.giving_up = Some(txt);
                    let Some(mut m) = self.mnt.mount.port() else { return self.finish_flip("the mount disconnected during the search".into(), None) };
                    self.mnt.intent.begin("flip_search", true); // a move of the search, written down before it is sent (intent.rs)
                    if let Err(e) = m.goto_equatorial(sent.0, sent.1) { log::warn!("the flip's search could not send the mount back to the aim: {e}"); }
                    self.mnt.tracking = false;
                    fs.moved = false;
                    fs.since = Instant::now();
                    fs.state_errors = 0;
                    f.search = Some(fs);
                    self.event("flip_search_gave_up", json!({ "why": kind, "looks": looks, "of": n, "elapsed_s": elapsed_s }));
                    return;
                }
                if let Some(res) = fs.giving_up.clone() {
                    // back to the aim: wait for the slew to end (the mount holds there), switch tracking on again, then finish
                    let Some(mut m) = self.mnt.mount.port() else { return self.finish_flip(res, None) };
                    match m.state() {
                        Err(_) => {
                            fs.state_errors += 1;
                            if fs.state_errors > 10 { return self.finish_flip(res, None); }
                        }
                        Ok(st) => {
                            fs.state_errors = 0;
                            fs.moved = fs.moved || st.slewing == Some(true);
                            if st.slewing == Some(false) && (fs.moved || fs.since.elapsed() > Duration::from_secs(8)) {
                                if m.set_tracking_rate(rate).and_then(|_| m.set_tracking(true)).is_ok() { self.mnt.tracking = true; self.mnt.rate = rate; self.mnt.rate_source = RateSource::Set; self.mnt.rate_persisted = None; }
                                return self.finish_flip(res, None);
                            }
                        }
                    }
                    f.search = Some(fs);
                    return;
                }
                let Some(mut m) = self.mnt.mount.port() else { return self.finish_flip("the mount disconnected during the search".into(), None) };
                let at = |steps: &[(f64, f64)], i: usize| crate::pointing::apply(sent, steps[i].0, steps[i].1);
                match fs.i {
                    None => {
                        // the first look
                        let (ra, dec) = at(&fs.steps, 0);
                        self.mnt.intent.begin("flip_search", true); // a move of the search, written down before it is sent (intent.rs)
                        if let Err(e) = m.goto_equatorial(ra, dec) {
                            f.turned = Some((skyctl_tracking::flip::expect_turn_over(f.mount_ha_h.unwrap_or(0.0)), "assumed"));
                            return self.finish_flip(format!("the search for the {noun} could not move the mount: {e}; put it back in its framing by hand, then press Hold position (the recording was not resumed)"), None);
                        }
                        self.mnt.tracking = false;
                        fs.i = Some(0);
                        fs.slewing = true;
                        fs.moved = false;
                        fs.since = Instant::now();
                    }
                    Some(i) if fs.slewing => match m.state() {
                        Err(_) => {
                            fs.state_errors += 1;
                            if fs.state_errors > 10 {
                                f.turned = Some((skyctl_tracking::flip::expect_turn_over(f.mount_ha_h.unwrap_or(0.0)), "assumed"));
                                return self.finish_flip(format!("the mount stopped answering during the search for the {noun}; put it back in its framing by hand, then press Hold position"), None);
                            }
                        }
                        Ok(st) => {
                            fs.state_errors = 0;
                            fs.moved = fs.moved || st.slewing == Some(true);
                            if st.slewing == Some(false) && (fs.moved || fs.since.elapsed() > Duration::from_secs(8)) {
                                let r = m.set_tracking_rate(rate).and_then(|_| m.set_tracking(true));
                                if r.is_ok() { self.mnt.tracking = true; self.mnt.rate = rate; self.mnt.rate_source = RateSource::Set; self.mnt.rate_persisted = None; }
                                fs.slewing = false;
                                fs.since = Instant::now();
                                fs.seen_since = None;
                                fs.look_max = 0.0;
                                let _ = i;
                            }
                        }
                    },
                    Some(i) => {
                        // waiting at a step: found when the tracker holds the target for a moment, else on to the next step
                        fs.look_max = fs.look_max.max(level_now);
                        if in_view && (fs.sighted || !hold_until_sighted) {
                            let t = *fs.seen_since.get_or_insert_with(Instant::now);
                            if t.elapsed() >= Duration::from_secs(FLIP_SEARCH_CONFIRM_S) {
                                let (dra, ddec) = fs.steps[i];
                                f.searched = Some(json!({ "looks": i + 1, "of": n, "found": { "dra_deg": dra, "ddec_deg": ddec } }));
                                f.not_in_view_since = None;
                                f.phase = "settling";
                                f.slew_done_at = Some(Instant::now() - Duration::from_secs(6)); // already settled
                                self.event("flip_search_found", json!({ "look": i + 1, "of": n, "dra_deg": dra, "ddec_deg": ddec }));
                                self.forget_search_radius();
                                return;
                            }
                        } else {
                            fs.seen_since = None;
                            if fs.since.elapsed() >= Duration::from_secs(FLIP_SEARCH_WAIT_S) {
                                // the look is over: the light it showed over the dark floor (the lowest level of any look) says whether the target is near, and the
                                // looks left go toward it; the time the looks took says how many the rest of the time pays for
                                let floor = fs.floor.map_or(fs.look_max, |v| v.min(fs.look_max));
                                fs.floor = Some(floor);
                                if crate::flipsearch::sighted(fs.look_max, floor) {
                                    fs.evidence.push((fs.steps[i], crate::flipsearch::excess(fs.look_max, floor)));
                                    if !fs.sighted { self.flip.sight_event = Some(json!({ "look": i + 1, "of": n, "level": fs.look_max, "floor": floor })); }
                                    fs.sighted = true;
                                    fs.dark_since = None; // a cloud is darkness AFTER the sighting: counted from here
                                    // a sliver of limb is light but no arc for the tracker to fit: look again closer, round the look that saw it, then go on toward it
                                    let extra = crate::flipsearch::refine(fs.reach_deg, fs.steps[i], &fs.steps, crate::pointing::SEARCH_RADIUS_DEG);
                                    let ev = fs.evidence.clone();
                                    crate::flipsearch::reorder_toward(&mut fs.steps[i + 1..], &ev);
                                    for (k, p) in extra.into_iter().enumerate() { fs.steps.insert(i + 1 + k, p); }
                                }
                                if let Some(b) = crate::flipsearch::affordable_looks(self.flip.search_limits.0, fs.started.elapsed(), i + 1) { fs.steps.truncate(b.max(i + 2).min(fs.steps.len())); }
                                let n = fs.steps.len();
                                if i + 1 >= n {
                                    f.searched = Some(json!({ "looks": n, "of": n, "found": null, "sighted": fs.sighted }));
                                    f.turned = Some((skyctl_tracking::flip::expect_turn_over(f.mount_ha_h.unwrap_or(0.0)), "assumed"));
                                    self.mnt.intent.begin("flip_search", true); // a move of the search, written down before it is sent (intent.rs)
                                    let _ = m.goto_equatorial(sent.0, sent.1);
                                    self.event("flip_search_exhausted", json!({ "looks": n, "radius_deg": crate::pointing::SEARCH_RADIUS_DEG, "sighted": fs.sighted }));
                                    let key = if fs.sighted { "flip.search_sighted_not_placed" } else { "flip.search_not_found" };
                                    return self.finish_flip(crate::msg::render(key, &[("noun", noun_term.clone()), ("looks", n.to_string()), ("n", n.to_string())]), None);
                                }
                                let (ra, dec) = at(&fs.steps, i + 1);
                                self.mnt.intent.begin("flip_search", true); // a move of the search, written down before it is sent (intent.rs)
                                if let Err(e) = m.goto_equatorial(ra, dec) {
                                    f.turned = Some((skyctl_tracking::flip::expect_turn_over(f.mount_ha_h.unwrap_or(0.0)), "assumed"));
                                    return self.finish_flip(format!("the search for the {noun} could not move the mount: {e}; put it back in its framing by hand, then press Hold position (the recording was not resumed)"), None);
                                }
                                self.mnt.tracking = false;
                                fs.i = Some(i + 1);
                                fs.slewing = true;
                                fs.moved = false;
                                fs.since = Instant::now();
                            }
                        }
                    }
                }
                if let Some(i) = fs.i { f.searched = Some(json!({ "looks": i + 1, "of": fs.steps.len(), "found": null, "sighted": fs.sighted })); }
                f.search = Some(fs);
            }
            "recalibrating" => {
                // the flip may have swapped the axes: measure them again, then go back to the target
                match &self.guide.state {
                    GuideState::Calibrating(_) => {}
                    _ if self.guide.cal_generation != f.cal_gen => {
                        let (Some(cal), Some((t, _))) = (self.guide.calibration, f.centre) else { return self.finish_flip("recalibrated, but the target is unknown".into(), None) };
                        let target = Vec2::new(t.0, t.1);
                        self.out.status.guiding.target = Some(t);
                        self.guide.state = GuideState::Guiding(SolarGuider::boxed(target, cal, gp));
                        self.guide.drift_model.clear();
                        self.guide.dead = None;
                        f.good_since = None;
                        f.phase = "re-centring";
                    }
                    _ => {
                        self.out.status.error = Some(crate::msg::keyed("error.flip_recalibration_failed_guiding_is_off", &[]));
                        self.finish_flip(format!("the {} is back at its place but the recalibration failed, so guiding is off", self.noun()), None);
                    }
                }
            }
            phase => {
                // centring / re-centring: done when the averaged error stays small for a few seconds
                let small = self.out.status.guiding.error_px.is_some_and(|e| e < (self.guide.params.deadband_px * 2.0).max(4.0));
                if !matches!(self.guide.state, GuideState::Guiding(_)) {
                    return self.finish_flip("guiding stopped during centring".into(), self.out.status.guiding.error_px);
                }
                if in_view {
                    f.not_in_view_since = None;
                } else if f.not_in_view_since.get_or_insert_with(Instant::now).elapsed() >= Duration::from_secs(FLIP_NOT_IN_VIEW_S) {
                    // the Sun was seen after the slew and has gone (cloud, a dark frame): do not guide on the model's memory of it
                    self.stop_guiding_quietly();
                    return self.finish_flip(format!("the {} is not in view any more: put it back in its framing by hand, then press Hold position (the recording was not resumed)", noun), None);
                }
                if small {
                    let t = *f.good_since.get_or_insert_with(Instant::now);
                    if t.elapsed() >= Duration::from_secs(4) {
                        let turned = f.centre.map(|c| c.1).unwrap_or(false);
                        let err = self.out.status.guiding.error_px;
                        if phase == "centring" && f.was_guiding {
                            f.cal_gen = self.guide.cal_generation;
                            f.phase = "recalibrating";
                            self.out.status.guiding.error_px = None;
                            self.begin_calibration();
                            return;
                        }
                        let tail = if f.was_guiding { ", recalibrated and guiding" } else { " and held" };
                        self.finish_flip(format!("done: the image {}, the {} is back at its place{tail}", if turned { "turned over (rotated 180 degrees)" } else { "did not turn over" }, noun), err);
                    }
                } else {
                    f.good_since = None;
                    if elapsed > Duration::from_secs(900) {
                        let e = self.out.status.guiding.error_px;
                        self.finish_flip(format!("could not bring the {} back within the time limit: check the calibration", noun), e);
                    }
                }
            }
        }
    }

    /// The target of a flip: the target's true position now plus the offset of the side the mount is going to (its own, or derived from the side it
    /// is on and the flip jump); `base` (the recorded pointing carried forward, as before) when no offset is known.
    pub(super) fn flip_target_with_offset(&mut self, base: (f64, f64), truth_now: (f64, f64), now_unix: f64) -> ((f64, f64), Option<crate::pointing::Used>) {
        use crate::calstore::Side;
        let Some(cur) = self.pointing_side() else { return (base, None) };
        let new = match cur { Side::East => Side::West, Side::West => Side::East };
        match self.pointing.store.offset_for(new, now_unix as i64) {
            Some(u) => {
                self.pointing.used = Some(u);
                (crate::pointing::apply(truth_now, u.dra_deg, u.ddec_deg), Some(u))
            }
            None => (base, None),
        }
    }

    /// The looks of a flip's search and the distance of its axis looks (`flipsearch`): the frame and the disc in degrees come from the optics (or,
    /// without a focal length, from the disc's radius in pixels when the position was recorded), the first looks from what is known of the error.
    pub(super) fn flip_search_plan(&self) -> (Vec<(f64, f64)>, f64, f64) {
        let pre = self.flip.state.as_ref().map(|f| &f.pre);
        let g = |k: &str| pre.and_then(|p| p.get(k)).and_then(|v| v.as_f64());
        let disc_arcsec = self.out.status.optics.target_radius_arcsec.filter(|r| *r > 0.0);
        let scale = self.out.status.optics.scale_arcsec_per_px.filter(|s| *s > 0.0).or_else(|| disc_arcsec.zip(g("sun_radius")).filter(|(_, px)| *px > 0.0).map(|(a, px)| a / px));
        let frame = scale.zip(g("frame_w")).zip(g("frame_h")).map(|((sc, w), h)| (w * sc / 3600.0, h * sc / 3600.0));
        let geo = crate::flipsearch::Geometry::new(frame, disc_arcsec.map(|a| a / 3600.0));
        let other = self.pointing_side().and_then(|cur| match cur { crate::calstore::Side::East => self.pointing.store.east, crate::calstore::Side::West => self.pointing.store.west }).map(|o| (o.dra_deg, o.ddec_deg));
        // the offset a search found last time counts only for a flip in the same direction (the same side of the meridian)
        let ha = self.flip.state.as_ref().and_then(|f| f.mount_ha_h).unwrap_or(0.0);
        let last = self.flip.last_flip.as_ref().filter(|l| l.get("mount_hour_angle_h").and_then(|v| v.as_f64()).is_some_and(|h| (h > 0.0) == (ha > 0.0)))
            .and_then(|l| l.pointer("/search/found")).and_then(|f| Some((f.get("dra_deg")?.as_f64()?, f.get("ddec_deg")?.as_f64()?)));
        let steps = crate::flipsearch::plan(&geo, crate::pointing::SEARCH_RADIUS_DEG, &crate::flipsearch::priors(other, last));
        (steps, geo.axis_step_deg(crate::pointing::SEARCH_RADIUS_DEG), geo.reach_deg())
    }
}
