//! A simulated guide camera (slice G2 of docs/project/deep-sky/guiding-sources.md), outside the engine and without any I/O.
//!
//! It renders mono 16 bit frames of a seeded star field and ties them to a small mount model, so the star guider of
//! [`crate::starguide`] can be tested against a camera instead of against hand-made frames. What it models, all of it deterministic
//! for a seed:
//!
//! * the pixel scale, from the guide optics (focal length and pixel size are settings, not constants);
//! * the pointing: pulses move the stars along the camera's RA and Dec axes (angle, mirroring and a pier flip are settings);
//! * the mount's errors: a periodic error (a sine, amplitude and period are settings), a linear drift per axis;
//! * the atmosphere: seeing jitter that is correlated in time and averages down in a long exposure;
//! * the camera: Gaussian stars whose signal grows with the exposure, a sky background, dark current, read and shot noise, hot pixels;
//! * events on the simulated clock: cloud (transmission), a satellite trail, saturation.
//!
//! * optionally (`dec_backlash_arcsec`, off by default) the Dec backlash: after a reversal the first part of a Dec pulse's travel is lost.
//!
//! Not modelled: field rotation, star colour, hot columns, frame transfer time. Unverified against a
//! real sky: the numbers are plausible, not measured.
//!
//! The engine's own simulated cameras are not touched; a later slice wraps this type in the `Camera` trait.

use crate::starguide::StarCalibration;
use skyctl_core::Vec2;

/// Arc seconds per pixel for guide optics.
pub fn arcsec_per_px(focal_mm: f64, pixel_um: f64) -> f64 {
    206.264806 * pixel_um / focal_mm
}

/// A small deterministic random source (SplitMix64); no dependency, same numbers on every platform.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed ^ 0x9E37_79B9_7F4A_7C15)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// Uniform in [0, 1).
    pub fn uniform(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
    /// Standard normal (Box-Muller).
    pub fn gauss(&mut self) -> f64 {
        let u1 = self.uniform().max(1e-300);
        let u2 = self.uniform();
        (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
    }
}

/// Something that happens on the simulated clock (seconds since the camera was made), judged at the middle of each exposure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SimEvent {
    /// Stars are dimmed to `transmission` (0 to 1) from `start` to `end`.
    Cloud { start: f64, end: f64, transmission: f64 },
    /// A bright trail across the frame in the frame whose middle falls in the window: from (x0, y0) to (x1, y1), `flux` counts per
    /// pixel along its line (at one second of exposure), `sigma` wide.
    Satellite { start: f64, end: f64, x0: f64, y0: f64, x1: f64, y1: f64, flux: f64 },
    /// The stars are `gain` times brighter (a bright star, a wrong exposure): the bright ones saturate.
    Saturate { start: f64, end: f64, gain: f64 },
}

#[derive(Clone, Debug)]
pub struct SimGuideConfig {
    pub width: usize,
    pub height: usize,
    pub seed: u64,
    /// The guide optics.
    pub focal_mm: f64,
    pub pixel_um: f64,
    /// The declination (degrees) the guide pulses and the periodic error are scaled for (RA motion on the sky shrinks with cos).
    pub dec_deg: f64,
    /// The camera's angle: the image direction of RA+ is (cos, sin) of this, in degrees; Dec+ is 90 degrees further (or the other way
    /// when `mirrored`).
    pub camera_angle_deg: f64,
    pub mirrored: bool,
    /// The guide rate as a fraction of the sidereal rate (15.0417 arc seconds a second).
    pub guide_rate: f64,
    /// A sine in RA: amplitude (arc seconds on the sky, half the peak to peak), period (seconds) and phase (radians).
    pub pe_amp_arcsec: f64,
    pub pe_period_s: f64,
    pub pe_phase: f64,
    /// A linear drift in arc seconds a second on the sky along RA and along Dec (polar alignment, flexure, refraction).
    pub drift_ra_arcsec_s: f64,
    pub drift_dec_arcsec_s: f64,
    /// Seeing: the RMS jitter of a star (arc seconds, per axis) in a very short exposure, and its correlation time (seconds).
    pub seeing_arcsec: f64,
    pub seeing_tau_s: f64,
    /// The stars: how many, the Gaussian sigma (pixels), the signal of the faintest in counts a second and the brightest-to-faintest ratio.
    pub star_count: usize,
    pub star_sigma_px: f64,
    pub faintest_flux_per_s: f64,
    pub flux_ratio: f64,
    /// The camera: background (counts), dark current (counts a second), read noise (counts RMS), hot pixels (count and height).
    pub background: f64,
    pub dark_per_s: f64,
    pub read_noise: f64,
    pub hot_pixels: usize,
    pub hot_height: f64,
    /// Shot noise on or off (with `read_noise` 0 and this false a frame is noiseless).
    pub shot_noise: bool,
    pub full_scale: f64,
    /// Dec backlash (arc seconds of travel lost after every reversal of the Dec pulses, and before the first one). 0 is none.
    pub dec_backlash_arcsec: f64,
    /// The same play given as milliseconds of Dec guide pulse (added to the above).
    pub dec_backlash_ms: f64,
    /// Polar alignment error (arc minutes): a Dec drift of this error, added to `drift_dec_arcsec_s`.
    pub polar_error_arcmin: f64,
    pub events: Vec<SimEvent>,
}

