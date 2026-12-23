//! Framing: where a camera's rectangle falls on the sky and how big an object is in it. Pure arithmetic (ADR 0071).
//!
//! Conventions (ADR 0071): the angle of a camera is the **position angle of the top edge of its picture**, in degrees from celestial north through
//! east, wrapped to `[0, 360)`. A rotator's *sky angle* (mechanical angle plus its per-serial offset) and a plate solve's `rotation_deg` are this same
//! number, used as they are. An object's own `pa_deg` is the position angle of its major axis, the same kind of angle (north through east).
//!
//! The picture of a **normal** (unmirrored) camera is the sky as seen from the ground: with the top edge at position angle `A`, its right edge is at
//! `A - 90` (north up means east on the left). A **mirrored** picture (a diagonal, an off-axis guider) has its right edge at `A + 90`; the area of sky
//! it covers is the same, only which corner is which changes.
//!
//! The corners are exact for a gnomonic (tangent plane) projection, which is what a telescope gives and what `setup::fov` assumes.

use crate::setup::Fov;

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Parity {
    Normal,
    Mirrored,
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Corner {
    pub ra_hours: f64,
    pub dec_deg: f64,
}

/// The four corners of the frame about the centre `(ra_hours, dec_deg)` with the top edge at position angle `angle_deg`, in the order
/// top-left, top-right, bottom-right, bottom-left **of the picture**. `width_deg` is the picture's horizontal side, `height_deg` its vertical one.
pub fn corners(ra_hours: f64, dec_deg: f64, width_deg: f64, height_deg: f64, angle_deg: f64, parity: Parity) -> [Corner; 4] {
    let a = angle_deg.to_radians();
    // unit vectors on the tangent plane as (east, north)
    let up = (a.sin(), a.cos());
    let right = match parity {
        Parity::Normal => ((a - std::f64::consts::FRAC_PI_2).sin(), (a - std::f64::consts::FRAC_PI_2).cos()),
        Parity::Mirrored => ((a + std::f64::consts::FRAC_PI_2).sin(), (a + std::f64::consts::FRAC_PI_2).cos()),
    };
    let (hx, hy) = ((width_deg / 2.0).to_radians().tan(), (height_deg / 2.0).to_radians().tan());
    let at = |sx: f64, sy: f64| {
        let xi = sx * hx * right.0 + sy * hy * up.0;
        let eta = sx * hx * right.1 + sy * hy * up.1;
        inverse_gnomonic(ra_hours, dec_deg, xi, eta)
    };
    [at(-1.0, 1.0), at(1.0, 1.0), at(1.0, -1.0), at(-1.0, -1.0)]
}

/// Tangent-plane offsets `xi` (east) and `eta` (north) (tangents of the angles) back to the sky.
pub(crate) fn inverse_gnomonic(ra_hours: f64, dec_deg: f64, xi: f64, eta: f64) -> Corner {
    let (ra0, d0) = ((ra_hours * 15.0).to_radians(), dec_deg.to_radians());
    let den = d0.cos() - eta * d0.sin();
    let ra = ra0 + xi.atan2(den);
    let dec = (d0.sin() + eta * d0.cos()).atan2(xi.hypot(den));
    Corner { ra_hours: (ra.to_degrees() / 15.0).rem_euclid(24.0), dec_deg: dec.to_degrees() }
}

/// How the object sits in the frame.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Verdict {
    /// The object's long side is from `TOO_SMALL_PERCENT` up to `TOO_BIG_PERCENT` of the frame's short side.
    Fits,
    /// Longer than the frame's short side.
    TooBig,
    /// Under a tenth of the frame's short side.
    TooSmall,
}

pub const TOO_SMALL_PERCENT: f64 = 10.0;
pub const TOO_BIG_PERCENT: f64 = 100.0;

impl Verdict {
    pub fn word(self) -> &'static str {
        match self {
            Verdict::Fits => "fits",
            Verdict::TooBig => "too_big",
            Verdict::TooSmall => "too_small",
        }
    }
}

/// The object's long side as a percentage of the frame's short side, and the verdict. `None` without a size.
pub fn judge(major_arcmin: f64, fov: &Fov) -> Option<(f64, Verdict)> {
    if !major_arcmin.is_finite() || major_arcmin <= 0.0 {
        return None;
    }
    let short_arcmin = fov.width_deg.min(fov.height_deg) * 60.0;
    let pct = major_arcmin / short_arcmin * 100.0;
    let v = if pct > TOO_BIG_PERCENT { Verdict::TooBig } else if pct < TOO_SMALL_PERCENT { Verdict::TooSmall } else { Verdict::Fits };
    Some((pct, v))
}

