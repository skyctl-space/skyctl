// The calibration sanity checks of PHD2's guiding, ported from PHD2 (https://github.com/OpenPHDGuiding/phd2, commit
// 9174a18034f2423a5365bffea421b282a08f280c, BSD-3-Clause): src/scope.cpp `Scope::SanityCheckCalibration` (lines 890 to 1007) with its
// constants (57 to 68), src/mount.cpp `Mount::AdjustCalibrationForScopePointing` (the two alerts at the start of guiding, 1253 to 1410),
// src/calstep_dialog.cpp `CalstepDialog::GetCalibrationDistance` and `GetCalibrationStepSize` (208 to 241) and src/myframe.h
// `MyFrame::GetPixelScale`. Copyright (c) 2006-2010 Craig Stark, (c) 2012 Bret McKee, (c) 2013-2019 Open PHD Guiding development team,
// (c) 2013-2020 Bruce Waddington.
//
// Redistribution and use in source and binary forms, with or without modification, are permitted provided that the conditions of
// PHD2's BSD 3-Clause licence are met: the copyright notice, the list of conditions and the disclaimer are kept (they are in
// LICENSE.phd2 at the repository root, installed in /usr/share/doc/skyctl/), and neither the name of the copyright holders nor the
// names of the contributors are used to endorse or promote this product. THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND
// CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES ARE DISCLAIMED (the full disclaimer is in LICENSE.phd2). SkyCtl is not
// affiliated with or endorsed by the PHD2 project.
//
// What is changed: Rust, no wxWidgets and no alert dialog (the caller raises the alert), no registry (the previous calibration and the
// two sets of details are arguments), and the result is a value, not a member. The Dec compensation is always on in SkyCtl.

//! PHD2's calibration sanity checks. They are advice: nothing here refuses a calibration, and PHD2 does not stop guiding for any of them
//! (it raises an alert and goes on). SkyCtl's own refusals (no return, more than 25 degrees off square, too little motion, too noisy,
//! lost) stay in `starcal.rs`, as the layer that protects the mount.

use super::output::norm_angle;
use std::f64::consts::PI;

/// `CALIBRATION_RATE_UNCALIBRATED`: the rate of an axis that was not calibrated (Dec guiding off).
pub const UNCALIBRATED_RATE: f64 = 123e4;
/// `CAL_ALERT_MINSTEPS`.
pub const MIN_STEPS: i32 = 4;
/// `CAL_ALERT_ORTHOGONALITY_TOLERANCE`, degrees.
pub const ORTHOGONALITY_TOLERANCE_DEG: f64 = 12.5;
/// `CAL_ALERT_DECRATE_DIFFERENCE`.
pub const DEC_RATE_DIFFERENCE: f64 = 0.20;
/// `CAL_ALERT_AXISRATES_TOLERANCE`.
pub const AXIS_RATES_TOLERANCE: f64 = 0.20;
/// `Scope::DEC_COMP_LIMIT`: 60 degrees, in radians.
pub const DEC_COMP_LIMIT: f64 = PI / 2.0 * 2.0 / 3.0;
/// The guide speed may differ this much (a fraction) from the calibration's before PHD2 alerts (`AdjustCalibrationForScopePointing`).
pub const GUIDE_SPEED_TOLERANCE: f64 = 0.05;
/// `CalstepDialog::DEFAULT_DISTANCE`, pixels (the least calibration distance), and `DEFAULT_STEPS`.
pub const DEFAULT_DISTANCE_PX: i32 = 25;
pub const DEFAULT_STEPS: i32 = 12;
const MIN_STEPS_CALC: f64 = 6.0;

/// The calibration in PHD2's form (`Calibration`): directions in camera radians, rates in pixels per millisecond at the calibration's
/// declination, the declination in radians (`None` is `UNKNOWN_DECLINATION`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CalForm {
    pub x_angle: f64,
    pub y_angle: f64,
    pub x_rate: f64,
    pub y_rate: f64,
    pub declination: Option<f64>,
}

/// `CalibrationDetails`: what the checks read of the run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CalDetails {
    pub ra_steps: i32,
    pub dec_steps: i32,
    /// Fraction of sidereal (0 is unknown: the ratio is taken as 1).
    pub ra_guide_speed: f64,
    pub dec_guide_speed: f64,
    /// Arc seconds a pixel.
    pub image_scale: f64,
}

