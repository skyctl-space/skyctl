//! Calibration and guiding. The image-to-axes mapping and direction maths are
//! ported from Vidoxide's `guiding.rs`; the timing logic is restructured as
//! pure state machines driven by the caller.

use serde::Serialize;
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use skyctl_core::{Mat2, Vec2};

#[derive(Copy, Clone, Debug, PartialEq, Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct Calibration {
    /// Image-space unit vector of positive primary-axis motion.
    pub primary_dir: Vec2,
    /// Image-space unit vector of positive secondary-axis motion.
    pub secondary_dir: Vec2,
    pub img_to_axes: Mat2,
    /// Measured response: image pixels moved per second at 1x sidereal guide rate, per axis.
    /// This is what lets the guider size its pulses for any pixel scale.
    pub rate: [f64; 2],
    /// Set only for a calibration made on a mount in alt-az mode (absent from the JSON otherwise). It marks the frame the axes belong to, so
    /// such a calibration is never used on an equatorial mount or the other way round, and keeps the altitude the azimuth rate was measured at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub altaz: Option<AltAzCal>,
}

/// What an alt-az calibration remembers (`Calibration::altaz`).
#[derive(Copy, Clone, Debug, PartialEq, Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct AltAzCal {
    /// Altitude of the target when the calibration was made, degrees; `None` when it was not known (no site).
    pub altitude_deg: Option<f64>,
}

/// Above this altitude an alt-az mount's azimuth axis moves the picture too little per step (the "keyhole"): no calibration, guiding pauses.
pub const ALTAZ_ZENITH_DEG: f64 = 80.0;
/// Guiding resumes when the target is back below this (so it does not switch on and off at the limit).
pub const ALTAZ_ZENITH_RESUME_DEG: f64 = 79.5;

impl Calibration {
    /// How the primary (azimuth) axis' response at `altitude_deg` compares with its response at the altitude of the calibration: an azimuth
    /// turn moves the sky by cos(altitude) of itself. 1 for an equatorial calibration, or when either altitude is not known.
    pub fn primary_gain_at(&self, altitude_deg: Option<f64>) -> f64 {
        let (Some(AltAzCal { altitude_deg: Some(then) }), Some(now)) = (self.altaz, altitude_deg) else { return 1.0 };
        let cos = |a: f64| a.min(ALTAZ_ZENITH_DEG).to_radians().cos();
        cos(now) / cos(then)
    }

    /// Builds the calibration from the image displacement seen while each axis was guided at `speed`
    /// (multiples of sidereal) for `secs` seconds. Fails if the directions are (nearly) parallel.
    pub fn from_motion(primary: Vec2, secondary: Vec2, secs: f64, speed: f64) -> Option<Calibration> {
        Calibration::from_motion_axes(primary, secondary, [secs, secs], speed)
    }

    /// As `from_motion`, for moves that lasted `secs[axis]` each (a move stopped early at the frame edge is shorter than planned).
    pub fn from_motion_axes(primary: Vec2, secondary: Vec2, secs: [f64; 2], speed: f64) -> Option<Calibration> {
        let p = primary.normalized()?;
        let s = secondary.normalized()?;
        if (p.x * s.y - p.y * s.x).abs() < 0.2 {
            return None;
        }
        let per = [secs[0] * speed, secs[1] * speed];
        if per.iter().any(|v| !(v.is_finite() && *v > 0.0)) { return None; }
        Some(Calibration {
            primary_dir: p,
            secondary_dir: s,
            img_to_axes: Mat2::from_cols(p, s).invert()?,
            rate: [primary.len() / per[0], secondary.len() / per[1]],
            altaz: None,
        })
    }

    /// Unit vector in axes space that moves the image along `image_offset`.
    pub fn guiding_direction(&self, image_offset: Vec2) -> Option<Vec2> {
        self.img_to_axes.apply(image_offset).normalized()
    }
}

/// Offsets larger than this (pixels), seen in sparse bursts, need a second burst to confirm them before the guider pulses.
const CONFIRM_PX: f64 = 40.0;

/// The longest single guide command: the mount ends a timed pulse by itself after 3 s.
const MAX_PULSE_CHUNK: Duration = Duration::from_millis(2500);

/// The longest single guide pulse the guider itself asks for, on either axis. A live ZWO AM3 session (2026-12-15, Sun, Dec drift 7 px/min) answered
/// Dec pulses of 0.24 to 0.5 s as calibrated (gain 0.9 to 1.0) but pulses of 0.8 s and more 3 to 8 times too far, the wrong way round, and
/// the guider stopped three times. A bigger error is corrected by several short pulses, one per judgement, `GUIDE_SETTLE` apart.
pub const MAX_GUIDE_PULSE: Duration = Duration::from_millis(400);
/// While the error is beyond `FAR_DEADBANDS` dead bands the pulse cap grows in proportion to it (error / `FAR_DEADBANDS` dead bands times the cap), up to this:
/// a 400 ms cap and one judgement per 8 s correct under 20 px/min, less than the Sun drifts in a simulator (12 to 15 px/min) and the 112 px a mount
/// fault left on 2026-12-15 could not be walked back. The pulse is still worked out from the calibrated rate (and `AGGRESSION`), so it never overshoots by design.
pub const MAX_GUIDE_PULSE_FAR: Duration = Duration::from_millis(1500);
/// The longest pulse with real-length pulses on (`GuideParams::real_length`), near the target and far from it.
pub const REAL_PULSE_CAP: Duration = Duration::from_millis(2500);
pub const REAL_PULSE_CAP_FAR: Duration = Duration::from_secs(5);
/// The error, in dead bands, up to which the cap stays `MAX_GUIDE_PULSE`.
pub const FAR_DEADBANDS: f64 = 3.0;
/// The wait after a pulse while the error is beyond `FAR_DEADBANDS` dead bands (shorter than `GUIDE_SETTLE`).
pub const GUIDE_SETTLE_FAR: Duration = Duration::from_secs(4);
/// The least time between the end of a pulse and the next judgement: the mount and the measurement settle before the response is read
/// (the window of 10 s is then half full at the first judgement). `GuideParams::settle` is this by default.
pub const GUIDE_SETTLE: Duration = Duration::from_secs(8);
/// The Dec axis is acted on at half the overall dead band (the user's `deadband_px` stays the upper bound), never below this: the averaged
/// position of the Sun's partial limb jitters by +-2 to 3 px, so 5 px is just above the noise (the owner's session showed 9.5 px error "averaged").
pub const DEC_DEADBAND_FLOOR_PX: f64 = 5.0;
pub const DEC_DEADBAND_SHARE: f64 = 0.5;

/// Back-off after a divergence (the error kept growing after corrections): no pulses for `BACKOFF_PAUSE` (the mount keeps tracking), then the
/// next `BACKOFF_HALF` corrections run at half the gain and half the longest pulse, the next `BACKOFF_RAMP` at three quarters, then normal.
/// The guider stops for good only at `BACKOFF_STOP_AFTER` divergences within `BACKOFF_WINDOW`.
pub const BACKOFF_PAUSE: Duration = Duration::from_secs(15);
pub const BACKOFF_HALF: u32 = 3;
pub const BACKOFF_RAMP: u32 = 2;
pub const BACKOFF_STOP_AFTER: usize = 3;
pub const BACKOFF_WINDOW: Duration = Duration::from_secs(600);
/// The loop corrects at most this fraction of the measured error per cycle (the user's `gain` is used when it is lower). A correction of the
/// whole error is stable only while the mount answers with a gain below 2; the live AM3 answered 1.0 to 1.4 normally and 1.8 to 2.6 in spikes
/// (the Dec rate itself came out 12.4, 18.4 and 15.6 px/s in three calibrations), with pulse motion arriving late: gains of 2.27 and then -6.35.
/// At 0.55 the loop stays stable up to a true gain of 3.6.
pub const AGGRESSION: f64 = 0.55;
/// The effective rate of an axis is the median of its last `RATE_RESPONSES` measured responses (needs `RATE_MIN_RESPONSES`), from pulses that were
/// expected to move the image at least `RATE_MIN_PX`, each response limited to a factor of `RATE_BOUNDS` of the calibrated rate.
pub const RATE_RESPONSES: usize = 5;
pub const RATE_MIN_RESPONSES: usize = 3;
pub const RATE_MIN_PX: f64 = 3.0;
pub const RATE_BOUNDS: (f64, f64) = (0.5, 1.5);
/// A sparse (burst) judgement may queue at most this many short pulses on one axis, `GUIDE_SETTLE` apart.
const SPARSE_MAX_PULSES: usize = 3;

/// Guide speeds in multiples of the sidereal rate, signed, per axis.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct GuideCommand {
    pub primary: f64,
    pub secondary: f64,
}

impl GuideCommand {
    pub const STOP: GuideCommand = GuideCommand { primary: 0.0, secondary: 0.0 };
}

/// The guider corrects the mount's *drift*, not the seeing: it averages the measured position over a window
/// (so atmospheric jitter cancels), ignores offsets inside a dead band, and sends small, gentle pulses, then
/// waits for a fresh average before judging again.
#[derive(Copy, Clone, Debug)]
pub struct GuideParams {
    /// Averaging window for the position estimate.
    pub window: Duration,
    /// Averaged offsets smaller than this (pixels) are left alone.
    pub deadband_px: f64,
    /// Fraction of the averaged error corrected per pulse (< 1: never over-correct).
    pub gain: f64,
    /// Guide rate for pulses, multiples of sidereal (gentle; the AM3 accepts 0.1-0.9).
    pub speed: f64,
    /// Faster rate (and longer pulses) used only while the averaged error exceeds `fast_above_px`,
    /// e.g. after a manual slew, so large offsets are not corrected at the gentle rate.
    pub fast_speed: f64,
    pub fast_above_px: f64,
    /// Pause after a correction before the next judgement, so the window refills with post-pulse positions.
    pub min_interval: Duration,
    pub max_pulse: Duration,
    /// How much of the interval to the next judgement the learned drift is compensated for in advance: 0.5 aims where the target
    /// will be half-way, 1.0 at the end of it (a constant drift then leaves a smaller steady offset).
    pub ff_fraction: f64,
    /// Integral term: this fraction of each judged error (outside the dead band) is added to a running sum that is added to the next
    /// errors, limited to `integral_limit_px`. 0 is a purely proportional loop (the Sun and the Moon).
    pub ki: f64,
    pub integral_limit_px: f64,
    /// Extra dead band per mount axis (pixels of image motion along the axis, primary then secondary): a correction on an axis
    /// whose wanted motion is below it is not sent. 0 leaves the overall `deadband_px` alone.
    pub axis_deadband_px: [f64; 2],
    /// The guider may raise the speed of an axis by itself when its pulses are cut short by `max_pulse` (see `BOOST_AFTER`). On by default.
    pub self_boost: bool,
    /// Longest pulse on either axis (`MAX_GUIDE_PULSE`); a longer correction is made by several judgements.
    pub pulse_cap: Duration,
    /// Least time from the end of a pulse to the next judgement (`GUIDE_SETTLE`; the shorter `min_interval` still applies).
    pub settle: Duration,
    /// The cap grows to this while the error is far (`MAX_GUIDE_PULSE_FAR`), and the settle shortens to `settle_far` (`GUIDE_SETTLE_FAR`).
    pub pulse_cap_far: Duration,
    pub settle_far: Duration,
    /// Declination acts at this error (px) instead of the dead band: `None` derives it (`dec_deadband`), `Some(x)` pins it (tests, the old behaviour).
    pub dec_deadband_px: Option<f64>,
    /// Back off on a divergence instead of stopping at once (see `BACKOFF_PAUSE`). Off: the first divergence stops.
    pub backoff: bool,
    /// The most of the error corrected per cycle (`AGGRESSION`); the lower of this and `gain` is used.
    pub aggression: f64,
    /// Size pulses with the rate measured from the responses (`RATE_RESPONSES`), not only the calibrated one.
    pub adaptive_rate: bool,
    /// Judge from the window's median, averaging only the samples near it (a jump of the tracker, a passing cloud, does not pull the estimate).
    /// The Moon's preset; the Sun and planets average every sample.
    pub robust: bool,
    /// Do not judge (hold, send nothing) while the robust spread of the window, per axis, is above this (px): thin cloud on an anchor.
    /// 0 is off.
    pub scatter_hold_px: f64,
    /// The setting "real-length pulses" (issue #540): the engine applies `real_length()` on a USB link only; over Bluetooth the 0.4 s cap stays
    /// (stuck pulses come with that link). Off by default. Read by the engine, not by the guider.
    pub real_pulses: bool,
}

impl Default for GuideParams {
    fn default() -> Self {
        GuideParams {
            window: Duration::from_secs(10),
            deadband_px: 3.0,
            gain: 0.7,
            speed: 0.2,
            fast_speed: 0.8,
            fast_above_px: 20.0,
            min_interval: Duration::from_secs(6),
            max_pulse: Duration::from_millis(1500),
            ff_fraction: 0.5,
            ki: 0.0,
            integral_limit_px: 0.0,
            axis_deadband_px: [0.0, 0.0],
            self_boost: true,
            pulse_cap: MAX_GUIDE_PULSE,
            settle: GUIDE_SETTLE,
            pulse_cap_far: MAX_GUIDE_PULSE_FAR,
            settle_far: GUIDE_SETTLE_FAR,
            dec_deadband_px: None,
            backoff: true,
            aggression: AGGRESSION,
            adaptive_rate: true,
            robust: false,
            scatter_hold_px: 0.0,
            real_pulses: false,
        }
    }
}

impl GuideParams {
    /// Real-length pulses over a USB link (issue #540): a pulse is as long as the calibrated rate asks, up to `REAL_PULSE_CAP` (`REAL_PULSE_CAP_FAR`
    /// when the error is far), sent as back-to-back commands of at most `MAX_PULSE_CHUNK` (the AM3 ends a command by itself after 3 s). The
    /// judgement, the dead band, the gain and `AGGRESSION` are unchanged, so it still never corrects more than a share of the error per cycle.
    /// The 2026-12-15 short-pulse limit was a Bluetooth finding; over USB there were no stuck pulses in about 1000 (issue #1276).
    pub fn real_length(mut self) -> GuideParams {
        self.pulse_cap = REAL_PULSE_CAP;
        self.pulse_cap_far = REAL_PULSE_CAP_FAR;
        self.max_pulse = self.max_pulse.max(REAL_PULSE_CAP_FAR);
        self
    }

    /// The guider as it was before 2026-12-15: pulses up to `max_pulse`, one dead band for both axes, the first divergence stops. For the tests that
    /// show what the new behaviour fixes.
    pub fn legacy(mut self) -> GuideParams {
        self.pulse_cap = Duration::from_secs(3600);
        self.settle = Duration::ZERO;
        self.pulse_cap_far = self.pulse_cap;
        self.settle_far = Duration::ZERO;
        self.dec_deadband_px = Some(self.deadband_px);
        self.backoff = false;
        self.aggression = f64::INFINITY;
        self.adaptive_rate = false;
        self.robust = false;
        self.scatter_hold_px = 0.0;
        self
    }

    /// The error (px, along the declination axis) at which that axis is corrected: half the dead band, but not below the noise floor
    /// `DEC_DEADBAND_FLOOR_PX`, and never above the dead band the user chose (a dead band the user made smaller than the floor is theirs).
    /// The planet profile (integral term) keeps one dead band.
    pub fn dec_deadband(&self) -> f64 {
        match self.dec_deadband_px {
            Some(v) => v,
            None if self.ki > 0.0 => self.deadband_px,
            None => (self.deadband_px * DEC_DEADBAND_SHARE).max(DEC_DEADBAND_FLOOR_PX).min(self.deadband_px),
        }
    }

    /// The planet profile's tuning, applied on top of the usual parameters (the Sun and the Moon do not use it): a planet's centre is
    /// measured to a pixel and its drift is steady, so a small integral term removes the offset a proportional loop leaves against it,
    /// and right-ascension errors below 6 px are left alone (the pulses there respond weakly and chase a slow wander).
    /// Why these numbers: see the planet scenario in the tests of this file and docs/guide/track.md.
    pub fn planet(mut self) -> GuideParams {
        self.ki = PLANET_KI;
        self.integral_limit_px = PLANET_INTEGRAL_LIMIT_PX;
        self.axis_deadband_px = [PLANET_RA_DEADBAND_PX, 0.0];
        // Saturn, 2026-12-17 (issue #773): the Moon's numbers (25 s, 25 px, gain 0.3, fast above 80 px) were still saved and let a 1 px/s drift
        // grow to 55 to 80 px. A planet's centre is measured to a pixel, so its own range ends here whatever was saved for the Moon.
        self.window = self.window.min(PLANET_WINDOW_MAX);
        self.deadband_px = self.deadband_px.min(PLANET_DEADBAND_MAX_PX);
        self.gain = self.gain.max(PLANET_GAIN_MIN);
        self.fast_above_px = self.fast_above_px.min(PLANET_FAST_ABOVE_MAX_PX);
        self
    }
}

impl GuideParams {
    /// The Moon's tuning, applied on top of the usual parameters. A crater (anchor mode) is not a limb: the tracker's position jumps by
    /// about 8 px from frame to frame and wanders by 10 px or more for seconds, and in thin cloud by 30 px (the session of 2026-12-15 sat
    /// at 11 to 56 px of averaged error and sent a pulse in both axes almost every cycle, and the measured responses to pulses of about
    /// 10 px pointed anywhere). So: one dead band of 25 px for both axes (the Sun's Dec half-share is for a limb with 2 to 3 px of
    /// jitter), a longer window and settle (25 s, 20 s), a median before the average, a gain of 0.3, the calibrated rate only (a response
    /// no bigger than the noise teaches nothing), the fast speed only above 80 px, and a hold while the window's spread says cloud.
    /// The dead band is at least 25 px and the gain at most 0.3 whatever the user saved (a larger dead band or a smaller gain is kept); the
    /// window and the fast threshold are the user's where they differ from the default, else the preset's. No integral term (a follow-up). Why these numbers: `moon_run` in the tests and docs/guide/track.md.
    pub fn moon(mut self) -> GuideParams {
        let d = GuideParams::default();
        if self.window == d.window { self.window = MOON_WINDOW; }
        // the owner's decision: on the Moon the preset's dead band is a minimum and its gain a maximum, whatever was saved (12 px and 0.5 were saved for the Sun)
        self.deadband_px = self.deadband_px.max(MOON_DEADBAND_PX);
        self.gain = self.gain.min(MOON_GAIN);
        if self.fast_above_px == d.fast_above_px { self.fast_above_px = MOON_FAST_ABOVE_PX; }
        if self.settle == d.settle { self.settle = MOON_SETTLE; }
        self.dec_deadband_px = Some(self.deadband_px);
        self.adaptive_rate = false;
        self.robust = true;
        self.scatter_hold_px = MOON_SCATTER_HOLD_PX;
        self
    }
}

pub const MOON_WINDOW: Duration = Duration::from_secs(25);
pub const MOON_SETTLE: Duration = Duration::from_secs(20);
pub const MOON_DEADBAND_PX: f64 = 25.0;
pub const MOON_GAIN: f64 = 0.3;
pub const MOON_FAST_ABOVE_PX: f64 = 80.0;
pub const MOON_SCATTER_HOLD_PX: f64 = 14.0;

pub const PLANET_KI: f64 = 0.25;
pub const PLANET_INTEGRAL_LIMIT_PX: f64 = 15.0;
pub const PLANET_RA_DEADBAND_PX: f64 = 6.0;
/// The planet profile's own limits on what was saved (issue #773): a longer window, a wider dead band, a lower gain or a higher fast threshold
/// (the Moon's) is brought back to these. The Aggressiveness slider's planet range (`aggressiveness::Baseline::Planet`) ends at the same numbers.
pub const PLANET_WINDOW_MAX: Duration = Duration::from_secs(10);
pub const PLANET_DEADBAND_MAX_PX: f64 = 4.0;
pub const PLANET_GAIN_MIN: f64 = AGGRESSION;
pub const PLANET_FAST_ABOVE_MAX_PX: f64 = 25.0;

/// Keeps the tracked position on `target` by correcting slow drift.
pub struct Guider {
    pub target: Vec2,
    cal: Calibration,
    /// See `set_primary_gain`.
    primary_gain: f64,
    params: GuideParams,
    samples: VecDeque<(Instant, Vec2)>,
    /// Pulses still to send after the current one (axis by axis: the mount has one guide rate).
    pending: VecDeque<(GuideCommand, Duration)>,
    pulse_end: Option<Instant>,
    judge_after: Option<Instant>,
    filtered_error: Option<Vec2>,
    /// The last correction was large, so the error dwarfs any seeing: re-check quickly instead of averaging for long.
    quick: bool,
    /// Total image motion (pixels) the pulses sent so far were meant to produce. Position minus this is what the mount
    /// would have done on its own: its drift, whatever the guider did.
    applied: Vec2,
    /// Measurements arrive in short bursts with long gaps (lane recordings): samples are only collected by `step`, and
    /// the caller says when to judge them (`judge_now`), e.g. when a burst ends.
    sparse: bool,
    /// The mount's learned unguided drift, px/s (from `DriftModel`): corrections aim where the Sun will be half-way to the
    /// next judgement, so a constant drift does not leave a constant offset (drift x interval / gain) behind.
    drift: Option<Vec2>,
    last_judge: Option<Instant>,
    /// Sparse mode: the large offset seen at the previous judgement, to be confirmed by the next before acting on it.
    pending_offset: Option<(Instant, Vec2)>,
    /// Divergence watchdog: the averaged offset (pixels) at the last judgement, whether pulses were sent for it, and in how many judgements in a
    /// row the offset was larger than before although pulses had been sent. A mount that moves the wrong way (axes reversed by a flip, a
    /// calibration that does not fit) makes every correction worse; seeing and drift cannot do that three times running.
    last_offset_len: Option<f64>,
    integral: Vec2,
    last_sent: bool,
    growing: u32,
    diverged: bool,
    /// Second divergence rule (a wrong orientation seen early, issue #304): the averaged offsets at the last judgements, each reached after
    /// pulses were sent for the one before it (the list starts again at any judgement that sent nothing, and when the target moves).
    trend: VecDeque<(Instant, f64)>,
    trend_target: Vec2,
    /// The caller does not want a pulse started now (frames are being recorded): the guider keeps collecting and averaging, so
    /// `filtered_error` stays current, but `judge` sends nothing and changes nothing else. See `set_hold`.
    hold: bool,
    /// The last judgement found the window too scattered (`GuideParams::scatter_hold_px`).
    scatter_held: bool,
    /// When not held: the longest time the pulses started by one judgement may add up to (the gap before the next burst starts).
    budget: Option<Duration>,
    /// Per axis: the factor on `params.speed` the guider raised itself to because the pulses it needed were cut short by `max_pulse`
    /// (1.0 = the user's speed), and the judgements in a row that were capped / were not.
    boost: [f64; 2],
    capped_run: [u32; 2],
    /// Sign of the error along each axis at the last capped judgement (0 when the last one was not capped).
    capped_sign: [f64; 2],
    free_run: [u32; 2],
    boosts: Vec<GuideBoost>,
    /// Divergences seen (times), for the back-off; no pulses until `backoff_until`; corrections left at reduced strength; a raise of the
    /// declination speed is not allowed once the guider has diverged.
    divergences: VecDeque<Instant>,
    backoff_until: Option<Instant>,
    caution_left: u32,
    dec_boost_locked: bool,
    backoffs: Vec<GuideBackoff>,
    /// Direction (sign) of the last pulse per axis, and whether a reversal of it has been seen once already (it needs a second judgement).
    last_dir: [f64; 2],
    reversal_seen: [bool; 2],
    /// Per axis: what the last pulse was expected to move (axis coordinates, signed) and the error along the axis before it.
    last_pulse: [Option<(f64, f64)>; 2],
    /// Measured responses over expected, per axis, newest last; the median (bounded) is the factor on the calibrated rate in use.
    responses: [VecDeque<f64>; 2],
    /// The large-error centring mode (`with_centring`): off, or the error above which it starts, and its state.
    centre_above_px: f64,
    centre: CentreState,
}

/// The large-error centring mode of a guider that has to bring the target back from far away (after a meridian flip): back-to-back pulses
/// at the fast speed on both axes, each move sized from a fresh averaged measurement through the calibration (`CENTRE_GAIN`, never more
/// than the error less `centre_margin`), judged again when it has run, until the error is under two dead bands (`centre_handover`), then
/// normal guiding takes over. The first move of each axis is a short probe (`CENTRE_PROBE`): a probe that moves the picture the wrong
/// way stops the mode and the guider (`wrong_way`), so a calibration for the other side of the pier cannot drive the target away.
/// The flip of 2026-12-22 (ZWO AM3, 1217 px off, Dec at 0.5x in 1.5 s pulses one judgement every 5.6 s) walked back at 2.3 px/s.
#[derive(Clone, Debug, Default)]
struct CentreState {
    active: bool,
    done: bool,
    /// The last move: the error along each axis before it (axis px) and what it was expected to move (axis px, signed; 0 = not moved).
    last: Option<([f64; 2], [f64; 2])>,
    /// The last move as sent: the error in the picture before it and, per axis, the signed speed times the seconds.
    sent: Option<(Vec2, [f64; 2])>,
    /// What every judged move did: the picture's displacement and the speed times seconds it was made with (`centring_calibration`).
    seen: Vec<(Vec2, [f64; 2])>,
    /// The mode ended because the error reached the hand-over, not because it stalled or went wrong.
    arrived: bool,
    /// Per axis: measured over expected of the moves so far (starts at 1), and whether a move of that axis has been seen to go the right way.
    factor: [f64; 2],
    confirmed: [bool; 2],
    stalls: u32,
    wrong_way: bool,
    events: Vec<CentreEvent>,
}

/// What the centring mode did, for the journal (`guide_centring` events).
#[derive(Clone, Debug, PartialEq)]
pub enum CentreEvent {
    /// The mode started at this averaged error (px).
    Started { offset_px: f64 },
    /// One move was sent: per axis the planned image motion along it (px, signed) and the pulse time (s).
    Move { offset_px: f64, planned_px: [f64; 2], secs: [f64; 2], probe: [bool; 2] },
    /// The error is under the hand-over threshold: normal guiding goes on.
    Done { offset_px: f64, moves: u32 },
    /// The moves stopped having an effect (the picture moved less than a quarter of what was sent, twice): normal guiding goes on.
    Stalled { offset_px: f64 },
    /// A move made the picture go the wrong way: the guider stops (`wrong_way`).
    WrongWay { axis: usize, expected_px: f64, moved_px: f64, offset_px: f64 },
}

/// The share of the measured error one centring move corrects.
pub const CENTRE_GAIN: f64 = 0.9;
/// The longest centring move on one axis (sent as back-to-back pulses of at most `MAX_PULSE_CHUNK`), and the first one of each axis (a probe).
pub const CENTRE_MOVE_MAX: Duration = Duration::from_secs(30);
pub const CENTRE_PROBE: Duration = Duration::from_secs(2);
/// The wait after a centring move before the picture is measured again (then at least `CENTRE_MIN_SAMPLES` positions over 1.5 s are averaged).
pub const CENTRE_SETTLE: Duration = Duration::from_secs(2);
pub const CENTRE_MIN_SAMPLES: usize = 5;
/// A move that was expected to move the picture at least this far along its axis is judged; one that moved it back by more than
/// `CENTRE_WRONG_WAY` of that went the wrong way.
pub const CENTRE_CHECK_MIN_PX: f64 = 20.0;
pub const CENTRE_WRONG_WAY: f64 = 0.3;
pub const CENTRE_HANDOVER_MIN_PX: f64 = 20.0;
pub const CENTRE_MARGIN_MIN_PX: f64 = 5.0;

/// The least each axis has moved the picture in the centring (px) for its calibration to be taken from it.
pub const CENTRE_CAL_MIN_PX: f64 = 100.0;
/// The fitted axes must be square within this (degrees), agree with the turned-over calibration's directions within `CENTRE_CAL_DIR_DEG`,
/// and have rates between these shares of it (2026-12-23 on the AM3: the RA holds ran 1.45 times the calibrated rate).
pub const CENTRE_CAL_SQUARE_DEG: f64 = 10.0;
pub const CENTRE_CAL_DIR_DEG: f64 = 20.0;
pub const CENTRE_CAL_RATE: (f64, f64) = (0.6, 1.8);

fn fit_centring(seen: &[(Vec2, [f64; 2])], cal: &Calibration) -> Option<Calibration> {
    let (mut s00, mut s01, mut s11) = (0.0, 0.0, 0.0);
    let (mut r0, mut r1) = (Vec2::default(), Vec2::default());
    for (d, x) in seen {
        s00 += x[0] * x[0];
        s01 += x[0] * x[1];
        s11 += x[1] * x[1];
        r0 = r0 + *d * x[0];
        r1 = r1 + *d * x[1];
    }
    let det = s00 * s11 - s01 * s01;
    // moves that always ran both axes in the same proportion cannot say which did what
    if !(det > 0.05 * s00 * s11 && det > 0.0) { return None; }
    let a = (r0 * s11 - r1 * s01) * (1.0 / det);
    let b = (r1 * s00 - r0 * s01) * (1.0 / det);
    let rate = [a.len(), b.len()];
    if !(rate[0] > 0.0 && rate[1] > 0.0) { return None; }
    let n = seen.len() as f64;
    let moved = |i: usize| seen.iter().map(|(_, x)| (x[i] * rate[i]).abs()).sum::<f64>();
    let rms = (seen.iter().map(|(d, x)| (*d - a * x[0] - b * x[1]).len().powi(2)).sum::<f64>() / n).sqrt();
    let mean = seen.iter().map(|(d, _)| d.len()).sum::<f64>() / n;
    if moved(0) < CENTRE_CAL_MIN_PX || moved(1) < CENTRE_CAL_MIN_PX || rms > (0.05 * mean).max(8.0) { return None; }
    let (p, q) = (a * (1.0 / rate[0]), b * (1.0 / rate[1]));
    if (p.x * q.x + p.y * q.y).abs() > CENTRE_CAL_SQUARE_DEG.to_radians().sin() { return None; }
    let near = CENTRE_CAL_DIR_DEG.to_radians().cos();
    for (i, (got, was)) in [(p, cal.primary_dir), (q, cal.secondary_dir)].into_iter().enumerate() {
        let ratio = rate[i] / cal.rate[i];
        if got.x * was.x + got.y * was.y < near * was.len() || !(CENTRE_CAL_RATE.0..=CENTRE_CAL_RATE.1).contains(&ratio) { return None; }
    }
    Some(Calibration { primary_dir: p, secondary_dir: q, img_to_axes: skyctl_core::Mat2::from_cols(p, q).invert()?, rate, altaz: cal.altaz })
}

/// The guider backed off after a divergence (for the `guiding_backoff` event).
#[derive(Clone, Debug, PartialEq)]
pub struct GuideBackoff {
    /// Divergences within `BACKOFF_WINDOW`, this one included.
    pub count: usize,
    pub pause_s: f64,
    pub growing_judgements: u32,
    pub last_offset_px: Option<f64>,
    pub offset_px: f64,
    /// Strength (gain and longest pulse) of the first corrections after the pause.
    pub resume_strength: f64,
    pub corrections_at_reduced_strength: u32,
}

/// The guider changed the guide speed of one axis (for the `guide_boost` event).
#[derive(Clone, Debug, PartialEq)]
pub struct GuideBoost {
    /// 1 = primary (right ascension), 2 = secondary (declination).
    pub axis: usize,
    pub from_speed: f64,
    pub to_speed: f64,
    /// The offset (px) at the judgement.
    pub offset_px: f64,
}

/// Judgements in a row in which the pulse an axis needed was longer than `max_pulse` allows: after this many the guider raises that
/// axis's speed. One capped judgement can be a passing excursion; two in a row are a drift the pulses cannot keep up with (the owner's
/// declination drift after a flip: one 1.5 s pulse at 0.2 times sidereal moved 2.5 px against 9 px of drift between corrections).
const BOOST_AFTER: u32 = 2;
/// Judgements in a row without a capped pulse after which a raised speed goes back one step.
const BOOST_RELAX_AFTER: u32 = 3;
/// The smallest step of a raise (and the step of a fall back): the speed is raised to what the capped pulse needed, at least this factor.
const BOOST_STEP: f64 = 1.5;
/// A fall back needs the pulses to fill less than this share of `max_pulse` at the lower speed.
const BOOST_RELAX_FILL: f64 = 0.8;
/// The mount's guide rate limit (the ZWO driver clamps to 0.1-0.9). The ceiling of a raise is `fast_speed`, which is never above this.
const MOUNT_MAX_SPEED: f64 = 0.9;

