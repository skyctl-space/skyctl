//! Recommended settings for a planet (issue #680), first version, without the seeing step: pure functions, no I/O, no engine. The routes that
//! use them are in `recommend_api.rs`. **It only proposes**: nothing here sets a control, and the person applies a proposal with a button.
//!
//! 1. [`region`]: the disc the planet locator finds, four diameters wide and three high (the disc is a quarter of the width: room to drift and for
//!    the seeing), rounded UP to the camera's region steps and kept inside the sensor.
//! 2. [`disc_level`] and [`LevelSearch`]: the level of the disc, a high percentile of ITS pixels (not the frame's maximum: at a high gain that is
//!    often one noisy pixel), and the few steps that bring exposure and gain to a target level without saturating it.
//! 3. [`frame_rate_knee`]: the longest exposure at which the frames per second are still the camera's own.
//! 4. [`recording_length`]: how long a recording may be before the planet's rotation blurs the detail the telescope can show, capped by the RAM
//!    buffer and the free disk.

use skyctl_core::{fit_roi, Frame, Roi, RoiLimits};

// ---- 1. the region ----------------------------------------------------------------------------------------------------------------------

/// The region is this many disc diameters wide (the disc is a quarter of it), three quarters as high, never under the smallest below.
pub const REGION_WIDTH_DIAMETERS: f64 = 4.0;
/// The smallest region proposed, in (binned) pixels: a tiny disc still gets room to wander.
pub const REGION_MIN_W: f64 = 256.0;

/// What the region is made from. Positions are in the frame as it is now (binned pixels, from its own top left corner), the region in sensor pixels.
pub struct RegionIn {
    pub disc_x: f64,
    pub disc_y: f64,
    pub disc_radius_px: f64,
    pub binning: u32,
    /// The region the camera reads now, and the sensor.
    pub roi: Roi,
    pub sensor: (u32, u32),
    pub limits: RoiLimits,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RegionOut {
    /// In sensor pixels, as `PUT /api/camera/roi` takes it.
    pub roi: Roi,
    /// The size of the picture it gives (after binning).
    pub frame_w: u32,
    pub frame_h: u32,
    /// The disc's width in pixels of that picture.
    pub disc_px: f64,
    /// The whole sensor was needed (the disc is large for it).
    pub whole_sensor: bool,
    /// It is the region the camera reads now.
    pub same_as_now: bool,
}

fn up(v: f64, step: u32) -> u32 {
    let s = step.max(1) as f64;
    ((v / s).ceil() * s) as u32
}

/// The region the camera reads is as good as the proposed one: within a tenth in size and the middle within a third of a disc diameter of it. Applying
/// a proposal makes the disc sit in the middle of a new picture where it is found at a radius a pixel or two different, so the next proposal differs by a
/// step: that is the same region, not a new one to offer.
fn close_enough(a: &Roi, b: &Roi, diameter_sensor_px: f64) -> bool {
    let near = |x: u32, y: u32| (x as f64 - y as f64).abs() <= 0.1 * y as f64;
    let (ax, ay) = (a.x as f64 + a.width as f64 / 2.0, a.y as f64 + a.height as f64 / 2.0);
    let (bx, by) = (b.x as f64 + b.width as f64 / 2.0, b.y as f64 + b.height as f64 / 2.0);
    near(a.width, b.width) && near(a.height, b.height) && (ax - bx).hypot(ay - by) <= diameter_sensor_px / 3.0
}

pub fn region(i: &RegionIn) -> Result<RegionOut, String> {
    let bin = i.binning.max(1) as f64;
    let diameter = 2.0 * i.disc_radius_px;
    if !(diameter > 1.0) || !i.disc_x.is_finite() || !i.disc_y.is_finite() {
        return Err("no disc".into());
    }
    let (sw, sh) = i.sensor;
    let w_frame = (REGION_WIDTH_DIAMETERS * diameter).max(REGION_MIN_W);
    // sensor pixels, rounded up to the camera's steps, then 3:4 of the width for the height
    let mut w = up(w_frame * bin, i.limits.step_w).max(i.limits.min_w);
    let mut h = up(w as f64 * 0.75, i.limits.step_h).max(i.limits.min_h);
    let mut whole = false;
    if w >= sw || h >= sh {
        // keep the aspect when only one side is too big
        w = w.min(sw);
        h = h.min(sh);
        whole = w == sw && h == sh;
    }
    // the disc's centre in sensor pixels: the corner of the region now plus its place in the picture
    let cx = i.roi.x as f64 + i.disc_x * bin;
    let cy = i.roi.y as f64 + i.disc_y * bin;
    let x = (cx - w as f64 / 2.0).round().clamp(0.0, (sw - w.min(sw)) as f64) as u32;
    let y = (cy - h as f64 / 2.0).round().clamp(0.0, (sh - h.min(sh)) as f64) as u32;
    let roi = fit_roi(Roi { x, y, width: w, height: h }, i.sensor, &i.limits)?;
    Ok(RegionOut {
        roi,
        frame_w: (roi.width as f64 / bin).round() as u32,
        frame_h: (roi.height as f64 / bin).round() as u32,
        disc_px: diameter,
        whole_sensor: whole || (roi.width >= sw && roi.height >= sh),
        same_as_now: roi == i.roi || close_enough(&roi, &i.roi, diameter * bin),
    })
}

// ---- 2. the level on the disc -------------------------------------------------------------------------------------------------------------

/// The level the proposal aims at, as a fraction of full scale, and how far from it counts as on target.
pub const TARGET_LEVEL: f64 = 0.70;
pub const LEVEL_TOLERANCE: f64 = 0.05;
/// The percentile of the disc's pixels that is "the level" (Phil's 99.5th: robust to one hot pixel, close to the brightest part).
pub const LEVEL_PERCENTILE: f64 = 99.5;
/// A pixel at or above this fraction of full scale counts as saturated; more than [`MAX_SATURATED`] of the disc's pixels is too many.
pub const SATURATED_AT: f64 = 0.98;
pub const MAX_SATURATED: f64 = 0.0005;
/// The disc's pixels are those inside this share of its radius: the limb, which is soft and noisy, does not count.
pub const DISC_INNER: f64 = 0.85;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DiscLevel {
    /// The `LEVEL_PERCENTILE`th percentile of the disc's pixels, 0 to 1 of full scale.
    pub level: f64,
    /// The share of the disc's pixels at [`SATURATED_AT`] of full scale or more, 0 to 1.
    pub saturated: f64,
    pub pixels: usize,
}

/// The level of the disc at `(cx, cy)` of `r` pixels in `frame`. `None` when the disc holds too few pixels to say.
pub fn disc_level(frame: &Frame, cx: f64, cy: f64, r: f64) -> Option<DiscLevel> {
    let rin = r * DISC_INNER;
    if rin < 2.0 { return None; }
    let full = frame.format.full_scale();
    let (w, h) = (frame.width as f64, frame.height as f64);
    let (x0, x1) = ((cx - rin).floor().max(0.0) as u32, (cx + rin).ceil().min(w - 1.0).max(0.0) as u32);
    let (y0, y1) = ((cy - rin).floor().max(0.0) as u32, (cy + rin).ceil().min(h - 1.0).max(0.0) as u32);
    let mut v: Vec<u16> = Vec::with_capacity((std::f64::consts::PI * rin * rin) as usize + 8);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let (dx, dy) = (x as f64 - cx, y as f64 - cy);
            if dx * dx + dy * dy <= rin * rin { v.push(frame.pixel(x, y)); }
        }
    }
    if v.len() < 12 { return None; }
    v.sort_unstable();
    let idx = (((LEVEL_PERCENTILE / 100.0) * v.len() as f64).ceil() as usize).clamp(1, v.len()) - 1;
    let sat_at = (SATURATED_AT * full) as u16;
    let n_sat = v.len() - v.partition_point(|p| *p < sat_at);
    Some(DiscLevel { level: v[idx] as f64 / full, saturated: n_sat as f64 / v.len() as f64, pixels: v.len() })
}

