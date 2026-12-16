//! The accuracy of `skyctl-sky` against an independent reference (ERFA through pyerfa; see `tools/gen_fixtures.py`). Fixed times, no clock.
//!
//! `cargo test -p skyctl-sky --test accuracy -- --nocapture` prints the measured residuals (the table in README.md).

use serde_json::Value;
use skyctl_sky::events::rise_transit_set;
use skyctl_sky::separation::separation_deg;
use skyctl_sky::twilight::{sun_limit, SunLimit, SUNRISE_DEG};
use skyctl_sky::*;

fn fixtures() -> Value {
    serde_json::from_str(include_str!("fixtures/reference.json")).expect("fixtures")
}

fn f(v: &Value) -> f64 {
    v.as_f64().expect("number")
}

struct Max(f64, String);
impl Max {
    fn new() -> Max {
        Max(0.0, String::new())
    }
    fn add(&mut self, x: f64, what: impl Fn() -> String) {
        if x > self.0 {
            self.0 = x;
            self.1 = what();
        }
    }
}

fn site_of(fx: &Value, i: usize) -> Site {
    let s = &fx["sites"][i];
    Site::new(f(&s["lat"]), f(&s["lon"]))
}

fn target_of(fx: &Value, i: usize) -> Target {
    let o = &fx["objects"][i];
    Target::fixed(f(&o["ra_deg"]) / 15.0, f(&o["dec_deg"]))
}

fn arcsec_between(ra1_h: f64, dec1: f64, ra2_deg: f64, dec2: f64) -> f64 {
    separation_deg(ra1_h, dec1, ra2_deg / 15.0, dec2) * 3600.0
}

#[test]
fn sidereal_time_agrees_to_a_few_milliarcseconds() {
    let fx = fixtures();
    let (mut mean, mut app) = (Max::new(), Max::new());
    for r in fx["sidereal"].as_array().unwrap() {
        let t = f(&r[0]);
        let d = |a: f64, b: f64| ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs() * 3600.0;
        mean.add(d(gmst_deg(t), f(&r[1])), || format!("GMST at {t}"));
        app.add(d(gast_deg(t), f(&r[2])), || format!("GAST at {t}"));
    }
    println!(
        "sidereal: GMST max {:.4} arcsec, GAST max {:.4} arcsec",
        mean.0, app.0
    );
    assert!(mean.0 < 0.01 && app.0 < 0.05, "{} {}", mean.1, app.1);
}

#[test]
fn apparent_place_is_within_one_arcsecond() {
    let fx = fixtures();
    let mut m = Max::new();
    let mut n = 0;
    for r in fx["apparent"].as_array().unwrap() {
        let (i, t) = (r[0].as_u64().unwrap() as usize, f(&r[1]));
        let o = &fx["objects"][i];
        let (ra, dec) = apparent_place(f(&o["ra_deg"]) / 15.0, f(&o["dec_deg"]), t);
        let e = arcsec_between(ra, dec, f(&r[2]), f(&r[3]));
        m.add(e, || format!("object {i} at {t}: {e:.3}"));
        n += 1;
    }
    println!(
        "apparent RA/Dec: {n} cases, max {:.3} arcsec ({})",
        m.0, m.1
    );
    assert!(m.0 < 1.0, "{}", m.1);
}

#[test]
fn altitude_and_azimuth_are_within_a_hundredth_of_a_degree() {
    let fx = fixtures();
    let (mut alt, mut az, mut az_sky) = (Max::new(), Max::new(), Max::new());
    let mut n = 0;
    for r in fx["altaz"].as_array().unwrap() {
        let (si, i, t) = (
            r[0].as_u64().unwrap() as usize,
            r[1].as_u64().unwrap() as usize,
            f(&r[2]),
        );
        let (a, z) = target_of(&fx, i).alt_az(site_of(&fx, si), t);
        let da = (a - f(&r[3])).abs();
        alt.add(da, || format!("site {si} object {i} at {t}"));
        if !r[4].is_null() {
            let dz = ((z - f(&r[4]) + 180.0).rem_euclid(360.0) - 180.0).abs();
            az.add(dz, || format!("site {si} object {i} at {t} (alt {a:.1})"));
            az_sky.add(dz * a.to_radians().cos(), || {
                format!("site {si} object {i} at {t}")
            });
        }
        n += 1;
    }
    println!(
        "alt/az: {n} cases, alt max {:.5} deg, az max {:.5} deg ({:.5} deg on the sky)",
        alt.0, az.0, az_sky.0
    );
    assert!(alt.0 < 0.01, "{}", alt.1);
    assert!(az_sky.0 < 0.01, "{}", az_sky.1);
}

