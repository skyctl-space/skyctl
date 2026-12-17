//! The Moon's phase against the published instants of the four principal phases of December 2024 (US Naval Observatory, UTC): new 1 Dec 06:21,
//! first quarter 8 Dec 15:26, full 15 Dec 09:02, last quarter 22 Dec 22:18. At the instant of a quarter the lit fraction is 0.5 to a few thousandths
//! (the Moon's latitude and distance move it from exactly half); at a new or a full Moon it is within a hundredth of 0 or 1.

use skyctl_sky::moon_phase;
use skyctl_sky::time::unix_from_civil;

fn at(d: i64, h: i64, m: i64) -> f64 {
    unix_from_civil(2024, 12, d, h, m, 0.0)
}

#[test]
fn the_four_principal_phases_of_december_2024() {
    let new = moon_phase(at(1, 6, 21));
    assert!(new.illuminated < 0.01, "new: {new:?}");
    assert_eq!(new.name(), "new");

    let fq = moon_phase(at(8, 15, 26));
    assert!((fq.illuminated - 0.5).abs() < 0.01 && fq.waxing, "first quarter: {fq:?}");
    assert!((fq.age_deg - 90.0).abs() < 1.0, "{fq:?}");
    assert_eq!(fq.name(), "first_quarter");

    let full = moon_phase(at(15, 9, 2));
    assert!(full.illuminated > 0.99, "full: {full:?}");
    assert_eq!(full.name(), "full");

    let lq = moon_phase(at(22, 22, 18));
    assert!((lq.illuminated - 0.5).abs() < 0.01 && !lq.waxing, "last quarter: {lq:?}");
    assert!((lq.age_deg - 270.0).abs() < 1.0, "{lq:?}");
    assert_eq!(lq.name(), "last_quarter");
}

#[test]
fn it_grows_to_full_and_shrinks_after_it() {
    let (a, b) = (moon_phase(at(12, 0, 0)), moon_phase(at(18, 0, 0)));
    assert!(a.waxing && !b.waxing, "{a:?} {b:?}");
    assert_eq!((a.name(), b.name()), ("waxing_gibbous", "waning_gibbous"));
    // a few days from the new Moon the crescent is thin and growing
    let c = moon_phase(at(4, 0, 0));
    assert!(c.waxing && c.illuminated > 0.02 && c.illuminated < 0.2 && c.name() == "waxing_crescent", "{c:?}");
}