/// One measurement of the disc at an exposure and gain.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Obs {
    pub exposure_us: f64,
    pub gain: f64,
    pub level: f64,
    pub saturated: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    pub exposure_min_us: f64,
    pub exposure_max_us: f64,
    pub gain_min: f64,
    pub gain_max: f64,
}

/// How the search ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LevelEnd {
    /// Within the tolerance of the target with the disc not saturated.
    OnTarget,
    /// The gain reached its maximum and the level is still low: the exposure was made longer (it may cost frame rate).
    LongerExposure,
    /// The gain reached its minimum and the level is still high: the exposure was made shorter.
    ShorterExposure,
    /// The exposure's own limit stopped it (the camera's shortest or longest).
    AtLimit,
    /// Out of measurements: the closest one is kept.
    Closest,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LevelOutcome {
    pub exposure_us: f64,
    pub gain: f64,
    /// What was measured at that setting (`None` when the setting was never measured: a prediction at a limit).
    pub measured: Option<Obs>,
    pub end: LevelEnd,
    pub history: Vec<Obs>,
}

pub enum Step {
    /// Measure the disc at this exposure and gain, then call `next` with the result.
    Measure { exposure_us: f64, gain: f64 },
    Done(LevelOutcome),
}

/// The search for exposure and gain that give the target level, as a state machine so the caller can wait between measurements: `next(None)`
/// the first time, then `next(Some(obs))` with what was measured at the setting it asked for. At most [`LevelSearch::MAX_MEASURES`] measurements.
///
/// The level rises with the exposure in proportion, and with the gain by a factor `exp(b * gain)`: `b` starts at ln(10) / 200 (the 0.1 dB steps
/// of ZWO and Player One gains: Phil's Jupiter numbers, 91 % at 395 and 76 % at 380, give 0.012) and is measured from two readings at one
/// exposure. The gain is moved first (the exposure stays at the frame rate's knee); only when the gain is at its end is the exposure moved.
pub struct LevelSearch {
    lim: Limits,
    target: f64,
    exposure_us: f64,
    gain: f64,
    history: Vec<Obs>,
    asked: Option<(f64, f64)>,
}

impl LevelSearch {
    pub const MAX_MEASURES: usize = 6;
    const B0: f64 = std::f64::consts::LN_10 / 200.0;

    pub fn new(exposure_us: f64, gain: f64, lim: Limits, target: f64) -> LevelSearch {
        LevelSearch { exposure_us: exposure_us.clamp(lim.exposure_min_us, lim.exposure_max_us), gain: gain.clamp(lim.gain_min, lim.gain_max), lim, target, history: vec![], asked: None }
    }