impl Default for SimGuideConfig {
    /// A 640 x 480 guide camera with 3.75 micron pixels on 240 mm (3.2 arc seconds a pixel) at declination 30, half-sidereal guide rate, a
    /// 10 arc second periodic error over 480 s, a slow drift, and 1.2 arc seconds of seeing.
    fn default() -> Self {
        SimGuideConfig {
            width: 640,
            height: 480,
            seed: 1,
            focal_mm: 240.0,
            pixel_um: 3.75,
            dec_deg: 30.0,
            camera_angle_deg: 20.0,
            mirrored: false,
            guide_rate: 0.5,
            pe_amp_arcsec: 10.0,
            pe_period_s: 480.0,
            pe_phase: 0.0,
            drift_ra_arcsec_s: 0.02,
            drift_dec_arcsec_s: -0.015,
            seeing_arcsec: 0.8,
            seeing_tau_s: 1.5,
            star_count: 70,
            star_sigma_px: 1.8,
            faintest_flux_per_s: 2500.0,
            flux_ratio: 16.0,
            background: 800.0,
            dark_per_s: 2.0,
            read_noise: 4.0,
            hot_pixels: 12,
            hot_height: 6000.0,
            shot_noise: true,
            full_scale: 65535.0,
            dec_backlash_arcsec: 0.0,
            dec_backlash_ms: 0.0,
            polar_error_arcmin: 0.0,
            events: Vec::new(),
        }
    }
}

impl SimGuideConfig {
    /// No noise of any kind and no seeing: a frame is the model, exactly.
    pub fn perfect() -> SimGuideConfig {
        SimGuideConfig { seeing_arcsec: 0.0, read_noise: 0.0, shot_noise: false, hot_pixels: 0, dark_per_s: 0.0, ..SimGuideConfig::default() }
    }
    pub fn scale(&self) -> f64 {
        arcsec_per_px(self.focal_mm, self.pixel_um)
    }
}

#[derive(Clone, Copy, Debug)]
struct CatStar {
    /// Where the star is on the frame when the pointing error is zero.
    x: f64,
    y: f64,
    flux_per_s: f64,
}

const SIDEREAL_ARCSEC_S: f64 = 15.0417;

#[derive(Clone, Debug)]
pub struct SimGuideCamera {
    cfg: SimGuideConfig,
    rng: Rng,
    stars: Vec<CatStar>,
    hot: Vec<(usize, usize)>,
    /// The simulated clock (seconds).
    t: f64,
    /// Pixels moved along the two axes by the pulses so far.
    pulsed: (f64, f64),
    /// Which way the image moves for each axis (turned by a flip).
    flip: bool,
    seeing: (f64, f64),
    /// Dec backlash still to be taken up (pixels), and the sign of the last Dec pulse (0 before the first).
    lash_left: f64,
    last_dec_sign: f64,
}