/// Judgements in a row with a growing offset after pulses that mean the guider is making it worse.
const DIVERGE_AFTER: u32 = 3;
/// The same watchdog also stops a steady growth that is slower to show in judgements (lane recordings judge once per burst, 20 to 30 s apart): the
/// offset is this many pixels larger than at the oldest judgement in the last `TREND_WINDOW`, never falling by more than `TREND_STEP_SLACK_PX`
/// from one judgement to the next, with at least `TREND_MIN_CORRECTIONS` corrections sent in between. The live case (issue #304) grew 74 to 107 px
/// in 50 s; seeing is a few pixels and a planet's wander is corrected as it comes, so neither does this twice in a row.
pub const TREND_GROWTH_PX: f64 = 25.0;
pub const TREND_WINDOW: Duration = Duration::from_secs(90);
pub const TREND_MIN_CORRECTIONS: usize = 2;
const TREND_STEP_SLACK_PX: f64 = 3.0;

impl Guider {
    pub fn new(target: Vec2, cal: Calibration, params: GuideParams) -> Guider {
        Guider { target, cal, primary_gain: 1.0, params, samples: VecDeque::new(), pending: VecDeque::new(), pulse_end: None, judge_after: None, filtered_error: None, quick: false, applied: Vec2::default(), sparse: false, drift: None, last_judge: None, pending_offset: None, last_offset_len: None, integral: Vec2::default(), last_sent: false, growing: 0, diverged: false, trend: VecDeque::new(), trend_target: target, hold: false, scatter_held: false, budget: None, boost: [1.0; 2], capped_run: [0; 2], capped_sign: [0.0; 2], free_run: [0; 2], boosts: vec![], divergences: VecDeque::new(), backoff_until: None, caution_left: 0, dec_boost_locked: false, backoffs: vec![], last_dir: [0.0; 2], reversal_seen: [false; 2], last_pulse: [None; 2], responses: [VecDeque::new(), VecDeque::new()], centre_above_px: 0.0, centre: CentreState::default() }
    }

    /// The large-error centring mode (see `CentreState`): once the averaged error is above `above_px` the guider moves the target back with
    /// long fast moves, judged after each, until it is under two dead bands; once, then it guides as usual. For the flip's centring only.
    pub fn with_centring(mut self, above_px: f64) -> Guider {
        self.centre_above_px = above_px.max(0.0);
        self
    }

    /// The centring mode is moving the target back now.
    pub fn centring(&self) -> bool { self.centre.active }

    /// A centring move made the picture go the wrong way: the guider has stopped (it sends nothing more); the calibration does not fit.
    pub fn wrong_way(&self) -> bool { self.centre.wrong_way }

    /// What the centring mode did since the last call (for the journal).
    pub fn take_centre_events(&mut self) -> Vec<CentreEvent> { std::mem::take(&mut self.centre.events) }

    /// The guiding calibration the centring's own moves measured, once it brought the target home: a least squares fit of the picture's
    /// displacement against what was sent on each axis. `None` (calibrate from scratch) unless both axes moved the picture at least
    /// `CENTRE_CAL_MIN_PX`, the moves tell the two axes apart, the fit leaves little over, the axes come out square, and each agrees in
    /// direction and rate with the calibration the centring ran on (the turned-over one).
    pub fn centring_calibration(&self) -> Option<Calibration> {
        if !self.centre.arrived || self.centre.wrong_way { return None; }
        fit_centring(&self.centre.seen, &self.cal)
    }

    /// New tuning while guiding (the Aggressiveness slider, the Save button): the next judgement uses it. The window, dead band, gain and
    /// speeds are read from `params` at every judgement, so nothing else needs resetting; the samples already collected stay.
    pub fn set_params(&mut self, params: GuideParams) {
        self.params = params;
    }

    /// The error kept growing after corrections, three judgements in a row: the guider should stop, the mount is not doing what the calibration says.
    pub fn diverged(&self) -> bool {
        self.diverged
    }

    /// Image motion the guide pulses so far were meant to cause, in pixels (from the calibration).
    pub fn applied(&self) -> Vec2 {
        self.applied
    }

    /// Forget the samples gathered so far (they came from another source, e.g. dead reckoning).
    pub fn reset_samples(&mut self) {
        self.samples.clear();
        self.filtered_error = None;
    }

    /// Offset of the *averaged* position from the target (what the guider acts on), once available.
    /// What the divergence rules were looking at: judgements in a row where the offset grew after a correction, the last offset's length (px)
    /// and the corrections in the trend window. For the log line that says why guiding stopped.
    pub fn divergence_state(&self) -> (u32, Option<f64>, usize) {
        (self.growing, self.last_offset_len, self.trend.len())
    }

    /// The factor on the calibrated rate of `axis` that the measured responses say is in force now (1.0 until enough are measured).
    pub fn effective_rate_factor(&self, axis: usize) -> f64 {
        if !self.params.adaptive_rate || self.responses[axis].len() < RATE_MIN_RESPONSES { return 1.0; }
        let mut v: Vec<f64> = self.responses[axis].iter().copied().collect();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        v[v.len() / 2].clamp(RATE_BOUNDS.0, RATE_BOUNDS.1)
    }

    /// Back-offs since the last call (for the log).
    pub fn take_backoffs(&mut self) -> Vec<GuideBackoff> {
        std::mem::take(&mut self.backoffs)
    }

    /// Whether the guider is in its pause after a divergence.
    pub fn in_backoff(&self, now: Instant) -> bool {
        self.backoff_until.is_some_and(|t| now < t)
    }

    /// Strength of the next correction: 1 normally, 0.5 for the first `BACKOFF_HALF` corrections after a back-off, 0.75 for the next `BACKOFF_RAMP`.
    /// An error beyond `FAR_DEADBANDS` dead bands: corrected with longer pulses and a shorter wait.
    fn is_far(&self, len: f64) -> bool {
        // while the position is carried on without a measurement (`budget`), nothing is "far": the learned drift is all there is to go by
        self.budget.is_none() && len > FAR_DEADBANDS * self.params.deadband_px
    }

    /// The pulse cap for an error of `len` px: `pulse_cap` inside `FAR_DEADBANDS` dead bands, then in proportion to the error up to `pulse_cap_far`.
    fn cap_for(&self, len: f64) -> Duration {
        let far = FAR_DEADBANDS * self.params.deadband_px;
        if far <= 0.0 || len <= far || self.budget.is_some() {
            return self.params.pulse_cap;
        }
        self.params.pulse_cap.mul_f64(len / far).min(self.params.pulse_cap_far.max(self.params.pulse_cap))
    }

    fn caution(&self) -> f64 {
        if self.caution_left > BACKOFF_RAMP { 0.5 } else if self.caution_left > 0 { 0.75 } else { 1.0 }
    }

    /// The divergence rules fired: stop for good at the third within `BACKOFF_WINDOW` (or at once without back-off), else pause, forget what
    /// the judgements believed, and come back cautiously. A raised declination speed is taken back and not raised again.
    fn diverge(&mut self, now: Instant, len: f64) {
        if !self.params.backoff { self.diverged = true; return; }
        self.divergences.push_back(now);
        while self.divergences.front().is_some_and(|t| now.duration_since(*t) > BACKOFF_WINDOW) { self.divergences.pop_front(); }
        if self.divergences.len() >= BACKOFF_STOP_AFTER { self.diverged = true; return; }
        self.caution_left = BACKOFF_HALF + BACKOFF_RAMP;
        self.backoffs.push(GuideBackoff { count: self.divergences.len(), pause_s: BACKOFF_PAUSE.as_secs_f64(), growing_judgements: self.growing, last_offset_px: self.last_offset_len, offset_px: len, resume_strength: 0.5, corrections_at_reduced_strength: self.caution_left });
        self.backoff_until = Some(now + BACKOFF_PAUSE);
        self.judge_after = Some(now + BACKOFF_PAUSE);
        self.growing = 0;
        self.trend.clear();
        self.last_offset_len = None;
        self.last_sent = false;
        self.pending.clear();
        self.pending_offset = None;
        self.samples.clear();
        self.quick = false;
        self.dec_boost_locked = true;
        if self.boost[1] > 1.0 {
            self.boosts.push(GuideBoost { axis: 2, from_speed: self.axis_speed(1), to_speed: self.params.speed, offset_px: len });
            self.boost[1] = 1.0;
        }
        self.capped_run = [0; 2];
        self.free_run = [0; 2];
        self.responses = [VecDeque::new(), VecDeque::new()];
        self.last_pulse = [None; 2];
    }

    /// Speed changes the guider made since the last call (for the log).
    pub fn take_boosts(&mut self) -> Vec<GuideBoost> {
        std::mem::take(&mut self.boosts)
    }

    /// The speed (times sidereal) the guider uses for pulses on `axis` (0 or 1) now, when the error is small.
    pub fn axis_speed(&self, axis: usize) -> f64 {
        self.params.speed * self.boost[axis]
    }

    /// Highest speed a self-raise may reach: the fast speed (the one already meant for large errors), never above the mount's limit and
    /// never below the user's own.
    fn boost_ceiling(&self) -> f64 {
        self.params.fast_speed.min(MOUNT_MAX_SPEED).max(self.params.speed)
    }

    /// One judgement's account of which axes needed a longer pulse than `max_pulse` allows (`needed`: the speed factor that would have
    /// made the pulse fit, `None` for an axis that was not capped). Raises the speed of an axis capped twice in a row, brings it back one
    /// step after three judgements without a cap. It never looks at the sign of the error, so a wrong-sign calibration is left to the
    /// divergence rules above, which count the same judgements as before.
    fn account_caps(&mut self, load: [f64; 2], sign: [f64; 2], offset_px: f64) {
        if !self.params.self_boost { return; }
        let ceiling = self.boost_ceiling() / self.params.speed.max(1e-9);
        for i in 0..2 {
            let from = self.axis_speed(i);
            if load[i] > 1.0 {
                self.free_run[i] = 0;
                // a saturated pulse counts only when the error is still on the same side as at the last one: a drift the pulses cannot
                // keep up with leaves it there, while a calibration that under-estimates the rate overshoots and the error flips side
                if self.capped_sign[i] == sign[i] { self.capped_run[i] += 1 } else { self.capped_run[i] = 1 }
                self.capped_sign[i] = sign[i];
                if self.capped_run[i] >= BOOST_AFTER && self.boost[i] < ceiling && !(i == 1 && self.dec_boost_locked) {
                    self.boost[i] = (self.boost[i] * load[i].max(BOOST_STEP)).min(ceiling);
                }
            } else {
                self.capped_run[i] = 0;
                self.capped_sign[i] = 0.0;
                // counts towards the fall back only when the pulse would still fit at the lower speed with some room to spare (no hunting)
                if load[i] * BOOST_STEP < BOOST_RELAX_FILL { self.free_run[i] += 1 } else { self.free_run[i] = 0 }
                if self.free_run[i] >= BOOST_RELAX_AFTER && self.boost[i] > 1.0 {
                    self.boost[i] = (self.boost[i] / BOOST_STEP).max(1.0);
                    self.free_run[i] = 0;
                }
            }
            let to = self.axis_speed(i);
            if (to - from).abs() > 1e-9 {
                self.boosts.push(GuideBoost { axis: i + 1, from_speed: from, to_speed: to, offset_px });
            }
        }
    }

    pub fn filtered_error(&self) -> Option<Vec2> {
        self.filtered_error
    }

    /// `hold`: no pulse is started (a running one finishes), the averaged error is still kept current. Released, the next judgement
    /// sizes one correction from the error at that moment, not from anything that was held back. `budget`: when not held, the
    /// total length the pulses of one judgement may have (a correction that would run into the next recorded burst is cut to fit).
    pub fn set_hold(&mut self, hold: bool, budget: Option<Duration>) {
        self.hold = hold;
        self.budget = budget;
    }

    /// The primary axis' response now against the calibrated one (`Calibration::primary_gain_at`): 1 on an equatorial mount.
    pub fn set_primary_gain(&mut self, gain: f64) {
        self.primary_gain = if gain.is_finite() && gain > 0.0 { gain } else { 1.0 };
    }

    /// The calibrated image rate of axis `i`, as it is at the altitude the mount points at now.
    fn rate(&self, i: usize) -> f64 {
        if i == 0 { self.cal.rate[0] * self.primary_gain } else { self.cal.rate[i] }
    }

    pub fn set_sparse(&mut self, sparse: bool) {
        self.sparse = sparse;
    }

    /// The mount's unguided drift in image pixels per second, once known (None: no feed-forward).
    pub fn set_drift(&mut self, drift: Option<Vec2>) {
        self.drift = drift;
    }

    /// The steady drift along the declination axis in image px per minute (`dec_drift_px_per_min`), from the drift the engine gave and the calibration.
    pub fn dec_drift_px_per_min(&self) -> Option<f64> {
        dec_drift_px_per_min(&self.cal, self.drift)
    }

    /// Time keeping only: ends or continues a running pulse. Call on frames that carry no measurement.
    /// How much longer the pulse just started (or running) lasts: what a mount that takes the length in its command is asked for.
    pub fn pulse_remaining(&self, now: Instant) -> Option<Duration> {
        self.pulse_end.map(|e| e.saturating_duration_since(now))
    }

    pub fn tick(&mut self, now: Instant) -> Option<GuideCommand> {
        let end = self.pulse_end?;
        if now < end {
            return None;
        }
        match self.pending.pop_front() {
            Some((cmd, dur)) => {
                self.pulse_end = Some(now + dur);
                Some(cmd)
            }
            None => {
                self.pulse_end = None;
                self.samples.clear(); // positions measured while moving say nothing about the drift
                let far = self.is_far(self.last_offset_len.unwrap_or(0.0));
                self.judge_after = Some(now + if self.centre.active { CENTRE_SETTLE } else if self.quick && self.params.settle.is_zero() { Duration::from_secs(2) } else if far { self.params.settle_far.min(self.params.settle) } else { self.params.min_interval.max(self.params.settle) });
                Some(GuideCommand::STOP)
            }
        }
    }

    /// Call on every new measurement; returns a command only when the mount needs one.
    pub fn step(&mut self, now: Instant, pos: Vec2) -> Option<GuideCommand> {
        // 1. a pulse is running (or just finished)
        if self.pulse_end.is_some() {
            return self.tick(now);
        }
        // 2. gather the averaging window
        self.samples.push_back((now, pos));
        let window = if self.sparse { Duration::from_secs(20) } else { self.params.window };
        while self.samples.front().is_some_and(|(t, _)| now.duration_since(*t) > window) {
            self.samples.pop_front();
        }
        if self.sparse {
            return None; // the caller judges when a burst ends
        }
        if self.judge_after.is_some_and(|t| now < t) {
            return None;
        }
        let span = now.duration_since(self.samples.front()?.0);
        let needed = if self.quick { Duration::from_millis(1500) } else { self.params.window / 2 };
        if span < needed {
            return None; // not enough data to tell drift from seeing
        }
        self.judge(now)
    }

    /// Judges the samples collected so far (at least a handful) and starts a correction if one is needed. For sparse
    /// measurements, called when a burst of them ends; the pulses then run while the next frames are not measured.
    pub fn judge_now(&mut self, now: Instant) -> Option<GuideCommand> {
        if self.pulse_end.is_some() || self.samples.len() < 8 || self.judge_after.is_some_and(|t| now < t) {
            return None;
        }
        self.judge(now)
    }

    /// The position the window says, and its spread (robust standard deviation per axis, the larger one; 0 unless `robust`). Robust: the
    /// per-axis median, then the mean of the samples within 2.5 spreads (at least 4 px) of it.
    fn window_estimate(&self) -> (Vec2, f64) {
        let n = self.samples.len() as f64;
        let mean = self.samples.iter().fold(Vec2::default(), |a, (_, p)| a + *p) * (1.0 / n);
        if !self.params.robust || self.samples.len() < 5 { return (mean, 0.0); }
        let med = |mut v: Vec<f64>| { v.sort_by(|a, b| a.total_cmp(b)); v[v.len() / 2] };
        let (mx, my) = (med(self.samples.iter().map(|(_, p)| p.x).collect()), med(self.samples.iter().map(|(_, p)| p.y).collect()));
        let sx = 1.4826 * med(self.samples.iter().map(|(_, p)| (p.x - mx).abs()).collect());
        let sy = 1.4826 * med(self.samples.iter().map(|(_, p)| (p.y - my).abs()).collect());
        let (lx, ly) = ((2.5 * sx).max(4.0), (2.5 * sy).max(4.0));
        let (mut sum, mut k) = (Vec2::default(), 0.0);
        for (_, p) in &self.samples {
            if (p.x - mx).abs() <= lx && (p.y - my).abs() <= ly { sum = sum + *p; k += 1.0; }
        }
        let est = if k > 0.0 { sum * (1.0 / k) } else { Vec2::new(mx, my) };
        (est, sx.max(sy))
    }

    /// The window is too scattered to judge (thin cloud on an anchor): nothing is sent until it settles. Only with `scatter_hold_px`.
    pub fn scatter_held(&self) -> bool { self.scatter_held }

    /// The error at which the centring mode hands over to normal guiding: two dead bands (at least `CENTRE_HANDOVER_MIN_PX`), never above the
    /// fast threshold. Normal guiding below the fast threshold judges once per half window with short pulses (2026-12-22: 113 to 82 px took
    /// 3 min 23 s, a correction every 18.4 s with the 34 s window), so the mode goes on down to near the dead band.
    fn centre_handover(&self) -> f64 {
        (2.0 * self.params.deadband_px).max(CENTRE_HANDOVER_MIN_PX).min(self.params.fast_above_px.max(CENTRE_HANDOVER_MIN_PX))
    }

    /// The error left at the end of a centring move: half a dead band (at least `CENTRE_MARGIN_MIN_PX`), so a move never aims past the target.
    fn centre_margin(&self) -> f64 {
        (0.5 * self.params.deadband_px).max(CENTRE_MARGIN_MIN_PX)
    }

    /// One judgement of the centring mode. `Some(answer)` is the judgement's answer; `None` hands the judgement over to normal guiding.
    fn judge_centring(&mut self, now: Instant, offset: Vec2) -> Option<Option<GuideCommand>> {
        let len = offset.len();
        if self.samples.len() < CENTRE_MIN_SAMPLES { return Some(None); } // a fresh average of several frames, never one measurement
        let axes_now = self.cal.img_to_axes.apply(offset);
        let now_ax = [axes_now.x, axes_now.y];
        // what the last move did along each axis: the change of the error over what it was expected to move
        if let Some((before_img, x)) = self.centre.sent.take() {
            self.centre.seen.push((before_img - offset, x)); // the object moved by the fall of the error
        }
        if let Some((before, expected)) = self.centre.last.take() {
            let mut any_judged = false;
            let mut stalled = true;
            for i in 0..2 {
                if expected[i].abs() < CENTRE_CHECK_MIN_PX { continue; }
                any_judged = true;
                let moved = before[i] - now_ax[i];
                let r = moved / expected[i];
                if r < -CENTRE_WRONG_WAY {
                    self.centre.wrong_way = true;
                    self.centre.active = false;
                    self.pending.clear();
                    self.centre.events.push(CentreEvent::WrongWay { axis: i + 1, expected_px: expected[i], moved_px: moved, offset_px: len });
                    return Some(None);
                }
                if r >= 0.25 {
                    stalled = false;
                    self.centre.confirmed[i] = true;
                    // the next move uses what this one did (bounded): a mount faster than calibrated is not sent past the target
                    self.centre.factor[i] = (self.centre.factor[i] * r).clamp(0.5, 2.0);
                }
            }
            if any_judged && stalled { self.centre.stalls += 1 } else if any_judged { self.centre.stalls = 0 }
            if self.centre.stalls >= 2 {
                self.centre.active = false;
                self.centre.done = true;
                self.centre.events.push(CentreEvent::Stalled { offset_px: len });
                self.after_centring();
                return None;
            }
        }
        let moves = self.centre.events.iter().filter(|e| matches!(e, CentreEvent::Move { .. })).count() as u32;
        if len <= self.centre_handover() {
            if self.centre.active { self.centre.events.push(CentreEvent::Done { offset_px: len, moves }); self.centre.arrived = true; }
            self.centre.active = false;
            self.centre.done = true;
            self.after_centring();
            return None;
        }
        if !self.centre.active {
            self.centre.active = true;
            self.centre.factor = [1.0; 2];
            self.centre.events.push(CentreEvent::Started { offset_px: len });
        }
        // plan: each axis in turn, at the fast speed, `CENTRE_GAIN` of its error but never more than its error less the margin
        let speed = self.params.fast_speed.min(MOUNT_MAX_SPEED).max(self.params.speed);
        let margin = self.centre_margin();
        self.pending.clear();
        let (mut planned, mut secs, mut probe) = ([0.0f64; 2], [0.0f64; 2], [false; 2]);
        let mut sent = [0.0f64; 2];
        for i in 0..2 {
            let err = now_ax[i];
            let want = (err.abs() * CENTRE_GAIN).min(err.abs() - margin);
            let rate = self.rate(i) * speed * self.centre.factor[i];
            if want <= 0.0 || rate <= 0.0 { continue; }
            let limit = if self.centre.confirmed[i] { CENTRE_MOVE_MAX } else { CENTRE_PROBE };
            let dur = Duration::from_secs_f64((want / rate).min(limit.as_secs_f64()));
            if dur < Duration::from_millis(100) { continue; }
            let v = if err > 0.0 { speed } else { -speed };
            let cmd = if i == 0 { GuideCommand { primary: v, secondary: 0.0 } } else { GuideCommand { primary: 0.0, secondary: v } };
            // the mount ends a guide command by itself after 3 s: the move is a hold re-issued every `MAX_PULSE_CHUNK`
            let mut left = dur;
            while left > Duration::ZERO {
                let chunk = left.min(MAX_PULSE_CHUNK);
                self.pending.push_back((cmd, chunk));
                left -= chunk;
            }
            let dir = if i == 0 { self.cal.primary_dir } else { self.cal.secondary_dir };
            self.applied = self.applied + dir * (self.rate(i) * v * dur.as_secs_f64());
            planned[i] = err.signum() * self.rate(i) * speed * self.centre.factor[i] * dur.as_secs_f64();
            secs[i] = dur.as_secs_f64();
            sent[i] = v * dur.as_secs_f64();
            probe[i] = !self.centre.confirmed[i];
        }
        // judged against what was planned with the factor in force (`factor` times the response then gives the mount's own)
        self.centre.last = Some((now_ax, planned));
        self.centre.sent = Some((offset, sent));
        let Some((cmd, dur)) = self.pending.pop_front() else {
            // nothing worth sending although the error is large (a zero rate): hand over
            self.centre.active = false;
            self.centre.done = true;
            self.after_centring();
            return None;
        };
        self.centre.events.push(CentreEvent::Move { offset_px: len, planned_px: planned, secs, probe });
        self.quick = true;
        self.last_judge = Some(now);
        self.pulse_end = Some(now + dur);
        self.samples.clear();
        Some(Some(cmd))
    }

    /// Normal guiding starts afresh after the centring mode: its watchdog and its rate learning know nothing of the long moves.
    fn after_centring(&mut self) {
        self.last_sent = false;
        self.last_offset_len = None;
        self.trend.clear();
        self.last_pulse = [None; 2];
        self.last_dir = [0.0; 2];
        self.growing = 0;
    }

    fn judge(&mut self, now: Instant) -> Option<GuideCommand> {
        let (mean, spread) = self.window_estimate();
        let offset = self.target - mean;
        self.filtered_error = Some(offset);
        self.scatter_held = self.params.scatter_hold_px > 0.0 && spread > self.params.scatter_hold_px;
        if self.hold || self.scatter_held {
            return None; // measured and judged, but nothing is sent now and no state moves on (the watchdog, the confirmation, the integral)
        }
        if self.centre.wrong_way { return None; }
        if self.centre_above_px > 0.0 && !self.centre.done && !self.sparse && self.budget.is_none() {
            if self.centre.active || offset.len() > self.centre_above_px {
                if let Some(c) = self.judge_centring(now, offset) { return c; }
            }
        }
        let sent_before = self.last_sent;
        // what the pulses of the last correction did, along each axis: the change of the error, less the drift over the interval
        if let Some(t) = self.last_judge.filter(|_| sent_before) {
            let dt = now.duration_since(t).as_secs_f64();
            let now_axes = self.cal.img_to_axes.apply(offset);
            let drift_axes = self.drift.map_or(Vec2::default(), |d| self.cal.img_to_axes.apply(d));
            for (i, (cur, dr)) in [(now_axes.x, drift_axes.x), (now_axes.y, drift_axes.y)].into_iter().enumerate() {
                if let Some((expected, before)) = self.last_pulse[i].take() {
                    if expected.abs() >= RATE_MIN_PX && self.params.adaptive_rate {
                        let moved = before - cur - dr * dt;
                        let r = (moved / expected).clamp(0.25, 3.0);
                        self.responses[i].push_back(r);
                        while self.responses[i].len() > RATE_RESPONSES { self.responses[i].pop_front(); }
                    }
                }
            }
        }
        self.last_pulse = [None; 2];
        // watchdog: did the offset grow after the pulses sent for the last one? (by more than the seeing could explain)
        let len = offset.len();
        if let Some(prev) = self.last_offset_len.filter(|_| self.last_sent) {
            if len > 1.15 * prev + 3.0 { self.growing += 1 } else { self.growing = 0 }
            if self.growing >= DIVERGE_AFTER && len > 3.0 * self.params.deadband_px { self.diverge(now, len); if !self.diverged { return None; } }
        } else {
            self.growing = 0;
        }
        // trend rule: steady growth over a few corrections, whatever the per-judgement ratio
        if !self.last_sent || (self.target - self.trend_target).len() > 0.5 { self.trend.clear(); }
        self.trend_target = self.target;
        self.trend.push_back((now, len));
        while self.trend.front().is_some_and(|(t, _)| now.duration_since(*t) > TREND_WINDOW) { self.trend.pop_front(); }
        if let Some(&(_, first)) = self.trend.front() {
            let steady = self.trend.iter().zip(self.trend.iter().skip(1)).all(|(a, b)| b.1 >= a.1 - TREND_STEP_SLACK_PX);
            if self.trend.len() > TREND_MIN_CORRECTIONS && steady && len - first > TREND_GROWTH_PX && len > 3.0 * self.params.deadband_px { self.diverge(now, len); if !self.diverged { return None; } }
        }
        self.last_offset_len = Some(len);
        self.last_sent = false;
        // feed-forward: where the Sun will be half-way to the next judgement, if nothing is done
        let interval = self.last_judge.map_or(self.params.min_interval, |t| now.duration_since(t)).clamp(self.params.min_interval, Duration::from_secs(120));
        self.last_judge = Some(now);
        let err = match self.drift {
            Some(d) => offset - d * (interval.as_secs_f64() * self.params.ff_fraction),
            None => offset,
        };
        // Declination acts earlier than the overall dead band (the mount drifts there with polar misalignment, and one long correction per
        // dead band is what the mount answers worst): when only its error is over `dec_deadband`, only Dec is corrected (see `ra_active`).
        let dec_err = self.cal.img_to_axes.apply(err).y.abs();
        let ra_active = err.len() >= self.params.deadband_px;
        if !ra_active && dec_err < self.params.dec_deadband() {
            self.quick = false;
            self.pending_offset = None;
            self.reversal_seen = [false; 2];
            self.account_caps([0.0, 0.0], [0.0, 0.0], len);
            if self.sparse { self.samples.clear(); } // the next burst starts a fresh average
            return None;
        }
        // Sparse measurements (one burst every ~30 s) cannot tell a real offset from a passing excursion (the scope was seen
        // sliding 400 px and coming back on its own): a large offset must be seen twice, about where it was, before a pulse.
        if self.sparse && err.len() > CONFIRM_PX {
            let confirmed = self.pending_offset.is_some_and(|(t, prev)| now.duration_since(t) < Duration::from_secs(150) && (prev - offset).len() < 0.25 * offset.len() + 15.0);
            if !confirmed {
                self.pending_offset = Some((now, offset));
                self.samples.clear();
                return None;
            }
        }
        self.pending_offset = None;
        // integral term (planets only): what the proportional part leaves behind against a steady drift. Fed only by small errors, so
        // a large one (a slew, a bad measurement) cannot wind it up.
        let mut err = err;
        if self.params.ki > 0.0 {
            if err.len() <= self.params.integral_limit_px * 2.0 {
                let mut i = self.integral + err * self.params.ki;
                if i.len() > self.params.integral_limit_px { i = i * (self.params.integral_limit_px / i.len()); }
                self.integral = i;
            }
            err = err + self.integral;
        }
        // 3. plan gentle pulses, one axis at a time: image motion wanted = gain x error, in axis coordinates
        let big = err.len() > self.params.fast_above_px;
        self.quick = big;
        let (speed, mut max_pulse) = if big { (self.params.fast_speed, self.params.max_pulse * 2) } else { (self.params.speed, self.params.max_pulse) };
        // Every pulse is short: a longer correction is several judgements (or, judged rarely in bursts, up to SPARSE_MAX_PULSES pulses
        // `settle` apart), and the first ones after a back-off are weaker.
        let caution = self.caution();
        let cap = self.cap_for(len).min(max_pulse).mul_f64(caution);
        let sparse_pulses = if self.sparse && self.budget.is_none() { SPARSE_MAX_PULSES } else { 1 };
        max_pulse = cap * sparse_pulses as u32;
        let a = self.cal.img_to_axes.apply(err * (self.params.gain.min(self.params.aggression) * caution));
        let axes_before = self.cal.img_to_axes.apply(offset);
        let mut budget = self.budget;
        let mut load = [0.0f64; 2];
        let mut held_back = false;
        for (i, px) in [a.x, a.y].into_iter().enumerate() {
            // an axis that was raised has its own speed (the large-error speed is the ceiling anyway, so it is left alone)
            // Declination never runs faster than the user's speed (several capped pulses instead, 2026-12-15); the length is worked out
            // with the speed that is sent, and the rate is the calibrated one times what the responses measured.
            let speed = if i == 1 && !self.params.backoff { if big { speed } else { speed * self.boost[i] } } else if i == 1 { self.params.speed } else if big { speed } else { speed * self.boost[i] };
            let rate = self.rate(i) * speed * self.effective_rate_factor(i); // image px per second while pulsing
            if rate <= 0.0 || px.abs() < self.params.axis_deadband_px[i] * self.params.gain || (i == 0 && !ra_active) {
                continue;
            }
            // A correction that turns round right after the one before it (an overshoot, or the last pulse's motion still arriving: live
            // 2026-12-15, a gain of 2.27 then -6.35 a few seconds apart) is not sent on one measurement: it waits for the next judgement.
            let sign = px.signum();
            if self.params.backoff && sent_before && self.last_dir[i] != 0.0 && sign != self.last_dir[i] && !self.reversal_seen[i] {
                self.reversal_seen[i] = true;
                held_back = true;
                continue;
            }
            self.reversal_seen[i] = false;
            self.last_dir[i] = sign;
            let wanted = px.abs() / rate;
            load[i] = wanted / max_pulse.as_secs_f64();
            let mut dur = Duration::from_secs_f64(wanted.min(max_pulse.as_secs_f64()));
            if let Some(b) = budget.as_mut() {
                dur = dur.min(*b);
                *b -= dur;
            }
            if dur < Duration::from_millis(100) {
                continue; // below what the measurement loop can time
            }
            let v = if px > 0.0 { speed } else { -speed };
            let cmd = if i == 0 { GuideCommand { primary: v, secondary: 0.0 } } else { GuideCommand { primary: 0.0, secondary: v } };
            // The mount stops a guide pulse by itself after 3 s: a longer correction is sent as back-to-back pulses of at most 2.5 s.
            let mut left = dur;
            let mut first = true;
            while left > Duration::ZERO {
                let chunk = left.min(MAX_PULSE_CHUNK).min(cap.max(Duration::from_millis(100)));
                if !first && self.sparse { self.pending.push_back((GuideCommand::STOP, self.params.settle)); }
                first = false;
                self.pending.push_back((cmd, chunk));
                left -= chunk;
            }
            let dir = if i == 0 { self.cal.primary_dir } else { self.cal.secondary_dir };
            self.applied = self.applied + dir * (self.rate(i) * self.effective_rate_factor(i) * v * dur.as_secs_f64());
            self.last_pulse[i] = Some((px.signum() * self.rate(i) * speed * dur.as_secs_f64(), if i == 0 { axes_before.x } else { axes_before.y }));
        }
        if !big { self.account_caps(load, [a.x.signum(), a.y.signum()], len); }
        if held_back && self.pending.is_empty() {
            self.samples.clear(); // measure again, afresh, before turning round
            self.judge_after = Some(now + if self.is_far(len) { self.params.settle_far } else { self.params.settle }.mul_f64(0.5));
            return None;
        }
        let (cmd, dur) = self.pending.pop_front()?;
        self.caution_left = self.caution_left.saturating_sub(1);
        self.last_sent = true;
        self.pulse_end = Some(now + dur);
        self.samples.clear();
        Some(cmd)
    }
}

/// What the mount does on its own, learned while guiding works: position minus the motion the pulses caused is the drift,
/// whatever the guider did about it. Its least-squares slope over the last minutes is the unguided drift in pixels per
/// second, along both image axes at once (so per mount axis too: the calibration maps one onto the other).
#[derive(Default)]
pub struct DriftModel {
    samples: VecDeque<(Instant, Vec2)>,
}

