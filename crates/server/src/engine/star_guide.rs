//! The star guider in the engine (ADR 0083, slice G5 of docs/project/deep-sky/guiding-sources.md): guide camera source.
//!
//! The pure core is in `skyctl_tracking` (`starguide`: the finder, the tracker with its secondaries and the correction law; `starwatch`: the lost
//! and trend rules). This file is the wiring and nothing else: a guide frame (`on_guide_frame` hands it over, the ONLY place guide frames are seen)
//! becomes a measurement, a measurement becomes pulses through the one pulse path every guider uses (`Mount::guide_for`, the stop after the pulse, the
//! `Pulse` record that the stop confirmation and the pad lease read, [ADR 0030](../../../../docs/adr/0030-confirm-our-own-stops-never-interfere.md)),
//! and the loop is stopped by the same `stop_guiding_quietly` as the solar guider, so a Stop motion, a Go to, a tracking switched off, a mount that
//! drops and a shutdown all end it with the pulse in flight cut short.
//!
//! It is NOT the solar guider and shares none of its state (`GuideState` stays `Off` while this runs; each refuses the other). The `GuideAlgorithm`
//! trait is solar-shaped (a position in, a speed command out, run until a stop) and is not implemented here: the star guider's output is a pulse
//! length per axis, so the pulse is planned here (`plan_pulses`) and ended by `step_star_guide`.
//!
//! Never acts on a single measurement: a correction needs two clean measured frames in a row, a frame whose exposure began before the last pulse
//! ended (plus the settle) is read but never acted on, an offset beyond a quarter of the frame is not believed, and a frame with a mass jump or a
//! low signal is read but not acted on. Lost stars keep the loop reading (nothing is moved, the status says `unguided`); a guide camera that drops
//! stops the pulses and waits for it, and guiding starts again by itself when it is back (error-handling.md, Q2).

use super::*;
use crate::status::StarDecStatus;
use skyctl_tracking::starguide::{DecMode, GuideParams as StarParams, StarCalibration, StarGuide, StarTracker, TrackParams};
use skyctl_tracking::starwatch::{DriftAgainst, DRIFT_AGAINST_S, FrameObs, GuideEventKind, StarWatch, WatchParams};
use std::collections::VecDeque;

/// The guide speed of a star pulse, in multiples of the sidereal rate (the calibration is measured at the same speed, G6).
pub(super) const STAR_GUIDE_SPEED: f64 = 0.5;
/// Measured, clean frames in a row before the first pulse (and again after the stars were lost).
const CONFIRM_FRAMES: u32 = 2;
/// How long the picture settles after a pulse before a frame is believed again.
pub(super) const SETTLE_AFTER_PULSE: Duration = Duration::from_millis(300);
/// An offset beyond this fraction of the frame's short side is not believed.
const MAX_JUMP_FRACTION: f64 = 0.25;
/// Looking for the first stars gives up after this long.
const SELECT_GIVE_UP: Duration = Duration::from_secs(30);
/// Lost stars are looked for again over the whole frame after this long.
const RESELECT_AFTER: Duration = Duration::from_secs(30);
/// Frames in the error window the RMS is taken over.
const RMS_WINDOW: usize = 100;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum StarPhase {
    Off,
    /// Looking for stars in the guide frames.
    Selecting,
    Guiding,
    /// The guide camera dropped: nothing is moved; it is looked for, and guiding starts again when it is back.
    WaitingCamera,
    /// The calibration run (G6, `star_calibrate.rs`): pulses on each axis and the star's places.
    Calibrating,
}

/// One part of a pulse: both axes (a zero speed is no move) for a length of time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PulseSeg {
    pub a1: f64,
    pub a2: f64,
    pub dur: Duration,
}

/// The parts of a pulse of `ra_ms` and `dec_ms` (signed: positive is axis 1 and axis 2 positive). Both axes start together; the shorter ends first and
/// the longer goes on alone, so the two never wait for each other. Pulses under `MIN_SEG` are not sent.
pub(super) fn plan_pulses(ra_ms: f64, dec_ms: f64, speed: f64) -> Vec<PulseSeg> {
    const MIN_SEG: f64 = 20.0;
    let (da, db) = (ra_ms.abs(), dec_ms.abs());
    let (sa, sb) = (ra_ms.signum() * speed, dec_ms.signum() * speed);
    let ms = |m: f64| Duration::from_secs_f64(m / 1000.0);
    let mut out = vec![];
    if da < MIN_SEG && db < MIN_SEG { return out; }
    if da < MIN_SEG { out.push(PulseSeg { a1: 0.0, a2: sb, dur: ms(db) }); return out; }
    if db < MIN_SEG { out.push(PulseSeg { a1: sa, a2: 0.0, dur: ms(da) }); return out; }
    let common = da.min(db);
    out.push(PulseSeg { a1: sa, a2: sb, dur: ms(common) });
    let rest = da.max(db) - common;
    if rest >= MIN_SEG { out.push(if da > db { PulseSeg { a1: sa, a2: 0.0, dur: ms(rest) } } else { PulseSeg { a1: 0.0, a2: sb, dur: ms(rest) } }); }
    out
}

