//! The star guider's calibration run in the engine (ADR 0083, slice G6): PHD2-style step calibration, with our refusals as a layer around it.
//!
//! The pure sequence is `skyctl_tracking::starcal::StarCalibrator` (RA out and back, a Dec backlash clearing, Dec out and back, the fit and the
//! refusals). This file sends what it asks for: each pulse goes through the star guider's one pulse path (`plan_pulses`, `star_send`, ended and stopped
//! by `step_star_guide`, so a Stop motion, a lost mount or a shutdown end a calibration as they end guiding), and each measurement is a guide frame
//! whose exposure began after the pulse ended and settled. The star's movement is the tracker's offset from the lock position. The result is saved for the guide
//! camera, its optics and the mount, with the side of the pier it was made on (`star_calstore`, ADR 0037); a restart, a flip and a turned camera are
//! judged as the solar guider's calibration is.
//!
//! A calibration is the only time the star guider moves the mount to measure rather than to correct. It never runs during a light frame (this slice
//! has no main camera source). Two attempts and then "the run goes on unguided" is the runner's rule (error-handling.md): it asks twice; this file
//! makes one attempt per request and says why it failed.

use super::star_guide::*;
use super::*;
use crate::calstore::Side;
use skyctl_tracking::starcal::{CalAction, CalAlert, CalAxis, CalMeta, CalParams, StarCalRefusal, StarCalibrator};
use skyctl_tracking::starguide::{StarTracker, TrackParams};

/// A frame is waited for this long after a pulse before the calibration gives up (the star is not coming back to the camera).
const FRAME_WAIT_LIMIT: Duration = Duration::from_secs(30);
/// Looking for the first stars gives up after this long.
const FIND_STARS_LIMIT: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum RunState {
    /// Looking for stars in the guide frames.
    FindStars,
    /// A pulse is being sent (`step_star_guide` ends it).
    Pulsing,
    /// Waiting for a settled frame to measure.
    WantFrame,
}

pub(super) struct CalRun {
    pub(super) cal: StarCalibrator,
    pub(super) tracker: Option<StarTracker>,
    pub(super) state: RunState,
    pub(super) started: Instant,
    pub(super) wait_since: Instant,
    pub(super) dec_deg: f64,
    /// "YYYY-MM-DD HH:MM:SS" UTC, for the guide log.
    pub(super) begins_at: String,
    /// Where the primary star was in the last measured frame (a test hides it).
    #[cfg(test)]
    pub(super) last_primary: Option<skyctl_core::Vec2>,
}

fn refusal_key(r: StarCalRefusal) -> (&'static str, &'static str) {
    match r {
        StarCalRefusal::TooLittleMotion { .. } => ("too_little_motion", "notice.guide.calibration_too_little_motion"),
        StarCalRefusal::NotPerpendicular => ("not_perpendicular", "notice.guide.calibration_not_perpendicular"),
        StarCalRefusal::NotReturned { axis: CalAxis::Ra, .. } => ("not_returned", "notice.guide.calibration_not_returned_ra"),
        StarCalRefusal::NotReturned { axis: CalAxis::Dec, .. } => ("not_returned", "notice.guide.calibration_not_returned_dec"),
        StarCalRefusal::StarLost => ("star_lost", "notice.guide.calibration_star_lost"),
        StarCalRefusal::TooNoisy { .. } => ("too_noisy", "notice.guide.calibration_too_noisy"),
        StarCalRefusal::BadParams => ("bad_params", "notice.guide.calibration_bad_params"),
        StarCalRefusal::Aborted => ("aborted", "notice.guide.calibration_aborted"),
    }
}

/// The status-bar message of each piece of advice (plan stage 3; PHD2 raises an alert and guides on, so these are warnings that say what to do).
pub(super) fn alert_key(a: &CalAlert) -> &'static str {
    match a {
        CalAlert::Steps { .. } => "notice.guide.cal_steps",
        CalAlert::Square { .. } => "notice.guide.cal_square",
        CalAlert::Ratio { .. } => "notice.guide.cal_ratio",
        CalAlert::Changed { .. } => "notice.guide.cal_changed",
        CalAlert::High { .. } => "notice.guide.cal_high",
    }
}

fn angle_deg(v: skyctl_core::Vec2) -> f64 { v.y.atan2(v.x).to_degrees() }

impl Engine {
    /// The camera, optics and mount a star guider calibration belongs to: the guide camera and its guide optics, and the mount.
    pub(super) fn star_cal_context(&self) -> Option<crate::calstore::Context> {
        let g = self.out.status.guide_camera.as_ref()?;
        let mount_info = self.mnt.mount.info()?;
        Some(crate::calstore::Context::new(&g.name, g.focal_mm, g.pixel_um, g.binning, &mount_info))
    }