impl DriftModel {
    const SPAN: Duration = Duration::from_secs(600);
    const MIN_SPAN: Duration = Duration::from_secs(60);

    pub fn clear(&mut self) {
        self.samples.clear();
    }

    /// A good measurement while guiding: `pos` is where the Sun was seen, `applied` the guider's `applied()` at that moment.
    /// Keeps about one sample a second.
    pub fn observe(&mut self, now: Instant, pos: Vec2, applied: Vec2) {
        if self.samples.back().is_some_and(|(t, _)| now.duration_since(*t) < Duration::from_secs(1)) {
            return;
        }
        self.samples.push_back((now, pos - applied));
        while self.samples.front().is_some_and(|(t, _)| now.duration_since(*t) > Self::SPAN) {
            self.samples.pop_front();
        }
    }

    /// Unguided drift, px/s, once there are at least a minute of good measurements. A median of pairwise slopes (Theil-Sen), so
    /// a few bad measurements cannot produce a wild drift, and capped at what a mount can really do.
    pub fn drift(&self) -> Option<Vec2> {
        let (first, last) = (self.samples.front()?, self.samples.back()?);
        if self.samples.len() < 20 || last.0.duration_since(first.0) < Self::MIN_SPAN {
            return None;
        }
        let step = (self.samples.len() / 80).max(1);
        let pts: Vec<(f64, Vec2)> = self.samples.iter().step_by(step).map(|(t, p)| (t.duration_since(first.0).as_secs_f64(), *p)).collect();
        let (mut sx, mut sy) = (Vec::new(), Vec::new());
        for i in 0..pts.len() {
            for j in i + 1..pts.len() {
                let dt = pts[j].0 - pts[i].0;
                if dt >= 10.0 {
                    sx.push((pts[j].1.x - pts[i].1.x) / dt);
                    sy.push((pts[j].1.y - pts[i].1.y) / dt);
                }
            }
        }
        if sx.len() < 10 {
            return None;
        }
        let med = |v: &mut Vec<f64>| { v.sort_by(|a, b| a.total_cmp(b)); v[v.len() / 2] };
        let d = Vec2::new(med(&mut sx), med(&mut sy));
        Some(if d.len() > 6.0 { d * (6.0 / d.len()) } else { d })
    }
}

/// The steady drift along the declination axis, image px per minute (signed), from the learned drift and the calibration: what a polar alignment
/// error looks like (issue #541). `None` without a learned drift.
pub fn dec_drift_px_per_min(cal: &Calibration, drift: Option<Vec2>) -> Option<f64> {
    let d = drift?;
    let v = cal.img_to_axes.apply(d).y * 60.0;
    v.is_finite().then_some(v)
}

/// Advice on polar alignment: the Dec drift stays above `POLAR_DRIFT_MIN_PX_PER_MIN` (pixels, converted from arcseconds by the caller when the scale
/// is known) in one direction for `POLAR_ADVICE_AFTER` without a break. One reading never decides (the learned drift is itself a slope over
/// minutes); the advice goes away only when the drift falls under 70 percent of the threshold, so it does not flicker.
pub const POLAR_DRIFT_MIN_PX_PER_MIN: f64 = 3.0;
/// The same threshold in arcseconds a minute (used when the image scale is known): about 8 arcmin of polar error at the pole.
pub const POLAR_DRIFT_MIN_ARCSEC_PER_MIN: f64 = 2.0;
pub const POLAR_ADVICE_AFTER: Duration = Duration::from_secs(300);

#[derive(Default)]
pub struct PolarWatch {
    since: Option<(Instant, f64)>,
    advising: bool,
}

impl PolarWatch {
    pub fn clear(&mut self) {
        *self = PolarWatch::default();
    }

    /// Feeds the current Dec drift (px/min, `None` when not known) and the threshold; says whether the advice is on.
    pub fn observe(&mut self, now: Instant, dec_px_per_min: Option<f64>, threshold: f64) -> bool {
        let Some(v) = dec_px_per_min else { self.clear(); return false };
        let above = v.abs() >= threshold;
        if self.advising && v.abs() >= threshold * 0.7 && self.since.is_some_and(|(_, s)| s == v.signum()) { return true; }
        if !above || self.since.is_some_and(|(_, s)| s != v.signum()) { self.since = None; self.advising = false; }
        if !above { return false; }
        let (t0, _) = *self.since.get_or_insert((now, v.signum()));
        self.advising = now.duration_since(t0) >= POLAR_ADVICE_AFTER;
        self.advising
    }
}

/// Stands in for the measurement while the Sun cannot be seen (cloud, trees, an eclipse): the last good position, moved on
/// by the learned drift and by whatever the guide pulses did since, so the guider keeps the framing instead of giving up.
pub struct DeadReckoning {
    t0: Instant,
    pos0: Vec2,
    applied0: Vec2,
    drift: Vec2,
}

impl DeadReckoning {
    pub fn new(t0: Instant, pos0: Vec2, applied0: Vec2, drift: Vec2) -> DeadReckoning {
        DeadReckoning { t0, pos0, applied0, drift }
    }

    /// Where the Sun should be now, given the guider's current `applied()`.
    pub fn position(&self, now: Instant, applied: Vec2) -> Vec2 {
        self.pos0 + self.drift * now.duration_since(self.t0).as_secs_f64() + (applied - self.applied0)
    }

    /// How far the pulses have moved the image since the last real measurement, pixels.
    pub fn moved_px(&self, applied: Vec2) -> f64 {
        (applied - self.applied0).len()
    }

    pub fn age(&self, now: Instant) -> Duration {
        now.duration_since(self.t0)
    }
}

#[derive(Debug, PartialEq)]
pub enum CalAction {
    None,
    Guide(GuideCommand),
    Done(Calibration),
    Failed(String),
}

/// What the calibrator knows about the picture, so it can size its moves to it (issue #246). Everything is optional: without
/// it the move is the default (4 s at 0.5x per axis), still watched for the frame edge.
#[derive(Copy, Clone, Debug, PartialEq, Default)]
pub struct CalField {
    pub width: f64,
    pub height: f64,
    /// Radius of the tracked target, pixels (a planet's disc, the Sun's).
    pub radius: Option<f64>,
    /// Expected image motion in pixels per second at 1x sidereal guide rate, from the optics (15.04 arcsec/s over the plate scale).
    pub px_per_sec_1x: Option<f64>,
    /// Stop a move when the target centre gets closer than this to the frame edge (and closer than it began), pixels.
    pub edge_margin: f64,
}

impl CalField {
    fn min_dim(&self) -> f64 {
        self.width.min(self.height)
    }
}

/// The default move: 4 s at 0.5x per axis.
const DEFAULT_MOVE: Duration = Duration::from_secs(4);
/// The most a move made longer by `Calibrator::at_least` is expected to move the picture (px).
const LONGER_MOVE_MAX_PX: f64 = 100.0;
const DEFAULT_SPEED: f64 = 0.5;
/// Sizing never goes below this move time or this speed (the mounts accept 0.1 to 0.9 of sidereal and a shorter move is lost in the start-up of the motor).
const MIN_MOVE: Duration = Duration::from_millis(1000);
const MIN_SPEED: f64 = 0.2;
/// The most guide time a calibration may command in total, out and back, whatever happens (the default is 16 s).
const HARD_CAP: Duration = Duration::from_secs(20);
/// Calibration with no measurement for this long is abandoned (the mount is stopped).
const MAX_GAP: Duration = Duration::from_secs(8);
/// A calibration that has not finished after this long is abandoned (the mount is stopped).
const MAX_TOTAL: Duration = Duration::from_secs(120);

/// How far a calibration move may take the target: a fifth of the short side of the frame or three target radii, whichever is less
/// (but not less than 40 px, where the measurement would be lost in the seeing, nor more than a third of the frame).
pub fn move_limit_px(f: &CalField) -> f64 {
    let mut limit = 0.2 * f.min_dim();
    if let Some(r) = f.radius.filter(|r| *r > 0.0) { limit = limit.min(3.0 * r); }
    limit.max(40.0).min(0.35 * f.min_dim().max(1.0))
}

/// Speed and time of one move for this field: the default unless it would carry the target further than `move_limit_px`, then
/// the time is shortened (to 1 s), then the speed (to 0.2x). Returns the predicted displacement too.
pub fn plan_move(field: Option<&CalField>) -> (f64, Duration, Option<f64>) {
    let Some(f) = field.filter(|f| f.min_dim() > 0.0) else { return (DEFAULT_SPEED, DEFAULT_MOVE, None) };
    let Some(r) = f.px_per_sec_1x.filter(|r| r.is_finite() && *r > 0.0) else { return (DEFAULT_SPEED, DEFAULT_MOVE, None) };
    let limit = move_limit_px(f);
    let mut speed = DEFAULT_SPEED;
    let mut secs = DEFAULT_MOVE.as_secs_f64();
    if r * speed * secs > limit {
        secs = (limit / (r * speed)).max(MIN_MOVE.as_secs_f64());
        if r * speed * secs > limit {
            speed = (limit / (r * secs)).clamp(MIN_SPEED, DEFAULT_SPEED);
            secs = (limit / (r * speed)).clamp(MIN_MOVE.as_secs_f64(), DEFAULT_MOVE.as_secs_f64());
        }
    }
    (speed, Duration::from_secs_f64(secs), Some(r * speed * secs))
}

/// Things the engine should tell the user about (events and notices) as the calibration goes.
#[derive(Clone, Debug, PartialEq)]
pub enum CalEvent {
    /// The measuring moves are done and the equal and opposite moves start.
    Returning { moved_px: f64, secs: [f64; 2], speed: f64 },
    /// A move was stopped early because the target came near the edge of the frame.
    CutShort { axis: usize, moved_px: f64, secs: f64, planned_secs: f64, margin_px: f64 },
    /// The calibration failed because the picture moved too little against the noise, the target is back, and the whole calibration starts
    /// again with a longer move: `attempt` is the number of the attempt that starts (2 or 3), `secs` its move time, `predicted_px` the
    /// displacement expected from what the last attempt measured, and `moved` / `recovered` its pixels out and back per axis (a mount with play comes back short on the axis that reverses)
    /// (the displacement expected from what the last attempt measured (`previous_moved_px`, its biggest move), `of` the most attempts there will be.
    Retry { attempt: u8, of: u8, secs: f64, predicted_px: f64, previous_moved_px: f64, reason: CalRetryReason, moved: [f64; 2], recovered: [Option<f64>; 2] },
}

/// Why a calibration is tried again with a longer move.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CalRetryReason {
    /// The target came back too far from where it began for the size of the moves (`CAL_MAX_RESIDUAL_FRACTION`).
    Residual,
    /// The picture moved less than `min_move_px` on an axis.
    TooLittle,
}

impl CalRetryReason {
    pub fn as_str(self) -> &'static str {
        match self { CalRetryReason::Residual => "residual", CalRetryReason::TooLittle => "moved_too_little" }
    }
}

/// How many times a calibration is repeated with a longer move, at most: twice the move time, then four times.
pub const CAL_MAX_RETRIES: u8 = 2;

/// Why a failed calibration was not tried again with a longer move (the failure says so).
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum CalNoRetry {
    /// A move was stopped at the frame edge: a longer one would be too.
    CutShort,
    /// The picture already moved as far as a calibration may take it (`move_limit_px`): no room for a longer move.
    NoRoom { moved_px: f64, limit_px: f64 },
    /// The move was large against the picture's own scatter (`CAL_RETRY_MIN_SNR` times it or more), so a longer move would not help: what
    /// failed is the drift or the tracker, not the size of the move. `scatter_px` is the measured scatter of the still picture.
    SteadyMove { moved_px: f64, scatter_px: f64 },
}

/// Why a calibration was ended at once because what it measured cannot be true (typed, for the engine's message).
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum CalCause {
    /// An axis moved the picture more than `CAL_PLAUSIBLE_FACTOR` times what the optics predict: the tracker followed something else
    /// (a limb fit sliding along a nearly straight edge). `expected_px` is the prediction.
    MoveTooBig { axis: usize, moved_px: f64, expected_px: f64 },
    /// Declination moved the picture more than `CAL_PLAUSIBLE_FACTOR` times what right ascension did for the same pulse.
    AxisRatio { dec_px: f64, ra_px: f64 },
}

/// The smallest drift (px/s) the calibrator takes out of its measurements. Below it nothing is subtracted, so a Sun or a planet (a polar
/// alignment residual of a fraction of a pixel a second) is calibrated exactly as it always was. The Moon with a Barlow, polar aligned by
/// compass, drifted 5.5 px/s (0.9 arcsec/s).
pub const CAL_DRIFT_MIN_PX_S: f64 = 2.0;
/// A drift counts only when its length is this many times the standard error of one component.
const CAL_DRIFT_SIGNIFICANCE: f64 = 3.0;
/// A failed return is repeated with a longer move only while the biggest move is under this many times the still picture's scatter (a longer
/// move then improves the odds); above it the move was plenty and the failure is the drift or the tracker. Only where drift was taken out or the target is the Moon.
pub const CAL_RETRY_MIN_SNR: f64 = 10.0;
/// A measured move (Moon) above this times the optics' prediction, or Dec above this times RA, means the tracker lost the feature.
pub const CAL_PLAUSIBLE_FACTOR: f64 = 2.0;
/// The Moon is watched this long before the first move (drift is measured over it: a limb fit that scatters by 20 px needs about 10 s to see 5 px/s); the Sun and planets 1.5 s.
const MOON_INIT_WINDOW: Duration = Duration::from_secs(10);

/// The drift of the picture measured while it stood still (px/s), the error of that, and the scatter of a position.
#[derive(Copy, Clone, Debug, PartialEq)]
struct DriftEstimate {
    v: Vec2,
    /// standard error of one component of `v`
    se: f64,
    /// scatter (robust standard deviation) of a position's length about the still line
    scatter: f64,
}

fn median_f(mut v: Vec<f64>) -> Option<f64> {
    if v.is_empty() { return None; }
    v.sort_by(|a, b| a.total_cmp(b));
    Some(v[v.len() / 2])
}

/// Theil-Sen velocity (px/s) of timed positions: the median of the slopes of pairs at least `min_dt` apart (at most 60 samples used).
fn theil_sen(s: &[(f64, Vec2)], min_dt: f64) -> Option<Vec2> {
    let step = s.len().div_ceil(60).max(1);
    let sub: Vec<(f64, Vec2)> = s.iter().step_by(step).copied().collect();
    let (mut sx, mut sy) = (vec![], vec![]);
    for i in 0..sub.len() {
        for j in i + 1..sub.len() {
            let dt = sub[j].0 - sub[i].0;
            if dt >= min_dt { sx.push((sub[j].1.x - sub[i].1.x) / dt); sy.push((sub[j].1.y - sub[i].1.y) / dt); }
        }
    }
    Some(Vec2::new(median_f(sx)?, median_f(sy)?))
}

impl CalFailure {
    /// How many attempts were made.
    pub fn attempts(&self) -> u8 {
        match self { CalFailure::Residual { attempts, .. } | CalFailure::TooLittle { attempts, .. } => *attempts }
    }
}

/// The numbers of a calibration that failed for a small or unsteady move, for a message that names them.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum CalFailure {
    /// The target came back `back_px` from where it began after the smaller move of `moved_px`.
    Residual { moved_px: f64, back_px: f64, percent: f64, limit_percent: f64, attempts: u8, no_retry: Option<CalNoRetry>, moved: [f64; 2], recovered: [Option<f64>; 2], drift_px_s: Option<f64>, scatter_px: Option<f64> },
    /// The picture moved only `moved_px` on `axis` (1 or 2); `cut` says the move was stopped at the frame edge.
    TooLittle { axis: usize, moved_px: f64, attempts: u8, cut: bool, no_retry: Option<CalNoRetry> },
}

/// A calibration is refused when the target came back further than this fraction of the smaller of the two moves from where it began.
/// The owner's Sun session of 2026-12-13: a clear calibration returned within 7 percent (2.4 px after 32 px); two made under cloud, with only
/// a partial limb in view, 61 and 63 percent (19.5 and 21.3 px after 31.8 and 33.6 px) and gave a declination rate a third too low. The sky's
/// own drift also leaves a residual that is not the picture's fault (the simulated 0.47 px/s of a rough polar alignment gives 37 percent
/// over the 30 s of a calibration), so the limit sits between that and the cloud cases: half. A mount with an imprecise return (timed
/// pulses, backlash) comes back within a few tens of percent and passes.
pub const CAL_MAX_RESIDUAL_FRACTION: f64 = 0.5;

/// The return residual as a fraction of the smaller move (None when a move is missing or zero).
fn residual_fraction(motion: [Option<Vec2>; 2], residual_px: f64) -> Option<f64> {
    let smaller = motion[0]?.len().min(motion[1]?.len());
    (smaller > 0.0).then(|| residual_px / smaller)
}

/// What a finished calibration moved (for the `calibration_done` event).
#[derive(Clone, Debug, PartialEq, Default, Serialize)]
pub struct CalReport {
    pub speed: f64,
    /// Seconds of guide pulse sent out on each axis (the same again back).
    pub secs: [f64; 2],
    /// Pixels the target moved on each axis, as measured.
    pub moved_px: [f64; 2],
    /// Predicted displacement of one move from the optics, when known.
    pub predicted_px: Option<f64>,
    /// Pixels between where the target was before the first move and after the return (None when it could not be measured).
    pub residual_px: Option<f64>,
    pub returned: bool,
    pub cut_short: bool,
    /// `residual_px` as a fraction of the smaller of the two moves (None when the return was not measured).
    pub residual_fraction: Option<f64>,
    /// The fraction above which the calibration is refused (`CAL_MAX_RESIDUAL_FRACTION`).
    pub residual_limit: f64,
    /// Pixels each axis was brought back by the return move (None when it was not measured): a mount with play in its gears recovers less than it moved.
    pub recovered_px: [Option<f64>; 2],
    /// The drift (px/s) taken out of the moves and the return, when it was big enough to matter (`CAL_DRIFT_MIN_PX_S`). Not serialised yet: the event's shape is the server's golden.
    #[serde(skip)]
    pub drift_px_s: Option<f64>,
    /// The return residual with that drift taken out (`residual_fraction` is judged on it when present; `residual_px` stays as measured).
    #[serde(skip)]
    pub residual_corrected_px: Option<f64>,
    /// The Moon only: the length (ms) of the Dec backlash-clearing move sent before the Dec measurement (0: none was sent). Not serialised yet (the event's shape is the server's golden).
    #[serde(skip)]
    pub backlash_clear_ms: u64,
    /// The Moon only: the play taken up by the clearing move, estimated as the part of its expected displacement that did not show (0 when none was sent).
    #[serde(skip)]
    pub backlash_px: Option<f64>,
    /// The Moon only: why no clearing move was sent when it was wanted (no room in the field, no optics prediction).
    #[serde(skip)]
    pub backlash_skipped: Option<&'static str>,
}

#[derive(Copy, Clone)]
struct Move {
    axis: usize,
    sign: f64,
    since: Instant,
    from: Vec2,
    /// total length of the move, and how much of it has been sent to the mount (as pulses of at most 2.5 s)
    planned: Duration,
    issued: Duration,
    ret: bool,
    /// when (seconds since the calibration began) the picture was where `from` says, for the drift
    from_t: f64,
    /// the Moon's Dec backlash-clearing move: not measured, the measured move follows it
    clear: bool,
}

enum Phase {
    Init,
    Moving(Move),
    Settling { mv: Move, since: Instant, executed: Duration },
}

/// Moves each axis in turn and measures the image displacement to learn the axis directions, then moves back the same amount
/// the opposite way so the target ends near where it began (it will not be exact: backlash, drift and the mount's start-up).
pub struct Calibrator {
    /// The target is the Moon: the failure text names it, and says which tracker to use (a crater), not the Sun's edge.
    pub moon: bool,
    /// On the Moon, clear Dec's backlash before measuring it (the owner's decision of 2026-12-20; false leaves the old moves, for comparison). The Sun and planets never do.
    pub clear_backlash: bool,
    /// The mount is in alt-az mode: the altitude axis' play is cleared before measuring it, whatever the target.
    pub alt_az: bool,
    phase: Phase,
    /// Recent positions: the start and end of each move use their median, so one bad frame (shadow, cloud) cannot spoil it.
    recent: VecDeque<(Instant, Vec2)>,
    init_since: Option<Instant>,
    motion: [Option<Vec2>; 2],
    pub move_time: Duration,
    /// The first try was made longer (`at_least`): the guide time one attempt may command grows with it.
    longer: bool,
    pub settle_time: Duration,
    pub speed: f64,
    pub min_move_px: f64,
    field: Option<CalField>,
    predicted_px: Option<f64>,
    started: Option<Instant>,
    last_step: Option<Instant>,
    start_pos: Option<Vec2>,
    executed: [Duration; 2],
    total_issued: Duration,
    edge_hits: u8,
    cut: bool,
    /// the calibration made from the two moves, handed out once the target is back
    result: Option<Calibration>,
    /// a failure to report once the target is back
    abort: Option<String>,
    /// what the abort is, when it is one a longer move may cure: (axis, px moved)
    abort_small: Option<(usize, f64)>,
    /// pixels each axis came back on its return move
    recovered: [Option<f64>; 2],
    /// how many times the whole calibration may be repeated with a longer move (0: never; `for_field` sets `CAL_MAX_RETRIES`)
    pub max_retries: u8,
    attempt: u8,
    failure: Option<CalFailure>,
    /// moves still to do on the way back: (axis, sign, duration)
    back: VecDeque<(usize, f64, Duration)>,
    returning: bool,
    residual: Option<f64>,
    events: Vec<CalEvent>,
    /// length of the guide pulse just handed out (a mount that takes the length in its command is told it)
    pulse: Option<Duration>,
    /// timed positions while the picture stood still (before the first move, between the moves), for the drift and the scatter
    still: Vec<Vec<(f64, Vec2)>>,
    cur_still: Vec<(f64, Vec2)>,
    /// timed positions while the move in progress runs, for the line fit
    cur_move: Vec<(f64, Vec2)>,
    /// the move of each axis from a line fit through it (Moon): its displacement over the pulse, drift out
    fit_motion: [Option<Vec2>; 2],
    start_t: f64,
    residual_corrected: Option<f64>,
    drift_used: Option<f64>,
    cause: Option<CalCause>,
    /// the Moon's Dec clearing move: its planned and its executed length (the return undoes it too), the play it showed, why it was skipped
    clear_planned: Duration,
    clear_time: Duration,
    clear_play_px: Option<f64>,
    clear_skipped: Option<&'static str>,
}

impl Calibrator {
    pub fn new() -> Calibrator {
        Calibrator {
            moon: false,
            clear_backlash: true,
            alt_az: false,
            phase: Phase::Init,
            recent: VecDeque::new(),
            init_since: None,
            motion: [None; 2],
            move_time: DEFAULT_MOVE,
            longer: false,
            settle_time: Duration::from_millis(1500),
            speed: DEFAULT_SPEED,
            min_move_px: 5.0,
            field: None,
            predicted_px: None,
            started: None,
            last_step: None,
            start_pos: None,
            executed: [Duration::ZERO; 2],
            total_issued: Duration::ZERO,
            edge_hits: 0,
            cut: false,
            result: None,
            abort: None,
            abort_small: None,
            recovered: [None; 2],
            max_retries: 0,
            attempt: 1,
            failure: None,
            back: VecDeque::new(),
            returning: false,
            residual: None,
            events: vec![],
            pulse: None,
            still: vec![],
            cur_still: vec![],
            cur_move: vec![],
            fit_motion: [None; 2],
            start_t: 0.0,
            residual_corrected: None,
            drift_used: None,
            cause: None,
            clear_planned: Duration::ZERO,
            clear_time: Duration::ZERO,
            clear_play_px: None,
            clear_skipped: None,
        }
    }

    /// A calibrator that sizes its moves to the picture and stops a move at the frame edge.
    pub fn for_field(field: CalField) -> Calibrator {
        let mut c = Calibrator::new();
        let (speed, time, predicted) = plan_move(Some(&field));
        c.speed = speed;
        c.move_time = time;
        c.predicted_px = predicted;
        c.field = Some(field);
        c.max_retries = CAL_MAX_RETRIES;
        c
    }

    /// Makes the first try at least this long per axis (the flip's calibration on a target that shows only an arc of its edge: 2026-12-23,
    /// a 4 s move of about 30 px was inside the noise of the fit and failed the return check), but not so long that the picture is expected
    /// to move more than `LONGER_MOVE_MAX_PX`: on a fine plate scale the arc itself changes too much. Call before the first step.
    pub fn at_least(&mut self, per_axis: Duration) {
        let mut secs = per_axis.as_secs_f64();
        if let Some(p) = self.predicted_px.filter(|p| *p > 0.0) { secs = secs.min(self.move_time.as_secs_f64() * LONGER_MOVE_MAX_PX / p); }
        if secs <= self.move_time.as_secs_f64() { return; }
        let k = secs / self.move_time.as_secs_f64().max(1e-9);
        self.predicted_px = self.predicted_px.map(|p| p * k);
        self.move_time = Duration::from_secs_f64(secs);
        self.longer = true;
    }

    /// The number of the attempt in progress (1 is the first).
    pub fn attempt(&self) -> u8 {
        self.attempt
    }

    /// The numbers of the failure that ended the calibration, when it was a small or unsteady move.
    pub fn failure(&self) -> Option<CalFailure> {
        self.failure
    }

    /// The most guide time one attempt may command (the default move needs 16 s of the 20; a longer one, on a retry, needs its own four moves).
    fn hard_cap(&self) -> Duration {
        // the Moon's clearing move is sent out and taken back
        (if self.attempt > 1 || self.longer { HARD_CAP.max(self.move_time * 4) } else { HARD_CAP }) + self.clear_planned * 2
    }

    /// Length of the guide pulse the last `CalAction::Guide` started (`None` for a stop).
    pub fn pulse_for(&self) -> Option<Duration> {
        self.pulse
    }

    /// Events (returning, cut short) since the last call.
    pub fn take_events(&mut self) -> Vec<CalEvent> {
        std::mem::take(&mut self.events)
    }

    /// What was moved, for the event that says the calibration is done.
    pub fn report(&self) -> CalReport {
        CalReport {
            speed: self.speed,
            secs: [self.executed[0].as_secs_f64(), self.executed[1].as_secs_f64()],
            moved_px: [self.motion[0].map_or(0.0, |m| m.len()), self.motion[1].map_or(0.0, |m| m.len())],
            predicted_px: self.predicted_px,
            residual_px: self.residual,
            returned: self.returning,
            cut_short: self.cut,
            residual_fraction: self.residual_corrected.or(self.residual).and_then(|r| residual_fraction(self.motion, r)),
            residual_limit: CAL_MAX_RESIDUAL_FRACTION,
            recovered_px: self.recovered,
            drift_px_s: self.drift_used,
            residual_corrected_px: self.residual_corrected,
            backlash_clear_ms: self.clear_time.as_millis() as u64,
            backlash_px: self.clear_play_px,
            backlash_skipped: self.clear_skipped,
        }
    }

    /// Why the calibration was ended at once, when what it measured could not be true.
    pub fn cause(&self) -> Option<CalCause> {
        self.cause
    }

    /// Seconds since the calibration began.
    fn secs(&self, now: Instant) -> f64 {
        self.started.map_or(0.0, |s| now.duration_since(s).as_secs_f64())
    }

    /// How long the picture is watched before the first move.
    fn init_window(&self) -> Duration {
        if self.moon { MOON_INIT_WINDOW } else { Duration::from_millis(1500) }
    }

    /// The drift of the still picture over every stretch it stood still (Theil-Sen inside each stretch, so a limb fit that jumps cannot
    /// make one), and how much a position scatters about it.
    fn drift_estimate(&self) -> Option<DriftEstimate> {
        let mut segs: Vec<&[(f64, Vec2)]> = self.still.iter().map(|v| v.as_slice()).collect();
        if !self.cur_still.is_empty() { segs.push(&self.cur_still); }
        segs.retain(|s| s.len() >= 6);
        let (mut sx, mut sy) = (vec![], vec![]);
        let mut stt = 0.0;
        for s in &segs {
            let step = s.len().div_ceil(60).max(1);
            let sub: Vec<(f64, Vec2)> = s.iter().step_by(step).copied().collect();
            for i in 0..sub.len() {
                for j in i + 1..sub.len() {
                    let dt = sub[j].0 - sub[i].0;
                    if dt >= 0.4 { sx.push((sub[j].1.x - sub[i].1.x) / dt); sy.push((sub[j].1.y - sub[i].1.y) / dt); }
                }
            }
            let tm = s.iter().map(|(t, _)| *t).sum::<f64>() / s.len() as f64;
            stt += s.iter().map(|(t, _)| (t - tm) * (t - tm)).sum::<f64>();
        }
        if stt < 0.5 { return None; }
        let v = Vec2::new(median_f(sx)?, median_f(sy)?);
        let (mut devx, mut devy) = (vec![], vec![]);
        for s in &segs {
            let rx: Vec<f64> = s.iter().map(|(t, p)| p.x - v.x * t).collect();
            let ry: Vec<f64> = s.iter().map(|(t, p)| p.y - v.y * t).collect();
            let (mx, my) = (median_f(rx.clone())?, median_f(ry.clone())?);
            devx.extend(rx.iter().map(|r| (r - mx).abs()));
            devy.extend(ry.iter().map(|r| (r - my).abs()));
        }
        // the worse axis counts: a limb fit scatters along the edge and hardly across it
        let sigma = 1.4826 * median_f(devx)?.max(median_f(devy)?);
        Some(DriftEstimate { v, se: sigma / stt.sqrt(), scatter: sigma * std::f64::consts::SQRT_2 })
    }

    /// The drift to take out: only one that is big enough to matter and well measured.
    fn drift_in_use(&self) -> Option<DriftEstimate> {
        let e = self.drift_estimate()?;
        (e.v.len() >= CAL_DRIFT_MIN_PX_S && e.v.len() >= CAL_DRIFT_SIGNIFICANCE * e.se).then_some(e)
    }

    fn cmd(&self, axis: usize, sign: f64) -> GuideCommand {
        let v = self.speed * sign;
        if axis == 0 { GuideCommand { primary: v, secondary: 0.0 } } else { GuideCommand { primary: 0.0, secondary: v } }
    }

    /// Coordinate-wise median of the positions of the last `window`; `None` with fewer than 3 samples.
    fn median(&self, now: Instant, window: Duration) -> Option<Vec2> {
        let mut xs: Vec<f64> = vec![];
        let mut ys: Vec<f64> = vec![];
        for (t, p) in &self.recent {
            if now.duration_since(*t) <= window {
                xs.push(p.x);
                ys.push(p.y);
            }
        }
        if xs.len() < 3 {
            return None;
        }
        xs.sort_by(|a, b| a.total_cmp(b));
        ys.sort_by(|a, b| a.total_cmp(b));
        Some(Vec2::new(xs[xs.len() / 2], ys[ys.len() / 2]))
    }

    fn stop(&mut self) -> CalAction {
        self.pulse = None;
        CalAction::Guide(GuideCommand::STOP)
    }

    /// Sends the next pulse (at most 2.5 s) of a move; fails when the total would pass the hard cap.
    fn issue(&mut self, mv: &mut Move) -> CalAction {
        let chunk = (mv.planned - mv.issued).min(MAX_PULSE_CHUNK);
        if self.total_issued + chunk > self.hard_cap() {
            self.pulse = None;
            return CalAction::Failed(format!("calibration stopped: it would have moved the mount for more than {} s in all", self.hard_cap().as_secs()));
        }
        self.total_issued += chunk;
        mv.issued += chunk;
        self.pulse = Some(chunk);
        CalAction::Guide(self.cmd(mv.axis, mv.sign))
    }

    fn begin(&mut self, now: Instant, axis: usize, sign: f64, planned: Duration, from: (Vec2, f64), ret: bool) -> CalAction {
        self.begin_kind(now, axis, sign, planned, from, ret, false)
    }

    #[allow(clippy::too_many_arguments)]
    fn begin_kind(&mut self, now: Instant, axis: usize, sign: f64, planned: Duration, from: (Vec2, f64), ret: bool, clear: bool) -> CalAction {
        let (from, from_t) = from;
        let mut mv = Move { axis, sign, since: now, from, planned, issued: Duration::ZERO, ret, from_t, clear };
        self.cur_move.clear();
        let a = self.issue(&mut mv);
        if matches!(a, CalAction::Guide(_)) { self.phase = Phase::Moving(mv); }
        self.edge_hits = 0;
        a
    }

    fn edge_distance(&self, p: Vec2) -> Option<f64> {
        let f = self.field.filter(|f| f.width > 0.0 && f.height > 0.0)?;
        Some(p.x.min(p.y).min(f.width - p.x).min(f.height - p.y))
    }