pub(super) struct StarGuideUnit {
    pub(super) phase: StarPhase,
    /// The calibration in use (G6 makes it; until then a test puts one here).
    pub(super) cal: Option<StarCalibration>,
    pub(super) tracker: Option<StarTracker>,
    pub(super) guide: Option<StarGuide>,
    pub(super) watch: StarWatch,
    pub(super) t0: Instant,
    pub(super) selecting_since: Instant,
    pub(super) lost_since: Option<Instant>,
    /// The parts of the pulse being sent, and when the one running ends.
    pub(super) segs: VecDeque<PulseSeg>,
    pub(super) seg_end: Option<Instant>,
    /// When the last pulse ended: frames whose exposure began before it (plus the settle) are not acted on.
    pub(super) pulse_end: Instant,
    pub(super) confirmed: u32,
    pub(super) errors: VecDeque<(f64, f64)>,
    pub(super) frames: u64,
    pub(super) measured: u64,
    pub(super) pulses: u32,
    pub(super) last_error: Option<f64>,
    pub(super) last_snr: Option<f64>,
    pub(super) stars: u32,
    /// The calibration run in progress (G6).
    pub(super) run: Option<super::star_calibrate::CalRun>,
    /// The saved calibration was tried for this context (once each, as the solar guider's).
    pub(super) restore_tried: Option<crate::calstore::Context>,
    pub(super) restore_since: Option<Instant>,
    /// What the calibration in use is: when it was made or saved, for which side, and whether it was restored.
    pub(super) cal_info: Option<CalInfo>,
    /// The context the calibration in use was made or restored for.
    pub(super) cal_ctx: Option<crate::calstore::Context>,
    /// The dither of the run (G7): the seeded walk, kept while the guider runs, and the amplitude and seed it was made for.
    pub(super) dither: Option<(skyctl_tracking::stardither::DitherPlanner, f64, u64)>,
    pub(super) dither_started: Option<Instant>,
    /// The size of the last guide frame (the lock of a PHD2 dither must stay inside it).
    pub(super) frame_px: (usize, usize),
    /// PHD2 dithers in Dec while Dec is guided one way, and guides both ways until the settle ends (`phdcontrol.cpp`): true from such a dither to the end of its settle.
    pub(super) settle_dec_both: bool,
    /// For the guide log (G8): the frame just measured, the correction made for it and the log lines it raised.
    pub(super) last_m: Option<skyctl_tracking::starguide::Measurement>,
    pub(super) last_step: Option<skyctl_tracking::starguide::GuideStep>,
    pub(super) log_events: Vec<skyctl_tracking::guidelog::LogEvent>,
    /// The stored corrections, as read for their context.
    pub(super) settings: Option<(crate::calstore::Context, crate::starsettings::Settings)>,
    /// The drift a one-way Dec mode cannot correct.
    pub(super) drift: DriftAgainst,
    pub(super) drifting_against: bool,
}

/// About the calibration in use (for the status).
#[derive(Clone, Copy, Debug)]
pub(super) struct CalInfo { pub(super) at: i64, pub(super) side: Option<crate::calstore::Side>, pub(super) restored: bool, pub(super) turned_over: bool, pub(super) backlash_ms: Option<f64>, pub(super) meta: Option<skyctl_tracking::starcal::CalMeta> }

impl StarGuideUnit {
    pub(super) fn new() -> Self {
        let now = Instant::now();
        StarGuideUnit {
            phase: StarPhase::Off, cal: None, tracker: None, guide: None, watch: StarWatch::new(WatchParams::guide_camera()), t0: now, selecting_since: now, lost_since: None,
            segs: VecDeque::new(), seg_end: None, pulse_end: now, confirmed: 0, errors: VecDeque::new(), frames: 0, measured: 0, pulses: 0, last_error: None, last_snr: None, stars: 0, run: None, restore_tried: None, restore_since: None, cal_info: None, cal_ctx: None, dither: None, dither_started: None, frame_px: (0, 0), settle_dec_both: false, last_m: None, last_step: None, log_events: vec![], settings: None, drift: DriftAgainst::new(DRIFT_AGAINST_S), drifting_against: false,
        }
    }

    /// It runs, or waits for its camera (what refuses a disconnection and the solar guider).
    pub(super) fn active(&self) -> bool { self.phase != StarPhase::Off }

    pub(super) fn reset(&mut self, now: Instant) {
        let (cal, info, tried, cctx) = (self.cal, self.cal_info, self.restore_tried.take(), self.cal_ctx.take());
        *self = StarGuideUnit::new();
        self.cal = cal;
        self.cal_ctx = cctx;
        self.cal_info = info;
        self.restore_tried = tried;
        self.t0 = now;
        self.selecting_since = now;
        self.pulse_end = now;
    }

    /// The time the engine's loop must wake for: the end of the pulse running.
    pub(super) fn wake_in(&self, now: Instant) -> Option<Duration> {
        self.seg_end.map(|e| e.saturating_duration_since(now))
    }

    fn rms(&self) -> Option<(f64, f64, f64)> {
        if self.errors.is_empty() { return None; }
        let n = self.errors.len() as f64;
        let (ra, dec) = self.errors.iter().fold((0.0, 0.0), |a, e| (a.0 + e.0 * e.0, a.1 + e.1 * e.1));
        let (ra, dec) = ((ra / n).sqrt(), (dec / n).sqrt());
        Some(((ra * ra + dec * dec).sqrt(), ra, dec))
    }
}

/// A frame's samples as 16-bit numbers (a guide camera is mono; an 8-bit one is scaled up).
fn samples(f: &Frame) -> Vec<u16> {
    match f.format {
        skyctl_core::PixelFormat::Mono16 => f.data.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect(),
        skyctl_core::PixelFormat::Mono8 => f.data.iter().map(|&v| v as u16 * 257).collect(),
    }
}