    fn done(&self, end: LevelEnd, exposure_us: f64, gain: f64) -> Step {
        let measured = self.history.iter().find(|o| o.exposure_us == exposure_us && o.gain == gain).copied();
        Step::Done(LevelOutcome { exposure_us, gain, measured, end, history: self.history.clone() })
    }

    fn on_target(&self, o: &Obs) -> bool {
        (o.level - self.target).abs() <= LEVEL_TOLERANCE && o.saturated <= MAX_SATURATED
    }

    /// The gain slope in force: measured from the two latest readings at one exposure that are not clipped, else the usual one.
    fn slope(&self) -> f64 {
        let ok = |o: &&Obs| o.saturated <= MAX_SATURATED && o.level > 0.02 && o.level < 0.97;
        let pts: Vec<&Obs> = self.history.iter().filter(ok).collect();
        if let [.., a, b] = pts.as_slice() {
            if a.exposure_us == b.exposure_us && (b.gain - a.gain).abs() >= 1.0 {
                let s = (b.level / a.level).ln() / (b.gain - a.gain);
                if s.is_finite() { return s.clamp(0.003, 0.03); }
            }
        }
        Self::B0
    }

    pub fn next(&mut self, obs: Option<Obs>) -> Step {
        let Some(o) = obs else {
            self.asked = Some((self.exposure_us, self.gain));
            return Step::Measure { exposure_us: self.exposure_us, gain: self.gain };
        };
        self.history.push(o);
        if self.on_target(&o) {
            // on target, but said so with the way it got there when the exposure had to move from where the search began
            let first = self.history.first().map_or(o.exposure_us, |h| h.exposure_us);
            let end = if o.exposure_us > first * 1.03 { LevelEnd::LongerExposure } else if o.exposure_us < first / 1.03 { LevelEnd::ShorterExposure } else { LevelEnd::OnTarget };
            return self.done(end, o.exposure_us, o.gain);
        }
        if self.history.len() >= Self::MAX_MEASURES { return self.closest(); }
        // how much brighter or dimmer the disc must become. A clipped reading says only "at least this bright": ask for less than it would give
        let clipped = o.saturated > MAX_SATURATED || o.level >= 0.98;
        let f = if clipped { self.target / o.level.max(0.5) * 0.85 } else { self.target / o.level.max(0.01) };
        let f = f.clamp(0.05, 20.0);
        let b = self.slope();
        let want_gain = o.gain + f.ln() / b;
        let new_gain = want_gain.round().clamp(self.lim.gain_min, self.lim.gain_max);
        if (new_gain - o.gain).abs() >= 1.0 {
            self.asked = Some((o.exposure_us, new_gain));
            return Step::Measure { exposure_us: o.exposure_us, gain: new_gain };
        }
        // the gain cannot move (it is at its end, or the change is under one unit): the rest of the factor goes to the exposure
        let left = f / (b * (new_gain - o.gain)).exp();
        let e = (o.exposure_us * left).clamp(self.lim.exposure_min_us, self.lim.exposure_max_us);
        if (e / o.exposure_us - 1.0).abs() < 0.03 {
            return self.closest();
        }
        let _ = (); // the end is told by which way it went
        self.asked = Some((e, new_gain));
        if self.history.iter().any(|h| h.exposure_us == e && h.gain == new_gain) { return self.closest(); }
        Step::Measure { exposure_us: e, gain: new_gain }
    }

    /// The reading closest to the target without clipping (else the dimmest, which is at least not clipped as much).
    fn closest(&self) -> Step {
        let clean = self.history.iter().filter(|o| o.saturated <= MAX_SATURATED);
        let best = clean.min_by(|a, b| (a.level - self.target).abs().total_cmp(&(b.level - self.target).abs()))
            .or_else(|| self.history.iter().min_by(|a, b| a.saturated.total_cmp(&b.saturated)))
            .copied();
        let Some(b) = best else { return Step::Done(LevelOutcome { exposure_us: self.exposure_us, gain: self.gain, measured: None, end: LevelEnd::Closest, history: self.history.clone() }) };
        let first_e = self.history.first().map_or(b.exposure_us, |o| o.exposure_us);
        let end = if b.exposure_us > first_e * 1.03 { LevelEnd::LongerExposure }
            else if b.exposure_us < first_e / 1.03 { LevelEnd::ShorterExposure }
            else if b.exposure_us <= self.lim.exposure_min_us * 1.03 || b.exposure_us >= self.lim.exposure_max_us / 1.03 { LevelEnd::AtLimit }
            else { LevelEnd::Closest };
        Step::Done(LevelOutcome { exposure_us: b.exposure_us, gain: b.gain, measured: Some(b), end, history: self.history.clone() })
    }
}

// ---- 3. the frame rate -------------------------------------------------------------------------------------------------------------------

/// The exposures tried (microseconds), shortest first; only those the camera allows are used.
pub const LADDER_US: [f64; 8] = [1000.0, 2000.0, 4000.0, 7000.0, 10000.0, 15000.0, 25000.0, 40000.0];
/// A rate within this share of the camera's own counts as not fallen.
pub const RATE_KEEP: f64 = 0.95;

pub fn ladder(min_us: f64, max_us: f64) -> Vec<f64> {
    let mut v: Vec<f64> = LADDER_US.iter().copied().filter(|e| *e >= min_us && *e <= max_us).collect();
    if v.is_empty() { v.push(min_us.max(1.0)); }
    v
}