#[test]
fn rise_transit_set_match_the_reference() {
    let fx = fixtures();
    let limits: Vec<f64> = fx["limits"].as_array().unwrap().iter().map(f).collect();
    let (mut rise, mut transit, mut set) = (Max::new(), Max::new(), Max::new());
    let (mut n, mut kinds) = (0, [0usize; 3]);
    for r in fx["events"].as_array().unwrap() {
        let (si, i, t0, li) = (
            r[0].as_u64().unwrap() as usize,
            r[1].as_u64().unwrap() as usize,
            f(&r[2]),
            r[3].as_u64().unwrap() as usize,
        );
        let ev = rise_transit_set(target_of(&fx, i), site_of(&fx, si), t0, limits[li]);
        let want = match r[4].as_str().unwrap() {
            "above" => Visibility::AlwaysAbove,
            "below" => Visibility::NeverRises,
            _ => Visibility::Crosses,
        };
        let what = || format!("site {si} object {i} t0 {t0} limit {}", limits[li]);
        assert_eq!(ev.visibility, want, "{}", what());
        kinds[match want {
            Visibility::Crosses => 0,
            Visibility::AlwaysAbove => 1,
            Visibility::NeverRises => 2,
        }] += 1;
        if !r[6].is_null() {
            transit.add((ev.transit.expect("transit") - f(&r[6])).abs(), what);
        }
        if want == Visibility::Crosses {
            rise.add((ev.rise.expect("rise") - f(&r[5])).abs(), what);
            set.add((ev.set.expect("set") - f(&r[7])).abs(), what);
        } else {
            assert!(ev.rise.is_none() && ev.set.is_none(), "{}", what());
        }
        n += 1;
    }
    println!(
        "events: {n} cases ({} crossing, {} circumpolar, {} never up); max |error| rise {:.2} s, transit {:.2} s, set {:.2} s",
        kinds[0], kinds[1], kinds[2], rise.0, transit.0, set.0
    );
    println!(
        "worst: transit {} / rise {} / set {}",
        transit.1, rise.1, set.1
    );
    assert!(
        kinds.iter().all(|&k| k > 10),
        "the fixtures must cover all three kinds"
    );
    assert!(transit.0 < 30.0, "transit {}", transit.1);
    assert!(rise.0 < 60.0, "rise {}", rise.1);
    assert!(set.0 < 60.0, "set {}", set.1);
}

#[test]
fn twilight_times_are_within_two_minutes() {
    let fx = fixtures();
    let limits: Vec<f64> = fx["sun_limits"].as_array().unwrap().iter().map(f).collect();
    assert_eq!(limits[0], SUNRISE_DEG);
    let mut m = Max::new();
    let (mut n, mut above, mut below) = (0, 0, 0);
    for r in fx["twilight"].as_array().unwrap() {
        let (si, t0, li) = (
            r[0].as_u64().unwrap() as usize,
            f(&r[1]),
            r[2].as_u64().unwrap() as usize,
        );
        let got: SunLimit = sun_limit(site_of(&fx, si), t0, limits[li]);
        let what = || format!("site {si} t0 {t0} limit {}", limits[li]);
        match r[3].as_str().unwrap() {
            "above" => {
                above += 1;
                assert_eq!(got.visibility, Visibility::AlwaysAbove, "{}", what());
                assert!(got.down.is_none() && got.up.is_none());
            }
            "below" => {
                below += 1;
                assert_eq!(got.visibility, Visibility::NeverRises, "{}", what());
            }
            _ => {
                assert_eq!(got.visibility, Visibility::Crosses, "{}", what());
                m.add((got.down.expect("down") - f(&r[4])).abs(), what);
                m.add((got.up.expect("up") - f(&r[5])).abs(), what);
            }
        }
        n += 1;
    }
    println!(
        "twilight: {n} cases ({above} sun never below, {below} never above), max {:.3} s ({})",
        m.0, m.1
    );
    assert!(
        above >= 1 && below >= 1,
        "the fixtures must hold a polar summer and a polar night"
    );
    assert!(m.0 < 120.0, "{}", m.1);
}

#[test]
fn the_suns_place_and_the_separation_from_it_are_within_one_arcsecond() {
    let fx = fixtures();
    let site = site_of(&fx, 0);
    let (mut sun, mut sep_formula, mut sep_full) = (Max::new(), Max::new(), Max::new());
    let mut suns = std::collections::HashMap::new();
    for r in fx["sun"].as_array().unwrap() {
        let t = f(&r[0]);
        let (ra, dec) = Target::Sun.apparent(site, t);
        sun.add(arcsec_between(ra, dec, f(&r[1]), f(&r[2])), || {
            format!("Sun at {t}")
        });
        suns.insert(t as i64, (f(&r[1]), f(&r[2])));
    }
    for r in fx["sun_separation"].as_array().unwrap() {
        let (i, t) = (r[0].as_u64().unwrap() as usize, f(&r[1]));
        let want = f(&r[2]);
        let (sra, sdec) = suns[&(t as i64)];
        let (ra, dec) = target_of(&fx, i).apparent(site, t);
        // the formula alone, from the reference's Sun and our object
        sep_formula.add(
            (separation_deg(ra, dec, sra / 15.0, sdec) - want).abs() * 3600.0,
            || format!("object {i} at {t}"),
        );
        // everything of ours
        sep_full.add(
            (sun_separation_deg(target_of(&fx, i), site, t) - want).abs() * 3600.0,
            || format!("object {i} at {t}"),
        );
    }
    println!("Sun: apparent place max {:.3} arcsec; separation from it: our formula {:.3} arcsec, whole chain {:.3} arcsec", sun.0, sep_formula.0, sep_full.0);
    assert!(sun.0 < 1.0, "{}", sun.1);
    assert!(sep_formula.0 < 1.0, "{}", sep_formula.1);
    assert!(sep_full.0 < 1.0, "{}", sep_full.1);
}

#[test]
fn the_moon_altitude_agrees_with_a_shorter_independent_series() {
    // ERFA's moon98 is a different and coarser series than the app's ELP2000-82B: this checks the chain (topocentric parallax, sidereal time),
    // and the tolerance is the reference's own, a few arcseconds
    let fx = fixtures();
    let mut m = Max::new();
    for r in fx["moon"].as_array().unwrap() {
        let (si, t) = (r[0].as_u64().unwrap() as usize, f(&r[1]));
        let (alt, _) =
            Target::Body(skyctl_tracking::bodies::Body::Moon).alt_az(site_of(&fx, si), t);
        m.add((alt - f(&r[4])).abs(), || {
            format!("site {si} at {t}: {alt} against {}", f(&r[4]))
        });
    }
    println!("Moon altitude against moon98: max {:.5} deg", m.0);
    assert!(m.0 < 0.02, "{}", m.1);
}
