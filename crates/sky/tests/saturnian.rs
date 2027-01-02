//! Saturn's moons (`saturnian.rs`) against JPL Horizons' offsets from Saturn (`fixtures/saturn-horizons.json`, built by `tools/gen_saturn_fixture.py`,
//! 48 instants 2026 to 2033, geocentric; check values only, never shipped). `cargo test -p skyctl-sky --test saturnian -- --nocapture` prints the errors.

use serde_json::Value;
use skyctl_sky::saturnian::{in_range, positions, seen, NAMES, POLAR_RATIO};

const FIXTURE: &str = include_str!("fixtures/saturn-horizons.json");

fn cases() -> Vec<Value> {
    let v: Value = serde_json::from_str(FIXTURE).unwrap();
    v["cases"].as_array().unwrap().clone()
}

/// Worst error per moon in Saturn radii, the pole angle (degrees) and the ring tilt (degrees), over the cases that satisfy `keep`.
fn worst(keep: impl Fn(f64) -> bool) -> ([f64; 5], f64, f64, usize) {
    let (mut w, mut pa, mut b, mut n) = ([0.0f64; 5], 0.0f64, 0.0f64, 0);
    for c in cases() {
        let unix = c["unix"].as_f64().unwrap();
        if !keep(unix) {
            continue;
        }
        n += 1;
        let s = positions(unix);
        // Horizons gives the offsets in arcseconds; a radius is the equatorial one at its own distance
        let radius_arcsec = c["ang_diam_arcsec"].as_f64().unwrap() / 2.0;
        for i in 0..5 {
            let m = &c["moons"][i];
            let (hx, hy) = (m["x_arcsec"].as_f64().unwrap() / radius_arcsec, m["y_arcsec"].as_f64().unwrap() / radius_arcsec);
            w[i] = w[i].max((s.moons[i].east - hx).hypot(s.moons[i].north - hy));
        }
        pa = pa.max(((s.pole_pa_deg - c["np_ang_deg"].as_f64().unwrap() + 540.0).rem_euclid(360.0) - 180.0).abs());
        // Horizons' sub-observer latitude is planetographic (the oblate globe's normal); the rings' tilt is the geometric one: convert ours
        let graphic = (s.ring_b_deg.to_radians().tan() / POLAR_RATIO.powi(2)).atan().to_degrees();
        b = b.max((graphic - c["sub_lat_deg"].as_f64().unwrap()).abs());
    }
    (w, pa, b, n)
}

/// The fit window of `tools/fit_saturn_moons.py`: 2024 to 2036.
const Y2024: f64 = 1_704_067_200.0;
const Y2036: f64 = 2_082_758_400.0;

#[test]
fn the_moons_agree_with_jpl_horizons_inside_the_fit_window() {
    let (w, pa, b, n) = worst(|u| (Y2024..Y2036).contains(&u));
    eprintln!("{n} cases in the window: worst Saturn radii {w:.3?}, pole angle {pa:.3} deg, ring tilt {b:.3} deg");
    for (i, lim) in [0.05, 0.05, 0.05, 0.05, 0.25].iter().enumerate() {
        assert!(w[i] < *lim, "{}: {:.3} Saturn radii", NAMES[i], w[i]);
    }
    assert!(pa < 0.2, "pole angle {pa}");
    assert!(b < 0.1, "ring tilt {b}");
}

#[test]
fn the_error_outside_the_window_is_why_the_route_has_a_range() {
    let (w, _, _, n) = worst(|u| u >= Y2036 || u < Y2024);
    eprintln!("{n} cases outside the window: worst Saturn radii {w:.3?}");
    // whatever was measured outside, the range the route trusts must stay inside what this test holds to the same limits
    let (wr, _, _, nr) = worst(in_range);
    eprintln!("{nr} cases in range: worst Saturn radii {wr:.3?}");
    for (i, lim) in [0.1, 0.1, 0.1, 0.1, 0.4].iter().enumerate() {
        assert!(wr[i] < *lim, "{} in range: {:.3}", NAMES[i], wr[i]);
    }
}

#[test]
fn the_moons_keep_their_order_and_their_distances() {
    // at any instant each moon is within its orbit's size of Saturn (a in radii: Tethys 4.9, Dione 6.3, Rhea 8.7, Titan 20.3, Iapetus 59)
    for c in cases() {
        let s = positions(c["unix"].as_f64().unwrap());
        for (i, a) in [4.9, 6.3, 8.75, 20.4, 60.0].iter().enumerate() {
            let r = (s.moons[i].east.powi(2) + s.moons[i].north.powi(2) + s.moons[i].depth.powi(2)).sqrt();
            assert!(r < *a * 1.05 && r > *a * 0.9, "{} at {r}", NAMES[i]);
        }
    }
}

#[test]
fn a_moon_on_the_disc_is_in_front_or_behind_and_one_beside_it_is_clear() {
    use skyctl_sky::galilean::Seen;
    let mut s = positions(1_800_000_000.0);
    // put Titan on the disc's centre, then the same beside it
    s.moons[3].east = 0.2;
    s.moons[3].north = 0.1;
    s.moons[3].depth = 5.0;
    assert_eq!(seen(&s, 3), Seen::Transit);
    s.moons[3].depth = -5.0;
    assert_eq!(seen(&s, 3), Seen::Behind);
    s.moons[3].east = 3.0;
    assert_eq!(seen(&s, 3), Seen::Clear);
}
