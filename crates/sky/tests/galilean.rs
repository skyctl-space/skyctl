//! The Galilean moons (`galilean.rs`, SPIKE) against Meeus' worked example 44.a and against JPL Horizons' satellite offsets (`fixtures/galilean-horizons.json`,
//! built by `tools/gen_galilean_fixture.py`, 2026 to 2028 every 37 days, seen from the geocentre and from the Sun; check values only, never shipped).
//! `cargo test -p skyctl-sky --test galilean -- --nocapture` prints the errors.

use serde_json::Value;
use skyctl_sky::galilean::{pole_pa_deg, positions, seen, sky_offset, Seen, NAMES};
use std::time::Instant;

const FIXTURE: &str = include_str!("fixtures/galilean-horizons.json");

/// Meeus, example 44.a: 1992 December 16 at 0h UT (JDE 2448972.50068). Unix time of 0h UT; the 69 s of TT - UTC then was 59 s, which the crate's own
/// TT takes care of (the example's JDE is matched to under a second).
#[test]
fn meeus_example_44a() {
    let unix = (2448972.5 - 2440587.5) * 86400.0;
    let g = positions(unix);
    let want = [(-3.44, 0.21), (7.44, 0.25), (1.24, 0.65), (7.08, 1.10)];
    for (i, (x, y)) in want.iter().enumerate() {
        let m = g.earth[i];
        assert!((m.x - x).abs() < 0.011 && (m.y - y).abs() < 0.011, "{}: {m:?} want {x} {y}", NAMES[i]);
    }
}

fn cases() -> Vec<Value> {
    let v: Value = serde_json::from_str(FIXTURE).unwrap();
    v["cases"].as_array().unwrap().clone()
}

/// Worst error per moon, in Jupiter radii, of the offset on the sky (our `x`, `y` turned by Horizons' own pole angle, so only the moons are judged).
fn worst_error(view: &str) -> [f64; 4] {
    let mut worst = [0.0f64; 4];
    for c in cases().iter().filter(|c| c["view"] == view) {
        let unix = c["unix"].as_f64().unwrap();
        let g = positions(unix);
        let radius = c["ang_diam_arcsec"].as_f64().unwrap() / 2.0;
        let pa = c["np_ang_deg"].as_f64().unwrap();
        let ours = if view == "geo" { g.earth } else { g.sun };
        for i in 0..4 {
            let (e, n) = sky_offset(ours[i].x, ours[i].y, pa);
            let h = &c["moons"][i];
            let (he, hn) = (h["x_arcsec"].as_f64().unwrap() / radius, h["y_arcsec"].as_f64().unwrap() / radius);
            worst[i] = worst[i].max((e - he).hypot(n - hn));
        }
    }
    println!("{view}: worst error in Jupiter radii (Io, Europa, Ganymede, Callisto) {worst:.3?}");
    worst
}

#[test]
fn the_moons_seen_from_the_earth_agree_with_horizons() {
    let w = worst_error("geo");
    let limit = [0.03, 0.12, 0.10, 0.20]; // measured 0.014, 0.076, 0.058, 0.140
    for i in 0..4 {
        assert!(w[i] < limit[i], "{}: {:.3} Jupiter radii", NAMES[i], w[i]);
    }
}

#[test]
fn the_moons_seen_from_the_sun_agree_with_horizons() {
    // what places the shadows on the disc and the eclipses
    let w = worst_error("sun");
    let limit = [0.03, 0.12, 0.10, 0.20];
    for i in 0..4 {
        assert!(w[i] < limit[i], "{}: {:.3} Jupiter radii", NAMES[i], w[i]);
    }
}

#[test]
fn in_front_or_behind_agrees_with_horizons_distances() {
    // z > 0 is toward the viewer: the moon is nearer than Jupiter
    for c in cases().iter().filter(|c| c["view"] == "geo") {
        let g = positions(c["unix"].as_f64().unwrap());
        let dj = c["delta_au"].as_f64().unwrap();
        for i in 0..4 {
            let dz = (dj - c["moons"][i]["delta_au"].as_f64().unwrap()) * 149_597_870.7 / 71_492.0;
            assert!((g.earth[i].z - dz).abs() < 0.3, "{} at {}: z {} Horizons {dz}", NAMES[i], c["unix"], g.earth[i].z);
        }
    }
}

#[test]
fn the_pole_angle_agrees_with_horizons() {
    let mut worst = 0.0f64;
    for c in cases().iter().filter(|c| c["view"] == "geo") {
        let ours = pole_pa_deg(c["unix"].as_f64().unwrap());
        let d = ((ours - c["np_ang_deg"].as_f64().unwrap() + 540.0).rem_euclid(360.0) - 180.0).abs();
        worst = worst.max(d);
    }
    println!("pole position angle: worst {worst:.3} degree");
    // 0.2 degree turns Callisto's label (26 radii out) by 0.09 radius: under the theory's own error
    assert!(worst < 0.2, "{worst}");
}

#[test]
fn a_moon_on_the_disc_is_in_transit_or_behind_and_its_shadow_is_on_the_disc() {
    // over two years every 20 minutes: each moon spends time in front, behind and eclipsed, and a shadow is only ever drawn inside the disc
    let (mut n_transit, mut n_behind, mut n_eclipse, mut n_shadow) = (0, 0, 0, 0);
    let t0 = 1_767_225_600.0;
    let mut t = t0;
    while t < t0 + 2.0 * 365.25 * 86400.0 {
        let g = positions(t);
        for i in 0..4 {
            let (s, shadow) = seen(&g, i);
            match s {
                Seen::Transit => n_transit += 1,
                Seen::Behind => n_behind += 1,
                Seen::Eclipsed => n_eclipse += 1,
                Seen::Clear => {}
            }
            if let Some((x, y)) = shadow {
                assert!(x * x + y * y <= 1.0 + 1e-9, "shadow off the disc {x} {y}");
                n_shadow += 1;
            }
        }
        t += 1200.0;
    }
    println!("transit {n_transit} behind {n_behind} eclipsed {n_eclipse} shadow {n_shadow} (of {} samples)", (2.0 * 365.25 * 72.0) as i64 * 4);
    assert!(n_transit > 1000 && n_behind > 1000 && n_eclipse > 1000 && n_shadow > 1000);
}

#[test]
fn cost_of_one_instant() {
    // the overlay asks once per refresh (the design: every 5 s), not per frame; this only shows it is negligible
    let t0 = 1_767_225_600.0;
    let n = 20_000;
    let start = Instant::now();
    let mut acc = 0.0;
    for k in 0..n {
        let t = t0 + k as f64 * 37.0;
        let g = positions(t);
        for i in 0..4 {
            acc += seen(&g, i).0 as u8 as f64;
        }
        acc += pole_pa_deg(t);
    }
    let us = start.elapsed().as_secs_f64() * 1e6 / n as f64;
    println!("one instant (four moons, states, shadows, the pole): {us:.2} microseconds ({acc:.0})");
    assert!(us < 5000.0);
}