#[derive(Debug, Clone, PartialEq)]
pub struct Knee {
    /// The longest exposure that still gives the camera's own rate.
    pub exposure_us: f64,
    /// The camera's own rate (frames per second) at the short exposures.
    pub max_fps: f64,
    /// The rate at the knee.
    pub fps_at_knee: f64,
    /// The rate fell at an exposure that was tried (else the longest tried is the knee and the rate never fell).
    pub fell: bool,
}

/// The longest exposure with `fps >= RATE_KEEP * max_fps`, where `max_fps` is the second best rate seen (one high reading does not set the
/// bar) or the only one. `samples` are `(exposure_us, fps)`; `None` without a sample with a rate.
pub fn frame_rate_knee(samples: &[(f64, f64)]) -> Option<Knee> {
    let mut s: Vec<(f64, f64)> = samples.iter().copied().filter(|(e, f)| *e > 0.0 && *f > 0.0).collect();
    if s.is_empty() { return None; }
    s.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut rates: Vec<f64> = s.iter().map(|x| x.1).collect();
    rates.sort_by(|a, b| b.total_cmp(a));
    let max_fps = if rates.len() >= 3 { rates[1] } else { rates[0] };
    let kept: Vec<&(f64, f64)> = s.iter().filter(|x| x.1 >= RATE_KEEP * max_fps).collect();
    // the longest exposure of the unbroken run from the shortest: a reading that is high again after a fall is noise, not the knee
    let mut knee = s[0];
    for x in &s {
        if kept.iter().any(|k| k.0 == x.0) { knee = *x; } else { break; }
    }
    Some(Knee { exposure_us: knee.0, max_fps, fps_at_knee: knee.1, fell: s.iter().any(|x| x.0 > knee.0 && x.1 < RATE_KEEP * max_fps) })
}

// ---- 4. the longest useful recording ---------------------------------------------------------------------------------------------------

/// Rotation period of the planet's visible features, in hours. Venus is the cloud tops (about four days), not the solid globe (243 days).
pub fn rotation_period_hours(planet: &str) -> Option<f64> {
    Some(match planet {
        "mercury" => 1407.6,
        "venus" => 96.0,
        "mars" => 24.623,
        "jupiter" => 9.925,
        "saturn" => 10.56,
        "uranus" => 17.24,
        "neptune" => 16.11,
        _ => return None,
    })
}

/// Detail at the centre of the disc moves `radius * 2 pi / period` arcseconds a second; a recording is as long as that motion stays under this
/// share of the finest detail the telescope can show (the recommended length) or this share (the longest).
pub const SMEAR_RECOMMENDED: f64 = 0.5;
pub const SMEAR_LONGEST: f64 = 0.8;
/// No recording is proposed longer than this, whatever the rotation allows.
pub const MAX_RECORDING_S: f64 = 600.0;

/// The finest detail the telescope shows, arcseconds: the Dawes limit (116 / aperture in mm), never finer than two pixels of the image.
pub fn detail_arcsec(aperture_mm: Option<f64>, scale_arcsec_px: Option<f64>) -> Option<f64> {
    match (aperture_mm.filter(|a| *a > 0.0), scale_arcsec_px.filter(|s| *s > 0.0)) {
        (Some(a), Some(s)) => Some((116.0 / a).max(2.0 * s)),
        (Some(a), None) => Some(116.0 / a),
        (None, Some(s)) => Some(2.0 * s),
        (None, None) => None,
    }
}

/// How fast a detail at the centre of the disc moves, arcseconds a minute.
pub fn centre_motion_arcsec_per_min(radius_arcsec: f64, period_h: f64) -> f64 {
    radius_arcsec * std::f64::consts::TAU / (period_h * 3600.0) * 60.0
}

