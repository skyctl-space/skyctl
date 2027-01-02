//! One "Aggressiveness" setting (0 gentle ... 100 firm) for the guider, mapped onto the four numbers that decide how hard it chases
//! the measured error: the averaging window, the dead band, the gain and the fast-correction threshold.
//!
//! Why it exists (2026-12-17, Moon in wind): the seeing jumped, the guider chased a crater by 50 to 124 px and the owner had to
//! find four sliders and guess. The mapping is here, in one place, and the server hands it to the page (`PUT /api/guiding/aggressiveness`),
//! so the page does not hold a second copy. The five stored parameters (`PUT /api/guiding/params`) stay as they were.
//!
//! The speed (`speed`, `fast_speed`) is NOT part of it: the pulse is sized from the calibrated rate, a different speed is an untested
//! change of that rate on the real mounts, and the numbers below already change how much and how often it pulses.
//! The integral term and the right-ascension dead band of the Planet profile, and the Moon's median and scatter hold, are fixed
//! by the profile and not touched.
//!
//! Two baselines, because the Moon's preset (`GuideParams::moon`) is a floor on the dead band and a ceiling on the gain by the owner's
//! decision, so it cannot be made firmer than it is:
//! - `Baseline::Standard` (the Sun, planets, other): 50 is today's default (10 s, 3 px, 0.7, 20 px), 0 is the wind end, 100 the firm end.
//! - `Baseline::Planet`: as Standard above 50, but its gentle end is the planet limit (10 s, 4 px, gain 0.55, fast above 25 px: `PLANET_GENTLE`, issue #773): a steady drift of about 1 px/s leaves no room for the Moon's 25 px.
//! - `Baseline::Moon`: 100 is the Moon's preset (25 s, 25 px, 0.3, 80 px); 0 is the wind end. There is nothing firmer.
//!
//! Window, dead band and fast threshold are interpolated geometrically (a doubling is the same step everywhere), the gain linearly.

use crate::guiding::{GuideParams, MOON_DEADBAND_PX, MOON_FAST_ABOVE_PX, MOON_GAIN, MOON_WINDOW, PLANET_DEADBAND_MAX_PX, PLANET_FAST_ABOVE_MAX_PX, PLANET_GAIN_MIN, PLANET_WINDOW_MAX};

/// The level of the "Windy" button: near the gentle end, where the seeing jumps and the wanted answer is to wait and average.
pub const WIND_PRESET_LEVEL: f64 = 15.0;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Baseline {
    /// The Sun, the planets and "other": today's defaults sit at 50.
    Standard,
    /// The Moon: its preset sits at 100 and is the firmest there is.
    Moon,
    /// A planet (issue #773): a centre measured to a pixel against a steady drift of about 1 px/s, so its gentle end is far firmer than the
    /// Sun's or the Moon's (no 25 px dead band, no 0.3 gain, no 25 s window). 50 is the default, 100 the firm end.
    Planet,
}

/// The four numbers the setting decides.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Tuning {
    pub window_s: f64,
    pub deadband_px: f64,
    pub gain: f64,
    pub fast_above_px: f64,
}

const STANDARD_GENTLE: Tuning = Tuning { window_s: 30.0, deadband_px: 8.0, gain: 0.25, fast_above_px: 40.0 };
const STANDARD_MID: Tuning = Tuning { window_s: 10.0, deadband_px: 3.0, gain: 0.7, fast_above_px: 20.0 };
const STANDARD_FIRM: Tuning = Tuning { window_s: 5.0, deadband_px: 1.5, gain: 0.9, fast_above_px: 12.0 };
const PLANET_GENTLE: Tuning = Tuning { window_s: PLANET_WINDOW_MAX.as_secs() as f64, deadband_px: PLANET_DEADBAND_MAX_PX, gain: PLANET_GAIN_MIN, fast_above_px: PLANET_FAST_ABOVE_MAX_PX };
const MOON_GENTLE: Tuning = Tuning { window_s: 40.0, deadband_px: 30.0, gain: 0.15, fast_above_px: 150.0 };
const MOON_FIRM: Tuning = Tuning { window_s: MOON_WINDOW.as_secs() as f64, deadband_px: MOON_DEADBAND_PX, gain: MOON_GAIN, fast_above_px: MOON_FAST_ABOVE_PX };