    /// Ends the calibration with `msg`, first bringing the target back by whatever was moved.
    fn abort_with(&mut self, now: Instant, msg: String) -> CalAction {
        self.abort = Some(msg);
        self.result = None;
        self.start_return(now)
    }

    /// Queues the equal and opposite moves (last move first) and starts them; with nothing to undo it ends the calibration.
    fn start_return(&mut self, now: Instant) -> CalAction {
        // Dec's way back includes the clearing move (the Moon), so the mount ends where it began
        let went = |a: usize| self.executed[a] + if a == 1 { self.clear_time } else { Duration::ZERO };
        self.back = [1usize, 0].iter().filter(|a| went(**a) > Duration::ZERO).map(|a| (*a, -1.0, went(*a))).collect();
        self.returning = !self.back.is_empty();
        if self.returning {
            let moved = match (self.start_pos, self.recent.back()) { (Some(s), Some((_, p))) => (*p - s).len(), _ => 0.0 };
            self.events.push(CalEvent::Returning { moved_px: moved, secs: [self.executed[0].as_secs_f64(), self.executed[1].as_secs_f64()], speed: self.speed });
        }
        self.next_back(now)
    }

    fn next_back(&mut self, now: Instant) -> CalAction {
        match self.back.pop_front() {
            Some((axis, sign, dur)) => {
                let last = self.recent.back().map_or(Vec2::default(), |(_, p)| *p);
                let from = self.median(now, Duration::from_millis(500)).unwrap_or(last);
                self.begin(now, axis, sign, dur, (from, 0.0), true)
            }
            None => self.finish(now),
        }
    }

    fn finish(&mut self, now: Instant) -> CalAction {
        self.pulse = None;
        self.phase = Phase::Init;
        self.residual = match (self.start_pos, self.median(now, self.settle_time)) { (Some(s), Some(e)) if self.returning => Some((e - s).len()), _ => None };
        // the drift of the picture over the calibration is not the mount's failure to come back: take it out of the return (a drift big enough only)
        let t_end = self.secs(now) - self.settle_time.as_secs_f64() / 2.0;
        let drift = self.drift_in_use();
        self.drift_used = drift.map(|d| d.v.len());
        self.residual_corrected = match (drift, self.start_pos, self.median(now, self.settle_time)) {
            (Some(d), Some(s), Some(e)) if self.returning => Some(((e - s) - d.v * (t_end - self.start_t)).len()),
            _ => None,
        };
        if let Some(msg) = self.abort.take() {
            if let Some((axis, moved)) = self.abort_small.take() {
                let (retry, no_retry) = self.plan_retry(moved.max(self.motion.iter().flatten().map(|m| m.len()).fold(0.0, f64::max)));
                if let Some((secs, predicted, prev)) = retry { return self.retry(CalRetryReason::TooLittle, secs, predicted, prev); }
                self.failure = Some(CalFailure::TooLittle { axis: axis + 1, moved_px: moved, attempts: self.attempt, cut: self.cut, no_retry });
            }
            let tail = match self.residual { Some(r) => format!(" The target was moved back to within {r:.0} px of where it started."), None => String::new() };
            return CalAction::Failed(format!("{msg}{tail}"));
        }
        if let (Some(_), Some(raw)) = (self.result.as_ref(), self.residual) {
            let r = self.residual_corrected.unwrap_or(raw);
            if let Some(f) = residual_fraction(self.motion, r).filter(|f| *f > CAL_MAX_RESIDUAL_FRACTION) {
                self.result = None;
                let moved = self.motion[0].unwrap().len().min(self.motion[1].unwrap().len());
                let biggest = self.motion[0].unwrap().len().max(self.motion[1].unwrap().len());
                // a move that was big against the picture's own scatter was big enough: a longer one only adds drift, so say what failed instead
                let scatter = self.drift_estimate().map(|e| e.scatter);
                let steady = (self.moon || drift.is_some()) && scatter.is_some_and(|sc| biggest >= CAL_RETRY_MIN_SNR * sc);
                let (retry, no_retry) = if steady { (None, Some(CalNoRetry::SteadyMove { moved_px: biggest, scatter_px: scatter.unwrap_or(0.0) })) } else { self.plan_retry(biggest) };
                if let Some((secs, predicted, prev)) = retry { return self.retry(CalRetryReason::Residual, secs, predicted, prev); }
                self.failure = Some(CalFailure::Residual { moved_px: moved, back_px: r, percent: f * 100.0, limit_percent: CAL_MAX_RESIDUAL_FRACTION * 100.0, attempts: self.attempt, no_retry, moved: self.moved_lens(), recovered: self.recovered, drift_px_s: self.drift_used, scatter_px: scatter });
                if steady {
                    let sc = scatter.unwrap_or(0.0);
                    let drift_note = match self.drift_used { Some(d) => format!(" The picture drifted {d:.1} px/s while the mount stood still (take that out by polar alignment; it was subtracted here)."), None => String::new() };
                    return CalAction::Failed(format!("the picture was not steady enough while calibrating (the target came back {r:.0} px from where it started after moving {moved:.0} px, {:.0} percent; up to {:.0} percent is accepted), and the moves were large against the picture's own scatter ({sc:.0} px), so a longer move would not help: the tracker did not follow one feature while the mount moved.{drift_note} {}", f * 100.0, CAL_MAX_RESIDUAL_FRACTION * 100.0, if self.moon { "Calibrate with the tracker on a crater (Anchor, near the middle of the picture) instead of the Moon's edge, which is nearly straight at this focal length. The calibration in use was kept" } else { "Calibrate again with more of the Sun's edge in view. The calibration in use was kept" }));
                }
                return CalAction::Failed(format!("the picture was not steady enough while calibrating (the target came back {r:.0} px from where it started after moving {moved:.0} px, {:.0} percent; up to {:.0} percent is accepted): {}", f * 100.0, CAL_MAX_RESIDUAL_FRACTION * 100.0, if self.moon { "calibrate again in steadier air, with the tracker on a crater (Anchor, near the middle of the picture) instead of the Moon's edge, whose fit moves with the seeing and with what little of the edge is in view. The calibration in use was kept" } else { "calibrate again in steadier light, with more of the Sun's edge in view. The calibration in use was kept" }));
            }
        }
        match self.result.take() {
            Some(c) => CalAction::Done(c),
            None => CalAction::Failed("calibration ended without a result".into()),
        }
    }

    /// The Moon only: the length of a move in Dec's measuring direction that takes up the gears' play before Dec is measured (PHD2 clears backlash
    /// the same way: move in the direction to be measured first). Half the measured move's time (at least a second): the play seen on the Moon was
    /// about a third of a move. `None` for the Sun and planets, and, with the reason kept for the report, when the field has no room: the
    /// travel of the clearing move and the measured one together must stay inside `move_limit_px` and the target must stay clear of the frame edge,
    /// whichever way Dec turns the picture.
    fn plan_clear(&mut self, at: Vec2) -> Option<Duration> {
        if !(self.moon || self.alt_az) || !self.clear_backlash { return None; }
        let (Some(f), Some(p)) = (self.field.filter(|f| f.min_dim() > 0.0), self.predicted_px.filter(|p| *p > 0.0)) else {
            self.clear_skipped = Some("no optics prediction to size it by");
            return None;
        };
        let dur = (self.move_time / 2).max(MIN_MOVE).min(self.move_time);
        let clear_px = p * dur.as_secs_f64() / self.move_time.as_secs_f64().max(1e-9);
        let room_ok = clear_px + p <= move_limit_px(&f) && self.edge_distance(at).is_none_or(|d| d >= f.edge_margin + clear_px + p);
        if !room_ok {
            self.clear_skipped = Some("no room in the field for it");
            return None;
        }
        Some(dur)
    }

    /// Decides whether the calibration is repeated with a longer move: twice the time of the attempt just made, then four times, never more
    /// than `max_retries`, never after a move was cut short at the frame edge, and never where the picture already moved as far as
    /// `move_limit_px` allows (the displacement is proportional to the time, so the biggest move measured says what a longer one would do;
    /// the optics' prediction is not trusted here, the measurement is). Returns the next move time and its predicted displacement, or the reason not to.
    fn plan_retry(&self, biggest_px: f64) -> (Option<(Duration, f64, f64)>, Option<CalNoRetry>) {
        if self.max_retries == 0 || self.attempt > self.max_retries { return (None, None); }
        if self.cut { return (None, Some(CalNoRetry::CutShort)); }
        let Some(limit) = self.field.filter(|f| f.min_dim() > 0.0).map(|f| move_limit_px(&f)) else { return (None, None) };
        let want: f64 = 2.0;
        // the displacement a longer move would give, from what this one gave; the factor is cut to stay inside the limit
        let factor = if biggest_px > 0.5 { want.min(limit / biggest_px) } else { want };
        if factor < 1.25 { return (None, Some(CalNoRetry::NoRoom { moved_px: biggest_px, limit_px: limit })); }
        let secs = self.move_time.mul_f64(factor);
        (Some((secs, biggest_px * factor, biggest_px)), None)
    }

    /// Starts the whole calibration over with the move time `secs` (the target is back from the last attempt; the mount is stopped).
    fn moved_lens(&self) -> [f64; 2] {
        [self.motion[0].map_or(0.0, |m| m.len()), self.motion[1].map_or(0.0, |m| m.len())]
    }

    fn retry(&mut self, reason: CalRetryReason, secs: Duration, predicted_px: f64, previous_moved_px: f64) -> CalAction {
        let (moved, recovered) = (self.moved_lens(), self.recovered);
        self.attempt += 1;
        self.move_time = secs;
        self.predicted_px = Some(predicted_px);
        self.phase = Phase::Init;
        self.recent.clear();
        self.init_since = None;
        self.motion = [None; 2];
        self.started = None;
        self.last_step = None;
        self.start_pos = None;
        self.executed = [Duration::ZERO; 2];
        self.total_issued = Duration::ZERO;
        self.edge_hits = 0;
        self.cut = false;
        self.result = None;
        self.abort = None;
        self.abort_small = None;
        self.recovered = [None; 2];
        self.back.clear();
        self.returning = false;
        self.residual = None;
        self.residual_corrected = None;
        self.drift_used = None;
        self.still.clear();
        self.cur_still.clear();
        self.cur_move.clear();
        self.fit_motion = [None; 2];
        self.cause = None;
        self.clear_planned = Duration::ZERO;
        self.clear_time = Duration::ZERO;
        self.clear_play_px = None;
        self.clear_skipped = None;
        self.pulse = None;
        self.events.push(CalEvent::Retry { attempt: self.attempt, of: self.max_retries + 1, secs: secs.as_secs_f64(), predicted_px, previous_moved_px, reason, moved, recovered });
        CalAction::None
    }

    pub fn step(&mut self, now: Instant, pos: Vec2) -> CalAction {
        if !matches!(self.phase, Phase::Init) || self.init_since.is_some() {
            if self.last_step.is_some_and(|t| now.duration_since(t) > MAX_GAP) {
                self.pulse = None;
                return CalAction::Failed(format!("calibration stopped: no measurement for {} s while the mount was being moved", MAX_GAP.as_secs()));
            }
            if self.started.is_some_and(|t| now.duration_since(t) > MAX_TOTAL) {
                self.pulse = None;
                return CalAction::Failed(format!("calibration stopped: it took more than {} s", MAX_TOTAL.as_secs()));
            }
        }
        self.last_step = Some(now);
        self.started.get_or_insert(now);
        self.recent.push_back((now, pos));
        while self.recent.front().is_some_and(|(t, _)| now.duration_since(*t) > Duration::from_secs(3)) {
            self.recent.pop_front();
        }
        // positions of the standing picture feed the drift; of a moving one, the line fit
        let t = self.secs(now);
        let still = match &self.phase { Phase::Init => true, Phase::Moving(_) => false, Phase::Settling { since, .. } => now.duration_since(*since) >= Duration::from_millis(500) };
        if still { self.cur_still.push((t, pos)); } else if !self.cur_still.is_empty() { let seg = std::mem::take(&mut self.cur_still); self.still.push(seg); }
        if let Phase::Moving(mv) = &self.phase { if !mv.ret { self.cur_move.push((t, pos)); } }
        match std::mem::replace(&mut self.phase, Phase::Init) {
            Phase::Init => {
                // look at the target for a moment first: the start of the first move is the median of that (the Moon is watched longer, for its drift)
                let since = *self.init_since.get_or_insert(now);
                if now.duration_since(since) < self.init_window() {
                    return CalAction::None;
                }
                let from = self.median(now, Duration::from_millis(1500)).unwrap_or(pos);
                self.start_pos = Some(from);
                self.start_t = t - 0.75;
                let planned = self.move_time;
                self.begin(now, 0, 1.0, planned, (from, t - 0.75), false)
            }
            Phase::Moving(mut mv) => {
                let elapsed = now.duration_since(mv.since);
                // too near the edge (two frames in a row, and nearer than it began): stop, the move so far is what is measured
                if !mv.ret {
                    if let (Some(f), Some(d), Some(d0)) = (self.field, self.edge_distance(pos), self.edge_distance(mv.from)) {
                        // a target whose centre began outside the frame (a partial Sun, its centre only estimated) is not at risk of leaving it
                        if f.edge_margin > 0.0 && d0 > 0.0 && d < f.edge_margin && d < d0 { self.edge_hits += 1 } else { self.edge_hits = 0 }
                        if self.edge_hits >= 2 {
                            let executed = elapsed.min(mv.issued);
                            // the clearing move is not measured: it ends where it is, and the measured move has its own guard
                            if mv.clear {
                                self.phase = Phase::Settling { mv, since: now, executed };
                                return self.stop();
                            }
                            self.cut = true;
                            self.events.push(CalEvent::CutShort { axis: mv.axis, moved_px: (pos - mv.from).len(), secs: executed.as_secs_f64(), planned_secs: mv.planned.as_secs_f64(), margin_px: f.edge_margin });
                            self.phase = Phase::Settling { mv, since: now, executed };
                            return self.stop();
                        }
                    }
                }
                if elapsed >= mv.planned {
                    self.phase = Phase::Settling { mv, since: now, executed: mv.planned };
                    return self.stop();
                }
                if mv.issued < mv.planned && elapsed >= mv.issued {
                    // the mount ends a guide command by itself after 3 s: keep the move going, or the motion measured is shorter than assumed
                    let a = self.issue(&mut mv);
                    if matches!(a, CalAction::Guide(_)) { self.phase = Phase::Moving(mv); }
                    return a;
                }
                self.phase = Phase::Moving(mv);
                CalAction::None
            }
            Phase::Settling { mv, since, executed } => {
                // between the two moves back a short pause is enough (the end of the way back is judged after the full settle)
                let wait = if mv.ret && !self.back.is_empty() { self.settle_time.min(Duration::from_millis(500)) } else { self.settle_time };
                if now.duration_since(since) < wait {
                    self.phase = Phase::Settling { mv, since, executed };
                    return CalAction::None;
                }
                self.pulse = None;
                if mv.clear {
                    // the slack is taken up: what did not show of the move is the play. The measured Dec move begins where the picture now stands.
                    let end = self.median(now, self.settle_time).unwrap_or(pos);
                    let t_end = t - self.settle_time.as_secs_f64() / 2.0;
                    let dv = self.drift_in_use().map_or(Vec2::default(), |e| e.v);
                    let d = (end - mv.from) - dv * (t_end - mv.from_t);
                    self.clear_time = executed;
                    let expected = self.predicted_px.filter(|p| *p > 0.0).map(|p| p * executed.as_secs_f64() / self.move_time.as_secs_f64().max(1e-9));
                    if let Some(e) = expected {
                        // a clearing move that moved the picture far beyond the optics is the tracker sliding, as in the measured moves
                        if d.len() > CAL_PLAUSIBLE_FACTOR * e {
                            self.cause = Some(CalCause::MoveTooBig { axis: 2, moved_px: d.len(), expected_px: e });
                            return self.abort_with(now, format!("the picture moved {:.0} px on axis 2 in the move that takes up its play, where the optics predict {e:.0} px: the tracker did not follow one feature while the mount moved. Calibrate with the tracker on a crater (Anchor, near the middle of the picture) instead of the Moon's edge, which is nearly straight at this focal length", d.len()));
                        }
                        self.clear_play_px = Some((e - d.len()).clamp(0.0, e));
                    }
                    let planned = self.move_time;
                    return self.begin(now, 1, 1.0, planned, (end, t_end), false);
                }
                if mv.ret {
                    let end = self.median(now, wait.max(Duration::from_millis(500))).unwrap_or(pos);
                    self.recovered[mv.axis] = Some((end - mv.from).len());
                    return self.next_back(now);
                }
                let axis = mv.axis;
                let end = self.median(now, self.settle_time).unwrap_or(pos);
                let t_end = t - self.settle_time.as_secs_f64() / 2.0;
                // what the picture did on its own meanwhile is not the mount's move
                let drift = self.drift_in_use();
                self.drift_used = drift.map(|e| e.v.len());
                let dv = drift.map_or(Vec2::default(), |e| e.v);
                let d = (end - mv.from) - dv * (t_end - mv.from_t);
                self.executed[axis] = executed;
                if d.len() < self.min_move_px {
                    let why = if self.cut { "the field is too tight for the default move: the target came near the edge of the frame before the image had moved enough to measure" } else { "is sky tracking on and the guide rate adequate?" };
                    self.abort_small = Some((axis, d.len()));
                    return self.abort_with(now, format!("image moved only {:.1}px on axis {} ({why})", d.len(), axis + 1));
                }
                // the Moon, a Barlow, wind: a measured move far beyond the optics' prediction, or Dec far beyond RA, is the tracker slipping along
                // the edge, and no pulse that follows would go the right way
                if self.moon {
                    if let Some(p) = self.predicted_px.filter(|p| *p > 0.0) {
                        if d.len() > CAL_PLAUSIBLE_FACTOR * p {
                            self.cause = Some(CalCause::MoveTooBig { axis: axis + 1, moved_px: d.len(), expected_px: p });
                            return self.abort_with(now, format!("the picture moved {:.0} px on axis {} where the optics predict {p:.0} px: the tracker did not follow one feature while the mount moved. Calibrate with the tracker on a crater (Anchor, near the middle of the picture) instead of the Moon's edge, which is nearly straight at this focal length", d.len(), axis + 1));
                        }
                    }
                    if let (1, Some(m0)) = (axis, self.motion[0]) {
                        if m0.len() > 0.0 && d.len() > CAL_PLAUSIBLE_FACTOR * m0.len() {
                            self.cause = Some(CalCause::AxisRatio { dec_px: d.len(), ra_px: m0.len() });
                            return self.abort_with(now, format!("axis 2 moved the picture {:.0} px and axis 1 only {:.0} px for the same pulse: the tracker did not follow one feature while the mount moved. Calibrate with the tracker on a crater (Anchor, near the middle of the picture) instead of the Moon's edge, which is nearly straight at this focal length", d.len(), m0.len()));
                        }
                    }
                }
                self.motion[axis] = Some(d);
                // the Moon: the rate from a line through the move after its dead time (its first second, or 40 percent), not end minus start, which leaves out a
                // mount's dead time at the start of an axis (a gear's play) and under-measures that axis
                if self.moon {
                    let skip = (executed.as_secs_f64() * 0.4).max(1.0);
                    let t0 = mv.since.duration_since(self.started.unwrap_or(mv.since)).as_secs_f64() + skip;
                    let t1 = mv.since.duration_since(self.started.unwrap_or(mv.since)).as_secs_f64() + executed.as_secs_f64();
                    let seg: Vec<(f64, Vec2)> = self.cur_move.iter().filter(|(ts, _)| *ts >= t0 && *ts <= t1).copied().collect();
                    if seg.len() >= 10 && seg.last().zip(seg.first()).is_some_and(|(b, a)| b.0 - a.0 >= 1.0) {
                        if let Some(v) = theil_sen(&seg, 0.5).map(|v| v - dv) {
                            let fit = v * executed.as_secs_f64();
                            // only when it points where the end-minus-start says (a limb fit that slid gives a line that does not)
                            if fit.len() > 0.0 && (fit.x * d.x + fit.y * d.y) / (fit.len() * d.len()) > 0.8 { self.fit_motion[axis] = Some(fit); }
                        }
                    }
                }
                if axis == 0 {
                    if let Some(clear) = self.plan_clear(end) {
                        self.clear_planned = clear;
                        return self.begin_kind(now, 1, 1.0, clear, (end, t_end), false, true);
                    }
                    let planned = self.move_time;
                    return self.begin(now, 1, 1.0, planned, (end, t_end), false);
                }
                match Calibration::from_motion_axes(self.fit_motion[0].or(self.motion[0]).unwrap(), self.fit_motion[1].or(self.motion[1]).unwrap(), [self.executed[0].as_secs_f64(), self.executed[1].as_secs_f64()], self.speed) {
                    Some(c) => {
                        // RA and Dec are perpendicular on the sky, so on the picture too (a mirror or a rotation does not change that):
                        // axes far from 90 degrees mean the tracker followed something else while the mount moved (a partial edge, the
                        // terminator, a cloud edge), and every later pulse would go the wrong way
                        let dot = c.primary_dir.x * c.secondary_dir.x + c.primary_dir.y * c.secondary_dir.y;
                        let apart = dot.clamp(-1.0, 1.0).acos().to_degrees();
                        if (90.0 - apart).abs() > 25.0 || c.rate.iter().any(|r| !(r.is_finite() && *r > 0.0)) {
                            self.abort_with(now, format!("the two axes came out {apart:.0} degrees apart and they should be near 90: the tracker did not follow one feature while the mount moved. Calibrate on a sharp feature (a crater or the whole disc), not on a partial edge."))
                        } else {
                            self.result = Some(c);
                            self.start_return(now)
                        }
                    }
                    None => self.abort_with(now, "axis directions are parallel; calibration unusable".into()),
                }
            }
        }
    }
}

impl Default for Calibrator {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skyctl_core::sim::{axis_dirs, PX_PER_SIDEREAL, TRACKING_DRIFT};

    /// Fake world: the true image position integrates drift + commanded guide motion in 100 ms steps;
    /// measurements add seeing jitter (deterministic pseudo-random, uniform within +-`jitter` px).
    struct World { primary_gain: f64, t0: Instant, now: Instant, pos: Vec2, cmd: GuideCommand, cmd_age: f64, drift: Vec2, jitter: f64, rng: u64, axes: Option<(Vec2, Vec2)>, wander: Option<(Vec2, f64, f64)>, pulse_limit: Option<f64>, pps: f64, dec_fault: Option<(f64, f64)>, sec_run: f64, sec_nom: f64, tail: Option<(f64, f64)>, tail_vel: Vec2, tail_left: f64, backlash: f64, backlash_axis: Option<usize>, dir_last: [f64; 2], slack: [f64; 2], edge: Option<(Vec2, f64)> }
    impl World {
        fn new(drift: Vec2, jitter: f64) -> World {
            let t = Instant::now();
            World { primary_gain: 1.0, t0: t, now: t, pos: Vec2::new(640.0, 480.0), cmd: GuideCommand::STOP, cmd_age: 0.0, drift, jitter, rng: 0x2545F4914F6CDD1D, axes: None, wander: None, pulse_limit: None, pps: PX_PER_SIDEREAL, dec_fault: None, sec_run: 0.0, sec_nom: 0.0, tail: None, tail_vel: Vec2::default(), tail_left: 0.0, backlash: 0.0, backlash_axis: None, dir_last: [0.0; 2], slack: [0.0; 2], edge: None }
        }
        /// A mount with backlash: the first `backlash` px of a move that reverses the last direction of an axis are lost (the first move is not).
        fn through_backlash(&mut self, i: usize, v: f64) -> f64 {
            if self.backlash <= 0.0 || v == 0.0 || self.backlash_axis.is_some_and(|a| a != i) { return v; }
            let s = v.signum();
            if self.dir_last[i] != 0.0 && s != self.dir_last[i] { self.slack[i] = self.backlash; }
            self.dir_last[i] = s;
            let mv = v.abs() * self.pps * 0.1;
            let eaten = self.slack[i].min(mv);
            self.slack[i] -= eaten;
            v * (mv - eaten) / mv
        }
        fn unit(&mut self) -> f64 {
            self.rng ^= self.rng << 13; self.rng ^= self.rng >> 7; self.rng ^= self.rng << 17;
            (self.rng >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
        }
        fn noise(&mut self) -> f64 { self.unit() * self.jitter }
        /// Sends a command to the mount: it restarts the mount's own 3 s timer.
        fn issue(&mut self, c: GuideCommand) { self.cmd = c; self.cmd_age = 0.0; self.pulse_limit = None; }
        /// As `issue`, for a pulse of known length (a mount that takes it in the command ends it by itself).
        fn issue_for(&mut self, c: GuideCommand, len: Option<Duration>) { self.issue(c); self.pulse_limit = len.map(|d| d.as_secs_f64()); }
        fn tick(&mut self) {
            let (p, q) = self.axes.unwrap_or_else(axis_dirs);
            // like the real mount: a guide command runs for at most 3 s on its own
            self.cmd_age += 0.1;
            let over = match self.pulse_limit { Some(l) => self.cmd_age > l.min(3.0) + 0.05, None => self.cmd_age > 3.0 };
            let c = if over { GuideCommand::STOP } else { self.cmd };
            if let Some((dir, amp, period)) = self.wander {
                // a slow periodic motion of the true position (periodic error, polar misalignment): amplitude `amp` px, `period` s
                let w = std::f64::consts::TAU / period;
                self.pos = self.pos + dir * (amp * w * (w * self.elapsed()).cos() * 0.1);
            }
            let (cp, cs) = (self.through_backlash(0, c.primary), self.through_backlash(1, c.secondary));
            self.pos = self.pos + (self.drift + p * (cp * self.pps * self.primary_gain) + q * (cs * self.pps)) * 0.1;
            if self.tail_left > 0.0 { self.pos = self.pos + self.tail_vel * 0.1; self.tail_left -= 0.1; }
            // a mount whose declination pulse motion keeps arriving after the pulse: `fraction` of it again, spread over the next `secs`
            if let Some((fraction, secs)) = self.tail {
                if c.secondary != 0.0 { self.sec_run += 0.1; self.sec_nom += c.secondary * self.pps * 0.1; }
                else if self.sec_run > 0.0 {
                    self.tail_vel = q * (self.sec_nom * fraction / secs);
                    self.tail_left = secs;
                    self.sec_run = 0.0;
                    self.sec_nom = 0.0;
                }
            }
            // the 2026-12-15 AM3: a declination pulse longer than `limit` seconds moves the image `factor` times too far, the wrong way round
            if let Some((limit, factor)) = self.dec_fault {
                if c.secondary != 0.0 {
                    self.sec_run += 0.1;
                    self.sec_nom += c.secondary * self.pps * 0.1;
                } else if self.sec_run > 0.0 {
                    if self.sec_run > limit { self.pos = self.pos + q * (self.sec_nom * -(factor + 1.0)); }
                    self.sec_run = 0.0;
                    self.sec_nom = 0.0;
                }
            }
            self.now += Duration::from_millis(100);
        }
        /// What the tracker would report: the true position plus seeing jitter.
        fn measured(&mut self) -> Vec2 {
            let (nx, ny) = (self.noise(), self.noise());
            let along = match self.edge { Some((dir, amp)) => dir * (self.unit() * amp), None => Vec2::default() };
            self.pos + Vec2::new(nx, ny) + along
        }
        fn elapsed(&self) -> f64 { self.now.duration_since(self.t0).as_secs_f64() }
    }

    // ---- alt-az (ADR 0037's rule does not apply: no pier side; the azimuth axis' response goes with cos(altitude)) -----------------------

    /// A calibration made on an alt-az mount with the azimuth axis answering at `alt_then` degrees of altitude.
    fn altaz_calibration(alt_then: f64) -> Calibration {
        let mut w = World::new(Vec2::default(), 0.0);
        w.primary_gain = alt_then.to_radians().cos();
        let mut cal = calibrate(&mut w);
        cal.altaz = Some(AltAzCal { altitude_deg: Some(alt_then) });
        cal
    }

    /// The pulses as long as the calibrated rate asks for (the caps would hide what the rate is used for), no rate learned from the answers.
    fn uncapped(gain: f64) -> GuideParams {
        let long = Duration::from_secs(3);
        GuideParams { gain, adaptive_rate: false, self_boost: false, max_pulse: long, pulse_cap: long, pulse_cap_far: long, speed: 0.5, fast_speed: 0.8, ..GuideParams::default() }
    }

    /// The error left 300 s after a 30 px push along azimuth, at altitude `alt_now`, with or without the rate scaled to that altitude.
    fn altaz_push(cal: Calibration, alt_now: f64, scaled: bool, secs: f64) -> (f64, bool) {
        let mut w = World::new(Vec2::default(), 0.0);
        w.primary_gain = alt_now.to_radians().cos();
        let params = uncapped(0.55);
        let mut g = Guider::new(w.pos - axis_dirs().0 * 30.0, cal, params);
        if scaled { g.set_primary_gain(cal.primary_gain_at(Some(alt_now))); }
        let _ = run(&mut w, &mut g, secs, 1.0);
        ((w.pos - g.target).len(), g.diverged())
    }

    #[test]
    fn an_altaz_calibration_keeps_its_altitude_and_scales_only_the_azimuth_rate() {
        let cal = altaz_calibration(30.0);
        assert!((cal.rate[0] - PX_PER_SIDEREAL * 30f64.to_radians().cos()).abs() < 0.8 && (cal.rate[1] - PX_PER_SIDEREAL).abs() < 0.8, "{:?}", cal.rate);
        let want = 70f64.to_radians().cos() / 30f64.to_radians().cos();
        assert!((cal.primary_gain_at(Some(70.0)) - want).abs() < 1e-12);
        assert_eq!(cal.primary_gain_at(Some(30.0)), 1.0);
        // nothing to scale by: no altitude now, none then, or an equatorial calibration
        assert_eq!(cal.primary_gain_at(None), 1.0);
        assert_eq!(Calibration { altaz: Some(AltAzCal { altitude_deg: None }), ..cal }.primary_gain_at(Some(70.0)), 1.0);
        let eq = Calibration { altaz: None, ..cal };
        assert_eq!(eq.primary_gain_at(Some(70.0)), 1.0);
    }

    #[test]
    fn climbing_from_30_to_70_degrees_the_scaled_guider_still_takes_out_the_error() {
        let cal = altaz_calibration(30.0);
        let ((with, diverged), (without, _)) = (altaz_push(cal, 70.0, true, 40.0), altaz_push(cal, 70.0, false, 40.0));
        assert!(!diverged && with < 3.0, "scaled: {with} px");
        assert!(without > 2.0 * with, "unscaled {without} px against {with} px: its pulses are less than half as long as needed");
    }

    #[test]
    fn coming_down_from_70_degrees_the_scaled_guider_does_not_overshoot() {
        let cal = altaz_calibration(70.0);
        for scaled in [true, false] {
            let mut w = World::new(Vec2::default(), 0.0);
            w.primary_gain = 30f64.to_radians().cos();
            let dir = axis_dirs().0;
            let mut g = Guider::new(w.pos - dir * 12.0, cal, uncapped(0.55));
            if scaled { g.set_primary_gain(cal.primary_gain_at(Some(30.0))); }
            let mut lowest = 12.0f64;
            for _ in 0..600 {
                let m = w.measured();
                if let Some(c) = g.step(w.now, m) { w.issue(c); }
                w.tick();
                let e = w.pos - g.target;
                lowest = lowest.min(e.x * dir.x + e.y * dir.y);
            }
            if scaled { assert!(lowest > -1.0, "no swing past the target: {lowest} px"); }
            else { assert!(lowest < -3.0, "the unscaled guider swings past: {lowest} px"); }
        }
    }

    /// Across the meridian the altitude axis turns round: the drift along it changes sign and every correction meets the gears' play.
    #[test]
    fn across_the_meridian_the_altitude_axis_turns_round_in_its_play_and_guiding_holds() {
        let cal = altaz_calibration(45.0);
        for play in [10.0, 30.0] {
            let q = axis_dirs().1;
            let mut w = World::new(q * 0.15, 0.8);
            w.primary_gain = 45f64.to_radians().cos();
            w.backlash = play;
            w.backlash_axis = Some(1);
            let mut g = Guider::new(w.pos, cal, GuideParams::default());
            let (_, before) = run(&mut w, &mut g, 400.0, 200.0);
            w.drift = q * -0.15;
            let (_, after) = run(&mut w, &mut g, 900.0, 300.0);
            assert!(!g.diverged(), "play {play}");
            assert!(before < 15.0 && after < 15.0, "play {play}: {before} px before the transit, {after} px well after it");
        }
    }

    #[test]
    fn an_altaz_calibrator_clears_the_altitude_axis_play_on_any_target() {
        let field = CalField { width: 1280.0, height: 960.0, radius: None, px_per_sec_1x: Some(PX_PER_SIDEREAL), edge_margin: 0.0 };
        for alt_az in [false, true] {
            let mut w = World::new(Vec2::default(), 0.0);
            let mut c = Calibrator::for_field(field);
            c.alt_az = alt_az;
            for _ in 0..3000 {
                let m = w.measured();
                match c.step(w.now, m) {
                    CalAction::Guide(g) => w.issue_for(g, c.pulse_for()),
                    CalAction::Done(_) => break,
                    CalAction::Failed(e) => panic!("{e}"),
                    CalAction::None => {}
                }
                w.tick();
            }
            assert_eq!(c.report().backlash_clear_ms > 0, alt_az, "{:?}", c.report());
        }
    }