/// The object's major axis relative to the picture's top edge, in degrees in `[0, 360)`: `pa - angle`. On a normal picture the axis is drawn that many
/// degrees **counter-clockwise** from the top (east is on the left), on a mirrored one that many degrees clockwise.
pub fn angle_in_frame(object_pa_deg: f64, camera_angle_deg: f64) -> f64 {
    (object_pa_deg - camera_angle_deg).rem_euclid(360.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::{fov, Optics};

    fn near(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} vs {b}");
    }

    /// 1000 mm, 4.8 um pixels, 4144 x 2822 (a 533-like sensor, synthetic): pixel 4.8 um / 1000 mm = 0.99 arcsec; 4144 px = 19.89 mm,
    /// 2 atan(9.944 / 1000) = 1.13926 deg; 2822 px = 13.5456 mm, 2 atan(6.7728 / 1000) = 0.77603 deg.
    fn rig() -> Fov {
        fov(&Optics { focal_mm: 1000.0, pixel_um: 4.8, width_px: 4144, height_px: 2822, binning: 1 }).unwrap()
    }

    #[test]
    fn the_field_and_the_sampling_by_hand() {
        let f = rig();
        near(f.scale_arcsec_px, 0.99, 0.001);
        near(f.width_deg, 1.13926, 0.0005);
        near(f.height_deg, 0.77603, 0.0005);
    }

    #[test]
    fn corners_at_angle_zero_have_north_on_top_and_east_on_the_left() {
        let c = corners(6.0, 0.0, 2.0, 1.0, 0.0, Parity::Normal);
        // top-left: north and east of the centre (RA larger, Dec positive); bottom-right: south and west
        assert!(c[0].dec_deg > 0.49 && c[0].ra_hours > 6.0, "{:?}", c[0]);
        assert!(c[1].dec_deg > 0.49 && c[1].ra_hours < 6.0, "{:?}", c[1]);
        assert!(c[2].dec_deg < -0.49 && c[2].ra_hours < 6.0, "{:?}", c[2]);
        assert!(c[3].dec_deg < -0.49 && c[3].ra_hours > 6.0, "{:?}", c[3]);
        // at the equator the half sides are 1 and 0.5 degree: 1 degree of RA is 4 minutes of time = 1/15 hour
        near(c[0].ra_hours, 6.0 + 1.0 / 15.0, 0.0005);
        near(c[0].dec_deg, 0.5, 0.002);
    }

    #[test]
    fn at_ninety_degrees_east_is_up_and_the_wide_side_runs_north_south() {
        let c = corners(6.0, 0.0, 2.0, 1.0, 90.0, Parity::Normal);
        // top edge points east: the two top corners have the larger RA; the picture's right edge is at PA 0 (north): top-right is north of top-left
        assert!(c[0].ra_hours > 6.0 && c[1].ra_hours > 6.0 && c[2].ra_hours < 6.0 && c[3].ra_hours < 6.0);
        assert!(c[1].dec_deg > c[0].dec_deg);
        near(c[1].dec_deg, 1.0, 0.002);
        near(c[1].ra_hours, 6.0 + 0.5 / 15.0, 0.0005);
    }

    #[test]
    fn a_solve_of_minus_179_93_draws_the_frame_upside_down_and_a_mirror_swaps_left_and_right() {
        let a = (-179.93f64).rem_euclid(360.0);
        near(a, 180.07, 1e-9);
        let c = corners(6.0, 0.0, 2.0, 1.0, a, Parity::Normal);
        assert!(c[0].dec_deg < 0.0 && c[3].dec_deg > 0.0);
        let m = corners(6.0, 0.0, 2.0, 1.0, 0.0, Parity::Mirrored);
        let n = corners(6.0, 0.0, 2.0, 1.0, 0.0, Parity::Normal);
        // the same four points of sky, left and right exchanged
        near(m[0].ra_hours, n[1].ra_hours, 1e-9);
        near(m[1].dec_deg, n[0].dec_deg, 1e-9);
    }

    #[test]
    fn near_the_pole_the_corners_stay_on_the_sphere_and_ra_wraps() {
        let c = corners(0.01, 89.0, 4.0, 2.0, 30.0, Parity::Normal);
        for k in c {
            assert!(k.dec_deg <= 90.0 && k.ra_hours >= 0.0 && k.ra_hours < 24.0);
        }
        let w = corners(23.99, 0.0, 2.0, 1.0, 0.0, Parity::Normal);
        assert!(w[0].ra_hours < 1.0 && w[1].ra_hours > 23.0);
    }

    #[test]
    fn the_verdict_by_hand() {
        let f = rig();
        // short side 0.77603 deg = 46.56 arcmin: M 31 (190 arcmin) is 408 %, the Ring (3.8) is 8.2 %, M 13 (20) is 43 %
        let (p, v) = judge(190.0, &f).unwrap();
        near(p, 408.1, 0.5);
        assert_eq!(v, Verdict::TooBig);
        assert_eq!(judge(3.8, &f).unwrap().1, Verdict::TooSmall);
        let (p, v) = judge(20.0, &f).unwrap();
        near(p, 42.95, 0.1);
        assert_eq!(v, Verdict::Fits);
        assert!(judge(0.0, &f).is_none() && judge(f64::NAN, &f).is_none());
    }

    #[test]
    fn the_object_angle_in_the_frame_is_wrapped() {
        near(angle_in_frame(35.0, 20.0), 15.0, 1e-9);
        near(angle_in_frame(10.0, 20.0), 350.0, 1e-9);
    }
}