impl Engine {
    pub(super) fn cmd_star_guide_start(&mut self, source: Option<String>) -> Reply {
        if !matches!(source.as_deref(), None | Some("guide_camera")) { return Err(crate::msg::keyed("error.guide.source_not_built", &[])); }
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
        let cal = self.star.cal.ok_or_else(|| crate::msg::keyed("error.guide.calibrate_first", &[]))?;
        // a calibration made on the other side of the pier is never used as it is (ADR 0037): judged as the restore judges it, by where the mount was last sent
        // and, at rest, by its hour angle; within three minutes of the meridian nothing can be said, and the guider's divergence rule watches
        match (self.star.cal_info.and_then(|i| i.side), self.star_side_now()) {
            (Some(made), Some(now_side)) if made != now_side => {
                self.event("guide_start_refused", json!({ "source": "guide_camera", "why": "calibration_other_side", "made": made.word(), "now": now_side.word() }));
                return Err(crate::msg::keyed("error.guide.calibration_other_side", &[]));
            }
            (Some(_), None) => self.event("guide_side_unknown", json!({ "source": "guide_camera" })),
            _ => {}
        }
        self.star_settings_migration_notice();
        self.star_min_move_auto_notice();
        // calibrated far from the equator and pointing elsewhere now: PHD2's advice at the start of guiding (it guides on)
        if let Some(a) = skyctl_tracking::starcal::start_advice(&cal, self.mnt.pointing.map(|((_, d), _)| d)) { self.raise_cal_alert(&a, "guiding_start"); }
        let now = self.now();
        self.star.reset(now);
        let p = self.star_params();
        self.star.guide = Some(self.new_star_guide(cal, p));
        self.star.phase = StarPhase::Selecting;
        self.event("guide_started", json!({ "source": "guide_camera", "dec_mode": crate::starsettings::word(p.dec_mode), "dec_backlash_ms": p.dec_backlash_ms }));
        self.refresh_star_status();
        self.publish();
        Ok(json!({}))
    }

    /// The side of the pier the mount is on, as the restore of a saved calibration judges it (`calstore::judge_side`): where it was last sent, else its hour angle.
    /// `None` when it cannot be told (near the meridian, at home, parked, slewing, position unknown).
    pub(super) fn star_side_now(&self) -> Option<crate::calstore::Side> {
        if self.alt_az() || !self.mount_side_can_be_judged() { return None; }
        let slewing = self.out.status.mount.as_ref().is_some_and(|m| m.slewing == Some(true));
        match crate::calstore::judge_side(self.mnt.sync_ha_ref, self.mount_meridian().map(|v| v.0), slewing) {
            crate::calstore::Judged::Side(s) => s,
            crate::calstore::Judged::Wait => None,
        }
    }

    /// A checked night flip turned the mount over: the loaded calibration is turned over (the Dec direction stays on a mount whose command follows the pier),
    /// kept for the side the mount is on now and saved so, as the solar flip does (ADR 0037). Nothing to turn when none is loaded.
    pub(super) fn cmd_star_guide_flipped(&mut self) -> Reply {
        if self.star.active() { return Err(crate::msg::keyed("error.guide.already_running", &[])); }
        let Some(cal) = self.star.cal else { return Ok(json!({ "turned": false })) };
        let turned = crate::star_calstore::turned_over(&cal, self.mnt.mount.dec_guide_follows_pier());
        let old = self.star.cal_info;
        // the side it holds now: the judged one, else the opposite of the side it was made for
        let side = self.star_side_now().or_else(|| old.and_then(|i| i.side).map(|s| match s { crate::calstore::Side::East => crate::calstore::Side::West, crate::calstore::Side::West => crate::calstore::Side::East }));
        self.star.cal = Some(turned);
        self.star.cal_info = Some(CalInfo { at: old.map_or_else(|| chrono::Utc::now().timestamp(), |i| i.at), side, restored: old.is_some_and(|i| i.restored), turned_over: true, backlash_ms: old.and_then(|i| i.backlash_ms), meta: old.and_then(|i| i.meta) });
        if let Some(ctx) = self.star_cal_context() {
            let at = self.star.cal_info.map_or(0, |i| i.at);
            if let Err(e) = crate::star_calstore::save(self.storage.config_file(), "guide_camera", &ctx, &turned, at, side, old.and_then(|i| i.backlash_ms), old.and_then(|i| i.meta).as_ref()) { log::warn!("the turned-over star guiding calibration was not saved: {e}"); }
            self.star.cal_ctx = Some(ctx);
        }
        self.star_log_flip(side.map(|s| match s { crate::calstore::Side::East => "East", crate::calstore::Side::West => "West" }));
        self.event("guide_calibration_turned", json!({ "source": "guide_camera", "side": side.map(|s| s.word()) }));
        self.refresh_star_status();
        self.publish();
        Ok(json!({ "turned": true }))
    }

    pub(super) fn cmd_star_guide_stop(&mut self) -> Reply {
        self.star_stop("stopped");
        self.publish();
        Ok(json!({}))
    }

    /// Ends the star guider: the pulse in flight is cut short (and confirmed as any stop of ours), nothing is left running. Quiet when it is off.
    pub(super) fn star_stop(&mut self, why: &str) {
        if !self.star.active() { return; }
        self.assist_abort(if why == "stopped" { "guiding_stopped" } else { why });
        let ran = self.star.seg_end.is_some();
        self.star.segs.clear();
        self.star.seg_end = None;
        if ran {
            if let Some(mut m) = self.mnt.mount.port() { let _ = m.guide(RadPerSec(0.0), RadPerSec(0.0)); }
            self.end_pulse();
        }
        self.star_log_guiding_ends();
        self.event("guide_stopped", json!({ "why": why, "pulses": self.star.pulses, "rms_px": self.star.rms().map(|r| r.0) }));
        self.star_to_idle(false);
    }

    /// Back to off, keeping the calibration and what is known about it. `publish`: the status is told at once (the caller is not a command).
    pub(super) fn star_to_idle(&mut self, publish: bool) {
        let (cal, info, tried, cctx) = (self.star.cal, self.star.cal_info, self.star.restore_tried.take(), self.star.cal_ctx.take());
        self.star = StarGuideUnit::new();
        self.star.cal = cal;
        self.star.cal_info = info;
        self.star.restore_tried = tried;
        self.star.cal_ctx = cctx;
        self.guide_subframe_clear();
        self.refresh_star_status();
        if let Some(o) = self.out.status.guide_camera.as_mut() { o.stars = None; }
        if publish { self.publish(); }
    }