/// The previous calibration (`oldCal`, `oldDetails`), when there is a valid one (`isValid`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Previous {
    pub y_rate: f64,
    pub x_angle: f64,
    pub image_scale: f64,
}

/// What a check found. The first in PHD2's order of confidence is the only one reported.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CalIssue {
    /// `CI_Steps`: too few steps.
    Steps { ra: i32, dec: i32 },
    /// `CI_Angle`: degrees from the nearest multiple of 90.
    Angle { deg: f64 },
    /// `CI_Rates`: the declination (degrees), the expected and the actual rate ratio.
    Rates { dec_deg: f64, expected: f64, actual: f64 },
    /// `CI_Different`: the previous Dec rate over the new one.
    Different { ratio: f64 },
}

impl CalIssue {
    /// PHD2's `CalibrationIssueType` numbers (`CI_Steps` 1, `CI_Angle` 2, `CI_Rates` 3, `CI_Different` 4).
    pub fn number(&self) -> i32 {
        match self {
            CalIssue::Steps { .. } => 1,
            CalIssue::Angle { .. } => 2,
            CalIssue::Rates { .. } => 3,
            CalIssue::Different { .. } => 4,
        }
    }

    /// The text PHD2 writes to its debug log after "Calibration alert details: ": the golden vectors compare it character by character.
    pub fn details(&self) -> String {
        match self {
            CalIssue::Steps { ra, dec } => format!("Actual RA calibration steps = {ra}, Dec calibration steps = {dec}"),
            CalIssue::Angle { deg } => format!("Non-orthogonality = {deg:.3}"),
            CalIssue::Rates { dec_deg, expected, actual } => format!("Expected ratio at dec={dec_deg:.1} is {expected:.3}, actual is {actual:.3}"),
            CalIssue::Different { ratio } => format!("Current/previous Dec rate ratio is {ratio:.3}"),
        }
    }
}

/// `degrees`.
fn degrees(r: f64) -> f64 {
    r * 180. / PI
}

/// `Scope::SanityCheckCalibration`: the one issue the new calibration raises, or none. `previous` is the calibration it replaces.
pub fn sanity_check(new: &CalForm, d: &CalDetails, previous: Option<&Previous>) -> Option<CalIssue> {
    let (x_steps, y_steps) = (d.ra_steps, d.dec_steps);
    // too few steps (Dec guiding might be disabled, so no Dec steps is fine)
    if x_steps < MIN_STEPS || (y_steps < MIN_STEPS && y_steps > 0) {
        return Some(CalIssue::Steps { ra: x_steps, dec: y_steps });
    }
    let mut issue = None;
    // non-orthogonal RA/Dec axes: the delta from the nearest multiple of 90 degrees
    let non_ortho = degrees((norm_angle(new.x_angle - new.y_angle).abs() - PI / 2.).abs());
    if non_ortho > ORTHOGONALITY_TOLERANCE_DEG {
        issue = Some(CalIssue::Angle { deg: non_ortho });
    } else if let Some(dec) = new.declination {
        // the RA and Dec rates are related by cos(dec): not checked when Dec is too high or the Dec rate is not calibrated
        if new.y_rate != UNCALIBRATED_RATE && dec.abs() <= DEC_COMP_LIMIT {
            let expected = dec.cos();
            let speed_ratio = if d.ra_guide_speed > 0. { d.dec_guide_speed / d.ra_guide_speed } else { 1.0 };
            let actual = new.x_rate * speed_ratio / new.y_rate;
            if (expected - actual).abs() > AXIS_RATES_TOLERANCE {
                issue = Some(CalIssue::Rates { dec_deg: degrees(dec), expected, actual });
            }
        }
    }
    // finally a significantly different result, but only when the configuration looks the same
    if issue.is_none() {
        if let Some(old) = previous {
            if (old.image_scale - d.image_scale).abs() < 0.1
                && degrees(old.x_angle - new.x_angle).abs() < 5.0
                && new.y_rate != UNCALIBRATED_RATE
                && old.y_rate != UNCALIBRATED_RATE
                && new.y_rate != 0.0
            {
                let ratio = old.y_rate / new.y_rate;
                if (1.0 - ratio).abs() > DEC_RATE_DIFFERENCE {
                    issue = Some(CalIssue::Different { ratio });
                }
            }
        }
    }
    issue
}