fn geo(a: f64, b: f64, t: f64) -> f64 { a * (b / a).powf(t) }
fn lin(a: f64, b: f64, t: f64) -> f64 { a + (b - a) * t }
fn between(a: &Tuning, b: &Tuning, t: f64) -> Tuning {
    Tuning { window_s: geo(a.window_s, b.window_s, t), deadband_px: geo(a.deadband_px, b.deadband_px, t), gain: lin(a.gain, b.gain, t), fast_above_px: geo(a.fast_above_px, b.fast_above_px, t) }
}

/// The numbers for `level` (0 to 100, clamped), rounded the way the sliders show them (window to 1 s, dead band to 0.5 px, gain to 0.01, fast to 1 px).
pub fn tuning(level: f64, baseline: Baseline) -> Tuning {
    let l = if level.is_finite() { level.clamp(0.0, 100.0) } else { 50.0 };
    let t = match baseline {
        Baseline::Standard => if l <= 50.0 { between(&STANDARD_GENTLE, &STANDARD_MID, l / 50.0) } else { between(&STANDARD_MID, &STANDARD_FIRM, (l - 50.0) / 50.0) },
        Baseline::Moon => between(&MOON_GENTLE, &MOON_FIRM, l / 100.0),
        Baseline::Planet => if l <= 50.0 { between(&PLANET_GENTLE, &STANDARD_MID, l / 50.0) } else { between(&STANDARD_MID, &STANDARD_FIRM, (l - 50.0) / 50.0) },
    };
    Tuning { window_s: t.window_s.round(), deadband_px: (t.deadband_px * 2.0).round() / 2.0, gain: (t.gain * 100.0).round() / 100.0, fast_above_px: t.fast_above_px.round() }
}

/// The level the default parameters stand for, where the slider starts when nothing was chosen.
pub fn default_level(baseline: Baseline) -> f64 {
    match baseline { Baseline::Standard | Baseline::Planet => 50.0, Baseline::Moon => 100.0 }
}

