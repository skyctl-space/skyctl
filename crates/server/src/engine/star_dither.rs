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
use skyctl_tracking::stardither::{DitherConfig, DitherOutcome, DitherPlanner, SettlePlan, SettleSpec};

impl Engine {
    pub(super) fn cmd_star_guide_dither(&mut self, arcsec: f64, seed: u64, tolerance_px: Option<f64>, settle_s: Option<f64>, timeout_s: Option<f64>, restart_walk: bool) -> Reply {
        if self.assist.run.is_some() { return Err(crate::msg::keyed("error.guide.assistant_running", &[])); }
        if self.star.phase != StarPhase::Guiding { return Err(crate::msg::keyed("error.guide.dither_not_guiding", &[])); }
        if self.star.watch.is_lost() { return Err(crate::msg::keyed("error.guide.dither_stars_lost", &[])); }
        if !(arcsec.is_finite() && (1.0..=60.0).contains(&arcsec)) { return Err(crate::msg::keyed("error.guide.dither_amplitude", &[])); }
        let scale = self.out.status.guide_camera.as_ref().and_then(|g| g.scale_arcsec_px).filter(|s| *s > 0.0)
            .ok_or_else(|| crate::msg::keyed("error.guide.optics_needed", &[]))?;
        let cal = self.star.cal.ok_or_else(|| crate::msg::keyed("error.guide.calibrate_first", &[]))?;
        let amplitude_px = arcsec / scale;
        // the walk is kept while the guider runs; a new radius or seed starts a new walk
        // with Dec guided one way only (or not at all) a Dec step could not be brought back: the walk is then along RA
        let ra_only = self.star_params().dec_mode != DecMode::Both;
        let stale = self.star.dither.as_ref().is_some_and(|(p, a, sd)| (*a - amplitude_px).abs() > 1e-9 || *sd != seed || p.ra_only() != ra_only);
        if stale || self.star.dither.is_none() {
            // ADR 0077's walk: no rule about repeating a direction
            let cfg = DitherConfig { amplitude_px, ra_only, no_repeat_direction: false, seed };
            self.star.dither = Some((DitherPlanner::new(cfg), amplitude_px, seed));
        }
        let now = self.now();
        let t = now.saturating_duration_since(self.star.t0).as_secs_f64();
        let spec = SettleSpec { tolerance_px: tolerance_px.unwrap_or(1.5).clamp(0.2, 20.0), settle_secs: settle_s.unwrap_or(10.0).clamp(0.0, 120.0), timeout_secs: timeout_s.unwrap_or(60.0).clamp(1.0, 600.0) };
        let (Some((planner, _, _)), Some(tracker)) = (self.star.dither.as_mut(), self.star.tracker.as_mut()) else { return Err(crate::msg::keyed("error.guide.dither_not_guiding", &[])) };
        if restart_walk { planner.reset(); }
        let mv = planner.begin(t, tracker, &cal, 1.0, SettlePlan::ByMeasurement(spec)).map_err(|e| match e {
            skyctl_tracking::stardither::DitherRefused::Settling => crate::msg::keyed("error.guide.dither_settling", &[]),
            skyctl_tracking::stardither::DitherRefused::NoAmplitude => crate::msg::keyed("error.guide.dither_amplitude", &[]),
        })?;
        self.star.dither_started = Some(now);
        if let Some(g) = self.star.guide.as_mut() { g.lock_moved(); }
        let lock = self.star.tracker.as_ref().map(|t| t.lock());
        let d = mv.image_delta(&cal, 1.0);
        self.star_log_event(skyctl_tracking::guidelog::LogEvent::SettleRule { tolerance_px: spec.tolerance_px, settle_s: spec.settle_secs, timeout_s: spec.timeout_secs });
        self.star_log_event(skyctl_tracking::guidelog::LogEvent::SettleStart);
        if let Some(l) = lock { self.star_log_event(skyctl_tracking::guidelog::LogEvent::Dither { dx: d.x, dy: d.y, lock_x: l.x, lock_y: l.y }); }
        self.star.watch.set_settling(true);
        self.event("dither_started", json!({ "source": "guide_camera", "index": mv.index, "ra_px": mv.ra_px, "dec_px": mv.dec_px, "ra_only": ra_only, "arcsec": arcsec, "tolerance_px": spec.tolerance_px, "settle_s": spec.settle_secs, "timeout_s": spec.timeout_secs }));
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
