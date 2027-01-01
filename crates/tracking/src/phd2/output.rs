// The output stage of PHD2's guiding, ported from PHD2 (https://github.com/OpenPHDGuiding/phd2, commit
// 9174a18034f2423a5365bffea421b282a08f280c, BSD-3-Clause): src/mount.cpp `Mount::MoveOffset` (lines 978 to 1106),
// `Mount::TransformCameraCoordinatesToMountCoordinates` (1135 to 1190) and `Mount::SetCalibration` (the orthogonality error);
// src/scope.cpp `Scope::MoveAxis` (725 to 838) with the per-axis cap, the Dec guide mode and the limit counter;
// src/phd.h (`ROUND`). Copyright (c) 2006-2010 Craig Stark, (c) 2012 Bret McKee, (c) 2013-2019 Open PHD Guiding development team.
//
// Redistribution and use in source and binary forms, with or without modification, are permitted provided that the conditions of
// PHD2's BSD 3-Clause licence are met: the copyright notice, the list of conditions and the disclaimer are kept (they are in
// LICENSE.phd2 at the repository root, installed in /usr/share/doc/skyctl/), and neither the name of the copyright holders nor the
// names of the contributors are used to endorse or promote this product. THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND
// CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES ARE DISCLAIMED (the full disclaimer is in LICENSE.phd2). SkyCtl is not
// affiliated with or endorsed by the PHD2 project.
//
// What is changed: Rust, no wxWidgets, no backlash compensation (SkyCtl has its own, after this stage), no guide log, no AO; the
// mount's pulse is a closure the caller gives; the limit alert is reported as a flag (PHD2's 30 s rate limit, the two minute grace
// and the wording belong to the caller).

//! The output stage: a pixel offset becomes a direction and a number of milliseconds per axis.
//!
//! In PHD2's order: the camera offset (where the star has to go) is turned into an offset along the mount's two axes by the angle
//! decomposition; the guide algorithms give the part to correct; the distance becomes `floor(|d| / rate + 0.5)` milliseconds with no
//! minimum pulse; the Dec guide mode may zero a Dec move; a move over the cap of its axis is cut to it and counted, and five counted
//! moves in a row in one direction raise the limit alert. The algorithms keep their own unclipped output: nothing here feeds back.

use super::algo::AxisAlgorithm;
use super::mutant::Mutant;
use crate::starguide::DecMode;
use std::f64::consts::PI;

/// PHD2's `LIMIT_REACHED_WARN_COUNT`: the alert is raised when the count of limited moves in one direction reaches it.
pub const LIMIT_REACHED_WARN_COUNT: i32 = 5;
/// PHD2's default maximum duration of a pulse on either axis, and the largest it can be set to.
pub const DEFAULT_MAX_DURATION_MS: i32 = 2500;
pub const MAX_DURATION_MAX_MS: i32 = 8000;
/// `Scope::AlertLimitReached`: no second alert within this many seconds, whatever the axis.
pub const LIMIT_ALERT_MIN_INTERVAL_S: i64 = 30;
/// `Scope::DeferPulseLimitAlertCheck`: no alert in the first two minutes after guiding starts.
pub const LIMIT_ALERT_GRACE_S: i64 = 120;

/// Which axis an alert is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlertAxis {
    Ra,
    Dec,
}

/// What `AlertLimitReached` tells the person (the wording is the caller's): the cap is at its default or above and the mount still cannot
/// correct (cable, calibration, mechanics; `can_pulse` says whether the mount takes guide pulses), the cap was lowered below its default, or
/// the cap is the largest possible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimitAlertKind {
    CannotCorrect { can_pulse: bool },
    CapBelowDefault,
    AtMaximum,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimitAlert {
    pub axis: AlertAxis,
    pub kind: LimitAlertKind,
}

/// PHD2's guide directions. West is RA+ and North is Dec+ in PHD2's words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    None,
    North,
    South,
    East,
    West,
}