/// What `AdjustCalibrationForScopePointing` alerts about when guiding starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StartIssue {
    /// The mount's guide speeds (fractions of sidereal) are not those of the calibration.
    SpeedChanged { from: f64, to: f64 },
    /// The calibration was made more than 60 degrees from the equator and the declination is not the same now: Dec compensation is skipped.
    HighDeclination { dec_deg: f64 },
}

/// The guide speed check: both axes are compared, and the first that is off is reported (the alert has no numbers in PHD2; the RA speed is
/// reported when it is the one that moved, else the Dec speed). Needs the mount to report its guide rates: `None` when it cannot.
pub fn speed_changed(cal_ra: f64, cal_dec: f64, now_ra: f64, now_dec: f64) -> Option<StartIssue> {
    if !(cal_ra > 0.0 && cal_dec > 0.0) {
        return None;
    }
    if (1.0 - now_ra / cal_ra).abs() > GUIDE_SPEED_TOLERANCE {
        return Some(StartIssue::SpeedChanged { from: cal_ra, to: now_ra });
    }
    if (1.0 - now_dec / cal_dec).abs() > GUIDE_SPEED_TOLERANCE {
        return Some(StartIssue::SpeedChanged { from: cal_dec, to: now_dec });
    }
    None
}

/// "Calibration was too far from equator, recalibration is needed": only when both declinations are known and differ.
pub fn high_declination(cal_dec: Option<f64>, now_dec: Option<f64>) -> Option<StartIssue> {
    let (c, n) = (cal_dec?, now_dec?);
    (n != c && c.abs() > DEC_COMP_LIMIT).then(|| StartIssue::HighDeclination { dec_deg: degrees(c) })
}

/// `MyFrame::GetPixelScale`: arc seconds a pixel.
pub fn pixel_scale(pixel_um: f64, focal_mm: i32, binning: i32) -> f64 {
    206.265 * pixel_um * binning as f64 / focal_mm as f64
}

/// `CalstepDialog::GetCalibrationDistance`: 20 arc seconds or 25 pixels, whichever is more, rounded up.
pub fn calibration_distance(scale_arcsec_px: f64) -> i32 {
    (DEFAULT_DISTANCE_PX as f64).max(20.0 / scale_arcsec_px).ceil() as i32
}

/// `CalstepDialog::GetCalibrationStepSize`: the RA pulse (milliseconds, rounded up to 50) that gives `desired_steps` steps over `distance`
/// pixels at `guide_speed` (a fraction of sidereal) at `dec_deg`, never so long that there are fewer than 6 steps.
pub fn calibration_step_ms(scale_arcsec_px: f64, guide_speed: f64, desired_steps: i32, dec_deg: f64, distance: i32) -> i32 {
    let total = distance as f64 * scale_arcsec_px / (15.0 * guide_speed);
    let pulse = total / desired_steps as f64 * 1000.0;
    let max_pulse = total / MIN_STEPS_CALC * 1000.0;
    let pulse = max_pulse.min(pulse / (dec_deg * PI / 180.).cos());
    (pulse / 50.0).ceil() as i32 * 50
}

#[cfg(test)]
mod tests {
    use super::*;

    const D: f64 = PI / 180.0;

    fn form(ortho_deg: f64, x_rate: f64, y_rate: f64, dec_deg: Option<f64>) -> CalForm {
        CalForm { x_angle: 0.0, y_angle: PI / 2.0 + ortho_deg * D, x_rate, y_rate, declination: dec_deg.map(|d| d * D) }
    }
    fn details(ra: i32, dec: i32) -> CalDetails {
        CalDetails { ra_steps: ra, dec_steps: dec, ra_guide_speed: 0.5, dec_guide_speed: 0.5, image_scale: 1.0 }
    }
    fn clean() -> CalForm {
        form(0.0, 0.001, 0.001, Some(0.0))
    }

    #[test]
    fn three_ra_steps_alert_and_four_do_not() {
        assert!(matches!(sanity_check(&clean(), &details(3, 10), None), Some(CalIssue::Steps { ra: 3, dec: 10 })));
        assert_eq!(sanity_check(&clean(), &details(4, 10), None), None);
    }

