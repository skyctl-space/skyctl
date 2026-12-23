//! The trend and divergence watchdog of the star guider (slice G1b of docs/project/deep-sky/guiding-sources.md, sections 5.2, 5.4 and 6).
//!
//! It reads one [`FrameObs`] per guide frame and returns typed [`GuideEvent`]s. Pure: time is passed in, nothing is sent, nothing is
//! logged; what the engine does with an event (the notice, the frame tag, `guiding_diverged`'s stop) is its later wiring, and the keys here
//! ([`GuideEventKind::key`]) are the names of the design's classes. Six of them are **proposed** and exist as data only until the
//! error-handling table takes them in: `guide_camera_lost`, `guide_source_unusable`, `guide_rms_high`, `guide_snr_falling`,
//! `guide_mass_changed`, `guide_calibration_invalid`; `guide_stars_lost`, `guide_star_replaced`, `guide_stars_back` and `guiding_diverged`
//! are the design's own. The tag `guide_suspect` joins `unguided` as a [`FrameTag`].
//!
//! Every condition raises its event once (on the rising edge) and clears below a lower limit (hysteresis), so a number that hovers at a
//! threshold does not chatter. Conditions over a window need the window to be full of measured frames, and they pause while a dither settles
//! ([`StarWatch::set_settling`]): the dither's own jump is not an error. Unverified on real nights: the thresholds are first guesses.

use crate::starguide::Measurement;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GuideEventKind {
    /// No star for the time (guide camera) or the frames (main camera) the rule gives. The run keeps exposing, frames tagged `unguided`.
    StarsLost,
    /// The primary star was replaced by a secondary.
    StarReplaced,
    /// Stars again, for a few frames in a row.
    StarsBack,
    /// The guide camera stopped answering (the engine's detection; proposed).
    CameraLost,
    /// The source asked for is missing at the start (proposed).
    SourceUnusable,
    /// The error is growing and large: `guiding_diverged`.
    Diverging,
    /// The RMS error over the window is above the limit (proposed).
    RmsHigh,
    /// The stars' signal-to-noise ratio fell over the window (proposed).
    SnrFalling,
    /// The star's mass changed over the window: cloud, a rising Moon, a loose focus (proposed).
    MassChanged,
    /// The calibration no longer fits: a rotator turned the camera (proposed).
    CalibrationInvalid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Info,
    Warning,
}

impl GuideEventKind {
    /// The event's name, as in error-handling.md and the events file.
    pub fn key(self) -> &'static str {
        match self {
            GuideEventKind::StarsLost => "guide_stars_lost",
            GuideEventKind::StarReplaced => "guide_star_replaced",
            GuideEventKind::StarsBack => "guide_stars_back",
            GuideEventKind::CameraLost => "guide_camera_lost",
            GuideEventKind::SourceUnusable => "guide_source_unusable",
            GuideEventKind::Diverging => "guiding_diverged",
            GuideEventKind::RmsHigh => "guide_rms_high",
            GuideEventKind::SnrFalling => "guide_snr_falling",
            GuideEventKind::MassChanged => "guide_mass_changed",
            GuideEventKind::CalibrationInvalid => "guide_calibration_invalid",
        }
    }

    pub fn severity(self) -> Severity {
        match self {
            GuideEventKind::StarReplaced | GuideEventKind::StarsBack => Severity::Info,
            _ => Severity::Warning,
        }
    }

    /// Exists in error-handling.md today (the others are proposed).
    pub fn is_designed(self) -> bool {
        matches!(self, GuideEventKind::StarsLost | GuideEventKind::StarReplaced | GuideEventKind::StarsBack | GuideEventKind::Diverging)
    }
}

/// What a frame is tagged with in the run's record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameTag {
    /// The frame was exposed with no guiding (stars lost, the camera gone, a calibration failed).
    Unguided,
    /// A frame whose measured offset is far from the lock position after a dither settled by time only.
    GuideSuspect,
}

