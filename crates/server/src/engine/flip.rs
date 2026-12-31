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
    /// The offset (mount minus truth, degrees) the mount had when the position was recorded, the side it was on, and what the flip jump did to the aim
    /// (ADR 0079): the jump is learned from them once the target is framed again.
    pub(super) pre_offset: Option<(f64, f64)>,
    pub(super) from_side: Option<crate::calstore::Side>,
    pub(super) jump_used: Option<Value>,
    /// Since when the target has been framed (not searched for): the six minutes of `FLIP_CENTRING_LIMIT_S` count from here.
    pub(super) centring_since: Option<Instant>,
    /// Coarse corrections made by a Go to (a pixel error too large for guide pulses), whether they were given up (they did not shrink the error),
    /// the one under way, and the error before it.
    pub(super) nudges: u32,
    pub(super) nudge_off: bool,
    pub(super) nudge: Option<NudgeState>,
    pub(super) nudge_err: Option<f64>,
    /// The target's positions over the last seconds, while a Go to of the flip waits for them to hold still (`steady_position`).
    pub(super) nudge_seen: Vec<(Instant, Vec2)>,
    pub(super) nudge_wait_since: Option<Instant>,
    /// The guide hold made by a loss of the target during centring has been given the turned calibration.
    pub(super) hold_fixed: bool,
    /// The calibration in use was taken from the centring's moves: if the re-centring stops on it, a full calibration follows.
    pub(super) cal_from_centring: bool,
}

pub(super) struct NudgeState {
    pub(super) moved: bool,
    pub(super) since: Instant,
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

/// How far the framing worked out from the old side's offset may differ in size from what the pixels say before it is not believed (degrees).
pub(super) const FRAMING_AGREE_DEG: f64 = 0.15;

/// The least time per axis of the flip's calibration on a target that shows only an arc of its edge.
pub(super) const FLIP_LIMB_CAL_MOVE_S: u64 = 8;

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

/// While the target is being brought back to its framing, how long it may be out of view (the tracker flickering, a cloud, a limb arc too thin to fit)
/// before the flip gives up waiting for it (2026-12-18: it gave up after 20 s and the tracker found the Sun 12 s later).
pub(super) const FLIP_CENTRING_WAIT_S: u64 = 90;
/// How close to its recorded framing (pixels) the target must be before guiding and the recording go on.
pub(super) const FLIP_FRAMING_TOLERANCE_PX: f64 = 30.0;
/// The most time the framing may take from when the target was found; past it guiding and the recording go on at the best framing, with a notice that
/// says how far off it is.
pub(super) const FLIP_CENTRING_LIMIT_S: u64 = 360;
/// A framing error above this (pixels) is corrected by a Go to, not by guide pulses (which move the picture a few pixels a second): at most
/// `FLIP_NUDGES_MAX` times, each no larger than `FLIP_NUDGE_MAX_DEG`, and given up when one does not shrink the error.
pub(super) const FLIP_NUDGE_ABOVE_PX: f64 = 150.0;
pub(super) const FLIP_NUDGES_MAX: u32 = 3;
pub(super) const FLIP_NUDGE_MAX_DEG: f64 = 0.6;
/// A Go to of the flip (and the judgement of the one before) acts on the target's position only once it has held within `FLIP_NUDGE_STEADY_PX` of its
/// mean for `FLIP_NUDGE_STEADY_S` (2026-12-22: the nudge acted 1.4 s after the search found a limb-only fit whose centre had moved 744 px in 12 s).
pub(super) const FLIP_NUDGE_STEADY_S: f64 = 2.0;
pub(super) const FLIP_NUDGE_STEADY_PX: f64 = 25.0;
/// Above this framing error (pixels) the flip's guider walks the target back with the large-error centring mode (`Guider::with_centring`): long moves
/// at the fast speed on both axes, each judged on a fresh measurement. 2026-12-22: 1217 px came back at 2.3 px/s with routine guiding.
pub(super) const FLIP_FAST_CENTRE_ABOVE_PX: f64 = 300.0;
/// The same after an RA-only Go to (a mount whose Dec guide command follows the pier): what is left is mostly declination, often under
/// `FLIP_FAST_CENTRE_ABOVE_PX`, and routine guiding would walk it back at a few pixels a second.
pub(super) const FLIP_FAST_AFTER_NUDGE_PX: f64 = 80.0;
/// The framing is within its tolerance but the centring still has a move to make (it hands over at 20 px, the tolerance is 30): the calibration
/// from its moves is taken at the hand-over, so the check waits for it, at most this long (one longest move, 30 s, and its judgement).
const FLIP_HANDOVER_WAIT_S: u64 = 40;

/// The mean of the positions seen over the last `span_s` seconds, once they cover that long and every one is within `spread_px` of the mean.
pub(super) fn steady_position(seen: &[(Instant, Vec2)], span_s: f64, spread_px: f64) -> Option<Vec2> {
    let (first, last) = (seen.first()?.0, seen.last()?.0);
    if last.duration_since(first).as_secs_f64() < span_s || seen.len() < 3 { return None; }
    let n = seen.len() as f64;
    let mean = seen.iter().fold(Vec2::default(), |a, (_, p)| a + *p) * (1.0 / n);
    seen.iter().all(|(_, p)| (*p - mean).len() <= spread_px).then_some(mean)
}
/// How far past the meridian (hours of hour angle, 30 s) a look of the search must stay: the mount turns back over for a look on the other side
/// (2026-12-18: each of those slews took 40 s and put the mount on the old side).
pub(super) const FLIP_SIDE_MARGIN_H: f64 = 30.0 / 3600.0;
/// How long the flip waits, after it gave up on the target being in view, for it to come back so guiding and the recording can go on by themselves.
pub(super) const FLIP_AFTERWARDS_S: u64 = 900;
/// How long after a turned-over flip the jump may be learned.
pub(super) const FLIP_JUMP_WINDOW_S: u64 = 600;
/// How long the owner has to answer when the framing was not reached before guiding and the recording go on at the best framing.
pub(super) const FLIP_ASK_TIMEOUT_S: u64 = 60;
/// How long the search for the target waits for light when the picture was dark (cloud) as the flip began: the flip itself never waits.
pub(super) const FLIP_CLOUD_PATIENCE_S: u64 = 900;

/// The question after a framing that was not reached: how far off and which way (across: right positive; down: down positive).
pub(super) struct FlipAsk { pub(super) since: Instant, pub(super) px: f64, pub(super) dx: f64, pub(super) dy: f64 }

/// What the search needs to keep its looks on the side of the meridian the flip turned the mount to.
#[derive(Clone, Copy)]
pub(super) struct SideFilter { lst_h: f64, past: bool }

impl SideFilter {
    /// Whether a mount sent to `pos` (RA hours, Dec degrees) stays on the side the flip aimed for.
    pub(super) fn allows(&self, pos: (f64, f64)) -> bool {
        let ha = hour_angle_wrapped(self.lst_h, pos.0);
        if self.past { ha >= FLIP_SIDE_MARGIN_H } else { ha <= -FLIP_SIDE_MARGIN_H }
    }
}

/// How far the target is from its framing, in words a person can use: the numbers across (right positive) and down (down positive).
pub(super) fn framing_dxdy(sun: Vec2, target: Vec2) -> (f64, f64) { (sun.x - target.x, sun.y - target.y) }

/// An automatic flip that did not turn the mount over tries again this much later, up to `FLIP_ATTEMPTS` times in all.
pub(super) const FLIP_RETRY_S: u64 = 120;

pub(super) const FLIP_ATTEMPTS: u32 = 3;

impl Engine {
    /// False for a mount known to be at home or parked ([`crate::calstore::side_can_be_judged`]), and for one whose position is in doubt (its hour
    /// angle says nothing, issue #600); true when it does not say.
    pub(super) fn mount_side_can_be_judged(&self) -> bool {
        if self.mnt.power_on_doubt == PowerOnDoubt::Position { return false; }
        self.out.status.mount.as_ref().is_none_or(|m| crate::calstore::side_can_be_judged(m.at_home, matches!(m.park, Some(ParkState::Parked))))
    }