    /// The Moon calibration that sent the guider the wrong way for a whole session: the tracker followed a partial edge, and the two
    /// axes came out 128 degrees apart. It must be refused with a message that says what to do, not stored.
    #[test]
    fn a_calibration_whose_axes_are_not_near_perpendicular_is_refused() {
        let mut w = World::new(Vec2::new(0.0, 0.0), 0.0);
        let a = 128f64.to_radians();
        w.axes = Some((Vec2::new(1.0, 0.0), Vec2::new(a.cos(), a.sin())));
        let mut c = Calibrator::new();
        for _ in 0..1000 {
            let m = w.measured();
            match c.step(w.now, m) {
                CalAction::Guide(g) => w.issue(g),
                CalAction::Done(cal) => panic!("accepted axes {cal:?}"),
                CalAction::Failed(e) => { assert!(e.contains("128 degrees apart") && e.contains("near 90"), "{e}"); return; }
                CalAction::None => {}
            }
            w.tick();
        }
        panic!("calibration never finished");
    }

    #[test]
    fn perpendicular_axes_a_little_off_are_still_accepted() {
        let mut w = World::new(Vec2::new(0.0, 0.0), 0.0);
        let a = 80f64.to_radians();
        w.axes = Some((Vec2::new(1.0, 0.0), Vec2::new(a.cos(), a.sin())));
        let cal = calibrate(&mut w);
        assert!(cal.primary_dir.x * cal.secondary_dir.x + cal.primary_dir.y * cal.secondary_dir.y < 0.25);
    }

    fn calibrate(w: &mut World) -> Calibration {
        let mut c = Calibrator::new();
        for _ in 0..1000 {
            let m = w.measured();
            match c.step(w.now, m) {
                CalAction::Guide(g) => w.issue_for(g, c.pulse_for()),
                CalAction::Done(cal) => { w.issue(GuideCommand::STOP); return cal; }
                CalAction::Failed(e) => panic!("{e}"),
                CalAction::None => {}
            }
            w.tick();
        }
        panic!("calibration never finished");
    }

    /// Runs the guider for `secs`; returns (pulses sent, worst *true* error in the last `tail` seconds).
    fn run(w: &mut World, g: &mut Guider, secs: f64, tail: f64) -> (usize, f64) {
        let (start, mut pulses, mut worst) = (w.elapsed(), 0usize, 0f64);
        while w.elapsed() - start < secs {
            let m = w.measured();
            if let Some(c) = g.step(w.now, m) {
                if c != GuideCommand::STOP { pulses += 1; }
                w.issue(c);
            }
            w.tick();
            if secs - (w.elapsed() - start) < tail {
                worst = worst.max((w.pos - g.target).len());
            }
        }
        (pulses, worst)
    }

    #[test]
    fn calibration_discovers_axis_directions_and_speed() {
        let mut w = World::new(TRACKING_DRIFT, 0.0);
        let cal = calibrate(&mut w);
        let (p, q) = axis_dirs();
        assert!((cal.primary_dir.x - p.x).abs() < 0.1 && (cal.primary_dir.y - p.y).abs() < 0.1, "{:?}", cal.primary_dir);
        assert!((cal.secondary_dir.x - q.x).abs() < 0.1 && (cal.secondary_dir.y - q.y).abs() < 0.1, "{:?}", cal.secondary_dir);
        for r in cal.rate {
            assert!((r - PX_PER_SIDEREAL).abs() < 1.5, "measured {r} px/s at 1x sidereal, expected {PX_PER_SIDEREAL}");
        }
    }

    #[test]
    fn a_guider_whose_corrections_make_it_worse_says_so_and_a_healthy_one_does_not() {
        // healthy: no flag over several minutes of drift under seeing
        let mut w = World::new(TRACKING_DRIFT, 3.5);
        let cal = calibrate(&mut w);
        let mut g = Guider::new(w.pos, cal, GuideParams::default());
        run(&mut w, &mut g, 300.0, 0.0);
        assert!(!g.diverged(), "a healthy guider was flagged");
        // the mount now moves the opposite way to what the calibration says (a flip that was not recalibrated)
        let (p, q) = axis_dirs();
        w.axes = Some((p * -1.0, q * -1.0));
        w.pos = w.pos + Vec2::new(30.0, 25.0);
        let mut found = false;
        let start = w.elapsed();
        while w.elapsed() - start < 400.0 && !found {
            let m = w.measured();
            if let Some(c) = g.step(w.now, m) { w.issue(c); }
            w.tick();
            found = g.diverged();
        }
        assert!(found, "reversed axes were not noticed");
    }

    /// Issue #304: lane recordings judge once per burst. A mount that moves the wrong way (a calibration of the other side of the pier) is stopped
    /// within `TREND_WINDOW` plus one judgement of the first wrong correction, well before the Sun leaves the frame, and a healthy guider is not.
    #[test]
    fn a_wrong_orientation_is_stopped_early_in_burst_guiding_and_a_healthy_burst_guider_is_not() {
        fn run_bursts(w: &mut World, g: &mut Guider, secs: f64, stop_on_diverged: bool) -> Option<(f64, f64)> {
            let start = w.elapsed();
            let mut i = 0u32;
            while w.elapsed() - start < secs {
                let phase = i % 250; // a burst of 1 s every 25 s
                if phase < 10 {
                    let m = w.measured();
                    if let Some(c) = g.step(w.now, m) { w.issue(c); }
                } else {
                    if phase == 10 { if let Some(c) = g.judge_now(w.now) { w.issue(c); } }
                    if let Some(c) = g.tick(w.now) { w.issue(c); }
                }
                w.tick();
                i += 1;
                if stop_on_diverged && g.diverged() { return Some((w.elapsed() - start, (w.pos - g.target).len())); }
            }
            None
        }
        let mut w = World::new(TRACKING_DRIFT, 3.5);
        let cal = calibrate(&mut w);
        let mut g = Guider::new(w.pos, cal, GuideParams::default().legacy());
        g.set_sparse(true);
        g.set_drift(Some(TRACKING_DRIFT));
        assert!(run_bursts(&mut w, &mut g, 900.0, true).is_none(), "a healthy burst guider was flagged");
        // the flip turned the picture over and the old calibration was restored: both directions are reversed, 74 px off to begin with
        let (p, q) = axis_dirs();
        w.axes = Some((p * -1.0, q * -1.0));
        w.drift = Vec2::default();
        g.set_drift(None);
        w.pos = g.target + Vec2::new(52.0, 52.0);
        let (secs, err) = run_bursts(&mut w, &mut g, 600.0, true).expect("a wrong orientation was not noticed");
        assert!(secs <= 120.0, "stopped after {secs:.0} s");
        assert!(err < 150.0, "the Sun was {err:.0} px away when it stopped");
    }

    /// A planet that wanders (periodic error, seeing) while guided with the planet tuning is not flagged by the trend rule.
    #[test]
    fn a_wandering_planet_does_not_trip_the_trend_rule() {
        let mut w = World::new(Vec2::default(), 1.7);
        w.wander = Some((Vec2::new(0.8, 0.6), 12.0, 240.0));
        let cal = calibrate(&mut w);
        let mut g = Guider::new(w.pos, cal, GuideParams::default().planet());
        g.set_sparse(true);
        for i in 0..18000u32 {
            let phase = i % 250;
            if phase < 10 { let m = w.measured(); if let Some(c) = g.step(w.now, m) { w.issue(c); } }
            else { if phase == 10 { if let Some(c) = g.judge_now(w.now) { w.issue(c); } } if let Some(c) = g.tick(w.now) { w.issue(c); } }
            w.tick();
            assert!(!g.diverged(), "flagged at {:.0} s", w.elapsed());
        }
    }

    #[test]
    fn seeing_jitter_alone_causes_no_pulses() {
        // no mount drift at all, +-3.5 px of seeing: a guider that chases the seeing would pulse constantly
        let mut w = World::new(Vec2::default(), 3.5);
        let cal = calibrate(&mut w);
        let mut g = Guider::new(w.pos, cal, GuideParams::default());
        let (pulses, worst) = run(&mut w, &mut g, 180.0, 180.0);
        assert_eq!(pulses, 0, "chased the seeing");
        assert!(worst < 2.0, "true position moved by {worst}");
    }

    #[test]
    fn corrects_realistic_mount_drift_with_few_gentle_pulses() {
        // ~8 px/min of drift (a typical residual after polar alignment) under +-3.5 px of seeing
        let mut w = World::new(Vec2::new(0.12, -0.08), 3.5);
        let cal = calibrate(&mut w);
        let mut g = Guider::new(w.pos, cal, GuideParams::default().legacy());
        run(&mut w, &mut g, 60.0, 0.0); // settle in
        let (pulses, worst) = run(&mut w, &mut g, 300.0, 300.0);
        // uncorrected, ~0.14 px/s would move the image ~42 px in 300 s
        assert!(worst < 8.0, "drift not held: worst true error {worst:.1} px");
        assert!(pulses <= 40, "too busy for this drift: {pulses} pulses in 300 s");
        assert!(pulses >= 4, "not correcting at all ({pulses})");
    }

    /// Bursts of 5 s every 40 s (the first starts at 3 s); returns (time in the cycle, capturing, seconds until the next burst).
    fn burst_phase(t: f64) -> (bool, f64) {
        let c = (t - 3.0).rem_euclid(40.0);
        if t < 3.0 { (false, 3.0 - t) } else if c < 5.0 { (true, 0.0) } else { (false, 40.0 - c) }
    }

    /// Runs `secs` with bursts; `pause`: hold while a burst is captured, and cut a correction to the gap. Returns the seconds at which
    /// each pulse (not each stop) was started, and the worst true error over the last `tail` seconds.
    fn run_bursts(w: &mut World, g: &mut Guider, secs: f64, pause: bool, tail: f64) -> (Vec<(f64, bool)>, f64) {
        let (start, mut pulses, mut worst) = (w.elapsed(), Vec::new(), 0f64);
        while w.elapsed() - start < secs {
            let (capturing, to_next) = burst_phase(w.elapsed());
            if pause { g.set_hold(capturing, if capturing { None } else { Some(Duration::from_secs_f64((to_next - 0.5).max(0.0))) }); }
            let m = w.measured();
            if let Some(c) = g.step(w.now, m) {
                if c != GuideCommand::STOP { pulses.push((w.elapsed(), capturing)); }
                w.issue(c);
            }
            w.tick();
            if secs - (w.elapsed() - start) < tail { worst = worst.max((w.pos - g.target).len()); }
        }
        (pulses, worst)
    }

    #[test]
    fn with_pausing_on_no_pulse_starts_while_a_burst_is_captured_and_the_drift_is_still_held() {
        let mut w = World::new(Vec2::new(0.12, -0.08), 3.5);
        let cal = calibrate(&mut w);
        let mut g = Guider::new(w.pos, cal, GuideParams::default());
        let (pulses, worst) = run_bursts(&mut w, &mut g, 600.0, true, 300.0);
        assert!(pulses.len() >= 4, "not correcting at all ({})", pulses.len());
        assert!(pulses.iter().all(|(_, capturing)| !capturing), "a pulse started during a burst: {pulses:?}");
        // every pulse (and its continuation) ends before the next burst starts: nothing moves the mount while frames are recorded
        for (t, _) in &pulses {
            let (_, to_next) = burst_phase(*t);
            assert!(to_next > 0.5, "a pulse at {t:.1} s starts {to_next:.1} s before a burst");
        }
        assert!(worst < 9.0, "drift not held with pausing: worst true error {worst:.1} px");
    }

    #[test]
    fn with_pausing_off_pulses_start_in_bursts_as_before() {
        let mut w = World::new(Vec2::new(0.12, -0.08), 3.5);
        let cal = calibrate(&mut w);
        let mut g = Guider::new(w.pos, cal, GuideParams::default());
        let (pulses, _) = run_bursts(&mut w, &mut g, 600.0, false, 0.0);
        assert!(pulses.iter().any(|(_, capturing)| *capturing), "without pausing some pulses fall in bursts: {pulses:?}");
    }

    #[test]
    fn a_held_guider_sends_one_correction_sized_for_the_error_when_released() {
        let mut w = World::new(Vec2::new(0.0, 0.0), 0.5);
        let cal = calibrate(&mut w);
        let mut g = Guider::new(w.pos, cal, GuideParams::default().legacy());
        g.set_hold(true, None);
        w.pos = w.pos + Vec2::new(12.0, 0.0); // pushed off by 12 px while held
        let mut sent = 0;
        for _ in 0..400 {
            let m = w.measured();
            if g.step(w.now, m).is_some() { sent += 1; }
            w.tick();
        }
        assert_eq!(sent, 0, "a pulse was sent while held");
        let held_err = g.filtered_error().expect("still judged while held").len();
        assert!((held_err - 12.0).abs() < 1.5, "the held error is kept current: {held_err}");
        g.set_hold(false, None);
        let mut starts = Vec::new();
        for _ in 0..200 {
            let m = w.measured();
            if let Some(c) = g.step(w.now, m) { if c != GuideCommand::STOP { starts.push(c); } w.issue(c); }
            w.tick();
        }
        // the stale 40 s of held time is not replayed: a correction for the error now is one pulse per axis, then a small follow-up at most
        assert!(!starts.is_empty() && starts.len() <= 4, "a correction sized for the error now, not a replay: {starts:?}");
        assert!((w.pos - g.target).len() < 12.0 * 0.5, "the correction was sized for the whole error: {}", (w.pos - g.target).len());
    }

    #[test]
    fn holds_even_a_harsh_drift_under_seeing() {
        // 28 px/min: far worse than a real mount; the guider must still hold it, just with more pulses
        let mut w = World::new(TRACKING_DRIFT, 3.5);
        let cal = calibrate(&mut w);
        let mut g = Guider::new(w.pos, cal, GuideParams::default().legacy());
        run(&mut w, &mut g, 60.0, 0.0);
        let (_, worst) = run(&mut w, &mut g, 180.0, 180.0);
        assert!(worst < 9.0, "harsh drift not held: worst true error {worst:.1} px");
    }

    /// The owner's flip of 2026-12-13: a drift of about 1 px/s along declination (a polar alignment error) was more than one pulse of at most
    /// 1.5 s at 0.2 times sidereal can undo between two judgements, so the error grew until the guider gave up. The guider now raises the speed
    /// of an axis whose pulses are cut short by `max_pulse` twice in a row, and holds the Sun.
    fn dec_drift_world(drift_px_s: f64) -> World {
        let (_, q) = axis_dirs();
        World::new(q * drift_px_s, 1.0)
    }

    /// The world with the drift AND its calibration: the mount is calibrated while the sky does not drift (a calibration made through a 1 px/s
    /// drift does not come back and is refused, CAL_MAX_RESIDUAL_FRACTION), then the drift starts.
    fn dec_drift_world_calibrated(drift_px_s: f64) -> (World, Calibration) {
        let mut w = dec_drift_world(0.0);
        let cal = calibrate(&mut w);
        let (_, q) = axis_dirs();
        w.drift = q * drift_px_s;
        (w, cal)
    }

    /// As the engine runs it: the drift model learns the mount's drift from where the Sun is seen and what the pulses did, and feeds it forward.
    /// Returns the worst true error after the first 90 s and whether the guider gave up.
    fn steady_drift_run(w: &mut World, g: &mut Guider, secs: f64) -> (f64, bool) {
        let (mut model, mut worst, mut diverged) = (DriftModel::default(), 0f64, false);
        let start = w.elapsed();
        while w.elapsed() - start < secs {
            let m = w.measured();
            if let Some(c) = g.step(w.now, m) { w.issue(c); }
            model.observe(w.now, m, g.applied());
            g.set_drift(model.drift());
            w.tick();
            diverged |= g.diverged();
            if w.elapsed() - start > 90.0 { worst = worst.max((w.pos - g.target).len()); }
        }
        (worst, diverged)
    }

    #[test]
    fn a_steady_declination_drift_that_one_pulse_cannot_undo_is_held_by_raising_the_speed() {
        let (mut w, cal) = dec_drift_world_calibrated(1.0);
        // the same mount, the same drift, with and without the guider's own speed raise
        let (mut w0, cal0) = dec_drift_world_calibrated(1.0);
        let mut g0 = Guider::new(w0.pos, cal0, GuideParams { self_boost: false, ..GuideParams::default().legacy() });
        let (plain_worst, _) = steady_drift_run(&mut w0, &mut g0, 600.0);
        let mut g = Guider::new(w.pos, cal, GuideParams::default().legacy());
        let (worst, diverged) = steady_drift_run(&mut w, &mut g, 600.0);
        let boosts = g.take_boosts();
        assert!(!diverged, "the guider gave up on a steady drift (boosts {boosts:?})");
        assert!(worst < 4.0 * GuideParams::default().legacy().deadband_px && worst < 0.7 * plain_worst, "worst true error {worst:.1} px after the first 90 s against {plain_worst:.1} px without the raise (boosts {boosts:?})");
        assert!(boosts.iter().any(|b| b.axis == 2 && b.to_speed > b.from_speed), "the declination speed was never raised: {boosts:?}");
        assert!(boosts.iter().all(|b| b.axis == 2), "the right ascension speed was raised too: {boosts:?}");
        assert!(boosts.iter().all(|b| b.to_speed <= GuideParams::default().legacy().fast_speed + 1e-9), "{boosts:?}");
    }

    #[test]
    fn a_raised_speed_falls_back_when_the_drift_stops() {
        let (mut w, cal) = dec_drift_world_calibrated(1.0);
        let mut g = Guider::new(w.pos, cal, GuideParams::default().legacy());
        run(&mut w, &mut g, 300.0, 0.0);
        assert!(g.axis_speed(1) > GuideParams::default().legacy().speed + 1e-9, "no raise to fall back from");
        g.take_boosts();
        w.drift = Vec2::default();
        run(&mut w, &mut g, 400.0, 0.0);
        assert!((g.axis_speed(1) - GuideParams::default().legacy().speed).abs() < 1e-9, "still at {}", g.axis_speed(1));
        let back = g.take_boosts();
        assert!(!back.is_empty() && back.iter().all(|b| b.to_speed < b.from_speed), "{back:?}");
    }

    /// A calibration that under-estimates the declination rate (the world moves 1.8 times what it says) saturates the pulses too, but each
    /// correction overshoots and the error flips side: that is not a drift, and a faster pulse would overshoot more.
    #[test]
    fn a_calibration_that_under_estimates_the_rate_does_not_raise_the_speed() {
        let mut w = World::new(Vec2::default(), 1.0);
        let cal = calibrate(&mut w);
        let (p, q) = axis_dirs();
        w.axes = Some((p, q * 1.8));
        // an offset just above what one longest pulse is meant to remove (gain x offset = rate x speed x max_pulse): the pulse is capped, and
        // being 1.8 times stronger than the calibration says it overshoots, so the error flips side
        let e = 1.15 * (cal.rate[1] * 0.2 * 1.5) / 0.7;
        w.pos = w.pos + q * e;
        let mut g = Guider::new(w.pos - q * e, cal, GuideParams::default().legacy());
        let mut model = DriftModel::default();
        let start = w.elapsed();
        let mut worst_late = 0f64;
        while w.elapsed() - start < 600.0 {
            let m = w.measured();
            if let Some(c) = g.step(w.now, m) { w.issue(c); }
            model.observe(w.now, m, g.applied());
            g.set_drift(model.drift());
            w.tick();
            if w.elapsed() - start > 200.0 { worst_late = worst_late.max((w.pos - g.target).len()); }
        }
        assert!(g.take_boosts().is_empty(), "the speed was raised for a calibration that only under-estimates the rate");
        assert!(!g.diverged(), "the guider gave up");
        assert!(worst_late < 3.0 * GuideParams::default().legacy().deadband_px, "did not converge: {worst_late:.1} px late in the run");
    }

    /// A boost must not hide a calibration with the wrong sign: with pulses that were cut short and an axis that moves the other way, the
    /// divergence rule still stops guiding as quickly as without a boost.
    #[test]
    fn a_boost_does_not_delay_the_stop_on_a_reversed_axis() {
        fn judgements_until_diverged(boost_allowed: bool) -> usize {
            let (mut w, cal) = dec_drift_world_calibrated(1.0);
            let mut params = GuideParams::default();
            if !boost_allowed { params.fast_speed = params.speed; }
            let mut g = Guider::new(w.pos, cal, params);
            let (p, q) = axis_dirs();
            w.axes = Some((p, q * -1.0)); // declination reversed, as after a flip without a recalibration
            let (mut sent, start) = (0usize, w.elapsed());
            while w.elapsed() - start < 600.0 && !g.diverged() {
                let m = w.measured();
                if let Some(c) = g.step(w.now, m) { if c != GuideCommand::STOP { sent += 1; } w.issue(c); }
                w.tick();
            }
            assert!(g.diverged(), "a reversed declination axis was not noticed (boost {boost_allowed})");
            sent
        }
        let with = judgements_until_diverged(true);
        let without = judgements_until_diverged(false);
        assert!(with <= without + 1, "with the boost it took {with} corrections to stop, without {without}");
    }

    #[test]
    fn large_offsets_are_pulled_back_reasonably_fast() {
        let mut w = World::new(TRACKING_DRIFT, 1.0);
        let cal = calibrate(&mut w);
        let target = w.pos;
        w.pos = w.pos + Vec2::new(40.0, -45.0); // e.g. after a manual slew
        let mut g = Guider::new(target, cal, GuideParams::default().legacy());
        let (_, worst) = run(&mut w, &mut g, 120.0, 20.0);
        assert!(worst < 10.0, "still {worst:.1} px off after 100 s");
    }

    #[test]
    fn dead_reckoning_keeps_the_framing_while_the_sun_is_hidden() {
        let mut w = World::new(TRACKING_DRIFT, 2.0);
        let cal = calibrate(&mut w);
        let target = w.pos;
        let mut g = Guider::new(target, cal, GuideParams::default().legacy());
        let mut dm = DriftModel::default();
        // five minutes of good guiding teaches the drift
        let start = w.elapsed();
        while w.elapsed() - start < 300.0 {
            let m = w.measured();
            dm.observe(w.now, m, g.applied());
            if let Some(c) = g.step(w.now, m) { w.issue(c); }
            w.tick();
        }
        let d = dm.drift().expect("drift learned");
        assert!((d - TRACKING_DRIFT).len() < 0.15, "learned {d:?} but the mount drifts {TRACKING_DRIFT:?}");
        // then four minutes in which nothing is measured: with and without dead reckoning
        let (mut with, mut without) = (World::new(TRACKING_DRIFT, 2.0), World::new(TRACKING_DRIFT, 2.0));
        let _ = (&mut with, &mut without);
        let dr = DeadReckoning::new(w.now, w.pos, g.applied(), d);
        let start = w.elapsed();
        let mut worst = 0f64;
        while w.elapsed() - start < 240.0 {
            let virt = dr.position(w.now, g.applied());
            if let Some(c) = g.step(w.now, virt) { w.issue(c); }
            w.tick();
            worst = worst.max((w.pos - target).len());
        }
        assert!(worst < 12.0, "the framing moved {worst:.1} px in four minutes of dead reckoning");
        // for comparison, doing nothing for the same time moves it by drift x time
        assert!(TRACKING_DRIFT.len() * 240.0 > 100.0);
    }

    /// Lane recordings: a one-second burst of measurements every 12 s, judged when the burst ends. Feed-forward from the
    /// learned drift removes the offset a purely proportional correction leaves behind against a steady drift.
    #[test]
    fn sparse_guiding_with_feed_forward_holds_the_framing() {
        fn run_bursts(ff: bool) -> f64 {
            let mut w = World::new(TRACKING_DRIFT, 1.0);
            let cal = calibrate(&mut w);
            let target = w.pos;
            let mut g = Guider::new(target, cal, GuideParams::default().legacy());
            g.set_sparse(true);
            if ff { g.set_drift(Some(TRACKING_DRIFT)); }
            let mut worst = 0f64;
            for i in 0..6000u32 {
                // 0.1 s per tick: a burst of 1 s of measurements every 12 s, judged on the tick after it
                let phase = i % 120;
                if phase < 10 {
                    let m = w.measured();
                    if let Some(c) = g.step(w.now, m) { w.issue(c); }
                } else {
                    if phase == 10 {
                        let r = g.judge_now(w.now);
                        if let Some(c) = r { w.issue(c); }
                    }
                    if let Some(c) = g.tick(w.now) { w.issue(c); }
                }
                w.tick();
                if i > 3000 { worst = worst.max((w.pos - target).len()); }
            }
            worst
        }
        let (plain, ff) = (run_bursts(false), run_bursts(true));
        assert!(ff < 6.0, "with feed-forward the framing still moved {ff:.1} px");
        assert!(ff < plain, "feed-forward ({ff:.1} px) should beat the plain proportional correction ({plain:.1} px)");
    }

    /// Lane recordings: the scope slides 400 px away and comes back by itself within a minute (seen on the real mount). The
    /// guider must not chase it, but must still correct a real, lasting offset.
    #[test]
    fn sparse_guiding_ignores_a_passing_excursion_but_corrects_a_lasting_offset() {
        let mut w = World::new(Vec2::new(0.0, 0.0), 1.0);
        let cal = calibrate(&mut w);
        let target = w.pos;
        let mut g = Guider::new(target, cal, GuideParams::default().legacy());
        g.set_sparse(true);
        let (mut pulses_during_excursion, mut moved_back) = (0, false);
        for i in 0..9000u32 {
            let t = i as f64 * 0.1;
            // excursion between 120 s and 160 s: +400 px along the image x axis and back, smoothly
            if (120.0..160.0).contains(&t) { let k = ((t - 120.0) / 40.0 * std::f64::consts::PI).sin(); w.pos = Vec2::new(target.x + 400.0 * k, target.y); }
            let phase = i % 300; // a burst of 1 s every 30 s
            if phase < 10 {
                let m = w.measured();
                if let Some(c) = g.step(w.now, m) { w.issue(c); }
            } else {
                if phase == 10 {
                    if let Some(c) = g.judge_now(w.now) { if (145.0..175.0).contains(&t) { pulses_during_excursion += 1; } w.issue(c); }
                }
                if let Some(c) = g.tick(w.now) { w.issue(c); }
            }
            w.tick();
            // a lasting offset from 400 s on (e.g. the user re-aimed): 150 px
            if i == 4000 { w.pos = w.pos + Vec2::new(150.0, 0.0); }
            if i > 8500 && (w.pos - target).len() < 15.0 { moved_back = true; }
        }
        assert_eq!(pulses_during_excursion, 0, "the guider chased a passing excursion");
        assert!(moved_back, "a lasting 150 px offset was never corrected");
    }

    /// The planet scenario of the Saturn session (issue #240): a steady drift of about 1 px/s on the declination axis, seeing of about
    /// 1 px, and a slow 100 s wander of 15 px on the right-ascension axis. Returns (steady error along the declination axis, RMS error
    /// along right ascension, worst total error, pulses, diverged), measured over the last 400 s of 900.
    fn planet_run(params: GuideParams, learned_drift: bool, wander_amp: f64) -> (f64, f64, f64, usize, bool) {
        let mut w = World::new(Vec2::default(), 0.0);
        let cal = calibrate(&mut w);
        let (p, q) = axis_dirs();
        w.jitter = 1.7; // uniform +-1.7 px: a standard deviation of 1 px
        w.drift = q * 1.0;
        w.wander = Some((p, wander_amp, 100.0));
        let target = w.pos;
        let mut g = Guider::new(target, cal, params);
        if learned_drift { g.set_drift(Some(q * 1.0)); }
        let (mut dec_sum, mut ra_sq, mut n, mut worst, mut pulses, mut diverged) = (0.0, 0.0, 0usize, 0f64, 0usize, false);
        let start = w.elapsed();
        while w.elapsed() - start < 900.0 {
            let m = w.measured();
            if let Some(c) = g.step(w.now, m) {
                if c != GuideCommand::STOP { pulses += 1; }
                w.issue(c);
            }
            w.tick();
            diverged |= g.diverged();
            if w.elapsed() - start > 500.0 {
                let e = w.pos - target;
                dec_sum += e.x * q.x + e.y * q.y;
                ra_sq += (e.x * p.x + e.y * p.y).powi(2);
                n += 1;
                worst = worst.max(e.len());
            }
        }
        (dec_sum / n as f64, (ra_sq / n as f64).sqrt(), worst, pulses, diverged)
    }

    /// The planet profile against the Sun's tuning on the scenario of the Saturn session. With the drift known (the guider learns it after a
    /// minute) the Sun's loop leaves the 10 to 12 px offset the session had; the integral term brings it to a few px, the 6 px
    /// right-ascension dead band sends fewer pulses, and nothing oscillates or diverges. Run with `--nocapture` for the numbers.
    #[test]
    fn planet_tuning_removes_the_steady_offset_without_oscillating() {
        // the Sun's tuning as the session had it: without the guider's own speed raise (added later), which this scenario would partly cure
        let sun = GuideParams { self_boost: false, ..GuideParams::default().legacy() };
        let planet = GuideParams { self_boost: false, ..GuideParams::default().legacy().planet() };
        for amp in [0.0, 10.0, 15.0] {
            let r = |p: GuideParams, known: bool| planet_run(p, known, amp);
            let (s_k, s_u, p_k, p_u) = (r(sun, true), r(sun, false), r(planet, true), r(planet, false));
            for (name, v) in [("sun tuning, drift known", s_k), ("sun tuning, drift unknown", s_u), ("planet tuning, drift known", p_k), ("planet tuning, drift unknown", p_u)] {
                eprintln!("wander {amp:4} px  {name:28} dec offset {:6.2} px  ra rms {:5.2} px  worst {:5.1} px  {:3} pulses  diverged {}", v.0, v.1, v.2, v.3, v.4);
            }
            assert!(s_k.0 > 8.0, "the scenario no longer shows the steady offset ({:.1} px)", s_k.0);
            assert!(p_k.0.abs() < 3.5 && p_u.0.abs() < 3.5, "steady declination offset with the planet tuning: {:.1} / {:.1} px", p_k.0, p_u.0);
            assert!(p_k.2 < 0.8 * s_k.2.max(15.0) + 5.0 && p_k.2 < 25.0, "worst error {:.1} px", p_k.2);
            // the wander itself (rms amp/1.41) is reduced, not amplified
            assert!(p_k.1 <= 0.85 * (amp / 1.414) + 0.5, "ra rms {:.1} px for a wander of {amp} px", p_k.1);
            assert!(p_k.3 <= s_k.3, "the planet tuning sent more pulses ({} against {})", p_k.3, s_k.3);
            if amp <= 10.0 { assert!(!p_k.4 && !p_u.4, "the planet tuning tripped the divergence rule on a healthy guider"); }
        }
    }

    /// Issue #773: Saturn on the Moon's saved numbers (25 s window, 25 px dead band, gain 0.3, fast above 80 px, the 0.4 s cap) with a drift of 1 px/s
    /// let the error grow to 55 to 80 px. The planet profile brings what was saved for the Moon back to its own range, and that holds the drift.
    #[test]
    fn a_planet_on_the_moons_saved_numbers_is_held_by_the_planet_range() {
        let moon_saved = GuideParams { window: MOON_WINDOW, deadband_px: MOON_DEADBAND_PX, gain: MOON_GAIN, fast_above_px: MOON_FAST_ABOVE_PX, ..GuideParams::default() };
        // what the engine used before: the integral term and the RA dead band of the planet profile on the Moon's numbers
        let unclamped = GuideParams { ki: PLANET_KI, integral_limit_px: PLANET_INTEGRAL_LIMIT_PX, axis_deadband_px: [PLANET_RA_DEADBAND_PX, 0.0], ..moon_saved };
        let clamped = moon_saved.planet();
        assert_eq!((clamped.window, clamped.deadband_px, clamped.gain, clamped.fast_above_px), (PLANET_WINDOW_MAX, PLANET_DEADBAND_MAX_PX, PLANET_GAIN_MIN, PLANET_FAST_ABOVE_MAX_PX));
        // a planet's own numbers inside the range are left as they are
        let own = GuideParams { window: Duration::from_secs(8), deadband_px: 2.0, gain: 0.8, fast_above_px: 15.0, ..GuideParams::default() }.planet();
        assert_eq!((own.window, own.deadband_px, own.gain, own.fast_above_px), (Duration::from_secs(8), 2.0, 0.8, 15.0));
        let saturn = |params: GuideParams| -> (f64, f64, bool) {
            // the Moon night's scale: 90 px/s at 1x sidereal, a steady drift of 1 px/s along Dec, seeing of 1 px, the drift model feeding the guider
            let mut w = World::new(Vec2::default(), 1.7);
            w.pps = 90.0;
            let cal = calibrate(&mut w);
            let (_, q) = axis_dirs();
            w.drift = q * 1.0;
            let mut g = Guider::new(w.pos, cal, params);
            let (mut model, start, mut worst, mut tail, mut n, mut diverged) = (DriftModel::default(), w.elapsed(), 0f64, 0f64, 0usize, false);
            while w.elapsed() - start < 900.0 {
                let m = w.measured();
                if let Some(c) = g.step(w.now, m) { w.issue_for(c, g.pulse_remaining(w.now)); }
                model.observe(w.now, m, g.applied());
                g.set_drift(model.drift());
                w.tick();
                diverged |= g.diverged();
                if w.elapsed() - start > 300.0 { let e = (w.pos - g.target).len(); worst = worst.max(e); tail += e; n += 1; }
            }
            (tail / n as f64, worst, diverged)
        };
        let (before, after) = (saturn(unclamped), saturn(clamped));
        eprintln!("moon numbers (mean, worst, diverged): {before:?}\nplanet range: {after:?}");
        assert!(before.0 > 15.0 || before.2, "the scenario no longer shows the error growing: {before:?}");
        assert!(after.0 < 13.0 && after.1 < 20.0 && !after.2, "planet range: mean {:.1} px, worst {:.1} px, diverged {}", after.0, after.1, after.2);
        // the capped pulse of a 1 px/s drift leaves about 10 px on a planet; real-length pulses (USB) hold it closer still
        let real = saturn(clamped.real_length());
        assert!(real.0 < after.0 && real.0 < 6.0 && !real.2, "real-length: {real:?} against {after:?}");
    }