pub struct LengthIn {
    pub planet: Option<String>,
    pub radius_arcsec: Option<f64>,
    pub detail_arcsec: Option<f64>,
    pub fps: f64,
    pub frame_bytes: u64,
    /// The most the RAM buffer may take, bytes (None: unknown), and whether the recording is stacked from memory (it then needs room for two).
    pub ram_bytes: Option<u64>,
    pub needs_two_bursts: bool,
    /// Free space on the drive after the reserve, bytes (None: unknown or not written).
    pub disk_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LengthOut {
    pub recommended_s: f64,
    pub longest_s: f64,
    pub limit: &'static str,
    /// The rotation's own lengths (recommended, longest) in seconds, and the motion in arcseconds a minute, when they could be worked out.
    pub rotation_s: Option<(f64, f64)>,
    pub motion_arcsec_per_min: Option<f64>,
    pub ram_s: Option<f64>,
    pub disk_s: Option<f64>,
    pub frames: u64,
    pub bytes: u64,
}

fn round_s(s: f64) -> f64 {
    if s >= 120.0 { (s / 10.0).floor() * 10.0 } else if s >= 20.0 { (s / 5.0).floor() * 5.0 } else { s.floor().max(1.0) }
}

pub fn recording_length(i: &LengthIn) -> LengthOut {
    let rotation = match (i.planet.as_deref().and_then(rotation_period_hours), i.radius_arcsec, i.detail_arcsec) {
        (Some(p), Some(r), Some(d)) if r > 0.0 && d > 0.0 => {
            let rate = centre_motion_arcsec_per_min(r, p) / 60.0; // arcsec per second
            Some((SMEAR_RECOMMENDED * d / rate, SMEAR_LONGEST * d / rate, rate * 60.0))
        }
        _ => None,
    };
    let per_s = (i.fps * i.frame_bytes as f64).max(1.0);
    let ram_s = i.ram_bytes.map(|b| b as f64 / if i.needs_two_bursts { 2.0 } else { 1.0 } / per_s);
    let disk_s = i.disk_bytes.map(|b| b as f64 * 0.95 / per_s);
    let cap = |want: f64| -> (f64, &'static str) {
        let mut best = (want.min(MAX_RECORDING_S), if want >= MAX_RECORDING_S { "default" } else { "rotation" });
        if let Some(r) = ram_s { if r < best.0 { best = (r, "ram") } }
        if let Some(d) = disk_s { if d < best.0 { best = (d, "disk") } }
        best
    };
    let base = rotation.map_or((MAX_RECORDING_S, MAX_RECORDING_S), |r| (r.0, r.1));
    let (rec, limit) = cap(base.0);
    let (longest, _) = cap(base.1);
    let rec = round_s(rec);
    let longest = round_s(longest).max(rec);
    let limit = if rotation.is_none() && limit == "rotation" { "default" } else { limit };
    LengthOut {
        recommended_s: rec,
        longest_s: longest,
        limit,
        rotation_s: rotation.map(|r| (r.0, r.1)),
        motion_arcsec_per_min: rotation.map(|r| r.2),
        ram_s,
        disk_s,
        frames: (rec * i.fps) as u64,
        bytes: (rec * i.fps) as u64 * i.frame_bytes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skyctl_core::PixelFormat;

    fn lim() -> RoiLimits { RoiLimits { step_x: 2, step_y: 2, step_w: 4, step_h: 2, min_w: 64, min_h: 64 } }

    // ---- Phil's numbers, 2026-12-17: Newtonian 150/750 with a x3 Barlow, 2250 mm, 0.266 arcsec/px, Jupiter 41.1 arcsec, a disc about 145 px across ----

    #[test]
    fn phils_jupiter_disc_gets_a_region_near_his_640_by_480() {
        let r = region(&RegionIn { disc_x: 320.0, disc_y: 240.0, disc_radius_px: 72.5, binning: 1, roi: Roi { x: 100, y: 100, width: 640, height: 480 }, sensor: (1936, 1216), limits: lim() }).unwrap();
        // 4 diameters = 580 wide, 435 high: the steps are 4 and 2
        assert_eq!((r.roi.width, r.roi.height), (580, 436), "{r:?}");
        // the disc stays in the middle: its centre is at 100 + 320 = 420 and 100 + 240 = 340 on the sensor
        assert_eq!((r.roi.x + r.roi.width / 2, r.roi.y + r.roi.height / 2), (420 / 2 * 2, 340 / 2 * 2));
        assert!(!r.whole_sensor);
        assert!(r.same_as_now, "his 640 x 480 is within a tenth of it: nothing to offer");
        assert_eq!(r.frame_w, 580);
    }

    #[test]
    fn a_region_is_never_outside_the_sensor_and_snaps_to_the_steps() {
        // the disc near the top left corner: the region is moved inside
        let r = region(&RegionIn { disc_x: 30.0, disc_y: 20.0, disc_radius_px: 40.0, binning: 1, roi: Roi { x: 0, y: 0, width: 1936, height: 1216 }, sensor: (1936, 1216), limits: lim() }).unwrap();
        assert_eq!((r.roi.x, r.roi.y), (0, 0));
        assert_eq!(r.roi.width % 4, 0);
        assert_eq!(r.roi.height % 2, 0);
        assert!(r.roi.x + r.roi.width <= 1936 && r.roi.y + r.roi.height <= 1216);
        // a tiny disc still gets the minimum width
        assert_eq!(r.roi.width, 320, "{r:?}"); // 4 x 80 = 320
        let tiny = region(&RegionIn { disc_x: 500.0, disc_y: 500.0, disc_radius_px: 10.0, binning: 1, roi: Roi { x: 0, y: 0, width: 1936, height: 1216 }, sensor: (1936, 1216), limits: lim() }).unwrap();
        assert_eq!(tiny.roi.width, 256);
        assert_eq!(tiny.roi.height, 192);
    }

    #[test]
    fn a_large_disc_takes_the_whole_sensor_and_says_so() {
        let r = region(&RegionIn { disc_x: 960.0, disc_y: 600.0, disc_radius_px: 500.0, binning: 1, roi: Roi { x: 0, y: 0, width: 1936, height: 1216 }, sensor: (1936, 1216), limits: lim() }).unwrap();
        assert!(r.whole_sensor && r.same_as_now, "{r:?}");
    }

    #[test]
    fn binning_scales_the_region_into_sensor_pixels() {
        let r = region(&RegionIn { disc_x: 200.0, disc_y: 150.0, disc_radius_px: 36.0, binning: 2, roi: Roi { x: 0, y: 0, width: 1936, height: 1216 }, sensor: (1936, 1216), limits: RoiLimits { step_x: 4, step_y: 4, step_w: 8, step_h: 4, min_w: 128, min_h: 128 } }).unwrap();
        // 4 x 72 = 288 binned px (the minimum is 256), 576 sensor px
        assert_eq!(r.roi.width, 576);
        assert_eq!(r.frame_w, 288);
        assert!((r.roi.x as i64 + r.roi.width as i64 / 2 - 400).abs() <= 4);
    }

    #[test]
    fn a_region_a_step_off_from_the_one_in_use_is_the_same_region() {
        let mk = |roi: Roi, r: f64| region(&RegionIn { disc_x: roi.width as f64 / 2.0, disc_y: roi.height as f64 / 2.0, disc_radius_px: r, binning: 1, roi, sensor: (1936, 1216), limits: lim() }).unwrap();
        let first = mk(Roi { x: 0, y: 0, width: 1936, height: 1216 }, 72.0);
        // the disc now sits in the middle of the new picture and is found 2 px wider
        let again = mk(first.roi, 74.0);
        assert!(again.same_as_now, "{again:?}");
        // a disc twice as big is a different region
        assert!(!mk(first.roi, 150.0).same_as_now);
    }

    #[test]
    fn no_disc_no_region() {
        assert!(region(&RegionIn { disc_x: 1.0, disc_y: 1.0, disc_radius_px: 0.0, binning: 1, roi: Roi { x: 0, y: 0, width: 640, height: 480 }, sensor: (640, 480), limits: lim() }).is_err());
    }

    fn disc_frame(level: f64, hot: bool, saturate_share: f64) -> Frame {
        // 8-bit frame 200 x 200, a disc of radius 40 at its centre with a soft gradient up to `level`, a dark sky
        let (w, h) = (200u32, 200u32);
        let mut d = vec![4u8; (w * h) as usize];
        let mut n = 0;
        for y in 0..h { for x in 0..w {
            let dd = (((x as f64 - 100.0).powi(2) + (y as f64 - 100.0).powi(2)).sqrt()) / 40.0;
            if dd <= 1.0 { d[(y * w + x) as usize] = (255.0 * level * (1.0 - 0.3 * dd * dd)).round() as u8; n += 1; }
        } }
        if hot { d[(10 * w + 10) as usize] = 255; d[(100 * w + 100) as usize] = 255; }
        let k = (n as f64 * saturate_share) as usize;
        let mut c = 0;
        'o: for y in 90..110 { for x in 90..110 { if c >= k { break 'o; } d[(y * w + x) as usize] = 255; c += 1; } }
        Frame::new(w, h, PixelFormat::Mono8, d)
    }

    #[test]
    fn the_level_is_read_on_the_disc_not_on_a_hot_pixel() {
        let f = disc_frame(0.7, true, 0.0);
        let l = disc_level(&f, 100.0, 100.0, 40.0).unwrap();
        // the 99.5th percentile of a disc that peaks at 0.7: close to 0.7, far from the 255 of the pixel on the sky and the one at its centre
        assert!((l.level - 0.7).abs() < 0.03, "{l:?}");
        assert!(l.saturated < 0.001, "one pixel is not saturation: {l:?}");
    }

    #[test]
    fn a_saturated_disc_is_seen() {
        let f = disc_frame(0.9, false, 0.02);
        let l = disc_level(&f, 100.0, 100.0, 40.0).unwrap();
        assert!(l.saturated > 0.015, "{l:?}");
        assert!(l.level > 0.99, "{l:?}");
    }

    #[test]
    fn a_disc_of_a_few_pixels_has_no_level() {
        assert!(disc_level(&disc_frame(0.5, false, 0.0), 100.0, 100.0, 1.5).is_none());
    }

    // a camera: the level is exposure x exp(b x gain), clipped at 1; b is Phil's 0.012 from his 91 % at 395 and 76 % at 380
    fn camera(k: f64, b: f64) -> impl Fn(f64, f64) -> Obs {
        move |e, g| {
            let raw = k * e * (b * g).exp();
            Obs { exposure_us: e, gain: g, level: raw.min(1.0), saturated: if raw > 1.0 { ((raw - 1.0) * 0.5).min(0.2) } else { 0.0 } }
        }
    }

    fn run(cam: &impl Fn(f64, f64) -> Obs, e: f64, g: f64, l: Limits, target: f64) -> LevelOutcome {
        let mut s = LevelSearch::new(e, g, l, target);
        let mut step = s.next(None);
        for _ in 0..20 {
            match step {
                Step::Measure { exposure_us, gain } => step = s.next(Some(cam(exposure_us, gain))),
                Step::Done(o) => return o,
            }
        }
        panic!("the search does not end");
    }

    fn jupiter_limits() -> Limits { Limits { exposure_min_us: 32.0, exposure_max_us: 1_000_000.0, gain_min: 0.0, gain_max: 480.0 } }

    #[test]
    fn phils_jupiter_7_ms_gain_395_comes_down_to_about_gain_372() {
        // 91 % at 7 ms and gain 395: k from that
        let b = 0.012_f64;
        let k = 0.91 / (7000.0 * (b * 395.0).exp());
        let cam = camera(k, b);
        let o = run(&cam, 7000.0, 395.0, jupiter_limits(), 0.70);
        assert_eq!(o.end, LevelEnd::OnTarget, "{o:?}");
        assert_eq!(o.exposure_us, 7000.0, "the exposure stays where the frame rate allows");
        assert!(o.gain >= 366.0 && o.gain <= 378.0, "gain {}", o.gain);
        assert!((o.measured.unwrap().level - 0.70).abs() <= LEVEL_TOLERANCE);
        assert!(o.history.len() <= 4);
        // and his own kept setting, 76 % at 380, is within the 5 points of a 70 % target only just: it is not proposed again when it is on target
        let o2 = run(&cam, 7000.0, 380.0, jupiter_limits(), 0.70);
        assert!(o2.gain < 380.0 + 1.0, "{o2:?}");
    }

    #[test]
    fn a_clipped_reading_asks_for_less_than_it_seems() {
        // 10 ms, gain 370: 97 % with 0.43 % saturated (Phil's third row)
        let b = 0.012_f64;
        let k = 0.97 / (10000.0 * (b * 370.0).exp());
        let cam = camera(k, b);
        let mut s = LevelSearch::new(10000.0, 370.0, jupiter_limits(), 0.70);
        let Step::Measure { .. } = s.next(None) else { panic!() };
        let first = Obs { exposure_us: 10000.0, gain: 370.0, level: 0.97, saturated: 0.0043 };
        match s.next(Some(first)) {
            Step::Measure { gain, .. } => assert!(gain < 370.0 - 20.0, "it must go down by a good step, not by the 0.97 -> 0.70 arithmetic: {gain}"),
            Step::Done(_) => panic!("a saturated disc is not on target"),
        }
        let o = run(&cam, 10000.0, 370.0, jupiter_limits(), 0.70);
        assert_eq!(o.end, LevelEnd::OnTarget, "{o:?}");
    }

    #[test]
    fn venus_1_ms_at_gain_255_is_left_alone() {
        // about 70 % with no saturation (Phil)
        let o = run(&|e, g| Obs { exposure_us: e, gain: g, level: 0.70, saturated: 0.0 }, 1000.0, 255.0, jupiter_limits(), 0.70);
        assert_eq!((o.end, o.exposure_us, o.gain, o.history.len()), (LevelEnd::OnTarget, 1000.0, 255.0, 1));
    }

    #[test]
    fn at_the_top_of_the_gain_the_exposure_is_made_longer() {
        let b = 0.012_f64;
        let l = Limits { gain_max: 300.0, ..jupiter_limits() };
        // a dim planet: at gain 300 and 4 ms it reads 20 %
        let k = 0.20 / (4000.0 * (b * 300.0).exp());
        let o = run(&camera(k, b), 4000.0, 300.0, l, 0.70);
        assert_eq!(o.end, LevelEnd::LongerExposure, "{o:?}");
        assert!(o.exposure_us > 10000.0 && o.exposure_us < 18000.0, "{o:?}");
        assert_eq!(o.gain, 300.0);
    }

    #[test]
    fn at_the_bottom_of_the_gain_the_exposure_is_made_shorter() {
        let b = 0.012_f64;
        let l = Limits { gain_min: 100.0, ..jupiter_limits() };
        // too bright even at gain 100 and 20 ms (a very bright planet, a long exposure): 3 x too much
        let k = 2.1 / (20000.0 * (b * 100.0).exp());
        let o = run(&camera(k, b), 20000.0, 100.0, l, 0.70);
        assert_eq!(o.end, LevelEnd::ShorterExposure, "{o:?}");
        assert!(o.exposure_us < 8000.0 && o.exposure_us > 5000.0, "{o:?}");
    }

    #[test]
    fn a_camera_whose_gain_does_not_follow_the_usual_slope_is_learned() {
        // a gain that doubles the level every 50 units (b = 0.0139), twice the usual 0.0115 per 100... and one that is much weaker
        for b in [0.004, 0.02] {
            let k = 0.30 / (5000.0 * (b * 100.0f64).exp());
            let o = run(&camera(k, b), 5000.0, 100.0, jupiter_limits(), 0.70);
            assert!(o.history.len() <= LevelSearch::MAX_MEASURES);
            assert!((o.measured.unwrap().level - 0.70).abs() <= LEVEL_TOLERANCE + 0.02, "b {b}: {o:?}");
        }
    }

    #[test]
    fn the_search_always_ends() {
        // noise: the camera answers differently every time
        let mut n = 0.0f64;
        let mut s = LevelSearch::new(5000.0, 200.0, jupiter_limits(), 0.7);
        let mut step = s.next(None);
        let mut count = 0;
        loop {
            match step {
                Step::Measure { exposure_us, gain } => { n += 1.0; count += 1; step = s.next(Some(Obs { exposure_us, gain, level: 0.3 + 0.4 * ((n * 1.7).sin().abs()), saturated: 0.0 })) }
                Step::Done(_) => break,
            }
            assert!(count <= LevelSearch::MAX_MEASURES + 1);
        }
    }

    #[test]
    fn the_rate_knee_is_phils_7_ms() {
        // about 114 to 118 fps up to 7 ms, 98 at 10 ms
        let k = frame_rate_knee(&[(1000.0, 118.0), (2000.0, 117.0), (4000.0, 116.0), (7000.0, 114.0), (10000.0, 98.0)]).unwrap();
        assert_eq!(k.exposure_us, 7000.0);
        assert!(k.fell);
        assert_eq!(k.max_fps, 117.0);
    }

    #[test]
    fn the_rate_knee_of_a_usb2_camera_comes_early() {
        let k = frame_rate_knee(&[(1000.0, 77.0), (2000.0, 76.0), (4000.0, 60.0), (7000.0, 58.0)]).unwrap();
        assert_eq!(k.exposure_us, 2000.0);
        assert!(k.fell);
        // a high reading after a fall does not move the knee
        let k = frame_rate_knee(&[(1000.0, 77.0), (2000.0, 76.0), (4000.0, 60.0), (7000.0, 77.0)]).unwrap();
        assert_eq!(k.exposure_us, 2000.0);
    }

    #[test]
    fn a_rate_that_never_falls_has_the_longest_tried_as_its_knee() {
        let k = frame_rate_knee(&[(1000.0, 30.0), (2000.0, 30.0), (4000.0, 29.5)]).unwrap();
        assert_eq!(k.exposure_us, 4000.0);
        assert!(!k.fell);
        assert!(frame_rate_knee(&[]).is_none());
        assert!(frame_rate_knee(&[(1000.0, 0.0)]).is_none());
    }

    #[test]
    fn the_ladder_keeps_to_what_the_camera_allows() {
        assert_eq!(ladder(1500.0, 12000.0), vec![2000.0, 4000.0, 7000.0, 10000.0]);
        assert_eq!(ladder(100000.0, 200000.0), vec![100000.0]);
    }

    #[test]
    fn jupiters_centre_moves_about_0_22_arcsec_a_minute() {
        // Phil: "about 0.22 arcsec per minute, against about 0.8 arcsec resolution for 150 mm"
        let m = centre_motion_arcsec_per_min(41.1 / 2.0, rotation_period_hours("jupiter").unwrap());
        assert!((m - 0.217).abs() < 0.005, "{m}");
        let d = detail_arcsec(Some(150.0), Some(0.266)).unwrap();
        assert!((d - 0.773).abs() < 0.01, "{d}");
    }

    fn phil_length(ram: Option<u64>, two: bool, disk: Option<u64>) -> LengthOut {
        recording_length(&LengthIn { planet: Some("jupiter".into()), radius_arcsec: Some(41.1 / 2.0), detail_arcsec: detail_arcsec(Some(150.0), Some(0.266)), fps: 114.0, frame_bytes: 640 * 480, ram_bytes: ram, needs_two_bursts: two, disk_bytes: disk })
    }

    #[test]
    fn phils_jupiter_recording_is_between_90_s_and_3_minutes() {
        let l = phil_length(None, false, None);
        assert_eq!(l.limit, "rotation");
        assert!(l.recommended_s >= 90.0 && l.recommended_s <= 120.0, "{l:?}");
        assert!(l.longest_s >= 150.0 && l.longest_s <= 180.0, "{l:?}");
        let (a, b) = l.rotation_s.unwrap();
        assert!((a - 107.0).abs() < 8.0 && (b - 171.0).abs() < 12.0, "{a} {b}");
    }

    #[test]
    fn phils_ram_buffer_cuts_a_two_minute_recording() {
        // 4.4 GB: 2 minutes at 114 fps is 13,700 frames, 4.2 GB: one burst only (as the notice said); stacked from memory it needs two
        let one = phil_length(Some(4_400_000_000), false, None);
        assert_eq!(one.limit, "rotation", "one burst of 4.4 GB holds {:?} s: more than the rotation allows", one.ram_s);
        assert!((one.ram_s.unwrap() - 125.6).abs() < 1.0, "{:?}", one.ram_s);
        let two = phil_length(Some(4_400_000_000), true, None);
        assert_eq!(two.limit, "ram");
        assert!(two.recommended_s <= 62.0 && two.recommended_s >= 55.0, "{two:?}");
        // 90 s gave 10,576 frames, 3.2 GB (Phil): 10,260 frames at 114 fps for 90 s, close, and it fits one burst
        assert!(10_300.0 * 307_200.0 < 4.4e9);
    }

    #[test]
    fn a_small_drive_limits_the_recording() {
        let l = phil_length(None, false, Some(3_000_000_000));
        assert_eq!(l.limit, "disk");
        assert!(l.disk_s.unwrap() > 75.0 && l.disk_s.unwrap() < 90.0, "{:?}", l.disk_s);
    }

    #[test]
    fn without_a_planet_the_length_is_the_default_cap() {
        let l = recording_length(&LengthIn { planet: None, radius_arcsec: None, detail_arcsec: None, fps: 60.0, frame_bytes: 300_000, ram_bytes: None, needs_two_bursts: false, disk_bytes: None });
        assert_eq!((l.limit, l.recommended_s, l.rotation_s), ("default", 600.0, None));
    }

    #[test]
    fn venus_and_mars_may_be_recorded_longer_than_jupiter() {
        let venus = recording_length(&LengthIn { planet: Some("venus".into()), radius_arcsec: Some(15.4), detail_arcsec: Some(0.77), fps: 60.0, frame_bytes: 300_000, ram_bytes: None, needs_two_bursts: false, disk_bytes: None });
        assert_eq!(venus.limit, "default");
        let mars = recording_length(&LengthIn { planet: Some("mars".into()), radius_arcsec: Some(7.0), detail_arcsec: Some(0.77), fps: 60.0, frame_bytes: 300_000, ram_bytes: None, needs_two_bursts: false, disk_bytes: None });
        assert!(mars.recommended_s > 300.0, "{mars:?}");
    }
}