impl SimGuideCamera {
    pub fn new(cfg: SimGuideConfig) -> SimGuideCamera {
        let mut rng = Rng::new(cfg.seed);
        let margin = 40.0;
        let mut stars: Vec<CatStar> = Vec::new();
        let mut guard = 0;
        while stars.len() < cfg.star_count && guard < cfg.star_count * 200 {
            guard += 1;
            let x = -margin + rng.uniform() * (cfg.width as f64 + 2.0 * margin);
            let y = -margin + rng.uniform() * (cfg.height as f64 + 2.0 * margin);
            if stars.iter().any(|s| (s.x - x).hypot(s.y - y) < 30.0) {
                continue;
            }
            // Many faint stars, few bright ones: a power law in the signal.
            let u = rng.uniform();
            let flux = cfg.faintest_flux_per_s * cfg.flux_ratio.powf(u * u);
            stars.push(CatStar { x, y, flux_per_s: flux });
        }
        let mut hot = Vec::new();
        for _ in 0..cfg.hot_pixels {
            hot.push((2 + (rng.uniform() * (cfg.width as f64 - 4.0)) as usize, 2 + (rng.uniform() * (cfg.height as f64 - 4.0)) as usize));
        }
        let seeing = (rng.gauss() * cfg.seeing_arcsec, rng.gauss() * cfg.seeing_arcsec);
        let cfg_lash = cfg.dec_backlash_arcsec.max(0.0) / cfg.scale();
        SimGuideCamera { cfg, rng, stars, hot, t: 0.0, pulsed: (0.0, 0.0), flip: false, seeing, lash_left: cfg_lash, last_dec_sign: 0.0 }
    }

    pub fn config(&self) -> &SimGuideConfig {
        &self.cfg
    }
    pub fn width(&self) -> usize {
        self.cfg.width
    }
    pub fn height(&self) -> usize {
        self.cfg.height
    }
    /// The simulated clock (seconds).
    pub fn time(&self) -> f64 {
        self.t
    }
    /// The hot pixels (x, y).
    pub fn hot_pixels(&self) -> &[(usize, usize)] {
        &self.hot
    }
    pub fn add_event(&mut self, e: SimEvent) {
        self.cfg.events.push(e);
    }

    fn dirs(&self) -> (Vec2, Vec2) {
        let a = self.cfg.camera_angle_deg.to_radians();
        let ra = Vec2::new(a.cos(), a.sin());
        let s = if self.cfg.mirrored { -1.0 } else { 1.0 };
        let dec = Vec2::new(-a.sin() * s, a.cos() * s);
        if self.flip { (Vec2::new(-ra.x, -ra.y), Vec2::new(-dec.x, -dec.y)) } else { (ra, dec) }
    }

    /// Pixels a second the image moves for a guide pulse, along RA and along Dec.
    pub fn pulse_rates_px_s(&self) -> (f64, f64) {
        let rate = self.cfg.guide_rate * SIDEREAL_ARCSEC_S / self.cfg.scale();
        (rate * self.cfg.dec_deg.to_radians().cos(), rate)
    }

    /// What a perfect calibration of this camera would say (for tests: the guider's own calibration comes from measuring).
    pub fn true_calibration(&self) -> StarCalibration {
        let (ra, dec) = self.dirs();
        let (r, d) = self.pulse_rates_px_s();
        StarCalibration { ra_dir: ra, dec_dir: dec, ra_rate: r, dec_rate: d, dec_deg: self.cfg.dec_deg }
    }

    /// The mount's guide pulse: signed milliseconds, positive is RA+ (or Dec+), moving the star along that axis. Applied at once.
    pub fn pulse_ra(&mut self, ms: f64) {
        self.pulsed.0 += self.pulse_rates_px_s().0 * ms / 1000.0;
    }
    pub fn pulse_dec(&mut self, ms: f64) {
        let dist = self.pulse_rates_px_s().1 * ms / 1000.0;
        let sign = if dist > 0.0 { 1.0 } else if dist < 0.0 { -1.0 } else { return };
        let lash = self.cfg.dec_backlash_arcsec.max(0.0) / self.cfg.scale() + self.pulse_rates_px_s().1 * self.cfg.dec_backlash_ms.max(0.0) / 1000.0;
        if self.last_dec_sign != 0.0 && sign != self.last_dec_sign {
            self.lash_left = lash;
        }
        self.last_dec_sign = sign;
        let absorbed = dist.abs().min(self.lash_left);
        self.lash_left -= absorbed;
        self.pulsed.1 += dist - sign * absorbed;
    }
    /// The mount flipped over the pier: the picture turns by 180 degrees (the motions reverse).
    pub fn flip_pier(&mut self) {
        self.flip = !self.flip;
    }
    /// Moves the stars by `v` image pixels as a hand slew or a dither would (not a pulse; the same effect).
    pub fn nudge_px(&mut self, v: Vec2) {
        let (ra, dec) = self.dirs();
        let det = ra.x * dec.y - ra.y * dec.x;
        self.pulsed.0 += (v.x * dec.y - v.y * dec.x) / det;
        self.pulsed.1 += (ra.x * v.y - ra.y * v.x) / det;
    }