    /// The divergence rule is the same for planets: a mount that moves the wrong way is stopped (the session stopped at 94 px, rightly).
    #[test]
    fn planet_tuning_still_stops_on_a_mount_that_moves_the_wrong_way() {
        let mut w = World::new(Vec2::default(), 1.7);
        let cal = calibrate(&mut w);
        let (p, q) = axis_dirs();
        w.drift = q * 1.0;
        let mut g = Guider::new(w.pos, cal, GuideParams::default().legacy().planet());
        g.set_drift(Some(q * 1.0));
        run(&mut w, &mut g, 200.0, 0.0);
        assert!(!g.diverged());
        w.axes = Some((p * -1.0, q * -1.0));
        w.pos = w.pos + Vec2::new(30.0, 25.0);
        let start = w.elapsed();
        while w.elapsed() - start < 400.0 && !g.diverged() {
            let m = w.measured();
            if let Some(c) = g.step(w.now, m) { w.issue(c); }
            w.tick();
        }
        assert!(g.diverged(), "reversed axes were not noticed with the planet tuning");
    }

    /// The Moon scenario of the 2026-12-15 session (ASI533MC, anchor mode on a crater): the tracker's position jumps by about +-8 px from
    /// frame to frame in clear sky, a slow steady drift is all the mount adds, and a thin cloud (30 s of +-40 px, with a few seconds when
    /// there is no measurement at all) crosses at 300 s. Returns (RMS true error from 100 s on, worst true error, pulses, pulses during
    /// the cloud, true error at the end of the cloud window plus 60 s).
    struct MoonRun { rms: f64, worst: f64, pulses: usize, cloud_pulses: usize, diverged: bool }
    fn moon_run(params: Option<GuideParams>, secs: f64) -> MoonRun { moon_run_in(params, secs, 0.005, Vec2::default()) }
    /// As `moon_run` with the mount's drift (px/s) and an offset (px) the picture starts with.
    fn moon_run_in(params: Option<GuideParams>, secs: f64, drift: f64, offset: Vec2) -> MoonRun {
        let mut w = World::new(Vec2::default(), 0.0);
        let cal = calibrate(&mut w);
        let (p, q) = axis_dirs();
        w.jitter = 8.0;
        w.drift = (p + q) * (drift / std::f64::consts::SQRT_2);
        let target = w.pos;
        w.pos = w.pos + offset;
        let mut g = params.map(|pr| Guider::new(target, cal, pr));
        // the anchor does not only jump: it also wanders for seconds at a time (the averaged error of the session sat at 11 to 56 px), here an
        // Ornstein-Uhlenbeck wander of 9 px (30 px in the cloud) with a correlation time of 6 s, on top of the frame-to-frame jump
        let mut wander = Vec2::default();
        let start = w.elapsed();
        let (mut sq, mut n, mut worst, mut pulses, mut cloud_pulses, mut diverged) = (0.0, 0usize, 0f64, 0usize, 0usize, false);
        while w.elapsed() - start < secs {
            let t = w.elapsed() - start;
            let cloud = (300.0..330.0).contains(&t);
            let blind = (318.0..323.0).contains(&t);
            w.jitter = if cloud { 40.0 } else { 8.0 };
            let (sigma, tau) = (if cloud { 30.0 } else { 9.0 }, 6.0);
            let (u, v) = { w.jitter = 1.0; let a = (w.noise(), w.noise()); w.jitter = if cloud { 40.0 } else { 8.0 }; a };
            wander = wander * (1.0 - 0.1 / tau) + Vec2::new(u, v) * (sigma * (2.0 * 0.1 / tau as f64).sqrt() * 1.732);
            if let Some(g) = g.as_mut() {
                let c = if blind { g.tick(w.now) } else { let m = w.measured() + wander; g.step(w.now, m) };
                if let Some(c) = c {
                    if c != GuideCommand::STOP { pulses += 1; if cloud { cloud_pulses += 1; } }
                    w.issue(c);
                }
                diverged |= g.diverged();
            }
            w.tick();
            if t > 100.0 { let e = (w.pos - target).len(); sq += e * e; n += 1; worst = worst.max(e); }
        }
        MoonRun { rms: (sq / n as f64).sqrt(), worst, pulses, cloud_pulses, diverged }
    }

    /// The Aggressiveness setting on the same noisy anchor (the Sun-side numbers, no Moon preset): the gentle end damps the noise, the
    /// firm end chases it. 900 s, seeded noise (run with `--nocapture`).
    #[test]
    fn gentle_damps_a_noisy_measurement_better_than_firm() {
        use crate::aggressiveness::{Baseline, WIND_PRESET_LEVEL};
        let at = |l: f64| GuideParams::default().with_aggressiveness(l, Baseline::Standard);
        let (gentle, windy, firm) = (moon_run(Some(at(0.0)), 900.0), moon_run(Some(at(WIND_PRESET_LEVEL)), 900.0), moon_run(Some(at(100.0)), 900.0));
        eprintln!("gentle : rms {:5.1} px  worst {:5.1} px  {} pulses", gentle.rms, gentle.worst, gentle.pulses);
        eprintln!("windy  : rms {:5.1} px  worst {:5.1} px  {} pulses", windy.rms, windy.worst, windy.pulses);
        eprintln!("firm   : rms {:5.1} px  worst {:5.1} px  {} pulses", firm.rms, firm.worst, firm.pulses);
        assert!(gentle.pulses * 2 <= firm.pulses, "{} pulses gentle against {} firm", gentle.pulses, firm.pulses);
        assert!(windy.pulses < firm.pulses);
        assert!(gentle.rms < firm.rms && gentle.worst < firm.worst, "gentle {:.1}/{:.1} px, firm {:.1}/{:.1} px (rms/worst)", gentle.rms, gentle.worst, firm.rms, firm.worst);
        assert!(!gentle.diverged);
    }

    /// Gentle still corrects a real drift: it is slower, not deaf (the Moon scenario with a real offset of 70 px and a drift of 0.08 px/s).
    #[test]
    fn gentle_still_corrects_a_real_offset() {
        use crate::aggressiveness::Baseline;
        let none = moon_run_in(None, 900.0, 0.08, Vec2::new(70.0, 0.0));
        let gentle = moon_run_in(Some(GuideParams::default().with_aggressiveness(0.0, Baseline::Standard)), 900.0, 0.08, Vec2::new(70.0, 0.0));
        eprintln!("none {:.1} gentle {:.1}", none.rms, gentle.rms);
        assert!(gentle.rms < none.rms * 0.8, "gentle leaves {:.1} px, no guiding {:.1} px", gentle.rms, none.rms);
    }

    /// The owner's settings of that session (dead band 12 px, gain 0.5, speed 0.5, window 10 s, settle 8 s) on that scenario: the guider
    /// answers noise. Numbers (run with `--nocapture`), 900 s, seeded noise:
    ///   no guiding (drift 0.005 px/s): true error rms 2.8 px, worst 4.5 px, 0 pulses.
    ///   Sun settings: true error rms 5.0 px, worst 11.2 px, 81 pulses (4 of them in the cloud): worse than leaving the mount alone.
    #[test]
    fn the_sun_settings_chase_the_moons_anchor_noise() {
        let sun = GuideParams { deadband_px: 12.0, gain: 0.5, speed: 0.5, ..GuideParams::default() };
        let (off, on) = (moon_run(None, 900.0), moon_run(Some(sun), 900.0));
        eprintln!("no guiding : rms {:5.1} px  worst {:5.1} px", off.rms, off.worst);
        eprintln!("sun settings: rms {:5.1} px  worst {:5.1} px  {} pulses ({} in the cloud)  diverged {}", on.rms, on.worst, on.pulses, on.cloud_pulses, on.diverged);
        assert!(on.pulses > 60, "the Sun settings sent only {} pulses on the Moon's noise", on.pulses);
        assert!(on.rms > 1.5 * off.rms, "the Sun settings now beat no guiding on the Moon's noise ({:.1} against {:.1} px)", on.rms, off.rms);
    }

    /// The Moon's preset on the same scenario: far fewer pulses, a true error no worse than leaving the mount alone, and nothing sent in the cloud.
    ///   Moon preset (25 px dead band, gain 0.3, 25 s window, median): true error rms 2.8 px, worst 4.5 px, 0 pulses (against 81, rms 5.0 px with the Sun settings).
    #[test]
    fn the_moon_preset_ignores_the_anchor_noise_and_still_corrects_a_real_offset() {
        let sun = GuideParams { deadband_px: 12.0, gain: 0.5, speed: 0.5, ..GuideParams::default() };
        let moon = GuideParams::default().moon();
        let (off, on, s) = (moon_run(None, 900.0), moon_run(Some(moon), 900.0), moon_run(Some(sun), 900.0));
        eprintln!("no guiding : rms {:5.1} px  worst {:5.1} px", off.rms, off.worst);
        eprintln!("sun settings: rms {:5.1} px  worst {:5.1} px  {} pulses ({} in the cloud)", s.rms, s.worst, s.pulses, s.cloud_pulses);
        eprintln!("moon preset : rms {:5.1} px  worst {:5.1} px  {} pulses ({} in the cloud)  diverged {}", on.rms, on.worst, on.pulses, on.cloud_pulses, on.diverged);
        assert!(on.pulses * 4 <= s.pulses, "{} pulses against {} with the Sun settings", on.pulses, s.pulses);
        assert!(on.rms < s.rms && on.rms <= off.rms * 1.3 + 0.5, "the preset leaves {:.1} px rms (no guiding {:.1}, Sun settings {:.1})", on.rms, off.rms, s.rms);
        assert_eq!(on.cloud_pulses, 0, "the preset pulsed in the cloud");
        assert!(!on.diverged);
    }

    /// The preset is not deaf: a real offset (the mount slipped by 70 px) and a real drift (0.08 px/s, five times what the Moon's rate leaves)
    /// are corrected through the same noise. True error rms from 100 s on, 900 s:
    ///   no guiding: rms 91.1 px, worst 112.7 px; Moon preset: rms 30.7 px, worst 55.2 px, 60 pulses (the error stays about one dead band of 25 px, by design).
    #[test]
    fn the_moon_preset_still_corrects_a_real_offset_and_drift() {
        let (off, on) = (moon_run_in(None, 900.0, 0.08, Vec2::new(70.0, 0.0)), moon_run_in(Some(GuideParams::default().moon()), 900.0, 0.08, Vec2::new(70.0, 0.0)));
        eprintln!("real offset, no guiding: rms {:5.1} px worst {:5.1} px;  moon preset: rms {:5.1} px worst {:5.1} px, {} pulses", off.rms, off.worst, on.rms, on.worst, on.pulses);
        assert!(on.rms < 0.5 * off.rms && on.rms < 35.0 && on.worst < 65.0, "the preset left {:.1} px rms against {:.1} unguided", on.rms, off.rms);
    }

    /// A dead band of 12 px and a gain of 0.5 saved for the Sun do not weaken the Moon: the preset's 25 px is a minimum and its 0.3 a maximum.
    /// A wider dead band or a lower gain is kept; the window is the user's only where it differs from the default.
    #[test]
    fn the_moon_preset_dead_band_is_a_minimum_and_its_gain_a_maximum() {
        let m = GuideParams { deadband_px: 12.0, gain: 0.5, ..GuideParams::default() }.moon();
        assert_eq!((m.deadband_px, m.gain), (MOON_DEADBAND_PX, MOON_GAIN));
        assert_eq!(m.dec_deadband(), MOON_DEADBAND_PX, "one dead band for both axes");
        let w = GuideParams { deadband_px: 40.0, gain: 0.2, window: Duration::from_secs(40), ..GuideParams::default() }.moon();
        assert_eq!((w.deadband_px, w.gain, w.dec_deadband(), w.window), (40.0, 0.2, 40.0, Duration::from_secs(40)));
        assert_eq!(GuideParams { deadband_px: 12.0, gain: 0.5, ..GuideParams::default() }.moon().window, MOON_WINDOW);
        let d = GuideParams::default().moon();
        assert_eq!((d.deadband_px, d.gain, d.dec_deadband(), d.window), (MOON_DEADBAND_PX, MOON_GAIN, MOON_DEADBAND_PX, MOON_WINDOW));
    }

    /// A cloud on an offset mount (step 3): the picture goes to +-40 px of noise with a 30 px wander for 30 s, with 5 s of no measurement in it.
    /// With the Moon preset the guider says it holds (`scatter_held`) and sends nothing from the start of the cloud to the end of it, and when
    /// the target is measured again it goes on correcting the real 50 px offset without a jump (the true error never exceeds what it was).
    /// The engine's dead reckoning feeds the guider a position, never a gap, so the gap is also tested here with `tick` only.
    #[test]
    fn the_moon_preset_holds_in_a_cloud_and_resumes_without_a_jump() {
        let mut w = World::new(Vec2::default(), 0.0);
        let cal = calibrate(&mut w);
        let target = w.pos;
        let mut g = Guider::new(target, cal, GuideParams::default().moon());
        w.jitter = 8.0;
        let mut slipped = false; // the mount slips by 50 px just before the cloud, so the correction has to wait for it to pass
        let start = w.elapsed();
        let (mut worst_before, mut worst_after, mut cloud_pulses, mut held_seen, mut last_cloud_err) = (0f64, 0f64, 0usize, false, f64::MAX);
        let mut wander = Vec2::default();
        while w.elapsed() - start < 600.0 {
            let t = w.elapsed() - start;
            if t > 195.0 && !slipped { slipped = true; w.pos = w.pos + Vec2::new(50.0, 0.0); }
            let cloud = (200.0..230.0).contains(&t);
            let blind = (215.0..220.0).contains(&t);
            w.jitter = if cloud { 40.0 } else { 8.0 };
            let (u, v) = { let j = w.jitter; w.jitter = 1.0; let a = (w.noise(), w.noise()); w.jitter = j; a };
            wander = wander * (1.0 - 0.1 / 6.0) + Vec2::new(u, v) * ((if cloud { 30.0 } else { 3.0 }) * (2.0 * 0.1 / 6.0f64).sqrt() * 1.732);
            let c = if blind { g.tick(w.now) } else { let m = w.measured() + wander; g.step(w.now, m) };
            if let Some(c) = c {
                if c != GuideCommand::STOP && cloud { cloud_pulses += 1; }
                w.issue(c);
            }
            if cloud && t > 215.0 { held_seen |= g.scatter_held(); }
            w.tick();
            let e = (w.pos - target).len();
            if t < 195.0 { worst_before = worst_before.max(e); }
            if cloud { last_cloud_err = e; }
            if t > 230.0 { worst_after = worst_after.max(e); }
        }
        eprintln!("worst before the cloud {worst_before:.1} px, at its end {last_cloud_err:.1} px, worst after {worst_after:.1} px, {cloud_pulses} pulses in the cloud, held seen {held_seen}");
        assert_eq!(cloud_pulses, 0, "the guider pulsed in the cloud");
        assert!(held_seen, "the guider never said it was holding in the cloud");
        assert!(worst_after <= 50.0 + 5.0 && worst_after <= last_cloud_err + 5.0, "a jump after the cloud: {worst_after:.1} px against {last_cloud_err:.1} px");
        assert!((w.pos - target).len() < 40.0, "the offset was not corrected after the cloud: {:.1} px", (w.pos - target).len());
    }

    /// The integral term does not wind up on a large error (a slew, a bad measurement): it only takes small ones.
    #[test]
    fn the_integral_term_ignores_large_errors() {
        let mut w = World::new(Vec2::default(), 0.5);
        let cal = calibrate(&mut w);
        let mut g = Guider::new(w.pos, cal, GuideParams::default().planet());
        let target = g.target;
        w.pos = w.pos + Vec2::new(60.0, 0.0);
        run(&mut w, &mut g, 150.0, 0.0);
        let (_, worst) = run(&mut w, &mut g, 120.0, 120.0);
        assert!((w.pos - target).len() < 6.0 && worst < 12.0, "still {worst:.1} px off after a 60 px offset was removed");
    }

    /// Runs a calibration to its end, like the engine does: pulses with their lengths, a stop at the end. Returns the result, the
    /// calibrator (for its report and events) and the smallest distance of a measured position from the top or left edge.
    fn calibrate_with(w: &mut World, mut c: Calibrator) -> (Result<Calibration, String>, Calibrator, f64) {
        let mut worst_edge = f64::MAX;
        for _ in 0..8000 {
            let m = w.measured();
            worst_edge = worst_edge.min(m.x.min(m.y));
            match c.step(w.now, m) {
                CalAction::Guide(g) => w.issue_for(g, c.pulse_for()),
                CalAction::Done(cal) => { w.issue(GuideCommand::STOP); return (Ok(cal), c, worst_edge); }
                CalAction::Failed(e) => { w.issue(GuideCommand::STOP); return (Err(e), c, worst_edge); }
                CalAction::None => {}
            }
            w.tick();
        }
        panic!("calibration never finished");
    }

    #[test]
    fn calibration_returns_the_target_near_where_it_started() {
        // no drift, a little seeing: out and back along the measured axes ends within a few pixels of the start
        let mut w = World::new(Vec2::default(), 0.5);
        let start = w.pos;
        let (cal, c, _) = calibrate_with(&mut w, Calibrator::new());
        let cal = cal.unwrap();
        let rep = c.report();
        assert!(rep.returned && !rep.cut_short);
        assert!(rep.moved_px.iter().all(|m| *m > 25.0), "{rep:?}");
        let residual = (w.pos - start).len();
        assert!(residual < 3.0, "the target ended {residual:.1} px from where it began (moved {:?})", rep.moved_px);
        assert!(rep.residual_px.unwrap() < 3.0, "{rep:?}");
        assert!((cal.rate[0] - PX_PER_SIDEREAL).abs() < 1.5);
        // with the sky drifting, the rest is the drift over the calibration (about 25 s at 0.47 px/s): the guider takes it from there
        let mut w = World::new(TRACKING_DRIFT, 0.5);
        let start = w.pos;
        let (cal, _, _) = calibrate_with(&mut w, Calibrator::new());
        assert!(cal.is_ok());
        let residual = (w.pos - start).len();
        assert!(residual < 0.47 * 30.0 + 3.0, "ended {residual:.1} px away with the drift");
    }

    /// The three calibrations of the owner's Sun session of 2026-12-13 (numbers only): the clear one passes, the two under cloud do not.
    #[test]
    fn the_residual_gate_judges_the_three_real_calibrations() {
        let frac = |moved: [f64; 2], r: f64| residual_fraction([Some(Vec2::new(moved[0], 0.0)), Some(Vec2::new(0.0, moved[1]))], r).unwrap();
        let clear = frac([32.2, 40.0], 2.4);
        assert!(clear < 0.08 && clear < CAL_MAX_RESIDUAL_FRACTION, "{clear}");
        let cloud_a = frac([31.8, 45.0], 19.5);
        let cloud_b = frac([40.0, 33.6], 21.3);
        assert!(cloud_a > 0.6 && cloud_a > CAL_MAX_RESIDUAL_FRACTION, "{cloud_a}");
        assert!(cloud_b > 0.6 && cloud_b > CAL_MAX_RESIDUAL_FRACTION, "{cloud_b}");
        // the smaller move is the yardstick, and a missing move gives no verdict
        assert_eq!(residual_fraction([Some(Vec2::new(10.0, 0.0)), None], 5.0), None);
        assert_eq!(residual_fraction([Some(Vec2::new(10.0, 0.0)), Some(Vec2::new(0.0, 40.0))], 5.0), Some(0.5));
    }

    #[test]
    fn a_calibration_that_did_not_come_back_is_refused_with_a_plain_message() {
        // the sky runs away at 1.2 px/s while the mount moves out and back (about 30 s): the target ends far from its start
        let mut w = World::new(Vec2::new(1.2, 0.0), 0.5);
        let (cal, c, _) = calibrate_with(&mut w, Calibrator::new());
        let rep = c.report();
        let why = cal.expect_err("a calibration that came back this far from its start was accepted");
        assert!(why.contains("not steady enough") && why.contains("calibrate again"), "{why}");
        assert!(rep.residual_fraction.unwrap() > CAL_MAX_RESIDUAL_FRACTION, "{rep:?}");
        assert_eq!(rep.residual_limit, CAL_MAX_RESIDUAL_FRACTION);
    }

    #[test]
    fn a_moon_calibration_that_did_not_come_back_names_the_moon_and_the_crater_tracker() {
        let mut w = World::new(Vec2::new(1.2, 0.0), 0.5);
        let mut c = Calibrator::new();
        c.moon = true;
        let (cal, _, _) = calibrate_with(&mut w, c);
        let why = cal.expect_err("accepted");
        assert!(why.contains("not steady enough") && why.contains("Moon") && why.contains("crater") && !why.contains("Sun"), "{why}");
    }

    #[test]
    fn a_steady_calibration_with_the_sky_drifting_is_still_accepted() {
        let mut w = World::new(TRACKING_DRIFT, 0.5);
        let (cal, c, _) = calibrate_with(&mut w, Calibrator::new());
        assert!(cal.is_ok());
        assert!(c.report().residual_fraction.unwrap() < CAL_MAX_RESIDUAL_FRACTION);
    }

    #[test]
    fn the_return_sends_equal_and_opposite_pulses() {
        let mut w = World::new(Vec2::default(), 0.0);
        let mut c = Calibrator::new();
        let mut sent: Vec<(GuideCommand, Duration)> = vec![];
        for _ in 0..3000 {
            let m = w.measured();
            match c.step(w.now, m) {
                CalAction::Guide(g) => { if let Some(d) = c.pulse_for() { sent.push((g, d)); } w.issue_for(g, c.pulse_for()); }
                CalAction::Done(_) => break,
                CalAction::Failed(e) => panic!("{e}"),
                CalAction::None => {}
            }
            w.tick();
        }
        let net_primary: f64 = sent.iter().map(|(g, d)| g.primary.signum() * if g.primary != 0.0 { d.as_secs_f64() } else { 0.0 }).sum();
        let net_secondary: f64 = sent.iter().map(|(g, d)| g.secondary.signum() * if g.secondary != 0.0 { d.as_secs_f64() } else { 0.0 }).sum();
        assert!(net_primary.abs() < 1e-9 && net_secondary.abs() < 1e-9, "not equal and opposite: {sent:?}");
        // the default move is 4 s per axis as pulses of 2.5 s and 1.5 s, and the same back
        let lens: Vec<f64> = sent.iter().map(|(_, d)| d.as_secs_f64()).collect();
        assert_eq!(lens, vec![2.5, 1.5, 2.5, 1.5, 2.5, 1.5, 2.5, 1.5]);
        // out on axis 1 then 2, back on axis 2 then 1
        assert!(sent[0].0.primary > 0.0 && sent[2].0.secondary > 0.0 && sent[4].0.secondary < 0.0 && sent[6].0.primary < 0.0);
    }

    #[test]
    fn moves_are_sized_to_the_field() {
        // the Saturn session: 496 px frame, a 44 px disc, 80 px/s at 1x: the default would carry it 160 px per axis
        let f = CalField { width: 496.0, height: 496.0, radius: Some(44.0), px_per_sec_1x: Some(80.0), edge_margin: 50.0 };
        assert!((move_limit_px(&f) - 99.2).abs() < 0.1);
        let (speed, time, predicted) = plan_move(Some(&f));
        assert!(predicted.unwrap() <= 99.3, "{predicted:?}");
        assert!(speed <= 0.5 && time.as_secs_f64() >= 1.0 && time.as_secs_f64() <= 4.0);
        // a very fast mount on a tiny field: the speed comes down too, never below 0.2x or 1 s
        let tight = CalField { width: 300.0, height: 300.0, radius: Some(30.0), px_per_sec_1x: Some(200.0), edge_margin: 25.0 };
        let (speed, time, _) = plan_move(Some(&tight));
        assert!((0.2..0.5).contains(&speed) && (time.as_secs_f64() - 1.0).abs() < 1e-9, "{speed} {time:?}");
        // a Sun on a wide frame, or an unknown scale: the default move, unchanged
        let sun = CalField { width: 1936.0, height: 1096.0, radius: Some(420.0), px_per_sec_1x: Some(14.0), edge_margin: 88.0 };
        assert_eq!(plan_move(Some(&sun)).0, 0.5);
        assert_eq!(plan_move(Some(&sun)).1, Duration::from_secs(4));
        assert_eq!(plan_move(Some(&CalField { px_per_sec_1x: None, ..f })).1, Duration::from_secs(4));
        assert_eq!(plan_move(None).0, 0.5);
    }

    #[test]
    fn a_sized_calibration_keeps_a_small_target_inside_a_small_field() {
        // a world where the mount is five times as fast as the default move expects (75 px/s at 1x): the default would move 150 px
        let (p, q) = axis_dirs();
        let field = CalField { width: 496.0, height: 496.0, radius: Some(44.0), px_per_sec_1x: Some(75.0), edge_margin: 50.0 };
        let mut w = World::new(Vec2::default(), 0.5);
        w.axes = Some((p * 5.0, q * 5.0));
        w.pos = Vec2::new(248.0, 248.0);
        let start = w.pos;
        let (cal, c, _) = calibrate_with(&mut w, Calibrator::for_field(field));
        let cal = cal.unwrap();
        let rep = c.report();
        assert!(rep.predicted_px.unwrap() <= 100.0 && rep.moved_px.iter().all(|m| *m <= 110.0), "{rep:?}");
        assert!(!rep.cut_short);
        assert!((cal.rate[0] - 75.0).abs() < 5.0 && (cal.rate[1] - 75.0).abs() < 5.0, "{:?}", cal.rate);
        assert!((cal.primary_dir - p).len() < 0.1);
        assert!((w.pos - start).len() < 5.0);
        // and the unsized one on the same mount goes much further
        let mut w = World::new(Vec2::default(), 0.5);
        w.axes = Some((p * 5.0, q * 5.0));
        w.pos = start;
        let (_, c, _) = calibrate_with(&mut w, Calibrator::new());
        assert!(c.report().moved_px[0] > 130.0);
    }

    #[test]
    fn a_partial_sun_whose_centre_is_off_the_frame_is_calibrated_not_cut_short() {
        // 2026-12-08: a Sun bigger than the frame, its centre estimate below the bottom edge: the edge guard cut every move after 2 to 5 px
        let (p, q) = axis_dirs();
        let field = CalField { width: 496.0, height: 496.0, radius: Some(600.0), px_per_sec_1x: None, edge_margin: 40.0 };
        let mut w = World::new(Vec2::default(), 0.3);
        w.axes = Some((p * 5.0, q * 5.0));
        w.pos = Vec2::new(248.0, 560.0);
        let (cal, mut c, _) = calibrate_with(&mut w, Calibrator::for_field(field));
        let events = c.take_events();
        assert!(!events.iter().any(|e| matches!(e, CalEvent::CutShort { .. })), "{events:?}");
        assert!(!c.report().cut_short);
        assert!(cal.is_ok(), "{cal:?}");
    }

    #[test]
    fn a_zero_margin_means_no_edge_guard_even_when_the_centre_starts_just_inside_the_frame() {
        // 2026-12-08, the first auto flip on the real Sun: the Sun's centre (margin 0, a disc larger than the frame) started a few px inside the
        // bottom edge and every move that carried it over the edge was cut short after 5 px
        let (p, q) = axis_dirs();
        let field = CalField { width: 496.0, height: 496.0, radius: Some(600.0), px_per_sec_1x: None, edge_margin: 0.0 };
        let mut w = World::new(Vec2::default(), 0.3);
        w.axes = Some((p * 5.0, q * 5.0));
        w.pos = Vec2::new(248.0, 494.0);
        let (cal, mut c, _) = calibrate_with(&mut w, Calibrator::for_field(field));
        let events = c.take_events();
        assert!(!events.iter().any(|e| matches!(e, CalEvent::CutShort { .. })), "{events:?}");
        assert!(cal.is_ok(), "{cal:?}");
    }

    #[test]
    fn a_move_toward_the_frame_edge_is_stopped_and_brought_back() {
        // the sizing is switched off (no optics), so the default move would go 150 px; the edge guard has to catch it
        let (p, q) = axis_dirs();
        let field = CalField { width: 496.0, height: 496.0, radius: Some(44.0), px_per_sec_1x: None, edge_margin: 50.0 };
        let mut w = World::new(Vec2::default(), 0.3);
        w.axes = Some((p * 5.0, q * 5.0));
        w.pos = Vec2::new(300.0, 248.0);
        let start = w.pos;
        let (cal, mut c, worst_edge) = calibrate_with(&mut w, Calibrator::for_field(field));
        let events = c.take_events();
        assert!(events.iter().any(|e| matches!(e, CalEvent::CutShort { .. })), "{events:?}");
        assert!(events.iter().any(|e| matches!(e, CalEvent::Returning { .. })), "{events:?}");
        assert!(worst_edge > 20.0, "the target came within {worst_edge:.0} px of the edge");
        assert!(c.report().cut_short);
        // the shorter move is still a valid calibration
        let cal = cal.unwrap();
        assert!((cal.rate[0] - 75.0).abs() < 8.0, "{:?}", cal.rate);
        assert!((w.pos - start).len() < 12.0, "ended {:.1} px away", (w.pos - start).len());
    }

    #[test]
    fn a_field_too_tight_for_any_move_fails_cleanly_with_the_target_back() {
        let (p, q) = axis_dirs();
        let field = CalField { width: 100.0, height: 100.0, radius: Some(10.0), px_per_sec_1x: None, edge_margin: 40.0 };
        let mut w = World::new(Vec2::default(), 0.0);
        w.axes = Some((p * 0.4, q * 0.4)); // a slow mount: the part of the move before the edge guard stops it is below what can be measured
        w.pos = Vec2::new(70.0, 50.0);
        let start = w.pos;
        let (cal, _, _) = calibrate_with(&mut w, Calibrator::for_field(field));
        let e = cal.expect_err("a field this small cannot be calibrated");
        assert!(e.contains("too tight") || e.contains("moved only"), "{e}");
        assert!((w.pos - start).len() < 6.0, "left {:.1} px away", (w.pos - start).len());
    }

    #[test]
    fn a_calibration_that_would_move_too_long_or_loses_its_measurements_stops() {
        // total guide time is capped
        let mut c = Calibrator::new();
        c.move_time = Duration::from_secs(30);
        let mut w = World::new(Vec2::default(), 0.0);
        let mut why = None;
        for _ in 0..3000 {
            let m = w.measured();
            match c.step(w.now, m) {
                CalAction::Guide(g) => w.issue_for(g, c.pulse_for()),
                CalAction::Failed(e) => { why = Some(e); break; }
                CalAction::Done(_) => panic!("finished"),
                CalAction::None => {}
            }
            w.tick();
        }
        assert!(why.expect("the cap did not stop it").contains("more than 20 s"));
        // no measurement for a long time while moving: failed (the engine then stops the mount)
        let mut c = Calibrator::new();
        let t = Instant::now();
        let p = Vec2::new(100.0, 100.0);
        let mut k = 0;
        let mut a = CalAction::None;
        while k < 40 { a = c.step(t + Duration::from_millis(100 * k), p); if matches!(a, CalAction::Guide(_)) { break; } k += 1; }
        assert!(matches!(a, CalAction::Guide(_)));
        assert!(matches!(c.step(t + Duration::from_millis(100 * k + 9000), p), CalAction::Failed(_)));
    }

    // ---- a calibration that moved too little is repeated once or twice with a longer move (the Moon session of 2026-12-18)

