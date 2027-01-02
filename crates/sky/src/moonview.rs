//! The Moon's face as the Earth sees it now, for the live-picture overlay (design note `docs/project/live-overlay-design-2026-12-31.md`, 2.3): the optical
//! libration (which part of the surface turns toward the Earth), the position angle of the Moon's axis on the sky, and each named feature of
//! [`moonterm::FEATURES`] placed on the disc in Moon radii, east and north on the sky, with whether it is lit.
//!
//! **Theory.** Meeus, "Astronomical Algorithms" (2nd ed.), chapter 53, the optical libration and the position angle of the axis, written from the published
//! formulas, on the same Moon (ELP2000-82B through `skyctl_tracking::lunar::geocentric`) and the same Sun as `moonterm`; the longitude libration is
//! `moonterm::terminator`'s sub-Earth longitude, so the two never disagree. The physical libration (under 0.04 degree) is left out, and so is the parallax
//! of the observer (the topocentric libration differs from the geocentric one by up to 1 degree, 1 percent of a disc: a few pixels at the limb).
//!
//! **Accuracy** (`tests::the_libration_agrees_with_jpl_horizons`, 13 epochs 2024 to 2028 against JPL Horizons' sub-observer longitude and latitude and
//! north-pole position angle): longitude and latitude within 0.05 degree, the axis within 0.15 degree. Nothing visible: the orientation of the picture
//! (about 1 degree from a guiding calibration) is the dominant error.
//!
//! **Projection.** Orthographic, as the Moon is seen from far away: for a feature at selenographic longitude `l` (east positive) and latitude `b`, and the
//! sub-Earth point `(l0, b0)`,
//! `x = cos b sin(l - l0)` (toward the selenographic east, which is the celestial WEST when the axis points to the celestial north),
//! `y = cos b0 sin b - sin b0 cos b cos(l - l0)` (toward the Moon's north pole) and `z = sin b0 sin b + cos b0 cos b cos(l - l0)` (toward the viewer, the
//! feature is on the near side when it is positive). The axis is at position angle `P` (north through east), so on the sky
//! `east = y sin P - x cos P` and `north = y cos P + x sin P`, in Moon radii.

use crate::moonterm::{self, Feature};
use crate::nutation::nutation;
use crate::time::centuries_tt;
use skyctl_tracking::lunar::geocentric;

/// Inclination of the mean lunar equator to the ecliptic, degrees (Meeus).
const INCLINATION_DEG: f64 = 1.54242;

/// Features whose depth `z` is below this are not placed: within about 7 degrees of the limb the relief hides them and a label would sit on the edge.
pub const LIMB_Z: f64 = 0.12;

/// The Moon's orientation toward the Earth now.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Libration {
    /// Sub-Earth point's selenographic longitude (east positive), degrees.
    pub l_deg: f64,
    /// Sub-Earth point's selenographic latitude (north positive), degrees.
    pub b_deg: f64,
    /// Position angle of the Moon's north pole on the sky (north through east), degrees, 0 to 360.
    pub pa_deg: f64,
    /// Sub-solar longitude (east positive), degrees: where the Sun is overhead.
    pub subsolar_lon_deg: f64,
}

/// The libration and the axis at a Unix time (UTC).
pub fn libration(unix: f64) -> Libration {
    let t = centuries_tt(unix);
    let term = moonterm::terminator(unix);
    let node = (125.0445479 - 1934.1362891 * t + 0.0020754 * t * t).rem_euclid(360.0);
    let nut = nutation(t);
    let dpsi = nut.dpsi_arcsec / 3600.0;
    let (mlon, mlat, _) = geocentric(unix);
    let (w, beta, inc) = ((mlon - dpsi - node).to_radians(), mlat.to_radians(), INCLINATION_DEG.to_radians());
    // Meeus 53.1: the sub-Earth latitude
    let b = (-w.sin() * beta.cos() * inc.sin() - beta.sin() * inc.cos()).clamp(-1.0, 1.0).asin();
    // the axis: V = node + dpsi (the physical terms are left out), then X, Y, the position angle of the pole
    let eps = nut.true_obliquity(t);
    let v = (node + dpsi).to_radians();
    let x = inc.sin() * v.sin();
    let y = inc.sin() * v.cos() * eps.cos() - inc.cos() * eps.sin();
    let omega = x.atan2(y);
    let lam = mlon.to_radians();
    let alpha = (lam.sin() * eps.cos() - beta.tan() * eps.sin()).atan2(lam.cos());
    let p = ((x * x + y * y).sqrt() * (alpha - omega).cos() / b.cos()).clamp(-1.0, 1.0).asin();
    Libration { l_deg: term.subearth_lon_deg, b_deg: b.to_degrees(), pa_deg: p.to_degrees().rem_euclid(360.0), subsolar_lon_deg: term.subsolar_lon_deg }
}