impl Direction {
    /// PHD2's `DirectionChar`: `N S E W`, and `-` for none.
    pub fn char(self) -> char {
        match self {
            Direction::None => '-',
            Direction::North => 'N',
            Direction::South => 'S',
            Direction::East => 'E',
            Direction::West => 'W',
        }
    }
}

/// `Mount::MOVE_RESULT`, with PHD2's numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveResult {
    Ok = 0,
    Error = 1,
    ErrorSlewing = 2,
    ErrorAoLimitReached = 3,
}

/// What `MoveOffset` is asked to do (`MOVEOPT_*`): the bits that change the output stage.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MoveOptions {
    /// Feed the offsets to the guide algorithms (a guide step).
    pub algo_result: bool,
    /// Ask the algorithms for a dead-reckoning move (no measurement).
    pub algo_deduce: bool,
    /// A manual move: allowed when guiding is disabled.
    pub manual: bool,
}

impl MoveOptions {
    /// A guide step (`MOVEOPTS_GUIDE_STEP`).
    pub const GUIDE_STEP: MoveOptions = MoveOptions { algo_result: true, algo_deduce: false, manual: false };
    /// A calibration move: no algorithm, no cap, no Dec mode.
    pub const CALIBRATION: MoveOptions = MoveOptions { algo_result: false, algo_deduce: false, manual: false };

    /// From PHD2's bits: 1 result, 2 deduce, 16 manual (4 backlash compensation and 8 graph change nothing here).
    pub fn from_bits(b: u32) -> MoveOptions {
        MoveOptions { algo_result: b & 1 != 0, algo_deduce: b & 2 != 0, manual: b & 16 != 0 }
    }
}

/// The calibration as the output stage needs it, in PHD2's form (`Calibration` and `Mount::m_xRate`, `m_yAngleError`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MountCal {
    /// The direction (camera radians, `atan2(y, x)`) the star moves when the mount is guided West.
    pub x_angle: f64,
    /// The direction the star moves when the mount is guided South.
    pub y_angle: f64,
    /// Pixels per millisecond of pulse, RA (at the declination now) and Dec.
    pub x_rate: f64,
    pub y_rate: f64,
}

/// `norm_angle`: an angle in -pi to pi.
pub fn norm_angle(v: f64) -> f64 {
    let (start, range) = (-PI, 2.0 * PI);
    let ofs = v - start;
    v - (ofs / range).floor() * range
}

impl MountCal {
    /// `m_yAngleError = norm_angle(xAngle - yAngle + pi/2)`: 0 for a perfect mount, and near 180 degrees when the camera is mirrored.
    pub fn y_angle_error(&self) -> f64 {
        norm_angle(self.x_angle - self.y_angle + PI / 2.0)
    }

    /// `TransformCameraCoordinatesToMountCoordinates`: the offset (where the star has to go, in camera pixels) as the distances along
    /// the two mount axes. A non-finite offset is refused (PHD2's invalid point).
    pub fn camera_to_mount(&self, cam: (f64, f64)) -> Option<(f64, f64)> {
        if !(cam.0.is_finite() && cam.1.is_finite()) {
            return None;
        }
        let hyp = cam.0.hypot(cam.1);
        let camera_theta = if cam.0 != 0.0 || cam.1 != 0.0 { cam.1.atan2(cam.0) } else { 0.0 };
        let x_angle = camera_theta - self.x_angle;
        let y_angle = camera_theta - (self.x_angle + self.y_angle_error());
        Some((x_angle.cos() * hyp, y_angle.sin() * hyp))
    }
}

/// `ROUND(x)`: `(int) floor(x + 0.5)`.
pub fn round_ms(x: f64) -> i32 {
    (x + 0.5).floor() as i32
}

/// What one axis did in a step (`MoveResultInfo` and the direction).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AxisMove {
    pub direction: Direction,
    /// The length of the pulse after the Dec mode and the cap (`amountMoved`); 0 when the pulse failed.
    pub duration_ms: i32,
    /// The length the algorithm's output asked for, before either.
    pub requested_ms: i32,
    /// The move was cut to the cap.
    pub limited: bool,
    /// The limit counter has reached [`LIMIT_REACHED_WARN_COUNT`] in this direction and PHD2's alert passed its rate limit and its grace period:
    /// the person is told (`OutputStage::now_s` is the clock of the rate limit).
    pub alert: Option<LimitAlert>,
}