    fn wide_field() -> CalField {
        CalField { width: 1280.0, height: 960.0, radius: None, px_per_sec_1x: None, edge_margin: 0.0 }
    }

    /// A mount that moves the picture 80 px per 4 s move and loses 35 px of each axis on the way back (backlash): the first attempt came
    /// back about 62 percent of the smaller move from where it began and failed, as five Moon calibrations did. Twice the move passes.
    fn backlash_world() -> World {
        let mut w = World::new(Vec2::default(), 0.5);
        w.pps = 40.0;
        w.backlash = 35.0;
        w
    }

    #[test]
    fn backlash_on_dec_alone_shows_as_a_short_return_on_dec_alone() {
        let mut w = backlash_world();
        w.backlash = 55.0;
        w.backlash_axis = Some(1);
        let (cal, c, _) = calibrate_with(&mut w, { let mut c = Calibrator::for_field(wide_field()); c.max_retries = 0; c });
        cal.expect_err("it should have failed");
        let Some(CalFailure::Residual { moved, recovered: [Some(ra), Some(dec)], .. }) = c.failure() else { panic!("{:?}", c.failure()) };
        // the server's message (calmsg) reads exactly this
        assert!(ra / moved[0] >= 0.7 && dec / moved[1] < 0.6, "{moved:?} {ra} {dec}");
    }

    #[test]
    fn a_small_move_that_failed_is_tried_again_with_twice_the_time_and_passes() {
        // without the retry it fails, as it did
        let (cal, c, _) = calibrate_with(&mut backlash_world(), { let mut c = Calibrator::for_field(wide_field()); c.max_retries = 0; c });
        let why = cal.expect_err("it should have failed with no retry");
        assert!(why.contains("not steady enough"), "{why}");
        assert!(matches!(c.failure(), Some(CalFailure::Residual { attempts: 1, no_retry: None, .. })), "{:?}", c.failure());
        // with it: the second attempt, a move twice as long, is accepted
        let mut w = backlash_world();
        let (cal, mut c, _) = calibrate_with(&mut w, Calibrator::for_field(wide_field()));
        let cal = cal.expect("the second attempt should have passed");
        assert_eq!(c.attempt(), 2);
        let ev = c.take_events();
        let retries: Vec<_> = ev.iter().filter(|e| matches!(e, CalEvent::Retry { .. })).collect();
        assert_eq!(retries.len(), 1, "{ev:?}");
        match retries[0] {
            CalEvent::Retry { attempt, secs, predicted_px, reason, .. } => {
                assert_eq!(*attempt, 2);
                assert!((secs - 8.0).abs() < 1e-9, "{secs}");
                assert!(*predicted_px > 100.0 && *predicted_px <= move_limit_px(&wide_field()), "{predicted_px}");
                assert_eq!(*reason, CalRetryReason::Residual);
            }
            _ => unreachable!(),
        }
        let rep = c.report();
        assert!(rep.secs.iter().all(|s| (s - 8.0).abs() < 1e-9), "{rep:?}");
        assert!(rep.residual_fraction.unwrap() < CAL_MAX_RESIDUAL_FRACTION, "{rep:?}");
        assert!(cal.rate[0] > 0.0 && cal.rate[1] > 0.0);
    }

    #[test]
    fn a_calibration_is_repeated_twice_at_most_with_twice_then_four_times_the_move() {
        // the sky runs away at 1.2 px/s: no move size cures that, so it tries 4 s, 8 s, 16 s and gives up with all three counted
        let mut w = World::new(Vec2::new(1.2, 0.0), 0.5);
        w.pps = 20.0;
        let field = CalField { width: 6000.0, height: 4000.0, radius: None, px_per_sec_1x: None, edge_margin: 0.0 };
        let mut c = Calibrator::for_field(field);
        let mut secs = vec![];
        let mut result = None;
        let mut lens: Vec<f64> = vec![];
        for _ in 0..12000 {
            let m = w.measured();
            let a = c.step(w.now, m);
            for e in c.take_events() { if let CalEvent::Retry { secs: s, .. } = e { secs.push(s); } }
            match a {
                CalAction::Guide(g) => { if let Some(d) = c.pulse_for() { lens.push(d.as_secs_f64()); } w.issue_for(g, c.pulse_for()) }
                CalAction::Failed(e) => { result = Some(e); break; }
                CalAction::Done(_) => panic!("accepted"),
                CalAction::None => {}
            }
            w.tick();
        }
        assert!(result.expect("it never gave up").contains("not steady enough"));
        assert_eq!(secs, vec![8.0, 16.0]);
        assert!(lens.iter().all(|l| *l <= MAX_PULSE_CHUNK.as_secs_f64() + 1e-9), "a pulse over the 2.5 s chunk: {lens:?}");
        assert!(matches!(c.failure(), Some(CalFailure::Residual { attempts: 3, no_retry: None, .. })), "{:?}", c.failure());
    }

    #[test]
    fn no_retry_when_there_is_no_room_for_a_longer_move_or_the_move_was_cut_short() {
        // the frame is small: a calibration may take the target 40 px at most and the first attempt already moved 80 (the limit floor is 40
        // px); a longer move would go further than the limit, so the failure says there was no room
        let small = CalField { width: 200.0, height: 200.0, radius: None, px_per_sec_1x: None, edge_margin: 0.0 };
        assert_eq!(move_limit_px(&small), 40.0);
        let mut w = backlash_world();
        w.pos = Vec2::new(100.0, 100.0);
        let (cal, mut c, _) = calibrate_with(&mut w, Calibrator::for_field(small));
        assert!(cal.is_err());
        assert!(matches!(c.failure(), Some(CalFailure::Residual { attempts: 1, no_retry: Some(CalNoRetry::NoRoom { limit_px, .. }), .. }) if limit_px == 40.0), "{:?}", c.failure());
        assert!(c.take_events().iter().all(|e| !matches!(e, CalEvent::Retry { .. })));
        // a move stopped at the frame edge is not repeated longer
        let (p, q) = axis_dirs();
        let field = CalField { width: 100.0, height: 100.0, radius: Some(10.0), px_per_sec_1x: None, edge_margin: 40.0 };
        let mut w = World::new(Vec2::default(), 0.0);
        w.axes = Some((p * 0.4, q * 0.4));
        w.pos = Vec2::new(70.0, 50.0);
        let (cal, mut c, _) = calibrate_with(&mut w, Calibrator::for_field(field));
        assert!(cal.is_err());
        assert!(c.take_events().iter().all(|e| !matches!(e, CalEvent::Retry { .. })));
        assert_eq!(c.attempt(), 1);
        assert!(matches!(c.failure(), Some(CalFailure::TooLittle { cut: true, no_retry: Some(CalNoRetry::CutShort), .. })), "{:?}", c.failure());
        // a calibrator that is not told to retry (no field, or max_retries 0) never does
        let mut c = Calibrator::new();
        c.max_retries = 2;
        let (cal, c, _) = calibrate_with(&mut backlash_world(), c);
        assert!(cal.is_err() && c.attempt() == 1, "no field, so no limit to keep inside, so no retry");
    }

    #[test]
    fn a_second_axis_with_play_comes_back_short_and_a_longer_move_passes() {
        // the Moon session of 2026-12-18 with the anchor on a crater: axis 2 moved 48 px and its equal and opposite return recovered only 24 (play of
        // a fixed few arcseconds in its gears, about 24 px at the 0.33 arcsec per pixel of that setup). On a 3008 px frame a calibration may go 400 px, so 2x is allowed.
        let field = CalField { width: 3008.0, height: 2000.0, radius: Some(2249.0), px_per_sec_1x: None, edge_margin: 0.0 };
        assert!(move_limit_px(&field) >= 400.0);
        let make = || { let mut w = World::new(Vec2::default(), 0.5); w.pps = 25.0; w.backlash = 28.0; w.backlash_axis = Some(1); w.pos = Vec2::new(1500.0, 1000.0); w };
        let mut one = Calibrator::for_field(field);
        one.max_retries = 0;
        let (cal, c, _) = calibrate_with(&mut make(), one);
        assert!(cal.is_err());
        let rep = c.report();
        assert!(rep.moved_px[1] > 45.0 && rep.moved_px[1] < 55.0, "{rep:?}");
        assert!(rep.recovered_px[0].unwrap() > 0.85 * rep.moved_px[0], "axis 1 came back whole: {rep:?}");
        assert!(rep.recovered_px[1].unwrap() < 0.6 * rep.moved_px[1], "axis 2 came back short: {rep:?}");
        match c.failure() {
            Some(CalFailure::Residual { moved, recovered, .. }) => assert!(recovered[1].unwrap() < 0.6 * moved[1]),
            f => panic!("{f:?}"),
        }
        let (cal, mut c, _) = calibrate_with(&mut make(), Calibrator::for_field(field));
        cal.expect("twice the move should have passed");
        assert!(c.take_events().iter().any(|e| matches!(e, CalEvent::Retry { attempt: 2, recovered, .. } if recovered[1].unwrap() < 0.6 * 50.0)));
    }

    #[test]
    fn a_picture_that_barely_moves_is_tried_again_with_a_longer_move() {
        // 5 px per move is under min_move_px (5.0) by a hair on axis 1: the second attempt, twice as long, measures it
        let mut w = World::new(Vec2::default(), 0.2);
        w.pps = 2.4; // 4 s at 0.5x: 4.8 px
        let (cal, mut c, _) = calibrate_with(&mut w, Calibrator::for_field(wide_field()));
        cal.expect("the longer move should have been measurable");
        let ev = c.take_events();
        assert!(ev.iter().any(|e| matches!(e, CalEvent::Retry { reason: CalRetryReason::TooLittle, attempt: 2, .. })), "{ev:?}");
    }

    #[test]
    fn a_sun_calibration_is_unchanged_on_the_first_attempt() {
        // the same world with the retry on (a field) and off: the pulses, the report and the calibration match exactly, and nothing is retried
        let run = |retries: u8| {
            let mut w = World::new(TRACKING_DRIFT, 0.5);
            let sun = CalField { width: 1936.0, height: 1096.0, radius: Some(420.0), px_per_sec_1x: Some(14.0), edge_margin: 0.0 };
            let mut c = Calibrator::for_field(sun);
            c.max_retries = retries;
            let mut sent = vec![];
            let mut done = None;
            for _ in 0..3000 {
                let m = w.measured();
                match c.step(w.now, m) {
                    CalAction::Guide(g) => { sent.push(format!("{:?} {:?}", g, c.pulse_for())); w.issue_for(g, c.pulse_for()); }
                    CalAction::Done(cal) => { done = Some(cal); break; }
                    CalAction::Failed(e) => panic!("{e}"),
                    CalAction::None => {}
                }
                w.tick();
            }
            let retried = c.take_events().iter().any(|e| matches!(e, CalEvent::Retry { .. }));
            (sent, format!("{:?}", done.expect("done")), format!("{:?}", c.report()), retried, c.attempt())
        };
        let (a, b) = (run(0), run(CAL_MAX_RETRIES));
        assert_eq!(a, b);
        assert!(!b.3);
        assert_eq!(b.4, 1);
        // out on axis 1 then 2, back on axis 2 then 1: 2.5 s and 1.5 s pulses of the 4 s move at 0.5x, each ended by a stop
        assert_eq!(b.0.len(), 12, "{:?}", b.0);
        assert!(b.0[0].ends_with("Some(2.5s)") && b.0[1].ends_with("Some(1.5s)") && b.0[2].ends_with("None"), "{:?}", b.0);
    }

    #[test]
    fn parallel_axes_are_rejected() {
        assert!(Calibration::from_motion(Vec2::new(1.0, 0.0), Vec2::new(-1.0, 0.0), 4.0, 0.5).is_none());
    }

    #[test]
    fn calibration_fails_if_image_does_not_move() {
        let mut c = Calibrator::new();
        let t = Instant::now();
        let p = Vec2::new(10.0, 10.0);
        let mut failed = false;
        for i in 0..200 {
            if matches!(c.step(t + Duration::from_millis(100 * i), p), CalAction::Failed(_)) { failed = true; break; }
        }
        assert!(failed, "a calibration where the image never moves must fail");
    }

    #[test]
    fn calibration_ignores_a_few_bad_frames() {
        // the same world as the other calibration test, with every tenth measurement a wild outlier (shadow, cloud)
        let mut w = World::new(TRACKING_DRIFT, 1.0);
        let mut c = Calibrator::new();
        let mut n = 0u32;
        for _ in 0..2000 {
            n += 1;
            let mut m = w.measured();
            if n % 10 == 0 { m = m + Vec2::new(300.0, -250.0); }
            match c.step(w.now, m) {
                CalAction::Guide(g) => w.issue(g),
                CalAction::Done(cal) => {
                    let (p, q) = axis_dirs();
                    assert!((cal.primary_dir - p).len() < 0.15 && (cal.secondary_dir - q).len() < 0.15, "{cal:?}");
                    return;
                }
                CalAction::Failed(e) => panic!("{e}"),
                CalAction::None => {}
            }
            w.tick();
        }
        panic!("calibration never finished");
    }

    // ---- the owner's Sun session of 2026-12-15: a steady Dec drift, a mount that answers long Dec pulses wrongly

    /// The live numbers: calibration about 16 px/s per axis at guide speed 0.5 (so 32 px/s at 1x), Dec drift -7.4 px/min, RA -0.6 px/min, a
    /// +-2 px wobble of the measured limb, a dead band of 12 px; the mount moves the image 3 times too far the wrong way after a Dec pulse over 0.75 s.
    fn live_world(fault: bool) -> (World, Calibration) {
        let mut w = World::new(Vec2::default(), 1.0);
        w.pps = 32.0;
        let cal = calibrate(&mut w);
        let (p, q) = axis_dirs();
        w.drift = p * (-0.6 / 60.0) + q * (-7.4 / 60.0);
        w.wander = Some((q, 2.0, 45.0));
        if fault { w.dec_fault = Some((0.75, 3.0)); }
        (w, cal)
    }

    fn live_params() -> GuideParams {
        GuideParams { deadband_px: 12.0, gain: 1.0, speed: 0.5, fast_speed: 0.8, ..GuideParams::default() }
    }

    struct LiveRun { diverged_at: Option<f64>, worst_after_warmup: f64, longest_pulse: f64, pulses: usize, backoffs: usize }

    /// As the engine runs it (the drift model feeds the guider), for `secs` simulated seconds, stopping at a stop.
    fn live_run(w: &mut World, g: &mut Guider, secs: f64) -> LiveRun {
        let mut model = DriftModel::default();
        let mut r = LiveRun { diverged_at: None, worst_after_warmup: 0.0, longest_pulse: 0.0, pulses: 0, backoffs: 0 };
        let start = w.elapsed();
        while w.elapsed() - start < secs {
            let m = w.measured();
            if let Some(c) = g.step(w.now, m) {
                if c != GuideCommand::STOP {
                    r.pulses += 1;
                    r.longest_pulse = r.longest_pulse.max(g.pulse_remaining(w.now).map_or(0.0, |d| d.as_secs_f64()));
                }
                w.issue(c);
            }
            model.observe(w.now, m, g.applied());
            g.set_drift(model.drift());
            r.backoffs += g.take_backoffs().len();
            w.tick();
            if g.diverged() { r.diverged_at = Some(w.elapsed() - start); break; }
            if w.elapsed() - start > 300.0 { r.worst_after_warmup = r.worst_after_warmup.max((w.pos - g.target).len()); }
        }
        r
    }

    #[test]
    fn the_old_guider_diverges_on_the_live_mount_and_the_new_one_holds_for_an_hour() {
        let (mut w, cal) = live_world(true);
        let mut old = Guider::new(w.pos, cal, live_params().legacy());
        let r = live_run(&mut w, &mut old, 1800.0);
        assert!(r.diverged_at.is_some_and(|t| t < 1800.0), "the old guider did not diverge in 30 minutes (longest pulse {:.2} s, {} pulses)", r.longest_pulse, r.pulses);
        assert!(r.longest_pulse > 0.75, "the old guider never sent a long pulse: {:.2} s", r.longest_pulse);

        let (mut w, cal) = live_world(true);
        let mut g = Guider::new(w.pos, cal, live_params());
        let r = live_run(&mut w, &mut g, 3600.0);
        assert!(r.diverged_at.is_none(), "the new guider stopped at {:?} s", r.diverged_at);
        assert_eq!(r.backoffs, 0, "the new guider needed a back-off on a healthy mount");
        assert!(r.longest_pulse <= MAX_GUIDE_PULSE_FAR.as_secs_f64() + 1e-6, "a pulse of {:.2} s", r.longest_pulse);
        assert!(r.pulses > 20, "{} pulses: it did not correct the drift", r.pulses);
        // the 12 px dead band stays the bound (the Dec action level is lower): the true error, with the 2 px wobble on top, stays near it
        assert!(r.worst_after_warmup < 15.0, "worst true error {:.1} px", r.worst_after_warmup);
    }

    #[test]
    fn declination_acts_at_half_the_dead_band_and_never_below_the_noise_floor_or_above_the_users_dead_band() {
        let p = |db: f64| GuideParams { deadband_px: db, ..GuideParams::default() }.dec_deadband();
        assert_eq!(p(12.0), 6.0);
        assert_eq!(p(8.0), 5.0, "the noise floor");
        assert_eq!(p(3.0), 3.0, "a dead band the user made smaller than the floor is theirs");
        assert_eq!(p(30.0), 15.0);
        assert_eq!(GuideParams { deadband_px: 12.0, ..GuideParams::default().planet() }.dec_deadband(), 12.0, "the planet keeps one dead band");
        assert_eq!(GuideParams { deadband_px: 12.0, ..GuideParams::default() }.legacy().dec_deadband(), 12.0);
    }

    #[test]
    fn one_wild_response_makes_the_guider_back_off_and_resume_and_three_stop_it() {
        // a flipped mount (reversed axes) and a Sun kicked 55 px away: the error keeps growing under the corrections
        let (mut w, cal) = live_world(false);
        let (p, q) = axis_dirs();
        let mut g = Guider::new(w.pos, cal, live_params());
        live_run(&mut w, &mut g, 240.0);
        assert!(!g.diverged());
        let mut model = DriftModel::default();
        let reverse = |w: &mut World| { w.axes = Some((p * -1.0, q * -1.0)); w.pos = w.pos + Vec2::new(30.0, 45.0); };
        let drive_until_backoff = |w: &mut World, g: &mut Guider, model: &mut DriftModel, secs: f64| -> Option<(f64, usize)> {
            let start = w.elapsed();
            while w.elapsed() - start < secs {
                let m = w.measured();
                if let Some(c) = g.step(w.now, m) { w.issue(c); }
                model.observe(w.now, m, g.applied());
                g.set_drift(model.drift());
                w.tick();
                let b = g.take_backoffs();
                if let Some(b) = b.first() { return Some((w.elapsed(), b.count)); }
                if g.diverged() { return None; }
            }
            None
        };
        reverse(&mut w);
        let (t_backoff, count) = drive_until_backoff(&mut w, &mut g, &mut model, 400.0).expect("no back-off on a mount that goes the wrong way");
        assert_eq!(count, 1);
        assert!(!g.diverged(), "the first divergence stopped the guider");
        // the mount is right again: during the pause nothing is sent, afterwards the guider resumes and brings the Sun back, and never stops
        w.axes = None;
        w.pos = w.pos - Vec2::new(0.0, 0.0);
        let mut pulses_in_pause = 0;
        while w.elapsed() - t_backoff < BACKOFF_PAUSE.as_secs_f64() - 0.5 {
            let m = w.measured();
            if g.step(w.now, m).is_some_and(|c| c != GuideCommand::STOP) { pulses_in_pause += 1; }
            w.tick();
        }
        assert_eq!(pulses_in_pause, 0, "pulses during the pause");
        assert!(g.in_backoff(w.now));
        let r = live_run(&mut w, &mut g, 900.0);
        assert!(r.diverged_at.is_none() && r.pulses > 3, "resumed: {:?} stop, {} pulses", r.diverged_at, r.pulses);
        assert!(r.longest_pulse <= MAX_GUIDE_PULSE_FAR.as_secs_f64() + 1e-6);
        assert!((w.pos - g.target).len() < 25.0, "the Sun is {:.0} px from the target", (w.pos - g.target).len());
        assert_eq!(g.axis_speed(1), live_params().speed, "the Dec speed was raised after a divergence");

        // three divergences within ten minutes stop it for good
        let (mut w, cal) = live_world(false);
        let mut g = Guider::new(w.pos, cal, live_params());
        let mut model = DriftModel::default();
        live_run(&mut w, &mut g, 240.0);
        w.axes = Some((p * -1.0, q * -1.0));
        let start = w.elapsed();
        let mut seen = 0;
        while w.elapsed() - start < 600.0 && !g.diverged() {
            w.pos = w.pos + Vec2::new(0.0, 0.0);
            if let Some((_, n)) = drive_until_backoff(&mut w, &mut g, &mut model, 600.0) { seen = n; reverse(&mut w); }
        }
        assert!(g.diverged(), "three divergences did not stop the guider (saw {seen} back-offs)");
        assert_eq!(seen, 2, "it should have backed off twice and stopped at the third");
        assert!(w.elapsed() - start < 600.0);
    }

    #[test]
    fn a_mount_whose_pulse_motion_arrives_late_does_not_make_the_guider_swing_and_a_stale_target_is_approached_in_short_steps() {
        // each Dec pulse moves the image twice as far as calibrated, the second half over the 6 s after the pulse
        let (mut w, cal) = live_world(false);
        w.tail = Some((1.0, 6.0));
        let (_, q) = axis_dirs();
        let mut g = Guider::new(w.pos, cal, live_params());
        // the Sun is 66 px off the hold target when guiding starts again (twelve minutes without guiding)
        w.pos = w.pos + q * 66.0;
        let (mut model, mut flips, mut last_sign, mut longest) = (DriftModel::default(), 0, 0.0f64, 0.0f64);
        let start = w.elapsed();
        let mut worst_late: f64 = 0.0;
        while w.elapsed() - start < 1500.0 {
            let m = w.measured();
            if let Some(c) = g.step(w.now, m) {
                if c.secondary != 0.0 {
                    if last_sign != 0.0 && c.secondary.signum() != last_sign { flips += 1; }
                    last_sign = c.secondary.signum();
                }
                if c != GuideCommand::STOP { longest = longest.max(g.pulse_remaining(w.now).map_or(0.0, |d| d.as_secs_f64())); }
                w.issue(c);
            }
            model.observe(w.now, m, g.applied());
            g.set_drift(model.drift());
            w.tick();
            assert!(!g.diverged(), "stopped at {:.0} s", w.elapsed() - start);
            if w.elapsed() - start > 600.0 { worst_late = worst_late.max((w.pos - g.target).len()); }
        }
        assert!(longest <= MAX_GUIDE_PULSE_FAR.as_secs_f64() + 1e-6, "a pulse of {longest:.2} s");
        assert!(flips <= 6, "{flips} reversals of the declination correction: it swings");
        assert!(worst_late < 20.0, "worst true error {worst_late:.1} px late in the run");
    }

    #[test]
    fn a_mount_that_answers_2_3_times_too_strongly_is_held_by_the_damped_loop_and_the_old_loop_swings() {
        let run = |params: GuideParams, secs: f64| {
            let (mut w, cal) = live_world(false);
            w.pps *= 2.3; // the mount answers 2.3 times the calibrated rate
            let mut g = Guider::new(w.pos, cal, params);
            let r = live_run(&mut w, &mut g, secs);
            (r, g)
        };
        let (r, g) = run(live_params(), 2400.0);
        assert!(r.diverged_at.is_none(), "the damped loop stopped at {:?} s", r.diverged_at);
        assert!(r.worst_after_warmup < 16.0, "worst true error {:.1} px", r.worst_after_warmup);
        let f = g.effective_rate_factor(1);
        assert!(f > 1.2, "the measured Dec rate factor is {f:.2}, expected near the bound of {}", RATE_BOUNDS.1);
        let (r, _) = run(live_params().legacy(), 1800.0);
        assert!(r.diverged_at.is_some() || r.worst_after_warmup > 30.0, "the old loop held (worst {:.1} px)", r.worst_after_warmup);
    }

    /// The simulators' Sun drifts at 0.2 to 0.25 px/s (12 to 15 px/min): the guider has to correct faster than that, with the drift model feeding it.
    #[test]
    fn a_steady_drift_of_a_quarter_pixel_a_second_is_held_within_6_px_for_10_minutes() {
        let mut w = World::new(Vec2::default(), 1.0);
        w.pps = 32.0;
        let cal = calibrate(&mut w);
        let (p, q) = axis_dirs();
        w.drift = p * 0.15 + q * 0.2;
        let mut g = Guider::new(w.pos, cal, GuideParams { deadband_px: 3.0, gain: 1.0, speed: 0.5, fast_speed: 0.8, ..GuideParams::default() });
        let (mut model, start, mut worst) = (DriftModel::default(), w.elapsed(), 0f64);
        while w.elapsed() - start < 600.0 {
            let m = w.measured();
            if let Some(c) = g.step(w.now, m) { w.issue(c); }
            model.observe(w.now, m, g.applied());
            g.set_drift(model.drift());
            w.tick();
            assert!(!g.diverged(), "stopped at {:.0} s", w.elapsed() - start);
            if w.elapsed() - start > 60.0 { worst = worst.max((w.pos - g.target).len()); }
        }
        assert!(worst < 6.0, "worst true error {worst:.1} px");
    }

    /// An offset left by a fault (112 px on 2026-12-15) is walked down by growing pulses and a shorter wait, not by one 400 ms pulse every 8 s.
    #[test]
    fn a_start_offset_of_100_px_is_walked_down_inside_the_dead_band_in_three_minutes_without_overshoot() {
        let mut w = World::new(Vec2::default(), 1.0);
        w.pps = 32.0;
        let cal = calibrate(&mut w);
        let (p, q) = axis_dirs();
        w.drift = p * 0.1 + q * 0.12;
        let mut g = Guider::new(w.pos, cal, GuideParams { deadband_px: 3.0, gain: 1.0, speed: 0.5, fast_speed: 0.8, ..GuideParams::default() });
        // the Sun sits 100 px away along the image's x and y mix
        w.pos = w.pos + Vec2::new(70.0, 71.0);
        let (mut model, start) = (DriftModel::default(), w.elapsed());
        let (mut inside_at, mut worst_other_way) = (None, 0f64);
        let start_err = w.pos - g.target;
        while w.elapsed() - start < 180.0 {
            let m = w.measured();
            if let Some(c) = g.step(w.now, m) { w.issue(c); }
            model.observe(w.now, m, g.applied());
            g.set_drift(model.drift());
            w.tick();
            assert!(!g.diverged(), "stopped at {:.0} s", w.elapsed() - start);
            let e = w.pos - g.target;
            if e.x * start_err.x + e.y * start_err.y < 0.0 { worst_other_way = worst_other_way.max(e.len()); }
            if inside_at.is_none() && e.len() < 3.0 { inside_at = Some(w.elapsed() - start); }
        }
        assert!(inside_at.is_some_and(|t| t < 180.0), "never within the dead band in 3 minutes (final {:.1} px)", (w.pos - g.target).len());
        assert!(worst_other_way < 20.0, "overshot to {worst_other_way:.1} px the other way");
    }

    /// One pulse that moves the image 10 times too far (the live ZWO fault) is a divergence: the guider backs off and recovers, it does not stop.
    #[test]
    fn a_stuck_pulse_that_moves_the_image_ten_times_too_far_makes_the_guider_back_off_and_recover() {
        let mut w = World::new(Vec2::default(), 1.0);
        w.pps = 32.0;
        let cal = calibrate(&mut w);
        let (p, q) = axis_dirs();
        w.drift = p * 0.05 + q * 0.1;
        let mut g = Guider::new(w.pos, cal, GuideParams { deadband_px: 6.0, gain: 1.0, speed: 0.5, fast_speed: 0.8, ..GuideParams::default() });
        let (mut model, start) = (DriftModel::default(), w.elapsed());
        let (mut backoffs, mut faulted, mut worst_late) = (0usize, false, 0f64);
        while w.elapsed() - start < 900.0 {
            let m = w.measured();
            if let Some(c) = g.step(w.now, m) {
                // the first Dec pulse after two minutes: the mount keeps moving, 10 times the pulse (and the wrong way: 5 times that again)
                if !faulted && w.elapsed() - start > 120.0 && c.secondary != 0.0 {
                    faulted = true;
                    let nominal = c.secondary * w.pps * g.pulse_remaining(w.now).map_or(0.4, |d| d.as_secs_f64());
                    w.pos = w.pos + q * (nominal * 9.0);
                }
                w.issue(c);
            }
            model.observe(w.now, m, g.applied());
            g.set_drift(model.drift());
            backoffs += g.take_backoffs().len();
            w.tick();
            assert!(!g.diverged(), "stopped for good at {:.0} s", w.elapsed() - start);
            if w.elapsed() - start > 600.0 { worst_late = worst_late.max((w.pos - g.target).len()); }
        }
        assert!(faulted, "the fault was never injected");
        assert!(backoffs <= 2, "{backoffs} back-offs");
        assert!(worst_late < 15.0, "worst true error {worst_late:.1} px late in the run");
    }
    // ---- issue #540: real-length pulses over USB, capped pulses over Bluetooth

    /// One guided run on a steady drift (px/s along the image's x and y mix), the drift model feeding the guider: (median error, 90th percentile,
    /// worst, the share of corrections above 0.4 s, diverged) over the last 15 of `mins` minutes.
    fn drift_run(params: GuideParams, drift: Vec2, mins: f64) -> (f64, f64, f64, f64, bool) {
        let mut w = World::new(Vec2::default(), 1.0);
        w.pps = 32.0;
        let cal = calibrate(&mut w);
        w.drift = drift;
        let mut g = Guider::new(w.pos, cal, params);
        let (mut model, start, mut errs) = (DriftModel::default(), w.elapsed(), Vec::new());
        let (mut long, mut all, mut diverged) = (0usize, 0usize, false);
        while w.elapsed() - start < mins * 60.0 {
            let m = w.measured();
            if let Some(c) = g.step(w.now, m) {
                if c != GuideCommand::STOP {
                    all += 1;
                    if g.pulse_remaining(w.now).is_some_and(|d| d > Duration::from_millis(450)) { long += 1; }
                }
                w.issue_for(c, g.pulse_remaining(w.now));
            }
            model.observe(w.now, m, g.applied());
            g.set_drift(model.drift());
            w.tick();
            diverged |= g.diverged();
            if w.elapsed() - start > (mins - 15.0) * 60.0 { errs.push((w.pos - g.target).len()); }
        }
        errs.sort_by(|a, b| a.total_cmp(b));
        (errs[errs.len() / 2], errs[errs.len() * 9 / 10], errs[errs.len() - 1], long as f64 / all.max(1) as f64, diverged)
    }

    fn sun_params() -> GuideParams { GuideParams { deadband_px: 3.0, gain: 1.0, speed: 0.5, fast_speed: 0.8, ..GuideParams::default() } }

    /// Drifts of 2 to 4 px/s (the Moon night of 2026-12-17 learned 1.9 px/s; the capped 0.4 s pulse, one judgement in 8 s, moves the image at most
    /// about 0.8 px/s by itself, the rest is the loop's speed raise): the capped guider sits further and further off and at 4 px/s stops on a
    /// divergence; the real-length one holds a clearly smaller error, never diverges, and does use pulses above the cap.
    #[test]
    fn real_length_pulses_keep_up_with_a_drift_the_capped_pulse_cannot() {
        let (p, q) = axis_dirs();
        for d in [2.0, 3.0, 4.0] {
            let drift = p * 0.3 + q * d;
            let (capped, real) = (drift_run(sun_params(), drift, 25.0), drift_run(sun_params().real_length(), drift, 25.0));
            eprintln!("drift {d} px/s: capped {capped:?}\n                real {real:?}");
            assert!(!real.4, "drift {d}: real-length pulses stopped on a divergence");
            assert!(real.0 < 0.75 * capped.0 && real.1 < 0.9 * capped.1, "drift {d}: median {:.1} px (p90 {:.1}) against {:.1} px ({:.1}) capped", real.0, real.1, capped.0, capped.1);
            assert!(real.1 < 26.0 && real.2 < 30.0, "drift {d}: p90 {:.1} px, worst {:.1} px", real.1, real.2);
            assert!(real.3 > 0.3, "drift {d}: few pulses were longer than the cap ({:.2})", real.3);
        }
    }

    /// A drift the capped guider already holds is held as well (the 2026-12-29 USB day: median 18 px, cap reached 44 percent of the time), no worse.
    #[test]
    fn real_length_pulses_hold_a_small_drift_as_well_as_the_capped_ones() {
        let (p, q) = axis_dirs();
        let drift = p * 0.1 + q * 0.25;
        let capped = drift_run(sun_params(), drift, 25.0);
        let real = drift_run(sun_params().real_length(), drift, 25.0);
        eprintln!("capped {capped:?}\nreal   {real:?}");
        assert!(real.2 < 8.0 && !real.4, "worst {:.1} px, diverged {}", real.2, real.4);
        assert!(real.0 <= capped.0 + 1.5, "median {:.1} px against {:.1} px capped", real.0, capped.0);
    }