    /// The slow part of the mount error along the axes (pixels) at time `t`, without the pulses: the periodic error and the drift.
    fn mount_error_px(&self, t: f64) -> (f64, f64) {
        let s = self.cfg.scale();
        let c = self.cfg.dec_deg.to_radians().cos();
        let pe = if self.cfg.pe_period_s > 0.0 { self.cfg.pe_amp_arcsec * (std::f64::consts::TAU * t / self.cfg.pe_period_s + self.cfg.pe_phase).sin() } else { 0.0 };
        let pe0 = if self.cfg.pe_period_s > 0.0 { self.cfg.pe_amp_arcsec * self.cfg.pe_phase.sin() } else { 0.0 };
        // The error is measured from where the camera started, so a fresh camera has every star at its catalogue place.
        // PHD2's published relation: error (arc minutes) = 3.81 x drift (arc seconds a minute) / cos(dec)
        let polar = self.cfg.polar_error_arcmin * c / 3.81 / 60.0;
        ((pe - pe0 + self.cfg.drift_ra_arcsec_s * t) * c / s, (self.cfg.drift_dec_arcsec_s + polar) * t / s)
    }

    /// Where the picture is now (image pixels from the catalogue places), without seeing: pulses, periodic error and drift, at `t`.
    pub fn offset_at(&self, t: f64) -> Vec2 {
        let (ra, dec) = self.dirs();
        let (me_ra, me_dec) = self.mount_error_px(t);
        let a = self.pulsed.0 + me_ra;
        let b = self.pulsed.1 + me_dec;
        Vec2::new(ra.x * a + dec.x * b, ra.y * a + dec.y * b)
    }

    /// The model's offset now (no seeing).
    pub fn truth(&self) -> Vec2 {
        self.offset_at(self.t)
    }

    /// The model's place of catalogue star `i` now (no seeing).
    pub fn star_position(&self, i: usize) -> Vec2 {
        let o = self.truth();
        Vec2::new(self.stars[i].x + o.x, self.stars[i].y + o.y)
    }
    pub fn star_count(&self) -> usize {
        self.stars.len()
    }

    /// Takes the star nearest to `p` out of the sky (a test: a star that is lost for good).
    pub fn hide_star_near(&mut self, p: Vec2) {
        let d = |i: usize| (self.star_position(i) - p).len();
        if let Some(i) = (0..self.stars.len()).min_by(|&a, &b| d(a).total_cmp(&d(b))) {
            self.stars.remove(i);
        }
    }

    /// Lets time pass with no exposure.
    pub fn advance(&mut self, secs: f64) {
        self.t += secs.max(0.0);
    }

    fn step_seeing(&mut self, dt: f64) {
        let sigma = self.cfg.seeing_arcsec;
        if sigma <= 0.0 {
            self.seeing = (0.0, 0.0);
            return;
        }
        let rho = (-dt / self.cfg.seeing_tau_s.max(1e-6)).exp();
        let k = (1.0 - rho * rho).sqrt() * sigma;
        self.seeing = (rho * self.seeing.0 + k * self.rng.gauss(), rho * self.seeing.1 + k * self.rng.gauss());
    }

