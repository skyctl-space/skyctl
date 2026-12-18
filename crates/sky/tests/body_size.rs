//! The apparent size of the Sun, the Moon and the planets against a published ephemeris: JPL Horizons (https://ssd.jpl.nasa.gov/horizons/), observer
//! table, quantity 13 "Ang-diam" (equatorial diameter, arcseconds), geocentric (500@399), 2026-12-17 00:00 UT, retrieved 2026-12-17.

use skyctl_sky::{Site, Target};
use skyctl_tracking::bodies::Body;

const AT: f64 = 1_797_465_600.0; // 2026-12-17T00:00:00Z

#[test]
fn the_discs_are_the_size_jpl_horizons_gives() {
    for (target, want, tol) in [
        (Target::Sun, 1949.375, 0.002),
        (Target::Body(Body::Moon), 1831.591, 0.002),
        (Target::Body(Body::Mercury), 4.783, 0.01),
        (Target::Body(Body::Venus), 30.879, 0.01),
        (Target::Body(Body::Mars), 9.020, 0.01),
        (Target::Body(Body::Jupiter), 41.096, 0.01),
        (Target::Body(Body::Saturn), 18.178, 0.01),
        (Target::Body(Body::Uranus), 3.807, 0.01),
        (Target::Body(Body::Neptune), 2.296, 0.01),
    ] {
        let got = target.angular_diameter_arcsec(None, AT).unwrap();
        assert!((got / want - 1.0).abs() < tol, "{target:?}: {got:.3} arcsec, Horizons {want}");
    }
}

#[test]
fn the_moon_from_a_site_is_a_little_larger_and_a_fixed_object_has_no_disc() {
    let geocentric = Target::Body(Body::Moon).angular_diameter_arcsec(None, AT).unwrap();
    // a place under the Moon sees it larger, the far side of the Earth smaller, by no more than 1.7 %
    let (ra, dec) = Target::Body(Body::Moon).apparent(Site { lat_deg: 0.0, lon_east_deg: 0.0 }, AT);
    let under = (ra * 15.0 - (skyctl_tracking::solar::local_sidereal_hours(AT, 0.0) * 15.0) + 540.0).rem_euclid(360.0) - 180.0;
    let seen = Target::Body(Body::Moon).angular_diameter_arcsec(Some(Site { lat_deg: dec, lon_east_deg: under }), AT).unwrap();
    assert!(seen > geocentric && seen < geocentric * 1.018, "{seen} vs {geocentric}");
    assert!(Target::fixed(1.0, 2.0).angular_diameter_arcsec(None, AT).is_none());
}