    /// The guide camera dropped (`guide_camera_lost` has told it): no pulse goes on, and the guider waits for the camera.
    pub(super) fn star_camera_lost(&mut self) {
        if !self.star.active() { return; }
        if self.star.phase == StarPhase::Calibrating {
            self.event("guide_calibration_failed", json!({ "source": "guide_camera", "reason": "camera_lost" }));
            return self.star_stop("camera_lost");
        }
        self.assist_abort("camera_lost");
        let ran = self.star.seg_end.is_some();
        self.star.segs.clear();
        self.star.seg_end = None;
        if ran {
            if let Some(mut m) = self.mnt.mount.port() { let _ = m.guide(RadPerSec(0.0), RadPerSec(0.0)); }
            self.end_pulse();
        }
        self.star_log_event(skyctl_tracking::guidelog::LogEvent::CameraLost);
        self.star.phase = StarPhase::WaitingCamera;
        self.star.tracker = None;
        self.refresh_star_status();
    }

    /// The guide camera is open again: a guider that was waiting looks for its stars again (the lock position is new, so nothing jumps).
    pub(super) fn star_camera_back(&mut self) {
        if self.star.phase != StarPhase::WaitingCamera { return; }
        let now = self.now();
        let cal = self.star.cal;
        let pulses = self.star.pulses;
        self.star.reset(now);
        self.star.cal = cal;
        self.star.pulses = pulses;
        if let Some(c) = cal { let p = self.star_params(); self.star.guide = Some(self.new_star_guide(c, p)); }
        self.star.phase = StarPhase::Selecting;
        self.star_log_guiding_ends();
        self.event("guide_resumed", json!({ "why": "guide_camera_back" }));
        self.refresh_star_status();
    }

    /// The end of the part of a pulse that runs, and the next part or the stop. Called every turn of the loop.
    pub(super) fn step_star_guide(&mut self) {
        self.star_try_restore();
        let Some(end) = self.star.seg_end else { return };
        let now = self.now();
        if now < end { return; }
        if let Some(seg) = self.star.segs.pop_front() {
            self.star_send(seg);
            return;
        }
        // the last part is over: stop (the same stop every guider sends) and let the picture settle
        self.star.seg_end = None;
        self.star.pulse_end = now;
        self.guide.pulse.command(true, now);
        let r = match self.mnt.mount.port() { Some(mut m) => m.guide(RadPerSec(0.0), RadPerSec(0.0)).map_err(s), None => Err(crate::msg::keyed("error.mount_disconnected", &[])) };
        if let Err(e) = r { return self.star_failed(&format!("guiding stopped: {e}")); }
        self.star_cal_pulse_done();
        self.assist_pulse_done();
    }

    pub(super) fn star_send(&mut self, seg: PulseSeg) {
        let now = self.now();
        self.guide.pulse.command(false, now);
        let r = match self.mnt.mount.port() {
            Some(mut m) => m.guide_for(RadPerSec(seg.a1 * SIDEREAL_RATE.0), RadPerSec(seg.a2 * SIDEREAL_RATE.0), seg.dur).map_err(s),
            None => Err(crate::msg::keyed("error.mount_disconnected", &[])),
        };
        match r {
            Ok(()) => self.star.seg_end = Some(now + seg.dur),
            Err(e) => self.star_failed(&format!("guiding stopped: {e}")),
        }
    }

    fn star_failed(&mut self, msg: &str) {
        log::warn!("{msg}");
        self.out.status.error = Some(msg.to_string());
        // a stop is still sent (the mount refused one command, not necessarily the next): `star_stop` sends it while a part is marked running
        self.star_stop("mount_refused");
    }

    /// One frame of the guide camera. Called by `on_guide_frame`, which has already counted it and made the picture.
    pub(super) fn star_on_frame(&mut self, frame: &Frame, geom: super::guide_subframe::Geometry) {
        use super::guide_subframe::Geometry;
        if !matches!(self.star.phase, StarPhase::Selecting | StarPhase::Guiding | StarPhase::Calibrating) { return; }
        if !self.mnt.mount.connected() { return self.star_stop("mount_gone"); }
        if !self.mnt.tracking { return self.star_stop("tracking_off"); }
        let now = self.now();
        let (w, h) = (frame.width as usize, frame.height as usize);
        let data = samples(frame);
        // a box is measured only by the guider that asked for it: a frame of another phase (the box was set before a calibration began) is read for nothing
        if geom != Geometry::Whole && !(self.star.phase == StarPhase::Guiding && self.assist.run.is_none()) { return; }
        self.star.frames += 1;
        if geom == Geometry::Whole { self.star.frame_px = (w, h); }
        match self.star.phase {
            StarPhase::Selecting => {
                match StarTracker::lock_on(w, h, &data, TrackParams::default()) {
                    Some(t) => {
                        let n = t.star_count();
                        self.star.tracker = Some(t);
                        self.star.phase = StarPhase::Guiding;
                        self.star.confirmed = 0;
                        self.star.stars = n as u32;
                        self.event("guide_stars_selected", json!({ "stars": n }));
                        self.star_log_guiding_begins();
                    }
                    None if now.saturating_duration_since(self.star.selecting_since) >= SELECT_GIVE_UP => {
                        self.event("guide_source_unusable", json!({ "reason": "no_star_in_frames" }));
                        self.notice_key("warning", "notice.guide.no_star", &[]);
                        self.star_stop("no_star");
                    }
                    None => {}
                }
            }
            StarPhase::Guiding if self.assist.run.is_some() => self.assist_frame(now, w, h, &data),
            StarPhase::Guiding => {
                self.star_measure(now, w, h, &data, geom);
                if let Some(m) = self.star.last_m.take() {
                    let (step, events) = (self.star.last_step.take(), std::mem::take(&mut self.star.log_events));
                    let t = now.saturating_duration_since(self.star.t0).as_secs_f64();
                    self.star_sample(&m);
                    self.star_log_frame(self.star.frames as u32, t, &m, step.as_ref(), events);
                }
            }
            StarPhase::Calibrating => self.star_cal_frame(now, w, h, &data),
            _ => {}
        }
        self.refresh_star_status();
    }