    #[test]
    fn one_to_three_dec_steps_alert_and_none_or_four_do_not() {
        for s in [1, 2, 3] {
            assert!(matches!(sanity_check(&clean(), &details(10, s), None), Some(CalIssue::Steps { .. })), "{s}");
        }
        for s in [0, 4] {
            assert_eq!(sanity_check(&clean(), &details(10, s), None), None, "{s}");
        }
    }

    #[test]
    fn the_axes_alert_over_12_5_degrees_either_way() {
        for e in [12.25, 12.5, 0.0, -12.25] {
            assert_eq!(sanity_check(&form(e, 0.001, 0.001, Some(0.0)), &details(10, 10), None), None, "{e}");
        }
        for e in [12.75, -12.75, 30.0] {
            let i = sanity_check(&form(e, 0.001, 0.001, Some(0.0)), &details(10, 10), None);
            assert!(matches!(i, Some(CalIssue::Angle { .. })), "{e}");
        }
        // a mirrored camera (the axes turn the other way round) is square too
        let mirrored = CalForm { x_angle: 0.0, y_angle: -PI / 2.0, ..clean() };
        assert_eq!(sanity_check(&mirrored, &details(10, 10), None), None);
    }

    #[test]
    fn the_rate_ratio_alerts_when_it_is_over_0_2_from_cos_dec() {
        let at = |r: f64| sanity_check(&form(0.0, 0.001, 0.001 / r, Some(0.0)), &details(10, 10), None);
        for r in [0.99, 1.19, 1.2] {
            assert_eq!(at(r), None, "{r}");
        }
        for r in [1.21, 1.3] {
            assert!(matches!(at(r), Some(CalIssue::Rates { .. })), "{r}");
        }
    }

    #[test]
    fn the_rate_ratio_is_not_checked_above_60_degrees_or_with_an_unknown_declination() {
        let with = |dec: Option<f64>| sanity_check(&form(0.0, 0.0016 * 0.5, 0.001, dec), &details(10, 10), None);
        assert!(matches!(with(Some(59.9)), Some(CalIssue::Rates { .. })));
        assert_eq!(with(Some(60.1)), None);
        assert_eq!(with(Some(-60.1)), None);
        assert_eq!(with(None), None);
    }

    #[test]
    fn a_different_guide_speed_on_each_axis_scales_the_ratio() {
        // RA at half the rate of Dec is off at Dec 0 when both guide at the same speed, and right when Dec guides at twice RA's speed
        let f = form(0.0, 0.0005, 0.001, Some(0.0));
        assert!(matches!(sanity_check(&f, &details(10, 10), None), Some(CalIssue::Rates { .. })));
        let mut d = details(10, 10);
        d.dec_guide_speed = 1.0;
        d.ra_guide_speed = 0.5;
        // actual = 0.0005 * 2 / 0.001 = 1.0 = cos(0)
        assert_eq!(sanity_check(&f, &d, None), None);
        // an unknown RA speed is taken as a ratio of 1
        d.ra_guide_speed = 0.0;
        assert!(sanity_check(&f, &d, None).is_some());
    }

    #[test]
    fn a_dec_axis_that_was_not_calibrated_is_not_judged() {
        let f = CalForm { y_rate: UNCALIBRATED_RATE, ..clean() };
        assert_eq!(sanity_check(&f, &details(10, 0), None), None);
        let prev = Previous { y_rate: 0.01, x_angle: 0.0, image_scale: 1.0 };
        assert_eq!(sanity_check(&f, &details(10, 0), Some(&prev)), None);
    }

    #[test]
    fn a_change_from_the_last_calibration_alerts_over_20_percent_at_the_same_scale_and_angle() {
        let prev = |q: f64| Previous { y_rate: 0.001 * q, x_angle: 0.0, image_scale: 1.0 };
        let f = form(0.0, 0.001, 0.001, None);
        for q in [0.81, 1.0, 1.19] {
            assert_eq!(sanity_check(&f, &details(10, 10), Some(&prev(q))), None, "{q}");
        }
        for q in [0.79, 1.21] {
            assert!(matches!(sanity_check(&f, &details(10, 10), Some(&prev(q))), Some(CalIssue::Different { .. })), "{q}");
        }
        // another scale, another angle, or no previous one: nothing to compare
        assert_eq!(sanity_check(&f, &details(10, 10), Some(&Previous { x_angle: 0.0, image_scale: 1.2, y_rate: 0.0015 })), None);
        assert_eq!(sanity_check(&f, &details(10, 10), Some(&Previous { x_angle: 6.0 * D, image_scale: 1.0, y_rate: 0.0015 })), None);
        assert_eq!(sanity_check(&f, &details(10, 10), Some(&Previous { x_angle: 4.9 * D, image_scale: 1.0, y_rate: 0.0015 })).is_some(), true);
        assert_eq!(sanity_check(&f, &details(10, 10), Some(&Previous { y_rate: UNCALIBRATED_RATE, x_angle: 0.0, image_scale: 1.0 })), None);
    }

