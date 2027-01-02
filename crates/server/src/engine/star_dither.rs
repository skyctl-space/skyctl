//! A dither through the star guider (ADR 0083, slice G7; amends ADR 0077 item 5).
//!
//! With the star guider running, a dither does not nudge the mount from the pad: the guider moves its LOCK position by the next step of the seeded
//! walk (`skyctl_tracking::stardither::DitherPlanner`, the walk of ADR 0077: places inside a disc around where the run began, a step is the
//! difference between places, the same seed gives the same places) and its ordinary correction brings the picture there, in pulses of the one
//! pulse path. The settle is by measurement: the error stays within the tolerance for the settle time, or the time-out ends (the run goes on, the
//! dither is logged as not settled: `dither_not_settled`). A dither is refused while the last one settles, while the stars are lost and while
//! the guider is not guiding. The trend conditions of the watchdog pause while it settles (`StarWatch::set_settling`): the jump is not an error.
//! Nothing here blocks the engine thread: the command plans and returns; the settle is judged on the guide frames as they come.

use super::star_guide::*;
use super::*;
use skyctl_tracking::starguide::DecMode;
use skyctl_tracking::phd2::dither::LockFrame;
use skyctl_tracking::stardither::{DitherConfig, DitherOutcome, DitherPattern, DitherPlanner, LockSpace, SettlePlan, SettleSpec};