    fn star_measure(&mut self, now: Instant, w: usize, h: usize, data: &[u16], geom: super::guide_subframe::Geometry) {
        use super::guide_subframe::Geometry;
        let t = now.saturating_duration_since(self.star.t0).as_secs_f64();
        let exposure = Duration::from_secs_f64(self.guide_exposure_s());
        let m = match (self.star.tracker.as_mut(), geom) {
            (Some(tr), Geometry::Whole) => tr.measure(w, h, data),
            (Some(tr), Geometry::Box(x, y)) => tr.measure_box(Vec2::new(x as f64, y as f64), w, h, data),
            (None, _) => return,
        };
        // where the star is, for the next box
        self.guide_cam.sub.star = m.offset.and_then(|o| self.star.tracker.as_ref().map(|t| t.lock() + o));
        let (fw, fh) = if geom == Geometry::Whole { (w, h) } else { self.guide_cam.sub.full_px.unwrap_or((w, h)) };
        let obs = FrameObs::from_measurement(t, &m);
        self.star.last_m = Some(m.clone());
        self.star.last_step = None;
        for ev in self.star.watch.feed(&obs) {
            use skyctl_tracking::guidelog::LogEvent;
            match ev.kind {
                GuideEventKind::StarsLost => self.star.log_events.push(LogEvent::StarsLost),
                GuideEventKind::StarsBack => self.star.log_events.push(LogEvent::StarsBack { stars: ev.stars.unwrap_or(0) }),
                GuideEventKind::StarReplaced => self.star.log_events.push(LogEvent::StarReplaced { stars: ev.stars.unwrap_or(0) }),
                _ => {}
            }
            let key = ev.kind.key();
            let detail = json!({ "value": ev.value, "limit": ev.limit, "stars": ev.stars });
            self.event(key, detail);
            match ev.kind {
                GuideEventKind::StarsLost => self.notice_key("warning", "notice.guide.stars_lost", &[]),
                GuideEventKind::StarsBack => self.notice_key("info", "notice.guide.stars_back", &[]),
                GuideEventKind::Diverging => {
                    self.notice_key("warning", "notice.guide.diverged", &[]);
                    return self.star_stop("diverged");
                }
                _ => {}
            }
        }
        self.star.stars = m.used as u32;
        self.star.last_snr = Some(m.snr).filter(|_| m.offset.is_some());
        self.star_dither_update(t, m.offset.map(|o| o.len()));
        let Some(off) = m.offset else {
            self.star.confirmed = 0;
            self.star.last_error = None;
            let since = *self.star.lost_since.get_or_insert(now);
            if geom == Geometry::Whole && self.star.watch.is_lost() && now.saturating_duration_since(since) >= RESELECT_AFTER {
                self.star.lost_since = Some(now);
                if let Some(t) = StarTracker::lock_on(w, h, data, TrackParams::default()) {
                    self.event("guide_stars_reselected", json!({ "stars": t.star_count() }));
                    self.star.tracker = Some(t);
                }
            }
            return;
        };
        self.star.lost_since = None;
        self.star.measured += 1;
        self.star.last_error = Some(off.len());
        let cal = match self.star.guide.as_ref() { Some(g) => g.cal, None => return };
        let (ra_err, dec_err) = cal.to_axes(off);
        self.star.errors.push_back((ra_err, dec_err));
        self.star_watch_drift(t, dec_err);
        while self.star.errors.len() > RMS_WINDOW { self.star.errors.pop_front(); }
        // a frame whose exposure began before the last pulse ended (and settled) shows the pulse itself: read, never acted on
        let started = now.checked_sub(exposure).unwrap_or(now);
        let clean = self.star.seg_end.is_none() && started >= self.star.pulse_end + SETTLE_AFTER_PULSE;
        if !clean { return; }
        self.star.confirmed += 1;
        let believable = off.len() <= MAX_JUMP_FRACTION * fw.min(fh) as f64 && !m.quality.mass_jump && !m.quality.low_snr;
        if self.star.confirmed < CONFIRM_FRAMES || !believable { return; }
        if self.guide.pulse.running() || self.guide.pulse.settling(now) { return; }
        let dec_deg = self.mnt.pointing.map(|((_, d), _)| d).unwrap_or(cal.dec_deg);
        let unix = super::unix_now() as i64;
        let step = match self.star.guide.as_mut() { Some(g) => { g.set_clock(unix); g.step(off, dec_deg) }, None => return };
        self.star.last_step = Some(step);
        // PHD2's "limit reached": five pulses in a row cut to the cap in one direction (past its 30 s rate limit and its two minutes of grace): a journal event
        for (axis, alert, ms) in [("ra", step.trace.ra_limit_alert, step.trace.ra_requested_ms), ("dec", step.trace.dec_limit_alert, step.trace.dec_requested_ms)] {
            if let Some(a) = alert {
                let cap = self.star.guide.as_ref().map_or(0.0, |g| if axis == "ra" { g.params.max_ra_ms } else { g.params.max_dec_ms });
                self.event("guide_limit_reached", json!({ "source": "guide_camera", "axis": axis, "cap_ms": cap, "asked_ms": ms, "kind": format!("{:?}", a.kind) }));
            }
        }
        if step.backlash_adjusted != 0 {
            let ms = self.star.guide.as_ref().map_or(0.0, |g| g.backlash_ms());
            self.event("guide_backlash_adjusted", json!({ "source": "guide_camera", "backlash_ms": ms, "raised": step.backlash_adjusted > 0 }));
        }
        let segs = plan_pulses(step.ra_ms, step.dec_ms, STAR_GUIDE_SPEED);
        if segs.is_empty() { return; }
        self.star.pulses += 1;
        self.star.segs = segs.into();
        if let Some(first) = self.star.segs.pop_front() { self.star_send(first); }
    }