    #[test]
    fn only_the_first_issue_is_reported_in_phd2s_order() {
        // few steps, and square is off too: steps first
        let f = form(30.0, 0.001, 0.001, Some(0.0));
        assert!(matches!(sanity_check(&f, &details(3, 10), None), Some(CalIssue::Steps { .. })));
        // square off and the rate off: square
        let f = form(30.0, 0.001, 0.0001, Some(0.0));
        assert!(matches!(sanity_check(&f, &details(10, 10), None), Some(CalIssue::Angle { .. })));
        // an angle or rate alert hides the comparison with the last calibration
        let prev = Previous { y_rate: 0.01, x_angle: 0.0, image_scale: 1.0 };
        assert!(matches!(sanity_check(&f, &details(10, 10), Some(&prev)), Some(CalIssue::Angle { .. })));
    }

    #[test]
    fn the_details_are_phd2s_text() {
        assert_eq!(CalIssue::Steps { ra: 3, dec: 10 }.details(), "Actual RA calibration steps = 3, Dec calibration steps = 10");
        assert_eq!(CalIssue::Angle { deg: 12.75 }.details(), "Non-orthogonality = 12.750");
        assert_eq!(CalIssue::Rates { dec_deg: 59.9, expected: 0.5023, actual: 0.8 }.details(), "Expected ratio at dec=59.9 is 0.502, actual is 0.800");
        assert_eq!(CalIssue::Different { ratio: 1.21 }.details(), "Current/previous Dec rate ratio is 1.210");
    }

    #[test]
    fn the_guide_speed_check_is_5_percent() {
        assert_eq!(speed_changed(0.5, 0.5, 0.5, 0.5), None);
        assert_eq!(speed_changed(0.5, 0.5, 0.52, 0.48), None);
        assert_eq!(speed_changed(0.5, 0.5, 0.524, 0.5), None);
        assert!(speed_changed(0.5, 0.5, 0.526, 0.5).is_some());
        assert!(speed_changed(0.5, 0.5, 0.5, 0.474).is_some());
        assert_eq!(speed_changed(0.0, 0.5, 0.9, 0.9), None);
        assert_eq!(speed_changed(0.5, 0.5, 0.9, 0.5), Some(StartIssue::SpeedChanged { from: 0.5, to: 0.9 }));
    }

    #[test]
    fn a_calibration_over_60_degrees_alerts_only_when_the_declination_changed() {
        let r = |d: f64| Some(d * D);
        assert_eq!(high_declination(r(59.9), r(10.0)), None);
        assert!(high_declination(r(60.1), r(10.0)).is_some());
        assert!(high_declination(r(-68.0), r(10.0)).is_some());
        assert_eq!(high_declination(r(68.0), r(68.0)), None);
        assert_eq!(high_declination(None, r(10.0)), None);
        assert_eq!(high_declination(r(68.0), None), None);
    }

    #[test]
    fn the_calibration_distance_is_25_pixels_or_20_arcseconds() {
        assert_eq!(calibration_distance(2.0), 25);
        assert_eq!(calibration_distance(0.8), 25);
        assert_eq!(calibration_distance(0.79), 26);
        assert_eq!(calibration_distance(0.2), 100);
        assert_eq!(calibration_distance(10.0), 25);
    }

    #[test]
    fn the_step_is_rounded_up_to_50_ms_and_keeps_six_steps() {
        // 25 px at 1.2 "/px, half sidereal: 4 s in all, 12 steps of 333 ms: 350
        assert_eq!(calibration_step_ms(1.2, 0.5, 12, 0.0, 25), 350);
        // the Dec lengthens the RA pulse, but never beyond one sixth of the total
        assert!(calibration_step_ms(1.2, 0.5, 12, 60.0, 25) <= 700);
        assert_eq!(calibration_step_ms(1.2, 0.5, 12, 89.0, 25), 700);
    }
}