impl GuideParams {
    /// These parameters with the window, dead band, gain and fast threshold of `level` (the speeds and everything else are kept).
    pub fn with_aggressiveness(mut self, level: f64, baseline: Baseline) -> GuideParams {
        let t = tuning(level, baseline);
        self.window = std::time::Duration::from_secs_f64(t.window_s);
        self.deadband_px = t.deadband_px;
        self.gain = t.gain;
        self.fast_above_px = t.fast_above_px;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_middle_is_todays_default_and_the_moons_end_is_its_preset() {
        let d = GuideParams::default();
        let m = tuning(50.0, Baseline::Standard);
        assert_eq!((m.window_s, m.deadband_px, m.gain, m.fast_above_px), (d.window.as_secs_f64(), d.deadband_px, d.gain, d.fast_above_px));
        let moon = GuideParams::default().moon();
        let f = tuning(100.0, Baseline::Moon);
        assert_eq!((f.window_s, f.deadband_px, f.gain, f.fast_above_px), (moon.window.as_secs_f64(), moon.deadband_px, moon.gain, moon.fast_above_px));
    }

    #[test]
    fn gentler_never_means_a_harder_chase_at_any_step() {
        for b in [Baseline::Standard, Baseline::Moon, Baseline::Planet] {
            let mut prev = tuning(0.0, b);
            for l in 1..=100 {
                let t = tuning(l as f64, b);
                assert!(t.window_s <= prev.window_s && t.deadband_px <= prev.deadband_px && t.fast_above_px <= prev.fast_above_px && t.gain >= prev.gain, "{b:?} step {l}: {t:?} after {prev:?}");
                prev = t;
            }
            let (g, f) = (tuning(0.0, b), tuning(100.0, b));
            assert!(g.window_s > f.window_s && g.deadband_px > f.deadband_px && g.gain < f.gain, "{b:?}: the ends are not apart: {g:?} {f:?}");
        }
    }

    #[test]
    fn every_level_is_inside_the_parameter_ranges_and_the_moons_floor_leaves_it_as_it_is() {
        // the ranges of PUT /api/guiding/params
        for b in [Baseline::Standard, Baseline::Moon, Baseline::Planet] {
            for l in 0..=100 {
                let t = tuning(l as f64, b);
                assert!((2.0..=60.0).contains(&t.window_s) && (0.0..=30.0).contains(&t.deadband_px) && (0.05..=1.0).contains(&t.gain) && (2.0..=200.0).contains(&t.fast_above_px), "{b:?} {l}: {t:?}");
            }
        }
        // on the Moon the preset only raises the dead band and lowers the gain: the mapped numbers pass through it unchanged
        for l in 0..=100 {
            let p = GuideParams::default().with_aggressiveness(l as f64, Baseline::Moon);
            let e = p.moon();
            assert_eq!((e.deadband_px, e.gain, e.window, e.fast_above_px), (p.deadband_px, p.gain, p.window, p.fast_above_px), "level {l}");
        }
    }

    /// Issue #773: the planet range never reaches the Moon's numbers, and the planet profile's limits pass every level through unchanged.
    #[test]
    fn the_planet_range_ends_at_the_planet_limits_and_the_profile_leaves_it_as_it_is() {
        let gentle = tuning(0.0, Baseline::Planet);
        assert_eq!((gentle.window_s, gentle.deadband_px, gentle.gain, gentle.fast_above_px), (PLANET_WINDOW_MAX.as_secs_f64(), PLANET_DEADBAND_MAX_PX, PLANET_GAIN_MIN, PLANET_FAST_ABOVE_MAX_PX));
        assert_eq!(tuning(50.0, Baseline::Planet), tuning(50.0, Baseline::Standard));
        assert_eq!(tuning(100.0, Baseline::Planet), tuning(100.0, Baseline::Standard));
        assert_eq!(default_level(Baseline::Planet), 50.0);
        for l in 0..=100 {
            let p = GuideParams::default().with_aggressiveness(l as f64, Baseline::Planet);
            let e = p.planet();
            assert_eq!((e.deadband_px, e.gain, e.window, e.fast_above_px), (p.deadband_px, p.gain, p.window, p.fast_above_px), "level {l}");
        }
    }

    #[test]
    fn the_wind_preset_is_gentle_and_out_of_range_input_is_clamped() {
        let w = tuning(WIND_PRESET_LEVEL, Baseline::Standard);
        let d = tuning(50.0, Baseline::Standard);
        assert!(w.window_s > 2.0 * d.window_s && w.deadband_px > 1.8 * d.deadband_px && w.gain < 0.6 * d.gain, "{w:?}");
        assert_eq!(tuning(-5.0, Baseline::Standard), tuning(0.0, Baseline::Standard));
        assert_eq!(tuning(900.0, Baseline::Moon), tuning(100.0, Baseline::Moon));
        assert_eq!(tuning(f64::NAN, Baseline::Standard), tuning(50.0, Baseline::Standard));
    }

    #[test]
    fn the_speeds_are_not_touched() {
        let base = GuideParams { speed: 0.35, fast_speed: 0.6, ..GuideParams::default() };
        let p = base.with_aggressiveness(0.0, Baseline::Standard);
        assert_eq!((p.speed, p.fast_speed, p.ki, p.robust), (0.35, 0.6, base.ki, base.robust));
    }
}