    /// In a one-way Dec mode, a drift the other way cannot be corrected: it is said once, after it has grown for long. The mode stays.
    fn star_watch_drift(&mut self, t: f64, dec_err: f64) {
        let Some(g) = self.star.guide.as_ref() else { return };
        let (mode, min) = (g.params.dec_mode, g.params.dec.min_move_px);
        let against = match mode { DecMode::NorthOnly => dec_err > 0.0, DecMode::SouthOnly => dec_err < 0.0, _ => false };
        if !against { self.star.drifting_against = false; }
        if !self.star.drift.update(t, dec_err, against, min) { return; }
        self.star.drifting_against = true;
        // the words are those of the mode the person chose
        let chosen = self.star_settings().dec_mode;
        self.event("guide_dec_drift_against", json!({ "source": "guide_camera", "dec_mode": chosen, "error_px": dec_err.abs() }));
        self.notice_key("warning", if chosen == "south_only" { "notice.guide.dec_drifts_north" } else { "notice.guide.dec_drifts_south" }, &[]);
    }

    pub(super) fn refresh_star_status(&mut self) {
        // the block exists while a guide camera is open (so the page can say whether it is calibrated) or while the guider runs
        if !self.star.active() && self.guide_cam.open.is_none() { self.out.status.guide = None; return; }
        let scale = self.out.status.guide_camera.as_ref().and_then(|g| g.scale_arcsec_px);
        let rms = self.star.rms();
        let lost = self.star.watch.is_lost() && self.star.phase == StarPhase::Guiding;
        let state = match self.star.phase {
            StarPhase::Off => "idle",
            StarPhase::Selecting => "selecting",
            StarPhase::WaitingCamera => "waiting_camera",
            StarPhase::Calibrating => "calibrating",
            _ if lost => "lost",
            _ => "guiding",
        };
        let tracker = self.star.tracker.as_ref().or(self.star.run.as_ref().and_then(|r| r.tracker.as_ref()));
        let (lock, marks) = match tracker {
            Some(t) => (Some((t.lock().x, t.lock().y)), t.references().iter().map(|p| (p.x, p.y)).collect()),
            None => (None, vec![]),
        };
        let tracked = tracker.map_or(0, |t| t.star_count() as u32);
        let angle = |v: skyctl_core::Vec2| (v.y.atan2(v.x).to_degrees() * 10.0).round() / 10.0;
        let calibration = self.star.cal.map(|c| StarCalStatus {
            ra_angle_deg: angle(c.ra_dir), dec_angle_deg: angle(c.dec_dir), ra_rate_px_s: c.ra_rate, dec_rate_px_s: c.dec_rate, dec_deg: c.dec_deg,
            at_unix: self.star.cal_info.map(|i| i.at), side: self.star.cal_info.and_then(|i| i.side).map(|s| s.word()),
            restored: self.star.cal_info.is_some_and(|i| i.restored), turned_over: self.star.cal_info.is_some_and(|i| i.turned_over),
            ra_steps: self.star.cal_info.and_then(|i| i.meta).map(|m| m.ra_steps), dec_steps: self.star.cal_info.and_then(|i| i.meta).map(|m| m.dec_steps),
            alert: self.star.cal_info.and_then(|i| i.meta).and_then(|m| m.alert)
                .or_else(|| if self.star.active() { skyctl_tracking::starcal::start_advice(&c, self.mnt.pointing.map(|((_, d), _)| d)) } else { None })
                .map(|a| crate::status::StarCalAlertStatus { code: a.code(), params: a.params().into_iter().map(|(k, v)| (k.to_string(), v)).collect(), details: a.details() }),
        });
        let dither = self.star.dither.as_ref().map(|(p, _, _)| StarDitherStatus {
            count: p.count(), not_settled: p.failed(), settling: p.settling(),
            at_ra_arcsec: scale.map(|s| (p.at().0 * s * 10.0).round() / 10.0), at_dec_arcsec: scale.map(|s| (p.at().1 * s * 10.0).round() / 10.0),
            mode: p.pattern().word().to_string(), arcsec: scale.map(|s| (p.amplitude_px() * s * 10.0).round() / 10.0),
        });
        let chosen = self.star_settings();
        let params = self.star_params();
        let dec = StarDecStatus {
            mode: chosen.dec_mode.clone(), effective_mode: crate::starsettings::word(params.dec_mode),
            backlash_ms: self.star.guide.as_ref().map_or(params.dec_backlash_ms, |g| g.backlash_ms()), backlash_set_ms: chosen.backlash_ms,
            backlash_adjust: chosen.backlash_adjust, backlash_measured_ms: self.star.cal_info.and_then(|i| i.backlash_ms), drifting_against: self.star.drifting_against,
        };
        let assistant = self.assist_status();
        let calibrating = self.star.run.as_ref().map(|r| StarCalProgress { leg: r.cal.table().last().map(|t| t.direction.name()), steps: r.cal.table().len() as u32 });
        self.out.status.guide = Some(StarGuideStatus {
            state, source: "guide_camera", stars: self.star.stars, tracked, lost, unguided: self.star.active() && (lost || self.star.phase != StarPhase::Guiding),
            error_px: self.star.last_error, rms_px: rms.map(|r| r.0), rms_ra_px: rms.map(|r| r.1), rms_dec_px: rms.map(|r| r.2),
            rms_arcsec: rms.zip(scale).map(|(r, s)| (r.0 * s * 100.0).round() / 100.0), snr: self.star.last_snr,
            frames: self.star.frames, measured: self.star.measured, pulses: self.star.pulses, lock, marks, calibrated: self.star.cal.is_some(), calibration, calibrating, dither, dec, assistant,
        });
        let n = if self.star.phase == StarPhase::Guiding { Some(self.star.stars) } else { None };
        if let Some(o) = self.out.status.guide_camera.as_mut() { o.stars = n; }
    }