    pub(super) fn cmd_star_guide_calibrate(&mut self) -> Reply {
        if self.star.active() { return Err(crate::msg::keyed("error.guide.already_running", &[])); }
        if self.guide_cam.open.is_none() {
            self.event("guide_source_unusable", json!({ "reason": "no_guide_camera" }));
            return Err(crate::msg::keyed("error.guide.no_guide_camera", &[]));
        }
        self.require_not_parked()?;
        if !self.mnt.mount.connected() { return Err(crate::msg::keyed("error.no_mount_connected", &[])); }
        self.require_no_field_rotation()?;
        self.require_guide_pulses()?;
        if !self.mnt.tracking { return Err(crate::msg::keyed("error.enable_the_mount_s_sky_tracking", &[])); }
        if !matches!(self.guide.state, GuideState::Off) { return Err(crate::msg::keyed("error.already_calibrating_guiding", &[])); }
        // the steps are sized from the scale of the guide camera's picture: it needs its guide optics
        let scale = self.out.status.guide_camera.as_ref().and_then(|g| g.scale_arcsec_px).filter(|s| *s > 0.0)
            .ok_or_else(|| crate::msg::keyed("error.guide.optics_needed", &[]))?;
        let dec_deg = self.mnt.pointing.map(|((_, d), _)| d).unwrap_or(0.0);
        let now = self.now();
        let (cal, info, tried) = (self.star.cal, self.star.cal_info, self.star.restore_tried.take());
        self.star.reset(now);
        self.star.cal = cal;
        self.star.cal_info = info;
        self.star.restore_tried = tried;
        let params = CalParams::for_optics(scale, STAR_GUIDE_SPEED, dec_deg, true);
        self.star.run = Some(CalRun { cal: StarCalibrator::new(params), tracker: None, state: RunState::FindStars, started: now, wait_since: now, dec_deg, begins_at: chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string(), #[cfg(test)] last_primary: None });
        self.star.phase = StarPhase::Calibrating;
        self.event("guide_calibration_started", json!({ "source": "guide_camera", "scale_arcsec_px": scale, "distance_px": params.target_px, "phd2_step_ms": skyctl_tracking::phd2::calcheck::calibration_step_ms(scale, STAR_GUIDE_SPEED, skyctl_tracking::phd2::calcheck::DEFAULT_STEPS, dec_deg, params.target_px as i32), "step_ra_ms": params.ra_step_ms, "step_dec_ms": params.dec_step_ms, "dec_deg": dec_deg }));
        self.refresh_star_status();
        self.publish();
        Ok(json!({}))
    }

    /// A guide frame while calibrating.
    pub(super) fn star_cal_frame(&mut self, now: Instant, w: usize, h: usize, data: &[u16]) {
        let exposure = Duration::from_secs_f64(self.guide_exposure_s());
        let Some(run) = self.star.run.as_mut() else { return };
        match run.state {
            RunState::Pulsing => {}
            RunState::FindStars => {
                match StarTracker::lock_on(w, h, data, TrackParams { search_radius: 45.0, ..TrackParams::default() }) {
                    Some(t) => {
                        run.tracker = Some(t);
                        let act = run.cal.next_action();
                        self.star_cal_act(act);
                    }
                    None if now.saturating_duration_since(run.started) >= FIND_STARS_LIMIT => self.star_cal_fail(StarCalRefusal::StarLost),
                    None => {}
                }
            }
            RunState::WantFrame => {
                let started = now.checked_sub(exposure).unwrap_or(now);
                if started < self.star.pulse_end + SETTLE_AFTER_PULSE {
                    if now.saturating_duration_since(run.wait_since) >= FRAME_WAIT_LIMIT { self.star_cal_fail(StarCalRefusal::StarLost); }
                    return;
                }
                let Some(tr) = run.tracker.as_mut() else { return };
                let m = tr.measure(w, h, data);
                #[cfg(test)]
                { run.last_primary = m.primary; }
                // the offset from the stars' own references, not a place in the picture: the primary star may be changed for another one
                // during the run, which moves the lock position to that star
                let act = run.cal.measured(m.offset);
                self.star_cal_act(act);
            }
        }
    }

    /// The last part of a pulse ended and the mount was stopped: the calibration asks for what is next.
    pub(super) fn star_cal_pulse_done(&mut self) {
        let Some(run) = self.star.run.as_mut() else { return };
        if run.state != RunState::Pulsing { return; }
        let act = run.cal.next_action();
        self.star_cal_act(act);
    }

    fn star_cal_act(&mut self, mut act: CalAction) {
        loop {
            match act {
                CalAction::Pulse { axis, ms } => {
                    let (r, d) = if axis == CalAxis::Ra { (ms, 0.0) } else { (0.0, ms) };
                    let mut segs: std::collections::VecDeque<PulseSeg> = plan_pulses(r, d, STAR_GUIDE_SPEED).into();
                    let Some(first) = segs.pop_front() else {
                        // a pulse too short to send (the calibration never asks for one): it counts as done
                        let Some(run) = self.star.run.as_mut() else { return };
                        act = run.cal.next_action();
                        continue;
                    };
                    if let Some(run) = self.star.run.as_mut() { run.state = RunState::Pulsing; }
                    self.star.segs = segs;
                    self.star_send(first);
                    return;
                }
                CalAction::Measure => {
                    let now = self.now();
                    if let Some(run) = self.star.run.as_mut() { run.state = RunState::WantFrame; run.wait_since = now; }
                    return;
                }
                CalAction::Done => return self.star_cal_done(),
                CalAction::Failed(r) => return self.star_cal_fail(r),
            }
        }
    }

    fn star_cal_fail(&mut self, r: StarCalRefusal) {
        let table = self.star.run.as_ref().map(|run| run.cal.table().len()).unwrap_or(0);
        let (why, key) = refusal_key(r);
        if let Some((begins, steps)) = self.star.run.as_ref().map(|run| (run.begins_at.clone(), run.cal.table().to_vec())) {
            if !steps.is_empty() && r != StarCalRefusal::Aborted { self.star_log_calibration_failed(&begins, &steps, &format!("{r:?}")); }
        }
        self.event("guide_calibration_failed", json!({ "source": "guide_camera", "reason": why, "detail": format!("{r:?}"), "steps": table }));
        if r != StarCalRefusal::Aborted { self.notice_key("warning", key, &[]); }
        self.star_to_idle(true);
    }

    fn star_cal_done(&mut self) {
        let Some(result) = self.star.run.as_ref().and_then(|run| run.cal.result().cloned()) else { return self.star_cal_fail(StarCalRefusal::Aborted) };
        self.star_cal_accept(result);
    }

    /// A calibration that passed our refusals: judged by PHD2's advice, kept, saved, and the guider goes idle with it.
    pub(super) fn star_cal_accept(&mut self, result: skyctl_tracking::starcal::StarCalResult) {
        let c = result.calibration;
        // PHD2's sanity checks: advice, never a refusal; the calibration is kept and guiding goes on whatever they say
        let scale = self.out.status.guide_camera.as_ref().and_then(|g| g.scale_arcsec_px).filter(|s| *s > 0.0);
        let previous = self.star.cal.zip(self.star.cal_info.and_then(|i| i.meta).map(|m| m.scale_arcsec_px));
        let alert = scale.and_then(|s| result.advice(s, STAR_GUIDE_SPEED, previous.as_ref().map(|(c, ps)| (c, *ps))));
        let meta = scale.map(|s| CalMeta { ra_steps: result.ra_steps, dec_steps: result.dec_steps, scale_arcsec_px: s, alert });
        if let Some(begins) = self.star.run.as_ref().map(|run| run.begins_at.clone()) { self.star_log_calibration(&begins, &result, alert.map(|a| a.phd2_word())); }
        let now_unix = chrono::Utc::now().timestamp();
        let side_save = self.mount_meridian().map(|v| Side::from_hour_angle(v.0));
        let side_now = self.mount_meridian().and_then(|v| Side::from_hour_angle_checked(v.0));
        let backlash = skyctl_tracking::starguide::usable_backlash_ms(result.backlash_px, result.noise_px, result.backlash_ms);
        if let Some(ctx) = self.star_cal_context() {
            if let Err(e) = crate::star_calstore::save(self.storage.config_file(), "guide_camera", &ctx, &c, now_unix, side_save, Some(backlash), meta.as_ref()) { log::warn!("the star guider's calibration was not saved: {e}"); }
            self.star.restore_tried = Some(ctx);
        }
        self.star.cal = Some(c);
        self.star.cal_info = Some(CalInfo { at: now_unix, side: side_now.or(side_save), restored: false, turned_over: false, backlash_ms: Some(backlash), meta });
        self.event("guide_calibration_done", json!({
            "source": "guide_camera", "side": side_save.map(|s| s.word()), "ra_angle_deg": result.ra_angle_deg, "dec_angle_deg": result.dec_angle_deg,
            "ra_rate_px_s": c.ra_rate, "dec_rate_px_s": c.dec_rate, "dec_deg": c.dec_deg, "ra_steps": result.ra_steps, "dec_steps": result.dec_steps,
            "ra_residual": result.ra_residual, "dec_residual": result.dec_residual, "backlash_px": result.backlash_px, "backlash_ms": result.backlash_ms, "backlash_usable_ms": backlash,
            "noise_px": result.noise_px, "mirrored": result.mirrored, "table_rows": result.steps.len() }));
        self.notice_key("info", "notice.guide.calibrated", &[]);
        if let Some(a) = alert { self.raise_cal_alert(&a, "calibration"); }
        self.star.watch.calibration_renewed();
        self.star_to_idle(false);
    }

    /// A piece of advice about the calibration: an event with its code and numbers and a warning in the status bar. The guider is not touched.
    pub(super) fn raise_cal_alert(&mut self, a: &CalAlert, when: &str) {
        let mut detail = a.to_json();
        detail["when"] = json!(when);
        detail["details"] = json!(a.details());
        self.event("guide_cal_alert", detail);
        self.notice_key("warning", alert_key(a), &a.params().into_iter().map(|(k, v)| (k, v)).collect::<Vec<_>>());
    }

    /// A saved calibration comes back when none is in use (after a restart, or a mount that came back), tried once for each context. It cannot know
    /// whether the camera was turned in its holder since. Called every turn of the loop; it does nothing at once.
    pub(super) fn star_try_restore(&mut self) {
        if self.star.phase != StarPhase::Off || self.guide_cam.open.is_none() { return; }
        let Some(ctx) = self.star_cal_context() else { return };
        if self.star.cal.is_some() {
            // the guide optics or the binning changed since: the calibration in use is for another picture
            if self.star.cal_ctx.as_ref().is_some_and(|c| *c != ctx) { self.star.cal = None; self.star.cal_info = None; self.star.cal_ctx = None; self.refresh_star_status(); } else { return; }
        }
        if self.star.restore_tried.as_ref() == Some(&ctx) { return; }
        if !self.mount_side_can_be_judged() { return; }
        let waited = *self.star.restore_since.get_or_insert_with(Instant::now);
        let ha = self.mount_meridian().map(|v| v.0);
        let slewing = self.out.status.mount.as_ref().is_some_and(|m| m.slewing == Some(true));
        let side_now = match crate::calstore::judge_side(self.mnt.sync_ha_ref, ha, slewing) {
            crate::calstore::Judged::Wait => return,
            crate::calstore::Judged::Side(s) => s,
        };
        if side_now.is_none() && ha.is_none() && self.site_time.site.is_some() && waited.elapsed() < Duration::from_secs(20) { return; }
        self.star.restore_tried = Some(ctx.clone());
        self.star.restore_since = None;
        let now = chrono::Utc::now().timestamp();
        let flip_turned = crate::config::read(self.storage.config_file()).get("last_flip")
            .filter(|f| f.get("turned_over").and_then(Value::as_bool) == Some(true)).and_then(|f| f.get("finished_unix")?.as_i64());
        let dec_pier = self.mnt.mount.dec_guide_follows_pier();
        let Some(r) = crate::star_calstore::restore(self.storage.config_file(), "guide_camera", &ctx, now, side_now, flip_turned, dec_pier) else { return };
        match r.cal {
            Some(c) => {
                let turned = r.plan == crate::calstore::Restore::TurnedOver;
                self.star.cal = Some(c);
                self.star.cal_ctx = Some(ctx);
                self.star.cal_info = Some(CalInfo { at: r.at, side: side_now, restored: true, turned_over: turned, backlash_ms: r.backlash_ms, meta: r.meta });
                self.event("guide_calibration_restored", json!({ "source": "guide_camera", "at": r.at, "turned_over": turned }));
                let when = chrono::DateTime::from_timestamp(r.at, 0).map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default();
                self.notice_key("info", if turned { "notice.guide.calibration_restored_turned" } else { "notice.guide.calibration_restored" }, &[("when", when)]);
            }
            None => {
                let why = match r.plan { crate::calstore::Restore::Refuse(w) => w, _ => "it could not be used".into() };
                self.event("guide_calibration_not_restored", json!({ "source": "guide_camera", "at": r.at, "why": why }));
            }
        }
        self.refresh_star_status();
        self.publish();
    }
}