    /// A mount that answers a long pulse 2.5 times too far (the Bluetooth finding) is not made worse by the setting when it is left off: the
    /// default keeps the 0.4 s cap, and only `real_length()` (the engine applies it on USB alone) lengthens it.
    #[test]
    fn the_default_parameters_keep_the_short_cap() {
        let d = GuideParams::default();
        assert_eq!((d.pulse_cap, d.pulse_cap_far, d.real_pulses), (MAX_GUIDE_PULSE, MAX_GUIDE_PULSE_FAR, false));
        let r = d.real_length();
        assert!(r.pulse_cap > Duration::from_secs(2) && r.pulse_cap_far >= r.pulse_cap && r.max_pulse >= r.pulse_cap_far);
        // a real-length correction longer than one command is sent as commands of at most 2.5 s, back to back: the mount ends each one itself at 3 s
        let mut w = World::new(Vec2::default(), 0.0);
        w.pps = 32.0;
        let cal = calibrate(&mut w);
        let (_, q) = axis_dirs();
        let mut g = Guider::new(w.pos - q * 120.0, cal, sun_params().real_length());
        let mut longest = Duration::ZERO;
        let start = w.elapsed();
        while w.elapsed() - start < 60.0 {
            let m = w.measured();
            if let Some(c) = g.step(w.now, m) {
                if c != GuideCommand::STOP { longest = longest.max(g.pulse_remaining(w.now).unwrap_or_default()); }
                w.issue_for(c, g.pulse_remaining(w.now));
            }
            w.tick();
        }
        assert!(longest <= MAX_PULSE_CHUNK, "a command of {longest:?} is longer than the re-issue interval");
        assert!(longest > Duration::from_millis(500), "no long pulse was sent ({longest:?})");
    }

    // ---- issue #541: the steady Dec drift and the polar alignment advice

    /// The Sun of 2026-12-15: about 7.4 px/min along Dec and almost nothing along RA. The guider learns it (`DriftModel`); the readout is that
    /// number along the declination axis, and the advice comes only after it stays over the threshold for five minutes.
    #[test]
    fn a_steady_dec_drift_is_read_out_and_advised_on_only_after_five_minutes() {
        let mut w = World::new(Vec2::default(), 1.0);
        w.pps = 32.0;
        let cal = calibrate(&mut w);
        let (p, q) = axis_dirs();
        w.drift = p * (0.3 / 60.0) + q * (7.4 / 60.0);
        let mut g = Guider::new(w.pos, cal, sun_params());
        let (mut model, mut watch, start) = (DriftModel::default(), PolarWatch::default(), w.elapsed());
        let (mut first_reading, mut advice_at, mut readings) = (None, None, Vec::new());
        while w.elapsed() - start < 900.0 {
            let m = w.measured();
            if let Some(c) = g.step(w.now, m) { w.issue_for(c, g.pulse_remaining(w.now)); }
            model.observe(w.now, m, g.applied());
            g.set_drift(model.drift());
            let dec = dec_drift_px_per_min(&cal, model.drift());
            if let Some(v) = dec { readings.push(v); first_reading.get_or_insert(w.elapsed() - start); }
            if watch.observe(w.now, dec, POLAR_DRIFT_MIN_PX_PER_MIN) { advice_at.get_or_insert(w.elapsed() - start); }
            w.tick();
        }
        let last = *readings.last().expect("no reading");
        assert!((last.abs() - 7.4).abs() < 1.5, "the readout says {last:.1} px/min for a drift of 7.4 px/min");
        assert!(first_reading.is_some_and(|t| t < 120.0), "first reading at {first_reading:?} s");
        let at = advice_at.expect("no advice on a steady 7.4 px/min");
        let t0 = first_reading.unwrap();
        assert!(at >= t0 + POLAR_ADVICE_AFTER.as_secs_f64() - 1.0, "advice at {at:.0} s, five minutes after the first reading at {t0:.0} s were not over");
    }

    /// No advice for a small drift, for a brief one, or when the sign keeps changing (a wander is not a polar error), and it goes away when the drift does.
    #[test]
    fn no_polar_advice_for_a_small_brief_or_wandering_drift() {
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        let th = POLAR_DRIFT_MIN_PX_PER_MIN;
        let mut small = PolarWatch::default();
        assert!((0..1200).step_by(10).all(|s| !small.observe(at(s), Some(th * 0.6), th)), "advice on a drift under the threshold");
        let mut brief = PolarWatch::default();
        assert!((0..290).step_by(10).all(|s| !brief.observe(at(s), Some(th * 3.0), th)), "advice before five minutes");
        assert!(!brief.observe(at(300), Some(th * 0.2), th) && !brief.observe(at(310), Some(th * 3.0), th), "a break must start the count again");
        assert!(!brief.observe(at(600), Some(th * 3.0), th) && brief.observe(at(610), Some(th * 3.0), th));
        let mut wander = PolarWatch::default();
        assert!((0..1200).step_by(10).all(|s| !wander.observe(at(s), Some(if (s / 100) % 2 == 0 { th * 3.0 } else { -th * 3.0 }), th)), "advice on a drift that changes sign");
        // no reading (no drift learned yet) clears it; a drift that fades below 70 percent of the threshold ends it, one just under the threshold does not flicker it
        let mut w = PolarWatch::default();
        assert!((0..=300).step_by(10).map(|s| w.observe(at(s), Some(th * 2.0), th)).last().unwrap());
        assert!(w.observe(at(400), Some(th * 0.9), th), "flickered off just under the threshold");
        assert!(!w.observe(at(410), Some(th * 0.5), th));
        assert!(!w.observe(at(420), None, th));
    }

    // ---- the Moon with a Barlow, 2026-12-19/20: drift, a Dec axis with play, a limb that slides along the edge

    /// 3008 px frame, the optics predict 180 px for a 4 s move at 0.5x (90 px/s at 1x), 5.5 px/s of drift along Dec, 50 px of play on Dec
    /// (the last move of Dec was the other way), 4.6 px of seeing and a position along Dec that scatters by about 12 px (the limb's tangent).
    fn moon_field() -> CalField { CalField { width: 3008.0, height: 3008.0, radius: Some(6042.0), px_per_sec_1x: Some(90.0), edge_margin: 240.0 } }
    fn moon_world() -> World {
        let (_, q) = axis_dirs();
        let mut w = World::new(q * 5.5, 8.0);
        w.pps = 90.0;
        w.pos = Vec2::new(1504.0, 1504.0);
        w.backlash = 50.0;
        w.backlash_axis = Some(1);
        w.dir_last[1] = -1.0;
        w.edge = Some((q, 20.0));
        w
    }
    fn moon_calibrator() -> Calibrator {
        let mut c = Calibrator::for_field(moon_field());
        c.moon = true;
        c
    }

    #[test]
    fn a_moon_calibration_through_drift_play_and_edge_noise_passes_where_the_old_rule_refused_it() {
        let mut w = moon_world();
        let (cal, c, _) = calibrate_with(&mut w, moon_calibrator());
        let rep = c.report();
        let cal = cal.unwrap_or_else(|e| panic!("{e} {rep:?}"));
        // what the old rule saw: the raw return against the smaller move is far beyond the limit
        let smaller = rep.moved_px[0].min(rep.moved_px[1]);
        assert!(rep.residual_px.unwrap() / smaller > CAL_MAX_RESIDUAL_FRACTION, "the old rule would have accepted this: {rep:?}");
        assert!(rep.residual_fraction.unwrap() < CAL_MAX_RESIDUAL_FRACTION, "{rep:?}");
        let d = rep.drift_px_s.expect("drift measured");
        assert!((d - 5.5).abs() < 2.5, "drift {d}");
        // the rates are the mount's (90 px/s at 1x on both axes), the play left out of Dec by the line fit
        assert!((cal.rate[0] - 90.0).abs() < 12.0 && (cal.rate[1] - 90.0).abs() < 18.0, "{:?}", cal.rate);
        assert_eq!(c.attempt(), 1);
    }

    #[test]
    fn the_moon_line_fit_gives_dec_its_true_rate_where_end_minus_start_under_measures_it() {
        let mut w = World::new(Vec2::default(), 1.0);
        w.pps = 90.0;
        w.pos = Vec2::new(1504.0, 1504.0);
        w.backlash = 50.0;
        w.backlash_axis = Some(1);
        w.dir_last[1] = -1.0;
        let (cal_old, _, _) = calibrate_with(&mut w, Calibrator::for_field(moon_field()));
        let cal_old = cal_old.unwrap();
        let mut w2 = World::new(Vec2::default(), 1.0);
        w2.pps = 90.0;
        w2.pos = Vec2::new(1504.0, 1504.0);
        w2.backlash = 50.0;
        w2.backlash_axis = Some(1);
        w2.dir_last[1] = -1.0;
        let (cal_new, _, _) = calibrate_with(&mut w2, moon_calibrator());
        let cal_new = cal_new.unwrap();
        assert!(cal_old.rate[1] < 0.8 * 90.0, "end minus start: {:?}", cal_old.rate);
        assert!(cal_new.rate[1] > 0.9 * 90.0 && cal_new.rate[1] < 1.1 * 90.0, "line fit: {:?}", cal_new.rate);
    }

    fn play_world(play: f64, jitter: f64) -> World {
        let mut w = World::new(Vec2::default(), jitter);
        w.pps = 90.0;
        w.pos = Vec2::new(1504.0, 1504.0);
        w.backlash = play;
        w.backlash_axis = Some(1);
        w.dir_last[1] = -1.0;
        w
    }

    #[test]
    fn the_moon_clears_dec_backlash_before_measuring_and_measures_better_than_without() {
        let (_, q) = axis_dirs();
        let mut with = moon_world();
        let (cal, c, _) = calibrate_with(&mut with, moon_calibrator());
        let (rep, cal) = (c.report(), cal.unwrap_or_else(|e| panic!("{e}")));
        let mut without = moon_world();
        let mut c0 = moon_calibrator();
        c0.clear_backlash = false;
        let (cal0, c0, _) = calibrate_with(&mut without, c0);
        let (rep0, cal0) = (c0.report(), cal0.unwrap_or_else(|e| panic!("{e}")));
        assert_eq!(rep.backlash_clear_ms, 2000, "{rep:?}");
        assert_eq!(rep0.backlash_clear_ms, 0);
        let play = rep.backlash_px.expect("play estimated");
        assert!((play - 50.0).abs() < 25.0, "play {play}");
        // the true move of Dec is 180 px: the end-minus-start of the measured move is now whole, and so is the rate
        assert!((rep.moved_px[1] - 180.0).abs() < 30.0, "{rep:?}");
        assert!(rep0.moved_px[1] < 150.0, "{rep0:?}");
        assert!((cal.rate[1] - 90.0).abs() <= (cal0.rate[1] - 90.0).abs(), "{:?} {:?}", cal.rate, cal0.rate);
        assert!((cal.rate[1] - 90.0).abs() < 12.0 && (cal.rate[0] - 90.0).abs() < 12.0, "{:?}", cal.rate);
        // the direction is Dec's
        assert!(cal.secondary_dir.x * q.x + cal.secondary_dir.y * q.y > 0.95, "{:?}", cal.secondary_dir);
        // the mount is back where it began: the clearing move was taken back too
        assert!(rep.returned && rep.residual_fraction.unwrap() < CAL_MAX_RESIDUAL_FRACTION, "{rep:?}");
        assert_eq!(c.attempt(), 1);
    }

    #[test]
    fn clearing_the_backlash_harms_no_world_and_is_right_for_any_play_up_to_three_clearing_lengths() {
        // clearing move: 2 s at 0.5x = 90 px; play 0 to 270 px
        let (_, q) = axis_dirs();
        for play in [0.0, 10.0, 30.0, 50.0, 90.0, 140.0, 200.0, 270.0] {
            let mut w = play_world(play, 1.0);
            let (cal, c, _) = calibrate_with(&mut w, moon_calibrator());
            let rep = c.report();
            // 2 s on the first attempt, half the longer move on a retry
            assert!(rep.backlash_clear_ms == 2000 || (c.attempt() > 1 && rep.backlash_clear_ms > 2000), "play {play}: {rep:?}");
            let mut w0 = play_world(play, 1.0);
            let mut c0 = moon_calibrator();
            c0.clear_backlash = false;
            let (cal0, _, _) = calibrate_with(&mut w0, c0);
            if let Ok(cal) = &cal {
                assert!(cal.secondary_dir.x * q.x + cal.secondary_dir.y * q.y > 0.95, "play {play}: {:?}", cal.secondary_dir);
                assert!(cal.rate[1] < 1.1 * 90.0, "play {play}: {:?}", cal.rate);
                // beyond one clearing move the slack that is left still costs the measurement, as it did before (the old moves retry longer); not harmed up to it
                if let (true, Ok(cal0)) = (play <= 90.0, &cal0) { assert!((cal.rate[1] - 90.0).abs() <= (cal0.rate[1] - 90.0).abs() + 3.0, "play {play}: {:?} against {:?}", cal.rate, cal0.rate); }
                // play up to one clearing move leaves nothing for the measurement to lose
                if play <= 80.0 { assert!((cal.rate[1] - 90.0).abs() < 8.0, "play {play}: {:?}", cal.rate); }
            }
            // a world with no play: no estimate of any, and it is accepted as before
            if play == 0.0 { assert!(cal.is_ok() && rep.backlash_px.unwrap() < 8.0, "{rep:?}"); }
        }
    }

    #[test]
    fn the_sun_and_a_planet_send_no_clearing_move_and_the_moon_skips_it_where_there_is_no_room() {
        let mut w = play_world(50.0, 1.0);
        let (_, c, _) = calibrate_with(&mut w, Calibrator::for_field(moon_field()));
        assert_eq!(c.report().backlash_clear_ms, 0);
        assert!(c.report().backlash_skipped.is_none());
        // the Moon near the frame edge: no room, said so, the old moves
        let mut w = play_world(50.0, 1.0);
        w.pos = Vec2::new(1504.0, 300.0);
        let (_, c, _) = calibrate_with(&mut w, moon_calibrator());
        assert_eq!(c.report().backlash_clear_ms, 0);
        assert_eq!(c.report().backlash_skipped, Some("no room in the field for it"));
    }

    #[test]
    fn a_calibration_in_which_the_picture_really_moves_too_little_still_says_so() {
        let mut w = moon_world();
        w.pps = 0.3; // 0.6 px in 4 s, 2.4 px in 16 s
        w.edge = None;
        w.jitter = 0.2;
        let (cal, c, _) = calibrate_with(&mut w, moon_calibrator());
        assert!(cal.is_err());
        assert!(matches!(c.failure(), Some(CalFailure::TooLittle { attempts: 3, .. })), "{:?}", c.failure());
    }

    #[test]
    fn a_move_far_beyond_the_optics_or_dec_far_beyond_ra_stops_the_moon_calibration_at_once() {
        // the tracker slid: Dec moved the picture 3 times too far (the 2353 and 2541 px of the night)
        let mut w = moon_world();
        w.edge = None;
        w.drift = Vec2::default();
        let (p, q) = axis_dirs();
        w.axes = Some((p, q * 3.0));
        w.backlash = 0.0;
        let (cal, mut c, _) = calibrate_with(&mut w, moon_calibrator());
        let why = cal.expect_err("accepted");
        assert!(matches!(c.cause(), Some(CalCause::MoveTooBig { axis: 2, .. })), "{:?} {why}", c.cause());
        assert!(why.contains("did not follow one feature") && why.contains("Anchor"), "{why}");
        assert_eq!(c.attempt(), 1);
        assert!(c.take_events().iter().all(|e| !matches!(e, CalEvent::Retry { .. })));
        assert!(c.report().returned, "the target is brought back");
        // with no prediction (no optics) the ratio of the axes says the same
        let mut w = World::new(Vec2::default(), 0.5);
        w.axes = Some((p, q * 2.5));
        let mut c = Calibrator::new();
        c.moon = true;
        let (cal, c, _) = calibrate_with(&mut w, c);
        assert!(cal.is_err());
        assert!(matches!(c.cause(), Some(CalCause::AxisRatio { .. })), "{:?}", c.cause());
        // the Sun is not judged by this rule
        let mut w = World::new(Vec2::default(), 0.5);
        w.axes = Some((p, q * 2.5));
        let (cal, c, _) = calibrate_with(&mut w, Calibrator::new());
        assert!(cal.is_ok() && c.cause().is_none());
    }

    #[test]
    fn a_failed_return_with_big_moves_against_small_scatter_does_not_try_a_longer_move_on_the_moon() {
        // the sky runs away at 1.2 px/s (under what is subtracted): on the Moon a longer move is not tried when the move was 100 times the scatter
        let make = || { let mut w = World::new(Vec2::new(1.2, 0.0), 0.5); w.pps = 20.0; w };
        let field = CalField { width: 6000.0, height: 4000.0, radius: None, px_per_sec_1x: None, edge_margin: 0.0 };
        let mut c = Calibrator::for_field(field);
        c.moon = true;
        let (cal, mut c, _) = calibrate_with(&mut make(), c);
        assert!(cal.expect_err("accepted").contains("not steady enough"));
        assert_eq!(c.attempt(), 1);
        assert!(matches!(c.failure(), Some(CalFailure::Residual { attempts: 1, no_retry: Some(CalNoRetry::SteadyMove { .. }), .. })), "{:?}", c.failure());
        assert!(c.take_events().iter().all(|e| !matches!(e, CalEvent::Retry { .. })));
    }

    /// A constant drift, whatever it is, changes neither the calibrated rates nor the axis directions (Sun and Moon).
    #[test]
    fn a_constant_drift_leaves_the_calibrated_rates_and_directions_unchanged() {
        let calibrated = |drift: Vec2, moon: bool| {
            let mut w = World::new(drift, 0.5);
            w.pps = 40.0;
            let mut c = Calibrator::new();
            c.moon = moon;
            let (cal, c, _) = calibrate_with(&mut w, c);
            (cal.unwrap_or_else(|e| panic!("drift {drift:?} moon {moon}: {e}")), c.report())
        };
        for moon in [false, true] {
            let (base, _) = calibrated(Vec2::default(), moon);
            for d in [Vec2::new(0.0, 3.0), Vec2::new(-4.0, 0.0), Vec2::new(3.0, -5.5), Vec2::new(-2.5, -2.5), Vec2::new(0.0, 6.0)] {
                let (cal, rep) = calibrated(d, moon);
                assert!(rep.drift_px_s.is_some(), "drift {d:?} not seen: {rep:?}");
                for i in 0..2 { assert!((cal.rate[i] - base.rate[i]).abs() < 0.03 * base.rate[i], "drift {d:?} moon {moon}: {:?} against {:?}", cal.rate, base.rate); }
                assert!((cal.primary_dir - base.primary_dir).len() < 0.03 && (cal.secondary_dir - base.secondary_dir).len() < 0.03, "drift {d:?}");
            }
        }
    }

    #[test]
    fn a_drift_under_the_threshold_is_left_alone_so_the_sun_and_planets_calibrate_as_before() {
        for d in [Vec2::default(), TRACKING_DRIFT, Vec2::new(0.0, 1.2), Vec2::new(0.0, 1.5)] {
            let mut w = World::new(d, 0.5);
            let (_, c, _) = calibrate_with(&mut w, Calibrator::new());
            let rep = c.report();
            assert!(rep.drift_px_s.is_none() && rep.residual_corrected_px.is_none(), "{d:?}: {rep:?}");
        }
    }


    // ---- the large-error centring mode (the flip of 2026-12-22) ----

    /// The owner's guide settings on 2026-12-22 and an AM3-like rate (about 17.4 px/s at 1x sidereal, 0.79 arcsec/px).
    fn flip_params() -> GuideParams {
        GuideParams { window: Duration::from_secs(34), deadband_px: 28.0, gain: 0.2, speed: 0.5, fast_speed: 0.8, fast_above_px: 120.0, ..GuideParams::default() }
    }

    /// A world calibrated on the first side, then turned over by a flip: the picture turns half a revolution, and the declination command
    /// reverses with the pier (`dec_follows_pier`, the AM3) or not. The calibration is the app's own turn-over of the measured one.
    fn flipped_world(dec_follows_pier: bool) -> (World, Calibration) {
        let mut w = World::new(Vec2::new(0.05, -0.03), 2.0);
        w.pps = 17.4;
        let cal = calibrate(&mut w);
        let (p, q) = axis_dirs();
        w.axes = Some((p * -1.0, if dec_follows_pier { q } else { q * -1.0 }));
        (w, crate::flip::flipped_calibration(&cal, dec_follows_pier).unwrap())
    }

    struct CentreRun { under_fast_at: Option<f64>, worst_past_target: f64, worst_len: f64, wrong_way: bool, diverged: bool, final_len: f64, events: Vec<CentreEvent>, commands_after_stop: usize }

    fn centre_run(w: &mut World, g: &mut Guider, secs: f64) -> CentreRun {
        let start_err = w.pos - g.target;
        let start = w.elapsed();
        let mut r = CentreRun { under_fast_at: None, worst_past_target: 0.0, worst_len: 0.0, wrong_way: false, diverged: false, final_len: 0.0, events: vec![], commands_after_stop: 0 };
        while w.elapsed() - start < secs {
            let m = w.measured();
            if let Some(c) = g.step(w.now, m) {
                if r.wrong_way && c != GuideCommand::STOP { r.commands_after_stop += 1; }
                w.issue_for(c, g.pulse_remaining(w.now));
            }
            r.events.extend(g.take_centre_events());
            w.tick();
            if g.wrong_way() { r.wrong_way = true; }
            if g.diverged() { r.diverged = true; break; }
            let e = w.pos - g.target;
            r.worst_len = r.worst_len.max(e.len());
            let along = (e.x * start_err.x + e.y * start_err.y) / start_err.len();
            if along < 0.0 { r.worst_past_target = r.worst_past_target.max(-along); }
            if r.under_fast_at.is_none() && e.len() < 120.0 { r.under_fast_at = Some(w.elapsed() - start); }
        }
        r.final_len = (w.pos - g.target).len();
        r
    }

    #[test]
    fn a_target_1200_px_off_on_both_axes_is_centred_in_minutes_on_both_pier_sides_without_overshoot() {
        for follows in [true, false] {
            for (sa, sb) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                let (mut w, cal) = flipped_world(follows);
                let target = w.pos;
                let (p, q) = w.axes.unwrap();
                w.pos = w.pos + p * (1200.0 * sa) + q * (1200.0 * sb);
                let mut g = Guider::new(target, cal, flip_params()).with_centring(300.0);
                let r = centre_run(&mut w, &mut g, 600.0);
                let tag = format!("dec follows the pier: {follows}, signs ({sa}, {sb})");
                assert!(!r.wrong_way && !r.diverged, "{tag}: stopped ({:?})", r.events.last());
                // 2 x 1200 px at 0.8 x 17.4 px/s is about 170 s of pulses; the guider of 2026-12-22 walked 2.3 px/s (about 17 minutes)
                assert!(r.under_fast_at.is_some_and(|t| t < 260.0), "{tag}: under 120 px only at {:?} s", r.under_fast_at);
                assert!(r.worst_past_target < 120.0, "{tag}: overshot {:.0} px past the target", r.worst_past_target);
                assert!(r.worst_len < 1200.0 * 2f64.sqrt() + 30.0, "{tag}: the error grew to {:.0} px", r.worst_len);
                assert!(r.events.iter().any(|e| matches!(e, CentreEvent::Done { .. })), "{tag}: no hand-over: {:?}", r.events);
                // normal guiding then holds it inside the dead band area
                assert!(r.final_len < 2.0 * 28.0, "{tag}: {:.0} px off at the end", r.final_len);
            }
        }
    }

    #[test]
    fn the_centring_moves_give_the_calibration_of_the_new_side() {
        for follows in [true, false] {
            for (sa, sb) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                let (mut w, cal) = flipped_world(follows);
                w.pps = 17.4 * 1.45; // the RA holds of 2026-12-23 ran 1.45 times the turned-over rate
                let target = w.pos;
                let (p, q) = w.axes.unwrap();
                w.pos = w.pos + p * (1600.0 * sa) + q * (500.0 * sb);
                let mut g = Guider::new(target, cal, flip_params()).with_centring(300.0);
                assert!(g.centring_calibration().is_none(), "nothing measured yet");
                let r = centre_run(&mut w, &mut g, 500.0);
                let got = g.centring_calibration().unwrap_or_else(|| panic!("follows {follows} ({sa}, {sb}): no calibration from {:?}", r.events));
                assert!((got.primary_dir - p).len() < 0.1 && (got.secondary_dir - q).len() < 0.1, "{got:?} against {p:?} {q:?}");
                assert!((got.rate[0] / w.pps - 1.0).abs() < 0.1 && (got.rate[1] / w.pps - 1.0).abs() < 0.15, "{:?} against {}", got.rate, w.pps);
            }
        }
    }

    #[test]
    fn no_calibration_is_taken_from_a_centring_that_measured_one_axis_or_went_wrong() {
        let (mut w, cal) = flipped_world(true);
        let target = w.pos;
        let (p, _) = w.axes.unwrap();
        w.pos = w.pos + p * 1200.0;
        let mut g = Guider::new(target, cal, flip_params()).with_centring(300.0);
        centre_run(&mut w, &mut g, 400.0);
        assert!(g.centring_calibration().is_none(), "the declination axis was never measured");
        // and a wrong turn-over, which the wrong-way guard stops
        let (mut w, _) = flipped_world(true);
        let (_, wrong) = flipped_world(false);
        let target = w.pos;
        let (p, q) = w.axes.unwrap();
        w.pos = w.pos + p * 900.0 + q * 400.0;
        let mut g = Guider::new(target, wrong, flip_params()).with_centring(300.0);
        let r = centre_run(&mut w, &mut g, 200.0);
        assert!(r.wrong_way && g.centring_calibration().is_none());
    }

    #[test]
    fn a_first_try_can_be_made_longer() {
        let mut c = Calibrator::new();
        c.at_least(Duration::from_secs(8));
        assert_eq!(c.move_time, Duration::from_secs(8));
        c.at_least(Duration::from_secs(2));
        assert_eq!(c.move_time, Duration::from_secs(8), "never shortened");
        let mut w = World::new(Vec2::default(), 0.3);
        let (cal, c, _) = calibrate_with(&mut w, c);
        assert!(cal.is_ok(), "{cal:?}");
        assert_eq!(c.report().secs, [8.0, 8.0]);
        // a fine plate scale: 4 s already moves 80 px, so the longer try stops at 100 px (5 s)
        let mut c = Calibrator::for_field(CalField { width: 1936.0, height: 1096.0, radius: Some(1200.0), px_per_sec_1x: Some(40.0), edge_margin: 0.0 });
        c.at_least(Duration::from_secs(8));
        assert!((c.move_time.as_secs_f64() - 5.0).abs() < 1e-6, "{:?}", c.move_time);
    }

    #[test]
    fn the_real_flip_error_of_2026_12_22_is_walked_back_about_six_times_faster() {
        // 1217 px along the declination axis, the AM3's rate; the old loop for comparison
        let run = |centring: bool| {
            let (mut w, cal) = flipped_world(true);
            let target = w.pos;
            let (_, q) = w.axes.unwrap();
            w.pos = w.pos + q * 1217.0;
            let g0 = Guider::new(target, cal, flip_params());
            let mut g = if centring { g0.with_centring(300.0) } else { g0 };
            centre_run(&mut w, &mut g, 900.0)
        };
        let fast = run(true);
        let slow = run(false);
        let (tf, ts) = (fast.under_fast_at.expect("the centring never got under 120 px"), slow.under_fast_at.unwrap_or(900.0));
        assert!(tf < 150.0, "the centring took {tf:.0} s");
        assert!(ts > 4.0 * tf, "old {ts:.0} s against new {tf:.0} s");
        assert!(fast.worst_past_target < 120.0, "overshot {:.0} px", fast.worst_past_target);
    }

    #[test]
    fn a_centring_move_that_goes_the_wrong_way_stops_the_guider_before_it_drives_the_target_away() {
        // the calibration says the declination command did not reverse with the pier, the mount says it did: the turn-over is wrong for Dec
        for dec_err in [622.0, -622.0] {
            let (mut w, _) = flipped_world(true);
            let (wrong, _) = { let (w2, c2) = flipped_world(false); (c2, w2) };
            let target = w.pos;
            let (_, q) = w.axes.unwrap();
            w.pos = w.pos + q * dec_err;
            let mut g = Guider::new(target, wrong, flip_params()).with_centring(300.0);
            let r = centre_run(&mut w, &mut g, 120.0);
            assert!(r.wrong_way, "no wrong-way stop: {:?}", r.events);
            assert!(r.events.iter().any(|e| matches!(e, CentreEvent::WrongWay { axis: 2, .. })), "{:?}", r.events);
            assert_eq!(r.commands_after_stop, 0, "pulses after the stop");
            // the probe is short: the target went at most about one probe (2 s at 0.8 x 17.4 px/s = 28 px) further away
            assert!(r.worst_len < 622.0 + 100.0, "the target was driven to {:.0} px", r.worst_len);
        }
    }

    #[test]
    fn centring_is_off_unless_asked_and_does_not_start_below_its_threshold() {
        let (mut w, cal) = flipped_world(true);
        let target = w.pos;
        let (p, _) = w.axes.unwrap();
        w.pos = w.pos + p * 200.0;
        let mut g = Guider::new(target, cal, flip_params()).with_centring(300.0);
        let r = centre_run(&mut w, &mut g, 60.0);
        assert!(r.events.is_empty(), "{:?}", r.events);
        let (mut w, cal) = flipped_world(true);
        let target = w.pos;
        w.pos = w.pos + p * 1000.0;
        let mut g = Guider::new(target, cal, flip_params());
        let r = centre_run(&mut w, &mut g, 30.0);
        assert!(r.events.is_empty(), "{:?}", r.events);
    }

    #[test]
    fn after_the_hand_over_the_framing_is_held_as_steadily_as_by_the_plain_guider() {
        // the same world and the same 10 minutes after the target is back: the guider that centred holds the dead band like one that never had to
        let hold = |g: &mut Guider, w: &mut World| {
            let (mut worst, mut reversals, mut last) = (0f64, 0u32, 0f64);
            let start = w.elapsed();
            while w.elapsed() - start < 600.0 {
                let m = w.measured();
                if let Some(c) = g.step(w.now, m) {
                    if c != GuideCommand::STOP {
                        let s = (c.primary + c.secondary).signum();
                        if last != 0.0 && s != last { reversals += 1; }
                        last = s;
                    }
                    w.issue_for(c, g.pulse_remaining(w.now));
                }
                w.tick();
                assert!(!g.diverged() && !g.wrong_way());
                worst = worst.max((w.pos - g.target).len());
            }
            (worst, reversals)
        };
        let (mut w, cal) = flipped_world(true);
        let target = w.pos;
        let (p, q) = w.axes.unwrap();
        w.pos = w.pos + p * 800.0 - q * 700.0;
        let mut g = Guider::new(target, cal, flip_params()).with_centring(300.0);
        let r = centre_run(&mut w, &mut g, 240.0);
        assert!(r.events.iter().any(|e| matches!(e, CentreEvent::Done { .. })), "{:?}", r.events);
        assert!(r.final_len < 2.0 * 28.0, "{:.0} px at the hand-over", r.final_len);
        let (worst_c, rev_c) = hold(&mut g, &mut w);
        let (mut w2, cal2) = flipped_world(true);
        let mut plain = Guider::new(w2.pos, cal2, flip_params());
        let (worst_p, rev_p) = hold(&mut plain, &mut w2);
        assert!(worst_c < worst_p + 10.0 && worst_c < 2.0 * 28.0, "after centring {worst_c:.1} px, plain {worst_p:.1} px");
        assert!(rev_c <= rev_p + 2, "after centring {rev_c} reversals, plain {rev_p}");
    }

    #[test]
    fn the_centring_on_the_2026_12_15_mount_either_converges_or_stops_it_never_drives_the_target_away() {
        // the live AM3 of 2026-12-15: Dec pulses over 0.75 s moved the picture three times too far the wrong way (the pulse that did not end)
        let (mut w, cal) = live_world(true);
        let target = w.pos;
        let (_, q) = axis_dirs();
        w.pos = w.pos + q * 600.0;
        let mut g = Guider::new(target, cal, live_params()).with_centring(300.0);
        let r = centre_run(&mut w, &mut g, 300.0);
        assert!(r.wrong_way || r.final_len < 120.0, "neither stopped nor centred: {:.0} px, {:?}", r.final_len, r.events);
        // at worst the probe (2 s at 0.8 x 32 px/s = 51 px) went four times its length the wrong way before the move was judged
        assert!(r.worst_len < 600.0 + 4.0 * 51.0 + 30.0, "driven to {:.0} px", r.worst_len);
        assert_eq!(r.commands_after_stop, 0);
    }
}