    /// Once per box, when guiding starts after the update that moved the saved corrections to PHD2's (plan section 9): one info line in the status bar
    /// (dismissable like any) that says what behaves differently now. Only when the migration changed something and nothing was shown before; the mark is
    /// kept in the box's configuration, so it never comes back, and it is not shown at the start of a session, only when guiding starts.
    fn star_settings_migration_notice(&mut self) {
        const MARK: &str = "guide_settings_migration_notice";
        let Some(ctx) = self.star_cal_context() else { return };
        let file = self.storage.config_file();
        if crate::config::read(file).contains_key(MARK) { return; }
        let Some(m) = crate::starsettings::stored_migration_change(file, &ctx) else { return };
        if let Err(e) = crate::config::set(file, MARK, json!({ "at_unix": chrono::Utc::now().timestamp() })) { log::warn!("the guide settings notice mark was not saved: {e}"); return; }
        self.event("guide_settings_migrated", json!({ "dec_aggression_pct": m.dec_aggression_pct, "max_move_px": m.max_move_px }));
        let p = |k: &'static str, v: f64| (k, format!("{v}"));
        match (m.dec_aggression_pct, m.max_move_px) {
            (Some(d), Some(x)) => self.notice_key("info", "notice.guide.settings_migrated_both", &[p("dec", d), p("max", x)]),
            (Some(d), None) => self.notice_key("info", "notice.guide.settings_migrated_dec", &[p("dec", d)]),
            (None, Some(x)) => self.notice_key("info", "notice.guide.settings_migrated_max", &[p("max", x)]),
            (None, None) => {}
        }
    }

    /// Once per box, with the migration notice's rules: an entry saved before Auto existed whose untouched 0.15 px minimum move is Auto now and
    /// differs at this image scale (plan section 9). Shown when guiding starts, never again.
    fn star_min_move_auto_notice(&mut self) {
        const MARK: &str = "guide_min_move_auto_notice";
        let Some(ctx) = self.star_cal_context() else { return };
        let file = self.storage.config_file();
        if crate::config::read(file).contains_key(MARK) { return; }
        let Some(m) = crate::starsettings::stored_min_move_change(file, &ctx, self.star_scale()) else { return };
        if let Err(e) = crate::config::set(file, MARK, json!({ "at_unix": chrono::Utc::now().timestamp() })) { log::warn!("the min move notice mark was not saved: {e}"); return; }
        self.event("guide_min_move_auto", json!({ "ra_px": m.ra, "dec_px": m.dec, "scale_arcsec_px": self.star_scale() }));
        let px = |v: f64| format!("{v:.2}");
        self.notice_key("info", "notice.guide.min_move_auto", &[("ra", px(m.ra)), ("dec", px(m.dec)), ("scale", px(self.star_scale().unwrap_or(0.0)))]);
    }

    /// The corrections of this guide camera on this mount (the defaults while either is missing). Read once for each context and kept.
    pub(super) fn star_settings(&mut self) -> crate::starsettings::Settings {
        let Some(ctx) = self.star_cal_context() else { return Default::default() };
        if let Some((c, s)) = &self.star.settings {
            if *c == ctx { return s.clone(); }
        }
        let s = crate::starsettings::load(self.storage.config_file(), &ctx);
        self.star.settings = Some((ctx, s.clone()));
        s
    }

    /// The guide camera's image scale (arc seconds a pixel), when its optics are set: what a minimum move on Auto follows.
    pub(super) fn star_scale(&self) -> Option<f64> {
        // from the optics, not the status's scale (that one is rounded to 0.01 for the screen): the smart default needs the real number
        let g = self.out.status.guide_camera.as_ref()?;
        let (f, p) = (g.focal_mm?, g.pixel_um?);
        // PHD2's `GetPixelScale`: 206.265 * pixel size * binning / focal length
        (f > 0.0 && p > 0.0).then(|| 206.265 * p * g.binning.max(1) as f64 / f)
    }

    /// The guider's parameters: the stored corrections, with the Dec mode as it applies on the side of the pier the telescope is on now, and the
    /// longest pulse of each axis for the link to the mount (decision D4 of the PHD2 parity plan, issue #540: over Bluetooth every command takes about
    /// 60 ms and a pulse cannot be cut short, so a pulse is at most 400 ms; over USB, or with no link to speak of, it has its real length, at most 2.5 s).
    pub(super) fn star_params(&mut self) -> StarParams {
        let s = self.star_settings();
        let mut p = s.params(self.pier_side_now(), self.mnt.mount.dec_guide_follows_pier(), self.star_scale());
        let cap = max_pulse_for_link(self.mnt.mount.link().map(|l| l.kind));
        p.max_ra_ms = p.max_ra_ms.min(cap);
        p.max_dec_ms = p.max_dec_ms.min(cap);
        if self.star.settle_dec_both { p.dec_mode = DecMode::Both; }
        p
    }