/// A feature placed on the Moon's disc.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Placed {
    pub feature: Feature,
    /// East and north on the sky, in Moon radii from the disc's centre.
    pub east: f64,
    pub north: f64,
    /// Depth toward the viewer, 0 (the limb) to 1 (the centre of the disc).
    pub depth: f64,
    /// The Sun's height over the feature, degrees.
    pub sun_alt_deg: f64,
}

/// One feature on the disc, or `None` when it is on the far side or too near the limb.
pub fn place(lib: &Libration, f: &Feature) -> Option<Placed> {
    let (l0, b0) = (lib.l_deg.to_radians(), lib.b_deg.to_radians());
    let (lat, dl) = (f.lat_deg.to_radians(), (f.lon_deg - lib.l_deg).to_radians());
    let x = lat.cos() * dl.sin();
    let y = b0.cos() * lat.sin() - b0.sin() * lat.cos() * dl.cos();
    let z = b0.sin() * lat.sin() + b0.cos() * lat.cos() * dl.cos();
    let _ = l0;
    if z < LIMB_Z {
        return None;
    }
    let (sp, cp) = (lib.pa_deg.to_radians().sin(), lib.pa_deg.to_radians().cos());
    Some(Placed { feature: *f, east: y * sp - x * cp, north: y * cp + x * sp, depth: z, sun_alt_deg: moonterm::sun_alt_deg(f.lat_deg, f.lon_deg, lib.subsolar_lon_deg) })
}

/// Whether a feature is a mare or a feature of the same size class that names a region of the disc (the `Few` density keeps these).
pub fn is_region(kind: &str) -> bool {
    matches!(kind, "mare" | "sinus" | "lacus" | "palus")
}