impl Engine {
    pub(super) fn cmd_star_guide_dither(&mut self, arcsec: f64, seed: u64, tolerance_px: Option<f64>, settle_s: Option<f64>, timeout_s: Option<f64>, restart_walk: bool, pattern: Option<DitherPattern>, ra_only_asked: bool) -> Reply {
        if self.assist.run.is_some() { return Err(crate::msg::keyed("error.guide.assistant_running", &[])); }
        if self.star.phase != StarPhase::Guiding { return Err(crate::msg::keyed("error.guide.dither_not_guiding", &[])); }
        if self.star.watch.is_lost() { return Err(crate::msg::keyed("error.guide.dither_stars_lost", &[])); }
        if !(arcsec.is_finite() && (1.0..=60.0).contains(&arcsec)) { return Err(crate::msg::keyed("error.guide.dither_amplitude", &[])); }
        let scale = self.out.status.guide_camera.as_ref().and_then(|g| g.scale_arcsec_px).filter(|s| *s > 0.0)
            .ok_or_else(|| crate::msg::keyed("error.guide.optics_needed", &[]))?;
        let cal = self.star.cal.ok_or_else(|| crate::msg::keyed("error.guide.calibrate_first", &[]))?;
        let amplitude_px = arcsec / scale;
        // the walk is kept while the guider runs; a new radius or seed starts a new walk
        // no pattern asked (Dither now on the Guiding card): the run's own goes on, else the walk
        let pattern = pattern.or_else(|| self.star.dither.as_ref().map(|(p, _, _)| p.pattern())).unwrap_or_default();
        let dec_mode = self.star_settings().params(self.pier_side_now(), self.mnt.mount.dec_guide_follows_pier(), self.star_scale()).dec_mode;
        // The walk (ADR 0077): with Dec guided one way (or not at all) a Dec step could not be brought back, so the walk is along RA.
        // The spiral follows PHD2 (`phdcontrol.cpp`): RA only only when Dec is off; with North or South only, Dec dithers and Dec is guided
        // both ways until the settle ends.
        let (ra_only, dec_both_for_settle) = match pattern {
            DitherPattern::Walk => (ra_only_asked || dec_mode != DecMode::Both, false),
            DitherPattern::Spiral | DitherPattern::Random => (ra_only_asked || dec_mode == DecMode::Off, matches!(dec_mode, DecMode::NorthOnly | DecMode::SouthOnly) && !ra_only_asked),
        };
        let stale = self.star.dither.as_ref().is_some_and(|(p, a, sd)| p.pattern() != pattern || match pattern { DitherPattern::Walk => (*a - amplitude_px).abs() > 1e-9 || *sd != seed || p.ra_only() != ra_only, DitherPattern::Random => *sd != seed, DitherPattern::Spiral => false });
        if stale || self.star.dither.is_none() {
            // ADR 0077's walk: no rule about repeating a direction
            let cfg = DitherConfig { pattern, amplitude_px, ra_only, no_repeat_direction: false, seed };
            self.star.dither = Some((DitherPlanner::new(cfg), amplitude_px, seed));
        }
        // the amount and the axes of PHD2's patterns are chosen at every dither, as PHD2 does; the spiral's steps go on from where they were
        if let Some((p, a, _)) = self.star.dither.as_mut() { if pattern != DitherPattern::Walk { p.set_amplitude(amplitude_px); p.set_ra_only(ra_only); *a = amplitude_px; } }
        let now = self.now();
        let t = now.saturating_duration_since(self.star.t0).as_secs_f64();
        let spec = SettleSpec { tolerance_px: tolerance_px.unwrap_or(1.5).clamp(0.2, 20.0), settle_secs: settle_s.unwrap_or(10.0).clamp(0.0, 120.0), timeout_secs: timeout_s.unwrap_or(60.0).clamp(1.0, 600.0) };
        let (Some((planner, _, _)), Some(tracker)) = (self.star.dither.as_mut(), self.star.tracker.as_mut()) else { return Err(crate::msg::keyed("error.guide.dither_not_guiding", &[])) };
        if restart_walk { planner.reset(); }
        let (w, h) = self.star.frame_px;
        let lock_space = (w > 0 && h > 0).then(|| LockSpace { frame: LockFrame { width: w, height: h, search_region: skyctl_tracking::starguide::TrackParams::default().search_radius.ceil() as i32 }, mount: cal.mount_cal(cal.dec_deg) });
        let mv = planner.begin_in(t, tracker, &cal, 1.0, SettlePlan::ByMeasurement(spec), lock_space.as_ref()).map_err(|e| match e {
            skyctl_tracking::stardither::DitherRefused::Settling => crate::msg::keyed("error.guide.dither_settling", &[]),
            skyctl_tracking::stardither::DitherRefused::NoAmplitude => crate::msg::keyed("error.guide.dither_amplitude", &[]),
            skyctl_tracking::stardither::DitherRefused::NoFrame | skyctl_tracking::stardither::DitherRefused::LockRefused => crate::msg::keyed("error.guide.dither_not_guiding", &[]),
        })?;
        self.star.dither_started = Some(now);
        // PHD2 resets its axis algorithms on a dither (`NotifyGuidingDithered`): their history is of the old place
        if let Some(g) = self.star.guide.as_mut() { g.dither_reset(); }
        if dec_both_for_settle {
            self.star.settle_dec_both = true;
            let p = self.star_params();
            if let Some(g) = self.star.guide.as_mut() { g.set_params(p); }
        }
        let lock = self.star.tracker.as_ref().map(|t| t.lock());
        let d = self.star.dither.as_ref().and_then(|(p, _, _)| p.last_image_delta()).unwrap_or_else(|| mv.image_delta(&cal, 1.0));
        self.star_log_event(skyctl_tracking::guidelog::LogEvent::SettleRule { tolerance_px: spec.tolerance_px, settle_s: spec.settle_secs, timeout_s: spec.timeout_secs });
        self.star_log_event(skyctl_tracking::guidelog::LogEvent::SettleStart);
        if let Some(l) = lock { self.star_log_event(skyctl_tracking::guidelog::LogEvent::Dither { dx: d.x, dy: d.y, lock_x: l.x, lock_y: l.y }); }
        self.star.watch.set_settling(true);
        self.event("dither_started", json!({ "source": "guide_camera", "pattern": pattern.word(), "index": mv.index, "algorithms_reset": true, "ra_px": mv.ra_px, "dec_px": mv.dec_px, "ra_only": ra_only, "arcsec": arcsec, "tolerance_px": spec.tolerance_px, "settle_s": spec.settle_secs, "timeout_s": spec.timeout_secs }));
        self.refresh_star_status();
        self.publish();
        Ok(json!({ "index": mv.index, "ra_px": mv.ra_px, "dec_px": mv.dec_px }))
    }

    /// Every measured (or missed) guide frame while guiding: the settle is judged on it.
    pub(super) fn star_dither_update(&mut self, t: f64, error_px: Option<f64>) {
        let now = self.now();
        let Some((planner, _, _)) = self.star.dither.as_mut() else { return };
        let Some(out) = planner.update(t, error_px) else { return };
        let count = planner.count();
        let secs = self.star.dither_started.take().map(|s| now.saturating_duration_since(s).as_secs_f64());
        self.star.watch.set_settling(false);
        if std::mem::take(&mut self.star.settle_dec_both) {
            let p = self.star_params();
            if let Some(g) = self.star.guide.as_mut() { g.set_params(p); }
        }
        self.star.log_events.push(skyctl_tracking::guidelog::LogEvent::SettleEnd { settled: out == DitherOutcome::Settled });
        match out {
            DitherOutcome::Settled => self.event("dither_settled", json!({ "source": "guide_camera", "index": count, "secs": secs })),
            DitherOutcome::NotSettled => {
                self.event("dither_not_settled", json!({ "source": "guide_camera", "index": count, "secs": secs }));
                self.notice_key("info", "notice.guide.dither_not_settled", &[("n", count.to_string())]);
            }
        }
    }
}