    /// A guider with the clock of the limit alert running and its two minutes of grace started (PHD2 defers the alert when guiding starts).
    fn new_star_guide(&self, cal: StarCalibration, p: StarParams) -> StarGuide {
        let mut g = StarGuide::new(cal, p);
        g.set_clock(super::unix_now() as i64);
        g.defer_limit_alert();
        g
    }

    pub(super) fn pier_side_now(&self) -> Option<crate::calstore::Side> { self.mount_meridian().and_then(|v| crate::calstore::Side::from_hour_angle_checked(v.0)) }

    /// `GET` and `PUT /api/guide/settings`: an empty change only reads. A running guider takes the new values at its next frame.
    pub(super) fn cmd_star_guide_settings(&mut self, patch: crate::starsettings::Patch) -> Reply {
        let ctx = self.star_cal_context();
        let mut s = self.star_settings();
        if !patch.is_empty() {
            let Some(ctx) = ctx.clone() else { return Err(crate::msg::keyed("error.guide.settings_need_rig", &[])) };
            s = s.patched(&patch, self.pier_side_now(), self.star_scale()).map_err(|key| crate::msg::keyed(key, &[]))?;
            crate::starsettings::save(self.storage.config_file(), &ctx, &s)?;
            self.star.settings = Some((ctx, s.clone()));
            let p = self.star_params();
            let mut changes = Vec::new();
            if let Some(g) = self.star.guide.as_mut() {
                changes = skyctl_tracking::guidelog::param_changes(g.params(), &p);
                g.set_params(p);
            }
            for e in changes { self.star_log_event(e); }
            if patch.dec_mode.is_some() { self.star.drift = DriftAgainst::new(DRIFT_AGAINST_S); self.star.drifting_against = false; }
            self.event("guide_settings", json!({ "source": "guide_camera", "dec_mode": s.dec_mode, "backlash_ms": s.backlash_ms, "backlash_adjust": s.backlash_adjust, "min_move_px": s.min_move(self.star_scale()), "min_move_auto": s.min_move_auto, "ra": s.ra.effective(), "dec": s.dec.effective(), "max_ra_ms": p.max_ra_ms, "max_dec_ms": p.max_dec_ms }));
            self.refresh_star_status();
            self.publish();
        }
        let p = self.star_params();
        let mut doc = s.document(self.star_scale());
        doc["effective_dec_mode"] = json!(crate::starsettings::word(p.dec_mode));
        doc["backlash_in_use_ms"] = json!(self.star.guide.as_ref().map_or(p.dec_backlash_ms, |g| g.backlash_ms()));
        doc["measured_backlash_ms"] = json!(self.star.cal_info.and_then(|i| i.backlash_ms));
        doc["can_save"] = json!(ctx.is_some());
        // the longest pulse the link allows (Bluetooth 400 ms): what is in use is the smaller of it and the person's
        doc["link_cap_ms"] = json!(max_pulse_for_link(self.mnt.mount.link().map(|l| l.kind)));
        if patch.deprecated() { doc["deprecated"] = json!("aggression and advanced are the version 1 names; use ra and dec, with their own algorithm and values"); }
        Ok(doc)
    }

    /// Test hook (G5): puts a calibration in place, as the calibration run of G6 will.
    #[cfg(test)]
    pub(super) fn cmd_test_star_calibration(&mut self, c: StarCalibration) -> Reply {
        self.star.cal = Some(c);
        self.star.cal_ctx = self.star_cal_context();
        Ok(json!({}))
    }
}

/// The longest pulse of one axis for the star guider (milliseconds), by how the mount is connected: 400 over Bluetooth, the 2.5 s the ZWO mounts hold
/// over USB, for a serial or network link and for the simulator alike.
pub(super) fn max_pulse_for_link(kind: Option<&str>) -> f64 {
    match kind {
        Some("ble") => 400.0,
        _ => 2500.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pulse_on_both_axes_starts_together_and_the_longer_goes_on_alone() {
        let p = plan_pulses(300.0, -500.0, 0.5);
        assert_eq!(p.len(), 2);
        assert_eq!((p[0].a1, p[0].a2, p[0].dur), (0.5, -0.5, Duration::from_millis(300)));
        assert_eq!((p[1].a1, p[1].a2, p[1].dur), (0.0, -0.5, Duration::from_millis(200)));
        let q = plan_pulses(500.0, 300.0, 0.5);
        assert_eq!((q[1].a1, q[1].a2), (0.5, 0.0));
    }

    #[test]
    fn a_bluetooth_link_caps_the_star_guide_pulse_at_400_ms_and_any_other_keeps_the_real_length() {
        assert_eq!(max_pulse_for_link(Some("ble")), 400.0);
        for k in [Some("usb"), None] {
            assert_eq!(max_pulse_for_link(k), 2500.0);
        }
    }

    #[test]
    fn equal_or_tiny_pulses_make_one_part_or_none() {
        assert_eq!(plan_pulses(200.0, 200.0, 0.5).len(), 1);
        assert_eq!(plan_pulses(10.0, -10.0, 0.5).len(), 0);
        let p = plan_pulses(0.0, 120.0, 0.5);
        assert_eq!((p.len(), p[0].a1, p[0].a2), (1, 0.0, 0.5));
        // the longer part of a near-equal pair is not split into a stub
        assert_eq!(plan_pulses(200.0, 210.0, 0.5).len(), 1);
    }

    #[test]
    fn no_part_is_longer_than_the_chunk_the_mounts_hold() {
        // the star guide's own limit is 2.5 s per axis (GuideParams::max_ra_ms, max_dec_ms): a part never exceeds it
        for (a, b) in [(2500.0, -2500.0), (2500.0, 100.0), (-60.0, 2400.0)] {
            assert!(plan_pulses(a, b, 0.5).iter().all(|s| s.dur <= Duration::from_millis(2500)));
        }
    }
}