/// The features to name now: on the near side, in sunlight (the Sun above the horizon; the dark side is never named), with those near the terminator
/// (the Sun between 0 and [`moonterm::WINDOW_DEG`] degrees high) first, the best of them (the terminator just past, the shadows long) before the rest,
/// then the regions, then the others by size. `terminator` says which ones are near the line.
pub fn visible(unix: f64) -> (Libration, Vec<(Placed, bool)>) {
    let lib = libration(unix);
    let mut v: Vec<(Placed, bool)> = moonterm::FEATURES
        .iter()
        .filter_map(|f| place(&lib, f))
        .filter(|p| p.sun_alt_deg > 0.0)
        .map(|p| {
            let near = p.sun_alt_deg <= moonterm::WINDOW_DEG;
            (p, near)
        })
        .collect();
    let best = |p: &Placed| {
        let d = moonterm::wrap180(p.feature.lon_deg - lib.subsolar_lon_deg);
        let past = if d < 0.0 { 90.0 + d } else { 90.0 - d };
        (1.0..=4.0).contains(&past)
    };
    v.sort_by(|(a, an), (b, bn)| {
        bn.cmp(an)
            .then(best(b).cmp(&best(a)))
            .then(is_region(b.feature.kind).cmp(&is_region(a.feature.kind)))
            .then(b.feature.diameter_km.total_cmp(&a.feature.diameter_km))
            .then(a.feature.name.cmp(b.feature.name))
    });
    (lib, v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::unix_from_civil;

    fn wrap180(d: f64) -> f64 {
        (d + 180.0).rem_euclid(360.0) - 180.0
    }

    /// JPL Horizons (geocentric, `ObsSub-LON`, `ObsSub-LAT`, `NP.ang`): check values only, nothing from it is read at run time.
    const HORIZONS: [((i64, i64, i64, i64), f64, f64, f64); 13] = [
        ((2024, 3, 1, 6), 353.520217, 3.066219, 16.2667),
        ((2024, 9, 11, 6), 352.792851, 6.487318, 4.4358),
        ((2025, 3, 24, 6), 352.496348, 6.085785, 350.0165),
        ((2025, 10, 4, 6), 353.724112, 1.871661, 340.3866),
        ((2026, 1, 1, 0), 358.716549, -6.556142, 350.0369),
        ((2026, 4, 16, 6), 354.524371, -3.474655, 338.0505),
        ((2026, 10, 27, 6), 357.340802, -6.480912, 343.6613),
        ((2027, 2, 1, 6), 4.329348, 6.322367, 7.9417),
        ((2027, 5, 9, 6), 358.601509, -5.016112, 357.1503),
        ((2027, 8, 14, 6), 2.758977, 2.715943, 353.6736),
        ((2027, 11, 19, 6), 359.834950, -0.213120, 11.8712),
        ((2028, 2, 24, 6), 0.637889, -2.379862, 342.6636),
        ((2028, 9, 5, 6), 359.080294, -6.062558, 337.1959),
    ];

    #[test]
    fn the_libration_agrees_with_jpl_horizons() {
        let (mut wl, mut wb, mut wp): (f64, f64, f64) = (0.0, 0.0, 0.0);
        for ((y, m, d, h), l, b, p) in HORIZONS {
            let lib = libration(unix_from_civil(y, m, d, h, 0, 0.0));
            let (el, eb, ep) = (wrap180(lib.l_deg - l).abs(), (lib.b_deg - b).abs(), wrap180(lib.pa_deg - p).abs());
            (wl, wb, wp) = (wl.max(el), wb.max(eb), wp.max(ep));
            assert!(el < 0.05 && eb < 0.05 && ep < 0.15, "{y}-{m}-{d}: {lib:?} against {l} {b} {p}");
        }
        eprintln!("worst libration error: longitude {wl:.3}, latitude {wb:.3}, axis {wp:.3} degree");
    }

    #[test]
    fn mare_crisium_is_on_the_western_limb_of_a_full_moon_with_north_up() {
        // at the full Moon (2027-02-20 about 23:22 UTC) Mare Crisium is on the celestial-west side (east < 0) and Tycho (far south) is in the south
        let lib = libration(unix_from_civil(2027, 2, 20, 23, 22, 0.0));
        let find = |n: &str| place(&lib, moonterm::FEATURES.iter().find(|f| f.name == n).unwrap()).unwrap();
        let (c, ty) = (find("Mare Crisium"), find("Tycho"));
        // the axis is within a few degrees of north, so "west" is the sign of the east offset
        let mid = |a: f64| if a > 180.0 { a - 360.0 } else { a };
        assert!(mid(lib.pa_deg).abs() < 25.0, "{lib:?}");
        assert!(c.east < -0.5 && c.north > 0.0, "{c:?}");
        assert!(ty.north < -0.5, "{ty:?}");
        assert!(c.east.hypot(c.north) < 1.0 && ty.east.hypot(ty.north) < 1.0);
    }

    #[test]
    fn nothing_on_the_dark_side_is_named_and_the_terminator_comes_first() {
        // first quarter 2027-02-12 about 07:00 UTC: the terminator lies near the 0 meridian
        let (lib, v) = visible(unix_from_civil(2027, 2, 12, 7, 0, 0.0));
        assert!(!v.is_empty());
        for (p, _) in &v {
            assert!(p.sun_alt_deg > 0.0 && p.depth >= LIMB_Z, "{p:?}");
            assert!(wrap180(p.feature.lon_deg - lib.subsolar_lon_deg).abs() < 90.0);
        }
        let first_far = v.iter().position(|(_, near)| !*near).unwrap_or(v.len());
        assert!(v[..first_far].iter().all(|(_, near)| *near), "the features near the terminator come first");
        assert!(first_far > 0 && first_far < v.len());
    }
}