impl AxisMove {
    fn none() -> AxisMove {
        AxisMove { direction: Direction::None, duration_ms: 0, requested_ms: 0, limited: false, alert: None }
    }
}

/// One `MoveOffset`, as `GuideStepInfo` records it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepInfo {
    /// The offset along the mount axes before the algorithms (`mountOfs`); after a dead-reckoning move, the deduced distances.
    pub mount_offset: Option<(f64, f64)>,
    /// The algorithms' outputs (`guideDistanceRA`, `guideDistanceDec`): unclipped, whatever the Dec mode and the cap did.
    pub guide_distance: (f64, f64),
    pub ra: AxisMove,
    pub dec: AxisMove,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoveOutcome {
    pub result: MoveResult,
    /// `None` when PHD2 records no step (a dead-reckoning move with nothing to move, a refused offset).
    pub step: Option<StepInfo>,
    /// The mount offset after the call (the transformed camera offset, or the deduced one).
    pub mount_offset: Option<(f64, f64)>,
}

/// Where the offset comes from.
#[derive(Clone, Copy, Debug)]
pub enum Offset {
    /// The camera offset, to be transformed.
    Camera(f64, f64),
    /// The offset along the mount axes is given (`mountOfs` already valid).
    Mount(f64, f64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LimitCounter {
    count: i32,
    direction: Direction,
}

impl LimitCounter {
    fn new() -> Self {
        LimitCounter { count: 0, direction: Direction::None }
    }
}

/// The scope's part of the output stage: the caps, the Dec guide mode, whether guiding is on and the limit counters.
#[derive(Clone, Debug)]
pub struct OutputStage {
    pub max_ra_ms: i32,
    pub max_dec_ms: i32,
    pub dec_mode: DecMode,
    pub guiding_enabled: bool,
    /// Whether the mount takes guide pulses (it only changes the wording of the limit alert).
    pub can_pulse_guide: bool,
    /// The clock, in seconds, for the alert's rate limit and grace period; set by the caller before a move.
    pub now_s: i64,
    last_alert_s: i64,
    alert_deferred_until_s: i64,
    ra_limit: LimitCounter,
    dec_limit: LimitCounter,
    mutant: Option<Mutant>,
}

impl OutputStage {
    pub fn new(max_ra_ms: i32, max_dec_ms: i32, dec_mode: DecMode) -> OutputStage {
        OutputStage { max_ra_ms, max_dec_ms, dec_mode, guiding_enabled: true, can_pulse_guide: true, now_s: 0, last_alert_s: 0, alert_deferred_until_s: 0, ra_limit: LimitCounter::new(), dec_limit: LimitCounter::new(), mutant: None }
    }

    #[doc(hidden)]
    pub fn set_mutant(&mut self, m: Option<Mutant>) {
        self.mutant = m;
    }

    /// The counts of limited moves in a row, RA and Dec, and the directions (for the tests and the log).
    pub fn limit_counts(&self) -> ((i32, Direction), (i32, Direction)) {
        ((self.ra_limit.count, self.ra_limit.direction), (self.dec_limit.count, self.dec_limit.direction))
    }

    /// `DeferPulseLimitAlertCheck`: no limit alert for two minutes from `now_s`.
    pub fn defer_limit_alert(&mut self) {
        self.alert_deferred_until_s = self.now_s + LIMIT_ALERT_GRACE_S;
    }

    /// `Scope::AlertLimitReached`: the rate limit (30 s, shared by both axes), the grace period, and which message applies.
    fn limit_alert(&mut self, duration: i32, axis: AlertAxis) -> Option<LimitAlert> {
        let now = self.now_s;
        if self.last_alert_s != 0 && now < self.last_alert_s + LIMIT_ALERT_MIN_INTERVAL_S {
            return None;
        }
        self.last_alert_s = now;
        if now < self.alert_deferred_until_s {
            return None;
        }
        let kind = if duration < MAX_DURATION_MAX_MS {
            if duration >= DEFAULT_MAX_DURATION_MS {
                LimitAlertKind::CannotCorrect { can_pulse: self.can_pulse_guide }
            } else {
                LimitAlertKind::CapBelowDefault
            }
        } else {
            LimitAlertKind::AtMaximum
        };
        Some(LimitAlert { axis, kind })
    }

    /// Forget the counters (a new guiding run).
    pub fn reset_limits(&mut self) {
        self.ra_limit = LimitCounter::new();
        self.dec_limit = LimitCounter::new();
    }

    fn round(&self, x: f64) -> i32 {
        if self.mutant == Some(Mutant::RoundInsteadOfFloor) { x.round() as i32 } else { round_ms(x) }
    }

    /// `Scope::MoveAxis`: the pulse `duration` (milliseconds, at least 0) in `direction`, with the Dec mode, the cap and the counter. `pulse`
    /// sends it (PHD2's `Guide`); a result other than `Ok` makes the move count as 0 ms.
    pub fn move_axis(&mut self, direction: Direction, duration: i32, opts: MoveOptions, pulse: &mut dyn FnMut(Direction, i32) -> MoveResult) -> (MoveResult, AxisMove) {
        let mut result = MoveResult::Ok;
        let mut duration = duration;
        let requested = duration;
        let mut limit_reached = false;
        let mut alert = None;
        let cap_ge = self.mutant == Some(Mutant::CapGe);
        let warn = if self.mutant == Some(Mutant::LimitCountFour) { LIMIT_REACHED_WARN_COUNT - 1 } else { LIMIT_REACHED_WARN_COUNT };

        'try_block: {
            if !self.guiding_enabled && !opts.manual {
                result = MoveResult::Error;
                duration = 0;
                break 'try_block;
            }
            match direction {
                Direction::North | Direction::South => {
                    if opts.algo_result || opts.algo_deduce {
                        if self.dec_mode == DecMode::Off || (direction == Direction::South && self.dec_mode == DecMode::NorthOnly) || (direction == Direction::North && self.dec_mode == DecMode::SouthOnly) {
                            duration = 0;
                        }
                        if if cap_ge { duration >= self.max_dec_ms } else { duration > self.max_dec_ms } {
                            duration = self.max_dec_ms;
                            limit_reached = true;
                        }
                        if limit_reached && direction == self.dec_limit.direction {
                            self.dec_limit.count += 1;
                            if self.dec_limit.count >= warn {
                                alert = self.limit_alert(duration, AlertAxis::Dec);
                            }
                        } else {
                            self.dec_limit.count = 0;
                        }
                        self.dec_limit.direction = if limit_reached { direction } else { Direction::None };
                    }
                }
                Direction::East | Direction::West => {
                    if opts.algo_result || opts.algo_deduce {
                        if if cap_ge { duration >= self.max_ra_ms } else { duration > self.max_ra_ms } {
                            duration = self.max_ra_ms;
                            limit_reached = true;
                        }
                        if limit_reached && direction == self.ra_limit.direction {
                            self.ra_limit.count += 1;
                            if self.ra_limit.count >= warn {
                                alert = self.limit_alert(duration, AlertAxis::Ra);
                            }
                        } else {
                            self.ra_limit.count = 0;
                        }
                        self.ra_limit.direction = if limit_reached { direction } else { Direction::None };
                    }
                }
                Direction::None => {}
            }

            if duration > 0 {
                result = pulse(direction, duration);
                if result != MoveResult::Ok {
                    // "guide failed": the error is the pulse's, and nothing was moved
                    duration = 0;
                }
            }
        }
        (result, AxisMove { direction, duration_ms: duration, requested_ms: requested, limited: limit_reached, alert })
    }

    /// `Mount::MoveOffset`: one guide step, or a direct move. `ra` and `dec` are the algorithms of the two axes (the offsets go through
    /// them when `opts.algo_result`), `pulse` sends a pulse.
    pub fn move_offset(
        &mut self,
        cal: &MountCal,
        ofs: Offset,
        opts: MoveOptions,
        ra: &mut dyn AxisAlgorithm,
        dec: &mut dyn AxisAlgorithm,
        pulse: &mut dyn FnMut(Direction, i32) -> MoveResult,
    ) -> MoveOutcome {
        let (mut x_distance, mut y_distance);
        let mount_offset;
        if opts.algo_deduce {
            x_distance = ra.deduce_result();
            y_distance = dec.deduce_result();
            if x_distance == 0.0 && y_distance == 0.0 {
                return MoveOutcome { result: MoveResult::Ok, step: None, mount_offset: None };
            }
            mount_offset = Some((x_distance, y_distance));
        } else {
            let mo = match ofs {
                Offset::Mount(x, y) => Some((x, y)),
                Offset::Camera(x, y) => cal.camera_to_mount((x, y)),
            };
            let Some(mo) = mo else {
                return MoveOutcome { result: MoveResult::Error, step: None, mount_offset: None };
            };
            mount_offset = Some(mo);
            x_distance = mo.0;
            y_distance = mo.1;
            if opts.algo_result {
                x_distance = ra.result(x_distance);
                y_distance = dec.result(y_distance);
            }
        }

        let x_direction = if x_distance > 0.0 { Direction::West } else { Direction::East };
        let y_direction = if y_distance > 0.0 { Direction::South } else { Direction::North };

        let requested_x = self.round((x_distance / cal.x_rate).abs());
        let (mut result, x_move) = self.move_axis(x_direction, requested_x, opts, pulse);
        let mut y_move = AxisMove::none();
        y_move.direction = y_direction;
        if result != MoveResult::ErrorSlewing && result != MoveResult::ErrorAoLimitReached {
            let requested_y = self.round((y_distance / cal.y_rate).abs());
            let (r, m) = self.move_axis(y_direction, requested_y, opts, pulse);
            result = r;
            y_move = m;
        }
        MoveOutcome { result, step: Some(StepInfo { mount_offset, guide_distance: (x_distance, y_distance), ra: x_move, dec: y_move }), mount_offset }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phd2::algo::Identity;

    fn cal() -> MountCal {
        MountCal { x_angle: 0.0, y_angle: PI / 2.0, x_rate: 0.5, y_rate: 0.5 }
    }

    fn run(stage: &mut OutputStage, ofs: (f64, f64), opts: MoveOptions) -> (MoveOutcome, Vec<(Direction, i32)>) {
        let mut sent = vec![];
        let out = stage.move_offset(&cal(), Offset::Mount(ofs.0, ofs.1), opts, &mut Identity, &mut Identity, &mut |d, ms| {
            sent.push((d, ms));
            MoveResult::Ok
        });
        (out, sent)
    }

    #[test]
    fn a_pulse_is_floor_of_half_more_with_no_minimum() {
        let mut s = OutputStage::new(2500, 2500, DecMode::Both);
        // 0.25 px at 0.5 px/ms is exactly 0.5 ms: it rounds up to 1 ms, and a pulse of 1 ms is sent (PHD2 has no minimum pulse)
        let (o, sent) = run(&mut s, (0.25, 0.0), MoveOptions::GUIDE_STEP);
        assert_eq!(sent, vec![(Direction::West, 1)]);
        assert_eq!(o.step.unwrap().ra.duration_ms, 1);
        let (_, sent) = run(&mut s, (0.2, 0.0), MoveOptions::GUIDE_STEP);
        assert!(sent.is_empty(), "under half a millisecond rounds to none");
        let (_, sent) = run(&mut s, (-3.0, 3.0), MoveOptions::GUIDE_STEP);
        assert_eq!(sent, vec![(Direction::East, 6), (Direction::South, 6)]);
    }

    #[test]
    fn the_cap_cuts_the_move_and_five_more_in_a_row_raise_the_alert() {
        let mut s = OutputStage::new(100, 100, DecMode::Both);
        let mut alerts = vec![];
        for i in 0..8 {
            let (o, _) = run(&mut s, (100.0, 0.0), MoveOptions::GUIDE_STEP);
            let ra = o.step.unwrap().ra;
            assert_eq!((ra.duration_ms, ra.requested_ms, ra.limited), (100, 200, true));
            alerts.push(ra.alert.is_some());
            let _ = i;
        }
        // the first limited move sets the direction (count 0), the next five count 1 to 5: the alert is due from the sixth move
        assert_eq!(alerts, vec![false, false, false, false, false, true, true, true]);
        // a move the other way, or one that is not limited, starts the count again
        run(&mut s, (-100.0, 0.0), MoveOptions::GUIDE_STEP);
        assert_eq!(s.limit_counts().0, (0, Direction::East));
        run(&mut s, (1.0, 0.0), MoveOptions::GUIDE_STEP);
        assert_eq!(s.limit_counts().0, (0, Direction::None));
    }

    #[test]
    fn the_dec_mode_zeroes_a_dec_move_and_the_algorithm_output_is_kept_in_the_step() {
        let mut s = OutputStage::new(2500, 2500, DecMode::NorthOnly);
        // y > 0 is a South move in PHD2: refused in North-only
        let (o, sent) = run(&mut s, (0.0, 4.0), MoveOptions::GUIDE_STEP);
        assert!(sent.is_empty());
        let st = o.step.unwrap();
        assert_eq!((st.dec.duration_ms, st.dec.requested_ms, st.dec.limited), (0, 8, false));
        assert_eq!(st.guide_distance, (0.0, 4.0), "the algorithm's output is not clipped by the mode");
        let (_, sent) = run(&mut s, (0.0, -4.0), MoveOptions::GUIDE_STEP);
        assert_eq!(sent, vec![(Direction::North, 8)]);
        // a calibration move is not subject to the mode or the cap
        let (_, sent) = run(&mut s, (0.0, 4.0), MoveOptions::CALIBRATION);
        assert_eq!(sent, vec![(Direction::South, 8)]);
    }

    #[test]
    fn a_failed_pulse_is_counted_as_nothing_and_a_slew_skips_the_other_axis() {
        let mut s = OutputStage::new(2500, 2500, DecMode::Both);
        let out = s.move_offset(&cal(), Offset::Mount(2.0, 2.0), MoveOptions::GUIDE_STEP, &mut Identity, &mut Identity, &mut |_, _| MoveResult::ErrorSlewing);
        assert_eq!(out.result, MoveResult::ErrorSlewing);
        let st = out.step.unwrap();
        assert_eq!((st.ra.duration_ms, st.dec.duration_ms), (0, 0));
        assert_eq!(st.dec.direction, Direction::South);
        s.guiding_enabled = false;
        let (o, sent) = run(&mut s, (2.0, 0.0), MoveOptions::GUIDE_STEP);
        assert!(sent.is_empty() && o.result == MoveResult::Error);
        let (_, sent) = run(&mut s, (2.0, 0.0), MoveOptions { manual: true, ..MoveOptions::CALIBRATION });
        assert_eq!(sent.len(), 1, "a manual move is allowed while guiding is off");
    }

    #[test]
    fn the_transform_is_the_angle_decomposition() {
        let c = MountCal { x_angle: 0.3, y_angle: 0.3 + PI / 2.0, x_rate: 1.0, y_rate: 1.0 };
        assert!(c.y_angle_error().abs() < 1e-12);
        // a point on the x axis has no y part
        let (x, y) = c.camera_to_mount((0.3f64.cos() * 5.0, 0.3f64.sin() * 5.0)).unwrap();
        assert!((x - 5.0).abs() < 1e-12 && y.abs() < 1e-12);
        assert!(c.camera_to_mount((f64::NAN, 0.0)).is_none());
        // a mirrored camera has an error near 180 degrees
        let m = MountCal { x_angle: 0.0, y_angle: -PI / 2.0, x_rate: 1.0, y_rate: 1.0 };
        assert!((m.y_angle_error().abs() - PI).abs() < 1e-12);
    }
}