    /// One exposure of `secs` seconds: the frame, row by row, `width * height` values. The clock moves on by `secs`; the picture is where it
    /// is in the middle of the exposure, seeing is averaged over the exposure.
    pub fn expose(&mut self, secs: f64) -> Vec<u16> {
        let secs = secs.max(1e-3);
        let mid = self.t + 0.5 * secs;
        self.step_seeing(secs);
        // A long exposure averages the jitter: about sqrt(tau / exposure) of it is left.
        let avg = if secs > self.cfg.seeing_tau_s { (self.cfg.seeing_tau_s / secs).sqrt() } else { 1.0 };
        let s = self.cfg.scale();
        let shake = Vec2::new(self.seeing.0 * avg / s, self.seeing.1 * avg / s);
        let off = self.offset_at(mid);
        let (w, h) = (self.cfg.width, self.cfg.height);

        let mut trans = 1.0;
        let mut gain = 1.0;
        let mut trails: Vec<SimEvent> = Vec::new();
        for e in &self.cfg.events {
            match *e {
                SimEvent::Cloud { start, end, transmission } if mid >= start && mid < end => trans *= transmission.clamp(0.0, 1.0),
                SimEvent::Saturate { start, end, gain: g } if mid >= start && mid < end => gain *= g,
                SimEvent::Satellite { start, end, .. } if mid >= start && mid < end => trails.push(*e),
                _ => {}
            }
        }

        let mut signal = vec![0.0f64; w * h];
        let sig = self.cfg.star_sigma_px;
        let rad = (4.5 * sig).ceil() as isize;
        let norm = 1.0 / (2.0 * std::f64::consts::PI * sig * sig);
        for st in &self.stars {
            let cx = st.x + off.x + shake.x;
            let cy = st.y + off.y + shake.y;
            let total = st.flux_per_s * secs * trans * gain;
            let (ix, iy) = (cx.round() as isize, cy.round() as isize);
            for y in (iy - rad).max(0)..=(iy + rad).min(h as isize - 1) {
                for x in (ix - rad).max(0)..=(ix + rad).min(w as isize - 1) {
                    let d2 = (x as f64 - cx).powi(2) + (y as f64 - cy).powi(2);
                    signal[y as usize * w + x as usize] += total * norm * (-d2 / (2.0 * sig * sig)).exp();
                }
            }
        }
        for e in trails {
            if let SimEvent::Satellite { x0, y0, x1, y1, flux, .. } = e {
                let (dx, dy) = (x1 - x0, y1 - y0);
                let len2 = (dx * dx + dy * dy).max(1e-9);
                for y in 0..h {
                    for x in 0..w {
                        let t = (((x as f64 - x0) * dx + (y as f64 - y0) * dy) / len2).clamp(0.0, 1.0);
                        let d2 = (x as f64 - (x0 + t * dx)).powi(2) + (y as f64 - (y0 + t * dy)).powi(2);
                        if d2 < 25.0 * sig * sig {
                            signal[y * w + x] += flux * secs * (-d2 / (2.0 * sig * sig)).exp();
                        }
                    }
                }
            }
        }

        let base = self.cfg.background + self.cfg.dark_per_s * secs;
        let mut out = vec![0u16; w * h];
        for i in 0..w * h {
            let mean = base + signal[i];
            let mut v = mean;
            if self.cfg.shot_noise {
                v += mean.max(0.0).sqrt() * self.rng.gauss();
            }
            if self.cfg.read_noise > 0.0 {
                v += self.cfg.read_noise * self.rng.gauss();
            }
            out[i] = v.round().clamp(0.0, self.cfg.full_scale) as u16;
        }
        for &(x, y) in &self.hot {
            let i = y * w + x;
            out[i] = (out[i] as f64 + self.cfg.hot_height).clamp(0.0, self.cfg.full_scale) as u16;
        }
        self.t += secs;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::starguide::*;

    fn lock(cam: &mut SimGuideCamera, exp: f64) -> StarTracker {
        let f = cam.expose(exp);
        StarTracker::lock_on(cam.width(), cam.height(), &f, TrackParams::default()).expect("locked")
    }

    #[test]
    fn the_scale_comes_from_the_optics() {
        assert!((arcsec_per_px(240.0, 3.75) - 3.2227).abs() < 0.001);
        let a = SimGuideCamera::new(SimGuideConfig { focal_mm: 120.0, ..SimGuideConfig::perfect() });
        let b = SimGuideCamera::new(SimGuideConfig { focal_mm: 240.0, ..SimGuideConfig::perfect() });
        assert!((a.pulse_rates_px_s().1 / b.pulse_rates_px_s().1 - 0.5).abs() < 1e-9);
    }

    #[test]
    fn a_perfect_frame_has_the_stars_where_the_model_says() {
        let mut cam = SimGuideCamera::new(SimGuideConfig::perfect());
        cam.advance(100.0);
        cam.pulse_ra(700.0);
        cam.pulse_dec(-400.0);
        let f = cam.expose(2.0);
        let p = Prepared::new(cam.width(), cam.height(), &f).unwrap();
        let params = FindParams::default();
        let found = auto_find(&p, &params);
        assert!(found.len() >= 3);
        let mid_truth = cam.offset_at(cam.time() - 1.0);
        for s in &found {
            let best = (0..cam.star_count())
                .map(|i| {
                    let c = Vec2::new(cam.stars[i].x + mid_truth.x, cam.stars[i].y + mid_truth.y);
                    (c.x - s.x).hypot(c.y - s.y)
                })
                .fold(f64::MAX, f64::min);
            assert!(best < 0.05, "a star is {best} px from the model");
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_frames_and_another_seed_does_not() {
        let mk = |seed| {
            let mut c = SimGuideCamera::new(SimGuideConfig { seed, ..SimGuideConfig::default() });
            c.pulse_ra(300.0);
            let a = c.expose(2.0);
            let b = c.expose(2.0);
            (a, b)
        };
        assert_eq!(mk(7), mk(7));
        assert_ne!(mk(7).0, mk(8).0);
    }

    #[test]
    fn the_tracker_measures_the_model_through_noisy_frames() {
        let mut cam = SimGuideCamera::new(SimGuideConfig { seeing_arcsec: 0.0, ..SimGuideConfig::default() });
        let mut tr = lock(&mut cam, 2.0);
        let first = cam.truth();
        let mut worst: f64 = 0.0;
        for k in 0..20 {
            cam.pulse_ra(150.0 * ((k % 3) as f64 - 1.0));
            cam.pulse_dec(90.0);
            let f = cam.expose(2.0);
            let m = tr.measure(cam.width(), cam.height(), &f);
            let want = cam.offset_at(cam.time() - 1.0);
            let got = m.offset.expect("a measurement");
            worst = worst.max((got.x - (want.x - first.x)).hypot(got.y - (want.y - first.y)));
        }
        assert!(worst < 0.15, "worst error {worst} px");
    }

    #[test]
    fn periodic_error_and_drift_move_the_picture_as_set() {
        let cfg = SimGuideConfig { pe_amp_arcsec: 9.66, pe_period_s: 400.0, drift_ra_arcsec_s: 0.0, drift_dec_arcsec_s: 0.0, camera_angle_deg: 0.0, dec_deg: 0.0, ..SimGuideConfig::perfect() };
        let cam = SimGuideCamera::new(cfg);
        let peak = cam.offset_at(100.0);
        assert!((peak.x - 9.66 / cam.config().scale()).abs() < 1e-9 && peak.y.abs() < 1e-9);
        let back = cam.offset_at(400.0);
        assert!(back.x.abs() < 1e-9);
        let d = SimGuideCamera::new(SimGuideConfig { pe_amp_arcsec: 0.0, drift_dec_arcsec_s: 0.3, camera_angle_deg: 0.0, ..SimGuideConfig::perfect() });
        assert!((d.offset_at(10.0).y - 3.0 / d.config().scale()).abs() < 1e-9);
    }

    #[test]
    fn seeing_is_correlated_and_averages_in_a_long_exposure() {
        let rms = |exp: f64| {
            let mut c = SimGuideCamera::new(SimGuideConfig { seeing_arcsec: 1.0, seeing_tau_s: 1.0, seed: 3, star_count: 0, ..SimGuideConfig::perfect() });
            let mut sum = 0.0;
            let n = 400;
            for _ in 0..n {
                c.step_seeing(exp);
                let avg = if exp > 1.0 { (1.0 / exp).sqrt() } else { 1.0 };
                sum += (c.seeing.0 * avg).powi(2);
            }
            (sum / n as f64).sqrt()
        };
        assert!(rms(0.2) > 0.7 && rms(0.2) < 1.3);
        assert!(rms(16.0) < 0.5 * rms(0.2));
        // Correlated: a short step changes little.
        let mut c = SimGuideCamera::new(SimGuideConfig { seeing_arcsec: 1.0, seeing_tau_s: 5.0, seed: 4, ..SimGuideConfig::perfect() });
        let before = c.seeing;
        c.step_seeing(0.1);
        assert!((c.seeing.0 - before.0).abs() < 0.5);
    }

    #[test]
    fn hot_pixels_are_there_and_the_guider_removes_them() {
        let mut cam = SimGuideCamera::new(SimGuideConfig { hot_pixels: 15, ..SimGuideConfig::default() });
        let f = cam.expose(2.0);
        let p = Prepared::new(cam.width(), cam.height(), &f).unwrap();
        assert!(p.hot_pixels >= 12, "removed {}", p.hot_pixels);
        for s in auto_find(&p, &FindParams::default()) {
            assert!(cam.hot_pixels().iter().all(|&(x, y)| (s.x - x as f64).hypot(s.y - y as f64) > 3.0));
        }
    }

    #[test]
    fn a_cloud_loses_the_star_and_it_is_found_again() {
        let mut cam = SimGuideCamera::new(SimGuideConfig { seeing_arcsec: 0.0, ..SimGuideConfig::default() });
        let mut tr = lock(&mut cam, 2.0);
        let t0 = cam.time();
        cam.add_event(SimEvent::Cloud { start: t0 + 4.0, end: t0 + 12.0, transmission: 0.0 });
        let mut lost = 0;
        let mut last = None;
        for _ in 0..10 {
            let f = cam.expose(2.0);
            let m = tr.measure(cam.width(), cam.height(), &f);
            if m.offset.is_none() {
                lost += 1;
            }
            last = m.offset;
        }
        assert!(lost >= 3, "lost {lost}");
        let want = cam.truth();
        let got = last.expect("found again");
        // The first light of the lock was at time 0 and the model has moved on by the error since: compare against the model.
        assert!((got.x - (want.x - cam.offset_at(1.0).x)).abs() < 1.0);
    }

    #[test]
    fn saturation_and_a_satellite_trail_are_seen() {
        let mut cam = SimGuideCamera::new(SimGuideConfig::default());
        let t0 = cam.time();
        cam.add_event(SimEvent::Saturate { start: t0 + 2.0, end: t0 + 4.0, gain: 40.0 });
        cam.add_event(SimEvent::Satellite { start: t0 + 4.0, end: t0 + 6.0, x0: 0.0, y0: 100.0, x1: 639.0, y1: 380.0, flux: 3000.0 });
        let normal = cam.expose(2.0);
        let sat = cam.expose(2.0);
        let trail = cam.expose(2.0);
        let max = |f: &[u16]| f.iter().copied().max().unwrap();
        assert!(max(&sat) == 65535 && max(&normal) < 40000);
        let on_trail = trail[(100 + 140) * 640 + 320] as i32;
        assert!(on_trail > normal[(100 + 140) * 640 + 320] as i32 + 2000);
    }

    fn calibrate(cam: &mut SimGuideCamera) -> StarCalibration {
        let mut tr = lock(cam, 1.0);
        let (secs, dec) = (2.0, cam.config().dec_deg);
        cam.pulse_ra(secs * 1000.0);
        let f = cam.expose(1.0);
        let a = tr.measure(cam.width(), cam.height(), &f).offset.expect("ra move");
        cam.pulse_ra(-secs * 1000.0);
        cam.pulse_dec(secs * 1000.0);
        let f = cam.expose(1.0);
        let b = tr.measure(cam.width(), cam.height(), &f).offset.expect("dec move");
        cam.pulse_dec(-secs * 1000.0);
        // Take the unwanted slow error out: both measurements include the same drift, the difference of their offsets is the dec move.
        let ra_move = a;
        let dec_move = Vec2::new(b.x - a.x + (cam.pulse_rates_px_s().0 * secs) * cam.dirs().0.x, b.y - a.y + (cam.pulse_rates_px_s().0 * secs) * cam.dirs().0.y);
        StarCalibration::from_motion(ra_move, secs, dec_move, secs, dec).expect("calibration")
    }

    #[test]
    fn calibration_through_the_camera_finds_the_axes() {
        let mut cam = SimGuideCamera::new(SimGuideConfig { pe_amp_arcsec: 0.0, drift_ra_arcsec_s: 0.0, drift_dec_arcsec_s: 0.0, seeing_arcsec: 0.0, ..SimGuideConfig::default() });
        let truth = cam.true_calibration();
        let cal = calibrate(&mut cam);
        assert!((cal.ra_dir.x - truth.ra_dir.x).abs() < 0.03 && (cal.ra_dir.y - truth.ra_dir.y).abs() < 0.03);
        assert!((cal.dec_dir.x - truth.dec_dir.x).abs() < 0.05 && (cal.dec_dir.y - truth.dec_dir.y).abs() < 0.05);
        assert!((cal.ra_rate / truth.ra_rate - 1.0).abs() < 0.05);
    }

    /// Runs a loop of 2 s frames; with `guided` the guider's pulses go back into the camera. Returns the RMS of the measured error (px).
    fn run(guided: bool, flip_midway: bool) -> f64 {
        let mut cam = SimGuideCamera::new(SimGuideConfig { seed: 11, ..SimGuideConfig::default() });
        let cal = cam.true_calibration();
        let mut tr = lock(&mut cam, 2.0);
        let mut guide = StarGuide::new(cal, GuideParams::default());
        let dec = cam.config().dec_deg;
        let (mut sum, mut n) = (0.0, 0);
        for k in 0..240 {
            if flip_midway && k == 120 {
                cam.flip_pier();
                guide.cal = guide.cal.turned_over();
                tr = lock(&mut cam, 2.0);
                guide.reset();
            }
            let f = cam.expose(2.0);
            let m = tr.measure(cam.width(), cam.height(), &f);
            if let Some(o) = m.offset {
                if k >= 20 {
                    sum += o.x * o.x + o.y * o.y;
                    n += 1;
                }
                if guided {
                    let s = guide.step(o, dec);
                    cam.pulse_ra(s.ra_ms);
                    cam.pulse_dec(s.dec_ms);
                }
            }
        }
        (sum / n.max(1) as f64).sqrt()
    }

    #[test]
    fn the_closed_loop_holds_what_the_unguided_mount_loses() {
        let unguided = run(false, false);
        let guided = run(true, false);
        eprintln!("unguided {unguided:.2} px, guided {guided:.2} px");
        assert!(unguided > 2.0, "the model should drift: {unguided}");
        assert!(guided < 1.0, "guided {guided}");
        assert!(guided < unguided / 4.0);
    }

    #[test]
    fn guiding_continues_after_a_flip_with_the_turned_over_calibration() {
        let g = run(true, true);
        assert!(g < 1.2, "guided across a flip {g}");
    }
    #[test]
    fn dec_backlash_is_off_by_default_and_eats_the_first_travel_after_a_reversal() {
        let mut off = SimGuideCamera::new(SimGuideConfig::perfect());
        off.pulse_dec(1000.0);
        off.pulse_dec(-1000.0);
        assert!(off.truth().len() < 1e-9, "no lash: out and back is zero");
        let cfg = SimGuideConfig { dec_backlash_arcsec: 4.0, ..SimGuideConfig::perfect() };
        let lash_px = 4.0 / cfg.scale();
        let mut on = SimGuideCamera::new(cfg);
        let rate = on.pulse_rates_px_s().1;
        on.pulse_dec(1000.0);
        assert!((on.truth().len() - (rate - lash_px)).abs() < 1e-9, "the first pulse takes up the lash too");
        on.pulse_dec(1000.0);
        assert!((on.truth().len() - (2.0 * rate - lash_px)).abs() < 1e-9, "the same direction loses nothing more");
        on.pulse_dec(-1000.0);
        assert!((on.truth().len() - rate).abs() < 1e-9, "a reversal loses the lash again");
    }
}