impl FrameTag {
    pub fn key(self) -> &'static str {
        match self {
            FrameTag::Unguided => "unguided",
            FrameTag::GuideSuspect => "guide_suspect",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceUnusableReason {
    NoGuideCamera,
    NoStarInCalibrationFrames,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GuideEvent {
    pub kind: GuideEventKind,
    pub at_secs: f64,
    /// The number that tripped it (an error in pixels, a ratio, a count of seconds) and the limit it was held to.
    pub value: Option<f64>,
    pub limit: Option<f64>,
    /// The number of stars, for the star events.
    pub stars: Option<usize>,
    pub reason: Option<SourceUnusableReason>,
}

impl GuideEvent {
    fn new(kind: GuideEventKind, at_secs: f64) -> GuideEvent {
        GuideEvent { kind, at_secs, value: None, limit: None, stars: None, reason: None }
    }
    /// For the engine's own detection of a guide camera that stopped answering.
    pub fn camera_lost(at_secs: f64) -> GuideEvent {
        GuideEvent::new(GuideEventKind::CameraLost, at_secs)
    }
    pub fn source_unusable(at_secs: f64, reason: SourceUnusableReason) -> GuideEvent {
        GuideEvent { reason: Some(reason), ..GuideEvent::new(GuideEventKind::SourceUnusable, at_secs) }
    }
}

/// What the watchdog needs to know about a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameObs {
    pub t_secs: f64,
    /// The distance of the picture from the lock position (pixels); `None`: no measurement.
    pub error_px: Option<f64>,
    pub snr: f64,
    pub mass: f64,
    pub stars: usize,
    /// The primary star was replaced in this frame.
    pub replaced: bool,
}

impl FrameObs {
    pub fn from_measurement(t_secs: f64, m: &Measurement) -> FrameObs {
        FrameObs { t_secs, error_px: m.offset.map(|o| o.len()), snr: m.snr, mass: m.mass, stars: m.used, replaced: m.quality.primary_replaced }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LostRule {
    /// A guide camera: no measurement for this many seconds.
    Seconds(f64),
    /// The main camera: this many frames in a row with no measurement.
    Frames(u32),
}

#[derive(Clone, Copy, Debug)]
pub struct WatchParams {
    pub lost: LostRule,
    /// Measured frames in a row before `StarsBack`.
    pub back_frames: u32,
    /// Measured frames in the window the trend conditions look at.
    pub window: usize,
    /// RMS error (pixels) over the window that raises `RmsHigh`; it clears below `rms_clear_frac` of it.
    pub rms_high_px: f64,
    pub rms_clear_frac: f64,
    /// `Diverging`: the mean error of the window's last third is above this (pixels) and more than twice that of its first third.
    pub diverge_px: f64,
    /// ... and clears when the last third is below this fraction of `diverge_px`.
    pub diverge_clear_frac: f64,
    /// `SnrFalling`: the mean SNR of the window's last quarter is below this fraction of its first quarter; clears above `snr_clear_frac`.
    pub snr_fall_frac: f64,
    pub snr_clear_frac: f64,
    /// `MassChanged`: the mean mass of the last quarter differs from the first quarter by more than this fraction; clears below half of it.
    pub mass_tol: f64,
    /// A rotation of the camera by more than this (degrees) makes the calibration invalid.
    pub rotation_deg: f64,
}

impl WatchParams {
    pub fn guide_camera() -> WatchParams {
        WatchParams {
            lost: LostRule::Seconds(10.0),
            back_frames: 2,
            window: 30,
            rms_high_px: 2.0,
            rms_clear_frac: 0.75,
            diverge_px: 4.0,
            diverge_clear_frac: 0.5,
            snr_fall_frac: 0.5,
            snr_clear_frac: 0.75,
            mass_tol: 0.4,
            rotation_deg: 1.0,
        }
    }
    /// The main camera: frames are minutes long, so the window is short and a loss is two frames.
    pub fn main_camera() -> WatchParams {
        WatchParams { lost: LostRule::Frames(2), window: 8, rms_high_px: 1.5, diverge_px: 3.0, ..WatchParams::guide_camera() }
    }
}

#[derive(Clone, Copy, Debug)]
struct Sample {
    error: f64,
    snr: f64,
    mass: f64,
}

pub struct StarWatch {
    p: WatchParams,
    window: VecDeque<Sample>,
    first_t: Option<f64>,
    last_seen: Option<f64>,
    missed_frames: u32,
    seen_run: u32,
    lost: bool,
    settling: bool,
    active: [bool; 6],
    calibration_ok: bool,
}

fn mean(v: impl Iterator<Item = f64>) -> f64 {
    let (mut s, mut n) = (0.0, 0.0);
    for x in v {
        s += x;
        n += 1.0;
    }
    if n > 0.0 { s / n } else { 0.0 }
}

impl StarWatch {
    pub fn new(p: WatchParams) -> StarWatch {
        StarWatch { p, window: VecDeque::new(), first_t: None, last_seen: None, missed_frames: 0, seen_run: 0, lost: false, settling: false, active: [false; 6], calibration_ok: true }
    }

    /// The stars are lost now.
    pub fn is_lost(&self) -> bool {
        self.lost
    }
    pub fn calibration_ok(&self) -> bool {
        self.calibration_ok
    }
    /// Is this condition raised now? (Only the trend conditions: `Diverging`, `RmsHigh`, `SnrFalling`, `MassChanged`.)
    pub fn raised(&self, k: GuideEventKind) -> bool {
        Self::slot(k).map(|i| self.active[i]).unwrap_or(false)
    }

    fn slot(k: GuideEventKind) -> Option<usize> {
        Some(match k {
            GuideEventKind::Diverging => 0,
            GuideEventKind::RmsHigh => 1,
            GuideEventKind::SnrFalling => 2,
            GuideEventKind::MassChanged => 3,
            _ => return None,
        })
    }

    /// A dither is settling: the trend conditions pause and the window starts again when it ends.
    pub fn set_settling(&mut self, settling: bool) {
        if self.settling != settling {
            self.window.clear();
        }
        self.settling = settling;
    }

    /// Forget the window (after a calibration, a flip, a slew).
    pub fn reset_window(&mut self) {
        self.window.clear();
        self.active = [false; 6];
    }

    /// A new calibration was made: it is valid again.
    pub fn calibration_renewed(&mut self) {
        self.calibration_ok = true;
        self.reset_window();
    }

    /// A rotator turned the camera by `deg` (either way). Returns the event when it makes the calibration invalid (once).
    pub fn rotator_turned(&mut self, at_secs: f64, deg: f64) -> Option<GuideEvent> {
        if deg.abs() > self.p.rotation_deg && self.calibration_ok {
            self.calibration_ok = false;
            return Some(GuideEvent { value: Some(deg.abs()), limit: Some(self.p.rotation_deg), ..GuideEvent::new(GuideEventKind::CalibrationInvalid, at_secs) });
        }
        None
    }

    /// The tag the frame just measured gets, if any: `Unguided` while the stars are lost (or this frame has none), and `GuideSuspect` when
    /// `suspect_after_dither` is the frame after a dither settled by time and its offset is more than three times the tolerance.
    pub fn frame_tag(&self, obs: &FrameObs, suspect_after_dither: Option<f64>) -> Option<FrameTag> {
        if self.lost || obs.error_px.is_none() {
            return Some(FrameTag::Unguided);
        }
        match (suspect_after_dither, obs.error_px) {
            (Some(tol), Some(e)) if crate::stardither::frame_is_suspect(e, tol) => Some(FrameTag::GuideSuspect),
            _ => None,
        }
    }

    /// Feeds one frame. Returns the events it raised, in order.
    pub fn feed(&mut self, obs: &FrameObs) -> Vec<GuideEvent> {
        let mut out = Vec::new();
        let t = obs.t_secs;
        self.first_t.get_or_insert(t);
        match obs.error_px {
            Some(e) => {
                self.last_seen = Some(t);
                self.missed_frames = 0;
                self.seen_run += 1;
                if obs.replaced {
                    out.push(GuideEvent { stars: Some(obs.stars), ..GuideEvent::new(GuideEventKind::StarReplaced, t) });
                }
                if self.lost && self.seen_run >= self.p.back_frames {
                    self.lost = false;
                    self.window.clear();
                    out.push(GuideEvent { stars: Some(obs.stars), ..GuideEvent::new(GuideEventKind::StarsBack, t) });
                }
                if !self.settling && !self.lost {
                    self.window.push_back(Sample { error: e, snr: obs.snr, mass: obs.mass });
                    while self.window.len() > self.p.window {
                        self.window.pop_front();
                    }
                    self.trends(t, &mut out);
                }
            }
            None => {
                self.seen_run = 0;
                self.missed_frames += 1;
                let gone = match self.p.lost {
                    LostRule::Frames(n) => self.missed_frames >= n,
                    LostRule::Seconds(s) => t - self.last_seen.or(self.first_t).unwrap_or(t) >= s,
                };
                if gone && !self.lost {
                    self.lost = true;
                    self.window.clear();
                    self.active = [false; 6];
                    let secs = t - self.last_seen.or(self.first_t).unwrap_or(t);
                    out.push(GuideEvent { value: Some(secs), ..GuideEvent::new(GuideEventKind::StarsLost, t) });
                }
            }
        }
        out
    }

    fn set(&mut self, kind: GuideEventKind, raise: bool, clear: bool, ev: GuideEvent, out: &mut Vec<GuideEvent>) {
        let i = Self::slot(kind).expect("a trend kind");
        if !self.active[i] && raise {
            self.active[i] = true;
            out.push(ev);
        } else if self.active[i] && clear {
            self.active[i] = false;
        }
    }

    fn trends(&mut self, t: f64, out: &mut Vec<GuideEvent>) {
        let n = self.window.len();
        if n < self.p.window || n < 8 {
            return;
        }
        let p = self.p;
        let third = n / 3;
        let quarter = n / 4;
        let w: Vec<Sample> = self.window.iter().copied().collect();

        let rms = (mean(w.iter().map(|s| s.error * s.error))).sqrt();
        let ev = GuideEvent { value: Some(rms), limit: Some(p.rms_high_px), ..GuideEvent::new(GuideEventKind::RmsHigh, t) };
        self.set(GuideEventKind::RmsHigh, rms > p.rms_high_px, rms < p.rms_high_px * p.rms_clear_frac, ev, out);

        let first = mean(w[..third].iter().map(|s| s.error));
        let last = mean(w[n - third..].iter().map(|s| s.error));
        let ev = GuideEvent { value: Some(last), limit: Some(p.diverge_px), ..GuideEvent::new(GuideEventKind::Diverging, t) };
        self.set(GuideEventKind::Diverging, last > p.diverge_px && last > 2.0 * first.max(0.5), last < p.diverge_px * p.diverge_clear_frac, ev, out);

        let (s0, s1) = (mean(w[..quarter].iter().map(|s| s.snr)), mean(w[n - quarter..].iter().map(|s| s.snr)));
        let ratio = if s0 > 0.0 { s1 / s0 } else { 1.0 };
        let ev = GuideEvent { value: Some(ratio), limit: Some(p.snr_fall_frac), ..GuideEvent::new(GuideEventKind::SnrFalling, t) };
        self.set(GuideEventKind::SnrFalling, ratio < p.snr_fall_frac, ratio > p.snr_clear_frac, ev, out);

        let (m0, m1) = (mean(w[..quarter].iter().map(|s| s.mass)), mean(w[n - quarter..].iter().map(|s| s.mass)));
        let change = if m0 > 0.0 { (m1 - m0).abs() / m0 } else { 0.0 };
        let ev = GuideEvent { value: Some(change), limit: Some(p.mass_tol), ..GuideEvent::new(GuideEventKind::MassChanged, t) };
        self.set(GuideEventKind::MassChanged, change > p.mass_tol, change < p.mass_tol * 0.5, ev, out);
    }
}

/// The Dec drift watcher of the one-way modes: the error has stayed on the side the guider may not correct, and has grown, for `hold_s`.
/// It says so once; an error back inside the minimum move starts again. It never changes anything itself.
#[derive(Clone, Copy, Debug)]
pub struct DriftAgainst {
    hold_s: f64,
    since: Option<(f64, f64)>,
    told: bool,
}

/// How long the drift must go the other way before it is said.
pub const DRIFT_AGAINST_S: f64 = 300.0;

impl DriftAgainst {
    pub fn new(hold_s: f64) -> DriftAgainst { DriftAgainst { hold_s, since: None, told: false } }

    /// One measured frame: `dec_err` (pixels along Dec), whether a correction of it is one the mode forbids (`against`) and the minimum move.
    /// True once, when it is to be said.
    pub fn update(&mut self, t: f64, dec_err: f64, against: bool, min_move: f64) -> bool {
        let e = dec_err.abs();
        if !against || e <= min_move {
            self.since = None;
            return false;
        }
        let (t0, e0) = *self.since.get_or_insert((t, e));
        if self.told || t - t0 < self.hold_s || e < e0 + min_move { return false; }
        self.told = true;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obs(t: f64, e: Option<f64>) -> FrameObs {
        FrameObs { t_secs: t, error_px: e, snr: 30.0, mass: 10000.0, stars: 5, replaced: false }
    }

    fn kinds(v: &[GuideEvent]) -> Vec<GuideEventKind> {
        v.iter().map(|e| e.kind).collect()
    }

    fn run(w: &mut StarWatch, from: f64, n: usize, f: impl Fn(usize) -> FrameObs) -> Vec<GuideEvent> {
        let mut all = Vec::new();
        for i in 0..n {
            let mut o = f(i);
            o.t_secs = from + 2.0 * i as f64;
            all.extend(w.feed(&o));
        }
        all
    }

    #[test]
    fn keys_and_tags_are_the_designed_names() {
        assert_eq!(GuideEventKind::StarsLost.key(), "guide_stars_lost");
        assert_eq!(GuideEventKind::StarReplaced.key(), "guide_star_replaced");
        assert_eq!(GuideEventKind::StarsBack.key(), "guide_stars_back");
        assert_eq!(GuideEventKind::CameraLost.key(), "guide_camera_lost");
        assert_eq!(GuideEventKind::SourceUnusable.key(), "guide_source_unusable");
        assert_eq!(GuideEventKind::Diverging.key(), "guiding_diverged");
        assert!(GuideEventKind::Diverging.is_designed() && !GuideEventKind::RmsHigh.is_designed());
        assert_eq!(FrameTag::GuideSuspect.key(), "guide_suspect");
        assert_eq!(FrameTag::Unguided.key(), "unguided");
        assert_eq!(GuideEvent::camera_lost(3.0).kind, GuideEventKind::CameraLost);
        assert_eq!(GuideEvent::source_unusable(3.0, SourceUnusableReason::NoGuideCamera).reason, Some(SourceUnusableReason::NoGuideCamera));
    }

    #[test]
    fn a_quiet_run_raises_nothing() {
        let mut w = StarWatch::new(WatchParams::guide_camera());
        let ev = run(&mut w, 0.0, 200, |i| obs(0.0, Some(0.6 + 0.2 * ((i % 5) as f64 - 2.0).abs())));
        assert!(ev.is_empty(), "{ev:?}");
    }

    #[test]
    fn stars_lost_after_ten_seconds_once_and_back_after_two_frames() {
        let mut w = StarWatch::new(WatchParams::guide_camera());
        run(&mut w, 0.0, 10, |_| obs(0.0, Some(0.5)));
        // Seen last at t = 18; frames at 20, 22, ..., 28 are misses (10 s is reached at 28).
        let ev = run(&mut w, 20.0, 4, |_| obs(0.0, None));
        assert!(ev.is_empty());
        let ev = run(&mut w, 28.0, 1, |_| obs(0.0, None));
        assert_eq!(kinds(&ev), vec![GuideEventKind::StarsLost]);
        assert!(w.is_lost());
        let ev = run(&mut w, 30.0, 5, |_| obs(0.0, None));
        assert!(ev.is_empty(), "raised once");
        assert_eq!(w.frame_tag(&obs(40.0, None), None), Some(FrameTag::Unguided));
        let ev = run(&mut w, 40.0, 1, |_| obs(0.0, Some(0.5)));
        assert!(ev.is_empty(), "one frame is not enough");
        assert_eq!(w.frame_tag(&obs(42.0, Some(0.5)), None), Some(FrameTag::Unguided), "still lost until it is back");
        let ev = run(&mut w, 42.0, 1, |_| obs(0.0, Some(0.5)));
        assert_eq!(kinds(&ev), vec![GuideEventKind::StarsBack]);
        assert_eq!(ev[0].stars, Some(5));
        assert!(!w.is_lost());
        assert_eq!(w.frame_tag(&obs(44.0, Some(0.5)), None), None);
    }

    #[test]
    fn a_single_dropout_inside_the_time_does_not_count_and_two_missed_frames_do_for_the_main_camera() {
        let mut w = StarWatch::new(WatchParams::guide_camera());
        run(&mut w, 0.0, 5, |_| obs(0.0, Some(0.5)));
        assert!(run(&mut w, 10.0, 1, |_| obs(0.0, None)).is_empty());
        assert!(run(&mut w, 12.0, 5, |_| obs(0.0, Some(0.5))).is_empty());
        let mut m = StarWatch::new(WatchParams::main_camera());
        assert!(run(&mut m, 0.0, 1, |_| obs(0.0, None)).is_empty());
        assert!(run(&mut m, 300.0, 1, |_| obs(0.0, Some(0.5))).is_empty());
        let ev = run(&mut m, 600.0, 2, |_| obs(0.0, None));
        assert_eq!(kinds(&ev), vec![GuideEventKind::StarsLost]);
    }

    #[test]
    fn a_replaced_star_is_reported_each_time() {
        let mut w = StarWatch::new(WatchParams::guide_camera());
        let mut o = obs(0.0, Some(0.5));
        o.replaced = true;
        o.stars = 3;
        let ev = w.feed(&o);
        assert_eq!(kinds(&ev), vec![GuideEventKind::StarReplaced]);
        assert_eq!(ev[0].stars, Some(3));
        assert_eq!(w.feed(&obs(2.0, Some(0.5))).len(), 0);
    }

    #[test]
    fn rms_has_a_threshold_and_a_hysteresis() {
        let mut w = StarWatch::new(WatchParams::guide_camera());
        // Hovering around 2.0 rms: the event comes once on the way up.
        let ev = run(&mut w, 0.0, 60, |i| obs(0.0, Some(if i % 2 == 0 { 2.2 } else { 2.0 })));
        assert_eq!(ev.iter().filter(|e| e.kind == GuideEventKind::RmsHigh).count(), 1);
        assert!(w.raised(GuideEventKind::RmsHigh));
        // Just under the limit but over the clear level: still raised, no second event.
        let ev = run(&mut w, 200.0, 60, |i| obs(0.0, Some(if i % 2 == 0 { 1.9 } else { 1.7 })));
        assert!(ev.iter().all(|e| e.kind != GuideEventKind::RmsHigh));
        assert!(w.raised(GuideEventKind::RmsHigh));
        // Below 0.75 of the limit: cleared, and a new rise raises again.
        run(&mut w, 400.0, 60, |_| obs(0.0, Some(0.8)));
        assert!(!w.raised(GuideEventKind::RmsHigh));
        let ev = run(&mut w, 600.0, 40, |_| obs(0.0, Some(3.0)));
        assert_eq!(ev.iter().filter(|e| e.kind == GuideEventKind::RmsHigh).count(), 1);
    }

    #[test]
    fn a_growing_error_is_divergence_and_a_steady_large_one_is_not() {
        let mut w = StarWatch::new(WatchParams::guide_camera());
        let ev = run(&mut w, 0.0, 60, |i| obs(0.0, Some(0.5 + 0.15 * i as f64)));
        let d = ev.iter().find(|e| e.kind == GuideEventKind::Diverging).expect("diverging");
        assert!(d.value.unwrap() > 4.0 && d.limit == Some(4.0));
        assert_eq!(GuideEventKind::Diverging.severity(), Severity::Warning);
        let mut w = StarWatch::new(WatchParams::guide_camera());
        let ev = run(&mut w, 0.0, 60, |_| obs(0.0, Some(5.0)));
        assert!(ev.iter().all(|e| e.kind != GuideEventKind::Diverging), "large but not growing");
        assert!(ev.iter().any(|e| e.kind == GuideEventKind::RmsHigh));
    }

    #[test]
    fn a_falling_snr_and_a_changing_mass_are_seen_and_a_steady_dim_star_is_not() {
        let mut w = StarWatch::new(WatchParams::guide_camera());
        let ev = run(&mut w, 0.0, 60, |i| FrameObs { snr: (30.0 - i as f64 * 0.4).max(5.0), mass: 10000.0 * (1.0 - i as f64 * 0.012).max(0.2), ..obs(0.0, Some(0.5)) });
        assert!(ev.iter().any(|e| e.kind == GuideEventKind::SnrFalling), "{ev:?}");
        assert!(ev.iter().any(|e| e.kind == GuideEventKind::MassChanged));
        let mut w = StarWatch::new(WatchParams::guide_camera());
        let ev = run(&mut w, 0.0, 100, |_| FrameObs { snr: 8.0, mass: 2000.0, ..obs(0.0, Some(0.5)) });
        assert!(ev.is_empty());
    }

    #[test]
    fn the_trend_conditions_pause_while_a_dither_settles() {
        let mut w = StarWatch::new(WatchParams::guide_camera());
        run(&mut w, 0.0, 40, |_| obs(0.0, Some(0.5)));
        w.set_settling(true);
        let ev = run(&mut w, 100.0, 30, |i| obs(0.0, Some(8.0 - 0.25 * i as f64)));
        assert!(ev.is_empty(), "{ev:?}");
        w.set_settling(false);
        let ev = run(&mut w, 200.0, 60, |_| obs(0.0, Some(0.5)));
        assert!(ev.is_empty());
    }

    #[test]
    fn a_rotator_turn_makes_the_calibration_invalid_once_until_it_is_made_again() {
        let mut w = StarWatch::new(WatchParams::guide_camera());
        assert!(w.rotator_turned(5.0, 0.4).is_none());
        let e = w.rotator_turned(6.0, -12.5).unwrap();
        assert_eq!(e.kind, GuideEventKind::CalibrationInvalid);
        assert_eq!(e.value, Some(12.5));
        assert!(!w.calibration_ok());
        assert!(w.rotator_turned(7.0, 30.0).is_none());
        w.calibration_renewed();
        assert!(w.calibration_ok());
        assert!(w.rotator_turned(8.0, 5.0).is_some());
    }

    #[test]
    fn the_suspect_tag_follows_the_three_tolerances_rule() {
        let w = StarWatch::new(WatchParams::main_camera());
        assert_eq!(w.frame_tag(&obs(0.0, Some(4.6)), Some(1.5)), Some(FrameTag::GuideSuspect));
        assert_eq!(w.frame_tag(&obs(0.0, Some(4.4)), Some(1.5)), None);
        assert_eq!(w.frame_tag(&obs(0.0, Some(40.0)), None), None);
    }

    #[test]
    fn it_reads_a_tracker_measurement() {
        use crate::simguide::{SimGuideCamera, SimGuideConfig};
        use crate::starguide::{StarTracker, TrackParams};
        let mut sim = SimGuideCamera::new(SimGuideConfig::default());
        let f = sim.expose(2.0);
        let mut tr = StarTracker::lock_on(sim.width(), sim.height(), &f, TrackParams::default()).unwrap();
        let mut w = StarWatch::new(WatchParams::guide_camera());
        for i in 0..20 {
            let m = tr.measure(sim.width(), sim.height(), &sim.expose(2.0));
            let o = FrameObs::from_measurement(i as f64 * 2.0, &m);
            assert!(o.error_px.is_some() && o.stars >= 1);
            assert!(w.feed(&o).is_empty());
        }
    }

    #[test]
    fn a_drift_the_one_way_mode_cannot_correct_is_said_once_after_it_has_grown_for_long() {
        let mut d = DriftAgainst::new(300.0);
        let said: Vec<usize> = (0..1000).filter(|&t| d.update(t as f64, 0.5 + t as f64 * 0.002, true, 0.15)).collect();
        assert_eq!(said, vec![300]);
        let mut d = DriftAgainst::new(300.0);
        assert!(!(0..1000).any(|t| d.update(t as f64, 0.6, true, 0.15)), "a steady error is not a drift");
        assert!(!(0..1000).any(|t| d.update(t as f64, t as f64 * 0.002, false, 0.15)), "the side it can correct is the guider's business");
    }
}