    /// Unattended flip: shortly before the meridian record the pointing and the Sun's place, after it (or as soon as the
    /// mount stops tracking by itself) stop the capture, send the mount to the recorded position and re-centre.
    pub(super) fn step_auto_flip(&mut self) {
        // an alt-az mount has no meridian flip: a saved "automatic flip" waits until the mount is equatorial again
        if !self.flip.auto.enabled || self.alt_az() || self.flip.last_auto_check.elapsed() < Duration::from_secs(1) {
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
        let now_unix = skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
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
            self.event("capture_paused", json!({ "why": "meridian flip", "resumes_after": "the flip is done and the target is back in its framing" }));
            self.abort_job("paused for the automatic meridian flip");
        }
        if !matches!(self.capture.job, Job::Idle) {
            return;
        }
        // Frames still buffered are written while the mount turns over (the writer has them in memory and needs nothing from the mount); the recording
        // is not resumed before they are all on the drive (`step_resume`). Guiding stops with the Go to, in this same turn.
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
        if self.flip.resume_after_flip.take().is_some() { self.flip_pause_given_up(); }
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
        self.flip.ask = None;
        self.flip.answer = None;
        let framing_off = self.flip.framing_off_px.take();
        let stop_kind = self.flip.stop_kind.take();
        self.flip.search_total_override = None;
        let mut help_new: Option<FlipHelp> = None;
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
                        // where it was framed (the target), where it is now (when it is in view) and how far off, as the record of the framing
                        let achieved = self.out.status.sun.filter(|_| self.target_in_view()).map(|sn| sn.pos);
                        let error_px = achieved.map(|p| (p.x - fx).hypot(p.y - fy));
                        json!({ "x": fx, "y": fy, "frame_w": w, "frame_h": h, "turned_over": over, "target": [fx, fy], "achieved": achieved.map(|p| [p.x, p.y]), "error_px": error_px, "tolerance_px": self.flip.framing_limits.2, "asked": framing_off.is_some() })
                    }
                    _ => Value::Null,
                }
            };
            let rec = json!({ "finished_unix": finished_unix, "pre": f.pre, "slew_s": f.slew_s, "total_s": total, "image_turned_over": f.centre.map(|c| c.1), "turned_over": turned.map(|t| t.0), "turned_over_from": turned.map(|t| t.1),
                "flip_rotation": self.flip.rotation.map(|r| r.sidecar()),
                "calibration": cal_txt, "summary": summary, "target_px": f.centre.map(|c| c.0), "post_error_px": post_error_px, "result": result,
                "ended_in": f.phase, "framing": framing, "mount_flags_before": f.flags_before, "mount_flags_after": flags_after, "mount_hour_angle_h": f.mount_ha_h, "attempt": attempt, "search": f.searched });
            let mut rec = rec;
            rec["jump_used"] = f.jump_used.clone().unwrap_or(Value::Null);
            rec["nudges"] = json!(f.nudges);
            // not finished and not waiting for the target to come back by itself: the flip needs the person (ADR 0079)
            if !result.starts_with("done") && framing_off.is_none() && self.flip.afterwards.is_none() {
                let linkish = result.contains("disconnected") || result.contains("could not move");
                let reason = if turned.is_some_and(|t| !t.0) { Some("not_turned_over") }
                    else if linkish { Some("link_lost") }
                    else if stop_kind == Some("paused") { Some("paused_by_user") }
                    else if f.phase == "searching" { Some(if stop_kind == Some("dark") { "cloud_wait" } else { "search_failed" }) }
                    else { None };
                if let Some(reason) = reason {
                    let unix = chrono::Utc::now().timestamp() as f64;
                    // the mount stops tracking about 19 minutes past its meridian unless it is turned over
                    let deadline = turned.filter(|t| !t.0).and_then(|_| self.mount_meridian().map(|v| unix + 19.0 * 60.0 - v.0 * 3600.0));
                    help_new = Some(FlipHelp { reason, since_unix: unix, deadline_unix: deadline, turned: turned.map(|t| t.0) });
                }
            }
            let _ = crate::config::set(self.storage.config_file(), "last_flip", rec.clone());
            self.event("flip_done", rec.clone());
            // the jump between the two sides is learned once the target is steady at its framing (ADR 0079)
            if result.starts_with("done") && turned.is_some_and(|t| t.0) {
                if let (Some(pre), Some(from)) = (f.pre_offset, f.from_side) {
                    self.flip.jump_learn = Some(JumpLearn { pre_offset: pre, from, until: self.now() + Duration::from_secs(FLIP_JUMP_WINDOW_S), steady_since: None });
                }
            }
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
            } else if let Some(px) = framing_off {
                self.notice_key("warning", "notice.meridian_flip_framing_off", &[("result", result.to_string()), ("px", format!("{px:.0}"))]);
            } else if result.starts_with("done") {
                self.notice_key("info", "notice.meridian_flip_done", &[("summary", summary.to_string())]);
            } else {
                self.notice_key("warning", "notice.meridian_flip_afterwards", &[("result", result.to_string()), ("summary", summary.to_string())]);
            }
        }
        self.out.status.flip = None;
        if let Some(h) = help_new.filter(|_| !retry) {
            self.event("flip_needs_you", json!({ "reason": h.reason, "deadline_unix": h.deadline_unix }));
            self.notice_key("warning", "notice.flip_needs_you", &[("reason", h.reason.to_string())]);
            self.flip.help = Some(h);
        }
        if retry { return; } // the recording stays paused until the flip works
        let done = !gave_up && self.flip.last_flip.as_ref().and_then(|l| l.get("result")).and_then(|r| r.as_str()).is_some_and(|r| r.starts_with("done"));
        // the target is back in its framing: focus first when a focuser is connected (the recording goes on when that ends, `step_flip_autofocus`)
        let focusing = done && self.focus_after_flip();
        if self.flip.resume_after_flip.is_some() {
            if done {
                if !focusing { self.plan.resume_at = Some(self.now() + Duration::from_secs(5)); } // let the mount and guiding settle first
            } else if self.flip.afterwards.is_some() {
                // waiting for the target to come back: the recording stays paused and starts again by itself when guiding holds it (`step_flip_afterwards`)
            } else if let Some((spec, start)) = self.flip.resume_after_flip.take() {
                // the same pause the person's Pause makes: Resume continues it, same names, numbering after the burst that was cut off
                self.plan.paused = Some(spec);
                self.plan.paused_start = Some(start);
                self.flip.paused_for_flip = true;
                self.flip_pause_given_up(); // the run waits for the person now, it does not start again by itself: "power off when done" is dropped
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
        // a tracker that re-acquired during the search took the radius of the looks (333 px for a disc of 300): it starts again from the disc's own
        if let (Some(t), Some(opt)) = (self.sun.tracker.as_mut(), self.sun.disc_radius.or(self.sun.expected_radius)) {
            let p = t.position();
            if p.radius.is_some_and(|r| (r / opt - 1.0).abs() > 0.05) { t.reseed(p.pos, opt); }
        }
    }

    /// The flip's own calibration: as any, but a target that shows only an arc of its edge starts with `FLIP_LIMB_CAL_MOVE_S` per axis.
    fn begin_flip_calibration(&mut self) {
        self.begin_calibration();
        let limb = self.out.status.sun.as_ref().is_some_and(|s| s.partial);
        if let GuideState::Calibrating(c) = &mut self.guide.state {
            if limb { c.at_least(Duration::from_secs(FLIP_LIMB_CAL_MOVE_S)); }
        }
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
        let now_unix = skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        // the looks of the search and the corrections stay on the side of the meridian the flip turned the mount to (None: not known, or the aim itself is not on it)
        let side_filter = self.flip.state.as_ref().and_then(|f| {
            let st = self.site_time.site?;
            let sf = SideFilter { lst_h: skyctl_tracking::solar::local_sidereal_hours(now_unix, st.longitude), past: f.mount_ha_h.unwrap_or(0.0) > 0.0 };
            sf.allows(f.sent).then_some(sf)
        });
        let nudge_scale = self.out.status.optics.measured_scale_arcsec_px.or(self.out.status.optics.scale_arcsec_per_px).filter(|v| *v > 0.0);
        let nudge_signs = self.mnt.mount.guide_sky_signs();
        let (limit_s, ask_s, tolerance) = self.flip.framing_limits;
        let total_override = self.flip.search_total_override;
        let mut events: Vec<(&'static str, Value)> = Vec::new();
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
        let unix_now = chrono::Utc::now().timestamp() as f64;
        let waiting = if matches!(f.phase, "centring" | "re-centring") && f.not_in_view_since.is_some() {
            Some(FlipWaitingStatus { reason: "target_out_of_view", deadline_unix: unix_now + (FLIP_CENTRING_WAIT_S as f64 - f.not_in_view_since.map_or(0.0, |t| t.elapsed().as_secs_f64())).max(0.0) })
        } else { None };
        let target_px = f.centre.map(|c| [c.0 .0, c.0 .1]);
        let error_px = f.centre.zip(self.out.status.sun).filter(|_| in_view).map(|(c, sn)| (sn.pos.x - c.0 .0).hypot(sn.pos.y - c.0 .1));
        self.out.status.flip = Some(FlipStatus { phase: f.phase, elapsed_s: elapsed.as_secs_f64(), detail, auto: f.auto, guiding_was_on: f.was_guiding, search, target_px, error_px, waiting, can_pause_search: f.phase == "searching" });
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
                            let (mut steps, step_deg, reach_deg) = plan_inputs.unwrap_or_else(|| (Vec::new(), 0.0, 0.0));
                            let planned = steps.len();
                            if let Some(sf) = side_filter { let sent = f.sent; steps.retain(|st| sf.allows(crate::pointing::apply(sent, st.0, st.1))); }
                            let skipped = planned - steps.len();
                            let n = steps.len();
                            self.flip.radius_before_search = Some(self.sun.measured_radius);
                            f.searched = Some(json!({ "looks": 0, "of": n, "found": null }));
                            f.search = Some(FlipSearch { steps, i: None, slewing: false, moved: false, since: Instant::now(), seen_since: None, state_errors: 0, started: Instant::now(), dark_since: None, giving_up: None, floor: None, look_max: 0.0, evidence: Vec::new(), sighted: false, step_deg, reach_deg });
                            f.phase = "searching";
                            let sent = f.sent;
                            self.event("flip_search_started", json!({ "looks": n, "sent": sent, "skipped_other_side": skipped }));
                        } else if since.elapsed() >= Duration::from_secs(FLIP_NOT_IN_VIEW_S) && (f.searched.is_some() || self.sun.dark_now) {
                            f.turned = Some((skyctl_tracking::flip::expect_turn_over(f.mount_ha_h.unwrap_or(0.0)), "assumed"));
                            self.finish_flip(format!("the {} is not in view after the flip: put it back in its framing by hand, then press Start guiding (the recording was not resumed)", noun), None);
                        }
                    } else if let Some(sun) = self.out.status.sun.as_ref() {
                        f.not_in_view_since = None;
                        if (w - g("frame_w")).abs() > 1.0 || (h - g("frame_h")).abs() > 1.0 {
                            self.finish_flip("the frame size changed since the position was recorded".into(), None);
                        } else {
                            // the optics turn the picture about the middle of the SENSOR: with a region of interest that is not centred the Sun lands
                            // elsewhere than the region's mirror, and that is what it is judged against
                            let region = region.unwrap_or_else(|| skyctl_tracking::flip::RegionGeometry::whole_frame(w, h));
                            // the target is chosen once, from the first look at the picture; a correction that follows keeps it
                            let (target, rotated) = match f.centre {
                                Some((c, r)) => (Vec2::new(c.0, c.1), r),
                                None => skyctl_tracking::flip::choose_target_in_region(before, sun.pos, w, h, &region),
                            };
                            let cal = self.guide.calibration.and_then(|c| if rotated { skyctl_tracking::flip::flipped_calibration(&c, dec_pier) } else { Some(c) });
                            f.centre = Some(((target.x, target.y), rotated));
                            f.turned = Some((rotated, "the picture"));
                            match cal {
                                None => self.finish_flip(format!("the mount {} but there is no guiding calibration: frame the {} by hand and calibrate", if rotated { "turned over" } else { "did not turn over" }, noun), None),
                                Some(cal) => {
                                    let (dx0, dy0) = framing_dxdy(sun.pos, target);
                                    // what a Go to is for: the whole error, or (a mount whose Dec guide command follows the pier) its right ascension part only, since
                                    // the direction of a declination Go to on the far side is not verified (2026-12-22 it went the wrong way and doubled the error)
                                    let part = |dx: f64, dy: f64| if dec_pier { cal.img_to_axes.apply(Vec2::new(dx, dy)).x.abs() } else { dx.hypot(dy) };
                                    let wants_nudge = part(dx0, dy0) > FLIP_NUDGE_ABOVE_PX && f.nudges < FLIP_NUDGES_MAX && !f.nudge_off;
                                    // never on one measurement: a Go to (and the judgement of the last one) waits for the target to hold still for a moment
                                    let judging_nudge = wants_nudge || f.nudge_err.is_some();
                                    let pos = if judging_nudge {
                                        let now_i = Instant::now();
                                        f.nudge_seen.push((now_i, sun.pos));
                                        f.nudge_seen.retain(|(t, _)| now_i.duration_since(*t) <= Duration::from_secs_f64(FLIP_NUDGE_STEADY_S + 1.0));
                                        steady_position(&f.nudge_seen, FLIP_NUDGE_STEADY_S, FLIP_NUDGE_STEADY_PX)
                                    } else { Some(sun.pos) };
                                    let Some(pos) = pos else {
                                        // a target that does not hold still for 10 s is left to the guide pulses (they judge on averages); nothing was put in
                                        // `events` before this in this turn
                                        if f.nudge_wait_since.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(10) { f.nudge_off = true; f.nudge_err = None; }
                                        return;
                                    };
                                    f.nudge_wait_since = None;
                                    f.nudge_seen.clear();
                                    let (dx, dy) = framing_dxdy(pos, target);
                                    let err_px = dx.hypot(dy);
                                    let part_px = part(dx, dy);
                                    // a Go to that did not shrink what it was for (or moved it the wrong way) is the last: the guide pulses, judged by the
                                    // picture, take the rest; nothing is sent to undo it
                                    if let Some(prev) = f.nudge_err.take() {
                                        if part_px > 0.8 * prev { f.nudge_off = true; events.push(("flip_nudge_given_up", json!({ "error_px": part_px, "before_px": prev, "wrong_way": part_px > prev }))); }
                                    }
                                    // a large error is corrected by a Go to by the amount the picture shows (guide pulses move it a few pixels a second); the
                                    // result is measured, and corrections stop when one does not shrink the error
                                    let mut nudged = false;
                                    if dec_pier && !f.nudge_off && f.nudges == 0 && part_px <= FLIP_NUDGE_ABOVE_PX && err_px > FLIP_NUDGE_ABOVE_PX {
                                        // the error is in declination, where no Go to is made: said once, and the guide pulses do it through the calibration
                                        f.nudge_off = true;
                                        let txt = crate::msg::render("flip.nudge_skipped_dec_sign_unverified", &[("noun", noun_term.clone()), ("px", format!("{err_px:.0}"))]);
                                        log::info!("{txt}");
                                        events.push(("flip_nudge_skipped", json!({ "why": "dec_guide_follows_pier", "key": "flip.nudge_skipped_dec_sign_unverified", "text": txt, "error_px": err_px, "across_px": dx, "down_px": dy })));
                                    }
                                    if part_px > FLIP_NUDGE_ABOVE_PX && f.nudges < FLIP_NUDGES_MAX && !f.nudge_off {
                                        let side = f.from_side.map(|sd| if rotated { match sd { crate::calstore::Side::East => crate::calstore::Side::West, crate::calstore::Side::West => crate::calstore::Side::East } } else { sd });
                                        let delta = nudge_scale.zip(nudge_signs).zip(side).and_then(|((sc, sg), sd)| crate::pointing::off_centre_correction(Vec2::new(dx, dy), &cal, sc, sg, dec_pier, sd));
                                        let now_pos = self.mnt.mount.equatorial_ok();
                                        let delta = delta.map(|(e, n)| (e, if dec_pier { 0.0 } else { n }));
                                        if let (Some((e, n)), Some(pos)) = (delta, now_pos) {
                                            let aim = crate::pointing::apply(pos, e, n);
                                            let deg = e.hypot(n);
                                            if deg <= FLIP_NUDGE_MAX_DEG && side_filter.map_or(true, |sf| sf.allows(aim)) {
                                                self.mnt.intent.begin("flip_nudge", true); // a move of the flip, written down before it is sent (intent.rs)
                                                let sent_ok = self.mnt.mount.port().map(|mut m| m.goto_equatorial(aim.0, aim.1).is_ok()).unwrap_or(false);
                                                if sent_ok {
                                                    self.mnt.tracking = false;
                                                    f.nudges += 1;
                                                    f.nudge_err = Some(part_px);
                                                    f.nudge = Some(NudgeState { moved: false, since: Instant::now() });
                                                    f.phase = "nudging";
                                                    nudged = true;
                                                    events.push(("flip_nudge", json!({ "n": f.nudges, "error_px": err_px, "across_px": dx, "down_px": dy, "east_deg": e, "north_deg": n, "ra_only": dec_pier })));
                                                } else {
                                                    f.nudge_off = true;
                                                }
                                            } else {
                                                f.nudge_off = true;
                                                events.push(("flip_nudge_refused", json!({ "error_px": err_px, "deg": deg, "other_side": !side_filter.map_or(true, |sf| sf.allows(aim)) })));
                                            }
                                        } else {
                                            f.nudge_off = true; // no sky directions for this mount, no scale, or no position: guide pulses do it
                                        }
                                    }
                                    if !nudged {
                                        self.out.status.guiding.target = Some((target.x, target.y));
                                        self.guide.centring_wrong_way = None;
                                        // a large error is walked back by the centring mode (long fast moves judged one by one), then guided as usual
                                        let above = if dec_pier && f.nudges > 0 { FLIP_FAST_AFTER_NUDGE_PX } else { FLIP_FAST_CENTRE_ABOVE_PX };
                                        self.guide.state = GuideState::Guiding(SolarGuider::boxed_centring(target, cal, gp, above));
                                        self.guide.drift_model.clear();
                                        self.guide.dead = None;
                                        f.phase = "centring";
                                        f.centring_since = Some(Instant::now());
                                        f.not_in_view_since = None;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            "nudging" => {
                // a coarse correction by a Go to: wait for the mount to arrive, switch tracking on again, let the picture settle, then look again
                let Some(mut m) = self.mnt.mount.port() else { return self.finish_flip("the mount disconnected".into(), None) };
                let Ok(st) = m.state() else { return };
                let rate = f.rate;
                let nd = f.nudge.get_or_insert(NudgeState { moved: false, since: Instant::now() });
                nd.moved = nd.moved || st.slewing == Some(true);
                if st.slewing == Some(false) && (nd.moved || nd.since.elapsed() > Duration::from_secs(8)) {
                    if m.set_tracking_rate(rate).and_then(|_| m.set_tracking(true)).is_ok() { self.mnt.tracking = true; self.mnt.rate = rate; self.mnt.rate_source = RateSource::Set; self.mnt.rate_persisted = None; }
                    f.nudge = None;
                    f.slew_done_at = Some(Instant::now());
                    f.phase = "settling";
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
                let (total_limit, dark_limit) = (total_override.unwrap_or(self.flip.search_limits.0), self.flip.search_limits.1);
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
                    self.flip.stop_kind = Some(kind);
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
                        if fs.steps.is_empty() {
                            f.searched = Some(json!({ "looks": 0, "of": 0, "found": null, "sighted": false }));
                            f.turned = Some((skyctl_tracking::flip::expect_turn_over(f.mount_ha_h.unwrap_or(0.0)), "assumed"));
                            return self.finish_flip(crate::msg::render("flip.search_not_found", &[("noun", noun_term.clone()), ("looks", "0".to_string()), ("n", "0".to_string())]), None);
                        }
                        let (ra, dec) = at(&fs.steps, 0);
                        self.mnt.intent.begin("flip_search", true); // a move of the search, written down before it is sent (intent.rs)
                        if let Err(e) = m.goto_equatorial(ra, dec) {
                            f.turned = Some((skyctl_tracking::flip::expect_turn_over(f.mount_ha_h.unwrap_or(0.0)), "assumed"));
                            return self.finish_flip(format!("the search for the {noun} could not move the mount: {e}; put it back in its framing by hand, then press Start guiding (the recording was not resumed)"), None);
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
                                return self.finish_flip(format!("the mount stopped answering during the search for the {noun}; put it back in its framing by hand, then press Start guiding"), None);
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
                                // a look on the other side of the meridian would turn the mount back over (40 s each on the AM3, 2026-12-18): dropped
                                if let Some(sf) = side_filter {
                                    let mut k = i + 1;
                                    while k < fs.steps.len() { if sf.allows(at(&fs.steps, k)) { k += 1 } else { fs.steps.remove(k); } }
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
                                    return self.finish_flip(format!("the search for the {noun} could not move the mount: {e}; put it back in its framing by hand, then press Start guiding (the recording was not resumed)"), None);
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
                        self.guide.centring_wrong_way = None;
                        self.guide.state = GuideState::Guiding(SolarGuider::boxed_centring(target, cal, gp, FLIP_FAST_CENTRE_ABOVE_PX));
                        self.guide.drift_model.clear();
                        self.guide.dead = None;
                        f.good_since = None;
                        f.phase = "re-centring";
                        f.hold_fixed = true; // measured on this side: a hold made by a loss must not turn it over
                    }
                    _ => {
                        self.out.status.error = Some(crate::msg::keyed("error.flip_recalibration_failed_guiding_is_off", &[]));
                        self.finish_flip(format!("the {} is back at its place but the recalibration failed, so guiding is off", self.noun()), None);
                    }
                }
            }
            phase => {
                // centring / re-centring: done when the target stays within `FLIP_FRAMING_TOLERANCE_PX` of its framing for a few seconds
                let err = self.out.status.guiding.error_px;
                let small = err.is_some_and(|e| e <= tolerance);
                let guiding = matches!(self.guide.state, GuideState::Guiding(_));
                if !guiding && self.guide.hold.is_none() {
                    if f.cal_from_centring {
                        // the calibration taken from the centring does not hold: measure it in full, once
                        f.cal_from_centring = false;
                        f.cal_gen = self.guide.cal_generation;
                        f.phase = "recalibrating";
                        f.good_since = None;
                        self.guide.centring_wrong_way = None;
                        self.out.status.guiding.error_px = None;
                        self.event("flip_calibration_from_centring_dropped", json!({}));
                        self.begin_flip_calibration();
                        return;
                    }
                    if let Some(w) = self.guide.centring_wrong_way.take() {
                        // the centring moved the picture the wrong way: the calibration does not fit this side; nothing more is sent
                        let n = |k: &str| w.get(k).and_then(|v| v.as_f64()).map(|v| format!("{v:.0}")).unwrap_or_default();
                        let txt = crate::msg::render("flip.centring_wrong_way", &[("noun", noun_term.clone()), ("moved", n("moved_px")), ("expected", n("expected_px")), ("axis", n("axis"))]);
                        return self.finish_flip(txt, err);
                    }
                    return self.finish_flip("guiding stopped during centring".into(), err);
                }
                // a hold made by the tracker's loss (guide.hold) keeps the calibration of the side before the flip: give it the turned one, once
                if !f.hold_fixed {
                    if let Some((t, _)) = self.guide.hold {
                        let rotated = f.centre.map_or(false, |c| c.1);
                        let cal = self.guide.calibration.and_then(|c| if rotated { skyctl_tracking::flip::flipped_calibration(&c, dec_pier) } else { Some(c) });
                        self.guide.hold = cal.map(|c| (t, c));
                        f.hold_fixed = true;
                    }
                }
                if in_view {
                    f.not_in_view_since = None;
                } else if f.not_in_view_since.get_or_insert_with(Instant::now).elapsed() >= Duration::from_secs(FLIP_CENTRING_WAIT_S) {
                    // The target has been out of view for the whole wait (a cloud, a limb arc too thin to fit): do not guide on the model's memory of it.
                    // Guiding goes on by itself, at the framing, when the tracker has it again (`guide.hold`), and the recording after it (`afterwards`).
                    let target = f.centre.map(|c| c.0);
                    let rotated = f.centre.map_or(false, |c| c.1);
                    self.stop_guiding_quietly();
                    self.flip.ask = None;
                    self.flip.afterwards = target.map(|t| Afterwards { target: t, until: Instant::now() + Duration::from_secs(FLIP_AFTERWARDS_S), steady_since: None, tolerance_px: tolerance });
                    let cal = self.guide.calibration.and_then(|c| if rotated { skyctl_tracking::flip::flipped_calibration(&c, dec_pier) } else { Some(c) });
                    self.finish_flip(crate::msg::render("flip.waiting_for_target", &[("noun", noun_term.clone()), ("seconds", FLIP_CENTRING_WAIT_S.to_string()), ("minutes", (FLIP_AFTERWARDS_S / 60).to_string())]), None);
                    // finish_flip turned the stored calibration when the mount turned over: the hold takes the stored one
                    let _ = cal;
                    self.guide.hold = target.zip(self.guide.calibration).map(|(t, c)| (Vec2::new(t.0, t.1), c));
                    return;
                }
                let target = f.centre.map(|c| Vec2::new(c.0 .0, c.0 .1));
                if small {
                    self.flip.ask = None;
                    let t = *f.good_since.get_or_insert_with(Instant::now);
                    let handing_over = phase == "centring" && f.was_guiding && t.elapsed() < Duration::from_secs(FLIP_HANDOVER_WAIT_S)
                        && matches!(&self.guide.state, GuideState::Guiding(g) if g.centring());
                    if t.elapsed() >= Duration::from_secs(4) && !handing_over {
                        let turned = f.centre.map(|c| c.1).unwrap_or(false);
                        if phase == "centring" && f.was_guiding {
                            // the centring's own long moves measured both axes: use that, and hold the framing on it; a full calibration when they did not
                            let fitted = match &self.guide.state { GuideState::Guiding(g) => g.centring_calibration(), _ => None };
                            if let (Some(cal), Some(t)) = (fitted, target) {
                                let side = if f.mount_ha_h.unwrap_or(0.0) > 0.0 { crate::calstore::Side::West } else { crate::calstore::Side::East };
                                f.cal_from_centring = true;
                                f.hold_fixed = true; // measured on this side: a hold made by a loss must not turn it over
                                f.phase = "re-centring";
                                f.good_since = None;
                                self.guide.calibration = Some(cal);
                                self.guide.cal_restored_from = None;
                                self.guide.cal_side = Some(side);
                                self.guide.cal_generation += 1;
                                self.halt_guide_pulse(); // the new guider knows nothing of the old one's move
                                self.guide.state = GuideState::Guiding(SolarGuider::boxed_centring(t, cal, gp, FLIP_FAST_CENTRE_ABOVE_PX));
                                self.guide.drift_model.clear();
                                self.guide.dead = None;
                                if let Some(ctx) = self.cal_context() {
                                    if let Err(e) = crate::calstore::save(self.storage.config_file(), &ctx, &cal, chrono::Utc::now().timestamp(), Some(side)) { log::warn!("the guiding calibration was not saved: {e}"); }
                                    self.guide.cal_restore_tried = Some(ctx);
                                }
                                self.event("flip_calibration_from_centring", json!({ "rate": cal.rate, "primary_dir": [cal.primary_dir.x, cal.primary_dir.y], "secondary_dir": [cal.secondary_dir.x, cal.secondary_dir.y] }));
                                return;
                            }
                            f.cal_gen = self.guide.cal_generation;
                            f.phase = "recalibrating";
                            self.out.status.guiding.error_px = None;
                            self.begin_flip_calibration();
                            return;
                        }
                        let tail = if f.was_guiding { ", recalibrated and guiding" } else { " and held" };
                        self.finish_flip(format!("done: the image {}, the {} is back at its place{tail}", if turned { "turned over (rotated 180 degrees)" } else { "did not turn over" }, noun), err);
                        return;
                    }
                } else {
                    f.good_since = None;
                    // the time is up and the framing is not reached: ask the owner (numbers, Resume now, Re-centre), and resume by itself after the timeout
                    let up = f.centring_since.is_some_and(|t| t.elapsed() >= limit_s);
                    if up && self.flip.ask.is_none() {
                        let (dx, dy) = match (self.out.status.sun, target) { (Some(sn), Some(t)) if in_view => framing_dxdy(sn.pos, t), _ => (0.0, 0.0) };
                        let px = err.unwrap_or_else(|| dx.hypot(dy));
                        self.flip.ask = Some(FlipAsk { since: Instant::now(), px, dx, dy });
                        events.push(("flip_asked", json!({ "error_px": px, "across_px": dx, "down_px": dy, "tolerance_px": tolerance, "timeout_s": ask_s.as_secs_f64() })));
                    }
                    if let Some(ask) = self.flip.ask.as_ref() {
                        let answer = self.flip.answer.take();
                        match answer.as_deref() {
                            Some("recentre") => {
                                self.flip.ask = None;
                                f.centring_since = Some(Instant::now());
                                events.push(("flip_answered", json!({ "answer": "recentre" })));
                            }
                            a if a == Some("resume") || ask.since.elapsed() >= ask_s => {
                                let (px, dx, dy) = (ask.px, ask.dx, ask.dy);
                                let by_timeout = a.is_none();
                                self.flip.ask = None;
                                self.event("flip_answered", json!({ "answer": if by_timeout { "timeout" } else { "resume" }, "error_px": px }));
                                self.flip.framing_off_px = Some(px);
                                let msg = crate::msg::render("flip.framing_off", &[("noun", noun_term.clone()), ("px", format!("{px:.0}")), ("dx", format!("{dx:+.0}")), ("dy", format!("{dy:+.0}")), ("tolerance", format!("{tolerance:.0}"))]);
                                self.finish_flip(msg, err);
                                return;
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        for (k, v) in events { self.event(k, v); }
    }

    /// Where the target was framed when the position was recorded, when that was off the middle of the sensor (over 5 percent of its short side, as for
    /// learning an offset): the place relative to the optical axis in picture pixels. `None`: centred, or the camera's geometry is not known.
    pub(super) fn recorded_off_centre(&self, pre: &Value) -> Option<Vec2> {
        let g = |k: &str| pre.get(k).and_then(|v| v.as_f64());
        let r = self.region_geometry()?;
        let p = r.to_sensor(Vec2::new(g("sun_x")?, g("sun_y")?));
        let (dx, dy) = (p.x - r.sensor_w / 2.0, p.y - r.sensor_h / 2.0);
        (dx.hypot(dy) > 0.05 * r.sensor_w.min(r.sensor_h)).then(|| Vec2::new(dx / r.scale, dy / r.scale))
    }

    /// The target of a flip: the target's true position now plus the offset of the side the mount is going to (its own, or derived from the side it
    /// is on and the flip jump), less where the target was framed from the optical axis, so that the framing is kept (2026-12-23: aiming the Sun's
    /// centre at the middle of the sensor landed a limb framing 836 px off). `base` (the recorded pointing carried forward, which keeps the framing
    /// by itself) when no offset is known, or when the framing is off the middle and neither the offset of this side nor a calibration says where.
    pub(super) fn flip_target_with_offset(&mut self, base: (f64, f64), truth_now: (f64, f64), pre: &Value) -> ((f64, f64), Option<crate::pointing::Used>, Value) {
        use crate::calstore::Side;
        let Some(cur) = self.pointing_side() else { return (base, None, Value::Null) };
        let new = match cur { Side::East => Side::West, Side::West => Side::East };
        let stamp = chrono::Utc::now().timestamp(); // the age of what was learned is the real clock's
        let Some(u) = self.pointing.store.offset_for(new, stamp) else { return (base, None, Value::Null) };
        let Some(d_img) = self.recorded_off_centre(pre) else {
            self.pointing.used = Some(u);
            return (crate::pointing::apply(truth_now, u.dra_deg, u.ddec_deg), Some(u), json!({ "method": "centred" }));
        };
        match self.framing_from_axis(pre, d_img, cur) {
            Some(((e, n), method)) => {
                self.pointing.used = Some(u);
                (crate::pointing::framed_aim(truth_now, (u.dra_deg, u.ddec_deg), (e, n)), Some(u), json!({ "method": method, "east_deg": e, "north_deg": n, "off_centre_px": d_img.len() }))
            }
            None => (base, None, json!({ "method": "recorded_pointing" })),
        }
    }

    /// Where the recorded framing is from the optical axis (east, north, degrees), and how that is known. First from the positions alone: the offset of
    /// the side the mount is on, less what the mount read against the target at the record (no picture direction is needed), when its size agrees with
    /// the pixels. Else from the guiding calibration of that side (`pointing::framing_off_axis`).
    fn framing_from_axis(&self, pre: &Value, d_img: Vec2, cur: crate::calstore::Side) -> Option<((f64, f64), &'static str)> {
        let g = |k: &str| pre.get(k).and_then(|v| v.as_f64());
        let scale = self.out.status.optics.measured_scale_arcsec_px.or(self.out.status.optics.scale_arcsec_per_px).filter(|s| *s > 0.0);
        if let (Some(old), Some(scale), Some(ra), Some(dec), Some(sra), Some(sdec)) = (self.pointing.store.offset_for(cur, chrono::Utc::now().timestamp()).filter(|o| !o.derived), scale, g("ra_hours"), g("dec_deg"), g("sun_ra_hours"), g("sun_dec_deg")) {
            let m = crate::pointing::measure((ra, dec), (sra, sdec));
            let off = (old.dra_deg - m.0, old.ddec_deg - m.1);
            if (off.0.hypot(off.1) - d_img.len() * scale / 3600.0).abs() <= FRAMING_AGREE_DEG { return Some((off, "side_offset")); }
        }
        let cal = self.guide.calibration.filter(|_| self.guide.cal_side == Some(cur))?;
        let (e, n) = crate::pointing::framing_off_axis(d_img, &cal, scale?, self.mnt.mount.guide_sky_signs()?, self.mnt.mount.dec_guide_follows_pier(), cur)?;
        (e.hypot(n) <= crate::pointing::OFF_CENTRE_MAX_DEG).then_some(((e, n), "calibration"))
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

impl Engine {
    /// After a flip that gave up waiting for the target (ADR 0079): guiding went on by itself, at the framing, when the tracker found the target again
    /// (`guide.hold`); the recording, still paused for the flip, goes on once guiding holds the framing for a few seconds. After
    /// `FLIP_AFTERWARDS_S` the recording stays paused for the person (Resume continues it) and the waiting ends.
    pub(super) fn step_flip_afterwards(&mut self) {
        let Some(a) = self.flip.afterwards.as_ref() else { return };
        if self.flip.state.is_some() { self.flip.afterwards = None; return; } // another flip began
        let now = self.now();
        let (until, tol) = (a.until, a.tolerance_px);
        let held = matches!(self.guide.state, GuideState::Guiding(_)) && self.target_in_view() && self.out.status.guiding.error_px.is_some_and(|e| e <= tol);
        if held {
            let t = *self.flip.afterwards.as_mut().map(|a| a.steady_since.get_or_insert(now)).unwrap();
            if now.saturating_duration_since(t) >= Duration::from_secs(4) {
                self.flip.afterwards = None;
                let noun = self.noun_term();
                let text = crate::msg::render("flip.afterwards_done", &[("noun", noun)]);
                if let Some(l) = self.flip.last_flip.as_mut() {
                    l["result"] = json!(format!("done: {text}"));
                    l["resumed"] = json!({ "guiding": true, "recording": self.flip.resume_after_flip.is_some() });
                    let _ = crate::config::set(self.storage.config_file(), "last_flip", l.clone());
                }
                self.notice_key("info", "notice.meridian_flip_afterwards_done", &[("text", text)]);
                self.event("flip_afterwards_done", json!({}));
                if !self.focus_after_flip() && self.flip.resume_after_flip.is_some() { self.plan.resume_at = Some(now + Duration::from_secs(5)); }
            }
        } else {
            if let Some(a) = self.flip.afterwards.as_mut() { a.steady_since = None; }
            if now >= until {
                self.flip.afterwards = None;
                self.event("flip_afterwards_gave_up", json!({ "after_s": FLIP_AFTERWARDS_S }));
                if let Some((spec, start)) = self.flip.resume_after_flip.take() {
                    self.plan.paused = Some(spec);
                    self.plan.paused_start = Some(start);
                    self.flip.paused_for_flip = true;
                    self.flip_pause_given_up();
                }
                self.out.status.error = Some(crate::msg::keyed("error.the_meridian_flip_did_not_finish", &[("noun", self.noun_term())]));
            }
        }
    }

    /// The answer to the question after a framing that was not reached (`Resume now` or `Re-centre`); read by the next step of the flip.
    pub(super) fn cmd_flip_answer(&mut self, answer: String, recording: Option<String>) -> Reply {
        if !matches!(answer.as_str(), "resume" | "recentre" | "search_again" | "keep_waiting" | "flip_again" | "abort" | "pause_search") {
            return Err(crate::msg::keyed("error.flip_answer_unknown", &[]));
        }
        match answer.as_str() {
            "abort" => return self.flip_abort(recording.as_deref()),
            "pause_search" => {
                let Some(f) = self.flip.state.as_mut().filter(|f| f.phase == "searching") else { return Err(crate::msg::keyed("error.flip_nothing_to_answer", &[])) };
                // stop the looks where they are, tracking on again, and go to the help state with the framing kept
                let rate = f.rate;
                f.turned = Some((skyctl_tracking::flip::expect_turn_over(f.mount_ha_h.unwrap_or(0.0)), "assumed"));
                f.search = None;
                let _ = self.send_our_stop();
                if let Some(mut m) = self.mnt.mount.port() { if m.set_tracking_rate(rate).and_then(|_| m.set_tracking(true)).is_ok() { self.mnt.tracking = true; self.mnt.rate = rate; self.mnt.rate_source = RateSource::Set; self.mnt.rate_persisted = None; } }
                self.flip.stop_kind = Some("paused");
                let noun = self.noun_term();
                self.finish_flip(crate::msg::render("flip.search_paused", &[("noun", noun)]), None);
                return Ok(json!({}));
            }
            "resume" | "recentre" if self.flip.help.is_none() => {
                if self.flip.ask.is_none() { return Err(crate::msg::keyed("error.flip_nothing_asked", &[])); }
                self.flip.answer = Some(answer);
                return Ok(json!({}));
            }
            _ => {}
        }
        let Some(help) = self.flip.help.as_ref() else { return Err(crate::msg::keyed("error.flip_nothing_to_answer", &[])) };
        let turned = help.turned;
        let allowed: &[&str] = if turned == Some(false) { &["flip_again", "resume"] } else { &["resume", "search_again", "keep_waiting"] };
        if !allowed.contains(&answer.as_str()) { return Err(crate::msg::keyed("error.flip_answer_not_allowed", &[("answer", answer)])); }
        // the recording that waits comes back into the flip's hands: it resumes when the flip does, or stays paused as before
        if let (Some(spec), Some(start)) = (self.plan.paused.take(), self.plan.paused_start.take()) { self.flip.resume_after_flip = Some((spec, start)); }
        self.flip.paused_for_flip = false;
        if answer == "resume" {
            // the person framed it: back to centring, guiding holds the framing and the recording follows
            let target = self.flip.last_flip.as_ref().and_then(|l| Some((l.pointer("/framing/target/0")?.as_f64()?, l.pointer("/framing/target/1")?.as_f64()?)));
            let Some(t) = target else { self.repause(); return Err(crate::msg::keyed("error.flip_nothing_to_answer", &[])); };
            self.flip.afterwards = Some(Afterwards { target: t, until: Instant::now() + Duration::from_secs(FLIP_AFTERWARDS_S), steady_since: None, tolerance_px: self.flip.framing_limits.2 });
            self.guide.hold = self.guide.calibration.map(|c| (Vec2::new(t.0, t.1), c));
            self.flip.help = None;
            self.event("flip_answered", json!({ "answer": "resume" }));
            return Ok(json!({}));
        }
        if answer == "keep_waiting" { self.flip.search_total_override = Some(self.flip.cloud_patience); }
        match self.cmd_start_flip(false, true) {
            Ok(v) => { self.event("flip_answered", json!({ "answer": answer })); Ok(v) }
            Err(e) => { self.flip.search_total_override = None; self.repause(); Err(e) }
        }
    }

    /// Puts the recording back in its pause when an answer could not go on.
    fn repause(&mut self) {
        if let Some((spec, start)) = self.flip.resume_after_flip.take() { self.plan.paused = Some(spec); self.plan.paused_start = Some(start); self.flip.paused_for_flip = true; self.flip_pause_given_up(); }
    }

    /// Abort the flip (ADR 0079): before it (the armed automatic flip is skipped for this crossing), during it (every move stops) or after it stopped
    /// and waits for the person. `recording`: `leave_paused` (default) or `end`.
    fn flip_abort(&mut self, recording: Option<&str>) -> Reply {
        let end = match recording { None | Some("leave_paused") => false, Some("end") => true, Some(_) => return Err(crate::msg::keyed("error.flip_answer_unknown", &[])) };
        if !(self.flip.state.is_some() || self.flip.help.is_some() || self.flip.afterwards.is_some() || self.flip.auto.enabled && !self.flip.auto_done) {
            return Err(crate::msg::keyed("error.flip_nothing_to_answer", &[]));
        }
        if self.flip.state.is_some() {
            let _ = self.send_our_stop();
            self.goto.state = None;
            let keep = self.flip.resume_after_flip.take();
            self.cancel_flip("aborted by you");
            self.flip.resume_after_flip = keep;
        }
        self.flip.auto_done = true; // the automatic flip does not start again for this crossing
        self.flip.is_auto = false;
        self.flip.aborted = true;
        self.flip.help = None;
        self.flip.ask = None;
        self.flip.afterwards = None;
        self.flip.search_total_override = None;
        self.stop_guiding_quietly();
        self.out.status.flip = None;
        self.repause();
        if end { let _ = self.cmd_capture_stop(); }
        self.event("flip_aborted", json!({ "recording": if end { "end" } else { "leave_paused" } }));
        self.notice_key("warning", "notice.flip_aborted", &[]);
        Ok(json!({}))
    }

    /// The key the flip jump is kept under: this mount model and this site.
    pub(super) fn flip_jump_key(&self) -> Option<String> {
        let model = self.mount_rate_key()?;
        let st = self.site_time.site?;
        Some(crate::flipjump::key(&model, st.latitude, st.longitude))
    }

    /// Reads the jump of the connected mount and site again when either changed.
    pub(super) fn refresh_flip_jump(&mut self) {
        let key = self.flip_jump_key();
        if key != self.flip.jump_key {
            self.flip.jump = key.as_ref().and_then(|k| crate::flipjump::load(self.storage.config_file(), k));
            self.flip.jump_key = key;
        }
    }

    pub(super) fn flip_jump_status(&self) -> Option<crate::status::FlipJumpStatus> {
        let j = self.flip.jump?;
        Some(crate::status::FlipJumpStatus { dra_deg: j.dra_deg, ddec_deg: j.ddec_deg, n: j.n, age_s: (chrono::Utc::now().timestamp() - j.at).max(0), learned_unix: j.at, direction: "east_to_west" })
    }

    /// Learns the flip jump once the target is steady at its framing after a flip that turned the mount over: what the mount's offset is on the new
    /// side minus what it was on the first, the framing being the same (ADR 0079). Quiet when the picture or the mount is not good enough.
    pub(super) fn maybe_learn_jump(&mut self) {
        let Some(jl) = self.flip.jump_learn.as_ref() else { return };
        let now = self.now();
        if now > jl.until { self.flip.jump_learn = None; return; }
        if self.flip.state.is_some() || self.flip.afterwards.is_some() { return; }
        let target = self.flip.last_flip.as_ref().and_then(|l| Some((l.pointer("/framing/target/0")?.as_f64()?, l.pointer("/framing/target/1")?.as_f64()?)));
        let at_framing = target.zip(self.out.status.sun).is_some_and(|(t, sn)| (sn.pos.x - t.0).hypot(sn.pos.y - t.1) <= FLIP_NUDGE_ABOVE_PX); // the Sun well inside the picture: what is measured is the mount's own position against the sky, which a few dozen pixels do not change
        let steady = at_framing && self.target_in_view() && self.mnt.tracking && self.pointing_ready(true, now).is_ok();
        if !steady {
            if let Some(j) = self.flip.jump_learn.as_mut() { j.steady_since = None; } return;
        }
        let t = *self.flip.jump_learn.as_mut().map(|j| j.steady_since.get_or_insert(now)).unwrap();
        if now.saturating_duration_since(t) < Duration::from_secs(5) { return; }
        let Some(jl) = self.flip.jump_learn.take() else { return };
        let unix = skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        let (Some(target_body), Some(key)) = (self.target_body(), self.flip_jump_key()) else { return };
        let (Some(truth), Some(((ra, dec), _))) = (self.target_equatorial(Some(target_body), unix), self.mnt.pointing) else { return };
        let now_off = crate::pointing::measure((ra, dec), truth);
        let shift = (now_off.0 - jl.pre_offset.0, now_off.1 - jl.pre_offset.1);
        let obs = crate::flipjump::Jump::observed(jl.from, shift);
        match crate::flipjump::Jump::learn(self.flip.jump, obs, chrono::Utc::now().timestamp()) {
            Some(j) => {
                crate::flipjump::save(self.storage.config_file(), &key, &j);
                self.flip.jump = Some(j);
                self.flip.jump_key = Some(key);
                self.event("flip_jump_learned", json!({ "observed_east_to_west": [obs.0, obs.1], "jump": [j.dra_deg, j.ddec_deg], "n": j.n, "from": jl.from.word(), "shift_deg": [shift.0, shift.1] }));
                if let Some(l) = self.flip.last_flip.as_mut() { l["jump_learned"] = json!([j.dra_deg, j.ddec_deg]); }
                self.notice_key("info", "notice.flip_jump_learned", &[("dra", format!("{:+.2}", j.dra_deg)), ("ddec", format!("{:+.2}", j.ddec_deg))]);
            }
            None => self.event("flip_jump_refused", json!({ "observed": [obs.0, obs.1], "limit_deg": crate::flipjump::MAX_JUMP_DEG })),
        }
    }
}

impl Engine {
    /// Forgets the stored flip jump of this mount and site (the Aim tab's Forget).
    pub(super) fn cmd_clear_flip_jump(&mut self) -> Reply {
        let key = self.flip_jump_key();
        if let Some(k) = key.as_ref() { crate::flipjump::forget(self.storage.config_file(), k); }
        self.flip.jump = None;
        self.event("flip_jump_cleared", json!({}));
        self.publish();
        Ok(json!({ "cleared": true }))
    }
}

impl Engine {
    /// After a flip that brought the target back to its framing: a short autofocus (`start_flip_autofocus`) when the option is on, a focuser is
    /// connected and the target is the Sun, the Moon or a planet (deep sky has its own, star-based autofocus). True when it started; the paused
    /// recording then goes on once it ends, whatever it found (`step_flip_autofocus`).
    pub(super) fn focus_after_flip(&mut self) -> bool {
        // no focuser (most solar setups): nothing to do and nothing to say
        if !self.flip.af_enabled || self.flip.af_after.is_some() || self.focus.focuser.is_none() { return false; }
        let why = if !matches!(self.profile, Profile::SunWhite | Profile::SunHa | Profile::Moon | Profile::Planet) { Some("profile") }
            else { None };
        if let Some(why) = why {
            self.event("flip_autofocus_skipped", json!({ "why": why }));
            return false;
        }
        let focus_was_on = self.out.status.focus.enabled;
        match self.start_gated_autofocus(AfMode::Refocus, self.flip.af_span, None, None, true) {
            Ok(()) => {
                self.flip.af_after = Some(AfterFlipAf { focus_was_on });
                self.event("flip_autofocus_start", json!({ "span": self.flip.af_span.unwrap_or_else(|| self.refocus_span().0), "recording_waits": self.flip.resume_after_flip.is_some() }));
                true
            }
            Err(e) => {
                self.event("flip_autofocus_skipped", json!({ "why": e }));
                self.notice_key("warning", "notice.flip_autofocus_not_started", &[]);
                false
            }
        }
    }

    /// Ends the focus after a flip once its sweep has ended (done, kept, failed or stopped): says what it did, switches focus assist off again when
    /// it was off before, and lets the paused recording go on.
    pub(super) fn step_flip_autofocus(&mut self) {
        if self.flip.af_after.is_none() || self.focus.autofocus.is_some() { return; }
        let after = self.flip.af_after.take().unwrap();
        if !after.focus_was_on {
            self.focus.state = None;
            self.out.status.focus = FocusStatus::default();
        }
        let r = self.focus.autofocus_result.clone();
        let state = r.as_ref().map_or("failed".to_string(), |r| r.state.clone());
        let start = r.as_ref().map_or(0, |r| r.start);
        let position = self.focus.focuser.as_ref().map(|f| f.state.position);
        match state.as_str() {
            "done" => self.notice_key("info", "notice.flip_autofocus_done", &[("from", start.to_string()), ("to", r.as_ref().and_then(|r| r.best).or(position).unwrap_or(start).to_string())]),
            "kept" => {
                let key = self.focus.last_back.unwrap_or("notice.flip_autofocus_kept_no_peak");
                self.notice_key("warning", key, &[("start", start.to_string())]);
            }
            _ => self.notice_key("warning", "notice.flip_autofocus_stopped", &[("position", position.map_or("?".to_string(), |p| p.to_string()))]),
        }
        let rec = json!({ "state": state, "from": start, "to": position, "best": r.as_ref().and_then(|r| r.best), "kept_why": self.focus.last_back.filter(|_| state == "kept") });
        self.event("flip_autofocus_end", rec.clone());
        if let Some(l) = self.flip.last_flip.as_mut() {
            l["autofocus"] = rec;
            let _ = crate::config::set(self.storage.config_file(), "last_flip", l.clone());
        }
        if self.flip.resume_after_flip.is_some() { self.plan.resume_at = Some(self.now() + Duration::from_secs(5)); }
        self.publish();
    }

    /// `span` 0 puts the focus after a flip back on the Refocus range (learned, or set in the Focus tab).
    pub(super) fn cmd_set_flip_autofocus(&mut self, enabled: Option<bool>, span: Option<u32>) -> Reply {
        if let Some(sp) = span {
            if sp == 0 { self.flip.af_span = None; }
            else if !(20..=5000).contains(&sp) { return Err(crate::msg::keyed("error.flip_autofocus_span", &[])); }
            else { self.flip.af_span = Some(sp); }
        }
        if let Some(on) = enabled { self.flip.af_enabled = on; }
        crate::config::set(self.storage.config_file(), "flip_autofocus", json!({ "enabled": self.flip.af_enabled, "span": self.flip.af_span }))?;
        self.event("flip_autofocus_settings", json!({ "enabled": self.flip.af_enabled, "span": self.flip.af_span }));
        self.publish();
        let span = self.flip.af_span.unwrap_or_else(|| self.refocus_span().0);
        Ok(json!({ "enabled": self.flip.af_enabled, "span": span, "span_set": self.flip.af_span.is_some() }))
    }
}
