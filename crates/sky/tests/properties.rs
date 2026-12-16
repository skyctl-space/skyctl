//! Properties, symmetries and edge cases. Fixed times only: nothing here reads the clock.

use skyctl_sky::events::{crossings, fixed_events};
use skyctl_sky::horizon::{altitude, radec_from_altaz};
use skyctl_sky::separation::separation_deg;
use skyctl_sky::time::{civil_from_unix, gmst_deg, local_noon, unix_from_civil};
use skyctl_sky::twilight::{
    dark_windows, intervals_where_positive, object_windows, sun_dark_intervals, sun_limit,
    ASTRONOMICAL_DEG, SUNRISE_DEG,
};
use skyctl_sky::*;
use skyctl_tracking::bodies::Body;

fn t(y: i64, mo: i64, d: i64, h: i64, mi: i64) -> f64 {
    unix_from_civil(y, mo, d, h, mi, 0.0)
}

const J2000: f64 = 946_728_000.0;

#[test]
fn the_calendar_round_trips_including_leap_days() {
    assert_eq!(unix_from_civil(1970, 1, 1, 0, 0, 0.0), 0.0);
    assert_eq!(unix_from_civil(2000, 1, 1, 12, 0, 0.0), J2000);
    for (y, m, d) in [
        (2028, 2, 29),
        (2000, 2, 29),
        (2100, 2, 28),
        (2100, 3, 1),
        (2026, 12, 31),
        (1999, 12, 31),
        (2024, 2, 29),
    ] {
        let u = unix_from_civil(y, m, d, 23, 59, 59.5);
        assert_eq!(civil_from_unix(u), (y, m, d, 23, 59, 59.5));
    }
    // the leap day is exactly one day after 28 February and one before 1 March
    assert_eq!(
        unix_from_civil(2028, 3, 1, 0, 0, 0.0) - unix_from_civil(2028, 2, 29, 0, 0, 0.0),
        86400.0
    );
    assert_eq!(
        unix_from_civil(2028, 2, 29, 0, 0, 0.0) - unix_from_civil(2028, 2, 28, 0, 0, 0.0),
        86400.0
    );
    assert_eq!(
        unix_from_civil(2100, 3, 1, 0, 0, 0.0) - unix_from_civil(2100, 2, 28, 0, 0, 0.0),
        86400.0,
        "2100 is not a leap year"
    );
}

#[test]
fn sidereal_time_grows_steadily_and_closes_after_a_sidereal_day() {
    let mut prev = gmst_deg(J2000);
    for i in 1..2000 {
        let g = gmst_deg(J2000 + i as f64 * 600.0);
        let step = (g - prev).rem_euclid(360.0);
        // 10 minutes of the Earth's rotation: 2.5069 degrees
        assert!((step - 2.50686).abs() < 1e-3, "step {step} at {i}");
        prev = g;
    }
    for start in [J2000, t(2026, 6, 21, 3, 0), t(2050, 1, 1, 0, 0)] {
        let d = (gmst_deg(start + 86164.0905) - gmst_deg(start) + 180.0).rem_euclid(360.0) - 180.0;
        assert!(d.abs() < 0.001, "{d}");
    }
    // the apparent time differs from the mean by the equation of the equinoxes: at most about 16 arcseconds (nutation in longitude, 17.2, times cos of the obliquity)
    for i in 0..100 {
        let u = J2000 + i as f64 * 86400.0 * 91.0;
        let d = ((gast_deg(u) - gmst_deg(u) + 180.0).rem_euclid(360.0) - 180.0) * 3600.0;
        assert!(d.abs() < 16.5, "{d}");
    }
}

#[test]
fn altitude_azimuth_round_trip() {
    let sites = [
        Site::new(40.0, -100.0),
        Site::new(-35.0, 150.0),
        Site::new(70.0, 20.0),
        Site::new(0.0, 0.0),
        Site::new(-89.0, 10.0),
    ];
    for site in sites {
        for (ra, dec) in [
            (0.0, 0.0),
            (5.5, 45.0),
            (13.0, -60.0),
            (18.0, 85.0),
            (23.9, -10.0),
        ] {
            for u in [J2000, t(2026, 6, 21, 3, 0), t(2028, 2, 29, 9, 30)] {
                let (alt, az) = alt_az(ra, dec, u, site);
                let (ra2, dec2) = radec_from_altaz(alt, az, u, site);
                assert!(
                    separation_deg(ra, dec, ra2, dec2) * 3600.0 < 1e-3,
                    "{site:?} {ra} {dec}"
                );
            }
        }
    }
}

#[test]
fn the_northern_and_southern_skies_are_mirror_images() {
    // the same hour angle at the opposite latitude and declination gives the opposite azimuth side and the same altitude
    let u = t(2026, 3, 20, 3, 0);
    let (n, s) = (Site::new(40.0, 30.0), Site::new(-40.0, 30.0));
    for (ra, dec) in [(1.0, 20.0), (7.0, 70.0), (15.0, 5.0)] {
        let (a1, z1) = alt_az(ra, dec, u, n);
        let (a2, z2) = alt_az(ra, -dec, u, s);
        assert!((a1 - a2).abs() < 1e-9);
        // azimuth from north through east in the north, from south through east in the south: z2 = 180 - z1
        assert!(
            ((z1 + z2 - 180.0).rem_euclid(360.0)).min(360.0 - (z1 + z2 - 180.0).rem_euclid(360.0))
                < 1e-7,
            "{z1} {z2}"
        );
    }
}

#[test]
fn the_date_line_is_one_place_from_either_side() {
    let u = t(2026, 12, 21, 3, 0);
    let (e, w) = (Site::new(-17.0, 180.0), Site::new(-17.0, -180.0));
    let (a1, z1) = alt_az(3.3, -30.0, u, e);
    let (a2, z2) = alt_az(3.3, -30.0, u, w);
    assert!((a1 - a2).abs() < 1e-9 && (z1 - z2).abs() < 1e-9);
    let ev1 = rise_transit_set(Target::fixed(3.3, -30.0), e, u, 30.0);
    let ev2 = rise_transit_set(Target::fixed(3.3, -30.0), w, u, 30.0);
    assert!(
        (ev1.rise.unwrap() - ev2.rise.unwrap()).abs() < 0.01
            && (ev1.set.unwrap() - ev2.set.unwrap()).abs() < 0.01
    );
    // and a site at 179.9 east is 0.2 degrees (48 s of time) from 180.1 east, not 359.8 degrees
    let a = rise_transit_set(Target::fixed(3.3, -30.0), Site::new(-17.0, 179.9), u, 30.0)
        .transit
        .unwrap();
    let b = rise_transit_set(Target::fixed(3.3, -30.0), Site::new(-17.0, -179.9), u, 30.0)
        .transit
        .unwrap();
    assert!(
        ((a - b).abs() - 48.0).abs() < 1.0 || ((a - b).abs() - 86164.0905 + 48.0).abs() < 1.0,
        "{}",
        a - b
    );
}

#[test]
fn the_apparent_place_stays_near_the_catalogue_place_at_the_epoch_and_precesses_afterwards() {
    // at J2000.0 the only differences are the aberration (up to 20.5 arcseconds), the nutation (up to 17) and the bias (0.02)
    let (ra, dec) = apparent_place(6.0, 30.0, J2000);
    assert!(separation_deg(6.0, 30.0, ra, dec) * 3600.0 < 40.0);
    // 26 years later: about 50.3 arcseconds a year of general precession, so a star on the equator at RA 0 h moves 20 arcminutes east and 9 north
    let (ra, dec) = apparent_place(0.0, 0.0, t(2026, 6, 1, 0, 0));
    let (dra, ddec) = ((ra + 12.0).rem_euclid(24.0) - 12.0, dec);
    assert!(
        (dra * 15.0 * 60.0 - 21.5).abs() < 1.5 && (ddec * 60.0 - 9.6).abs() < 1.5,
        "{} {}",
        dra * 15.0 * 60.0,
        ddec * 60.0
    );
    // right ascension is always 0 to 24
    for h in [0.0, 23.99999, 12.0] {
        let (ra, _) = apparent_place(h, 10.0, t(2030, 1, 1, 0, 0));
        assert!((0.0..24.0).contains(&ra));
    }
    // a pole: the declination stays at most 90 and the right ascension is finite
    let (ra, dec) = apparent_place(0.0, 90.0, t(2030, 1, 1, 0, 0));
    assert!(ra.is_finite() && dec <= 90.0 && dec > 89.7);
    let (_, dec) = apparent_place(12.0, -90.0, t(2030, 1, 1, 0, 0));
    assert!((-90.0..-89.7).contains(&dec));
}

#[test]
fn rise_and_set_are_symmetric_about_the_transit_and_sit_on_the_limit() {
    let site = Site::new(40.0, -100.0);
    let t0 = local_noon(t(2026, 9, 23, 0, 0), site.lon_east_deg);
    for (ra, dec) in [(1.5, 20.0), (6.0, -30.0), (13.5, -10.0), (20.0, 60.0)] {
        for limit in [STANDARD_HORIZON_DEG, 30.0] {
            let ev = fixed_events(ra, dec, site, t0, limit);
            if ev.visibility != Visibility::Crosses {
                continue;
            }
            let (r, tr, s) = (ev.rise.unwrap(), ev.transit.unwrap(), ev.set.unwrap());
            // the rise before the transit and the set after, inside one sidereal day (the order within the window may differ)
            let before = (tr - r).rem_euclid(86164.0905);
            let after = (s - tr).rem_euclid(86164.0905);
            assert!((before - after).abs() < 1.0, "{before} {after}");
            // the altitude of the apparent place at those times is the limit
            let (ara, adec) = Epoch::new(t0 + 43200.0).apparent(ra, dec);
            for x in [r, s] {
                assert!(
                    (altitude(ara, adec, x, site) - limit).abs() < 1e-3,
                    "{}",
                    altitude(ara, adec, x, site) - limit
                );
            }
        }
    }
}

#[test]
fn circumpolar_and_never_rising_objects() {
    let t0 = t(2026, 6, 21, 12, 0);
    // at 70 north: Polaris is up all day at any limit up to about 69; a star at -80 declination never rises
    let polar = Site::new(70.0, 20.0);
    let ev = rise_transit_set(Target::fixed(2.53, 89.26), polar, t0, STANDARD_HORIZON_DEG);
    assert_eq!(ev.visibility, Visibility::AlwaysAbove);
    assert!(ev.rise.is_none() && ev.set.is_none() && ev.transit.is_some());
    assert_eq!(
        rise_transit_set(Target::fixed(2.53, 89.26), polar, t0, 80.0).visibility,
        Visibility::NeverRises
    );
    let ev = rise_transit_set(Target::fixed(10.0, -80.0), polar, t0, STANDARD_HORIZON_DEG);
    assert_eq!(ev.visibility, Visibility::NeverRises);
    assert!(ev.rise.is_none() && ev.set.is_none());
    assert!(ev.transit_altitude_deg.unwrap() < 0.0);
    // at the pole the altitude is the declination, all day
    let pole = Site::new(90.0, 0.0);
    assert_eq!(
        fixed_events(5.0, 10.0, pole, t0, 5.0).visibility,
        Visibility::AlwaysAbove
    );
    assert_eq!(
        fixed_events(5.0, 10.0, pole, t0, 30.0).visibility,
        Visibility::NeverRises
    );
    let south = Site::new(-90.0, 0.0);
    assert_eq!(
        fixed_events(5.0, -10.0, south, t0, 5.0).visibility,
        Visibility::AlwaysAbove
    );
    let (alt, az) = alt_az(5.0, 10.0, t0, pole);
    assert!((alt - 10.0).abs() < 1e-6 && az.is_finite());
    // at the equator every object (that is not at a pole) rises and sets, for the standard horizon
    let eq = Site::new(0.0, 0.0);
    for dec in [-80.0, -30.0, 0.0, 45.0, 80.0] {
        assert_eq!(
            fixed_events(3.0, dec, eq, t0, STANDARD_HORIZON_DEG).visibility,
            Visibility::Crosses,
            "{dec}"
        );
    }
    // the limit is respected: an object that transits at 40 degrees never reaches 50
    let mid = Site::new(40.0, -100.0);
    let ev = fixed_events(3.0, 0.0, mid, t0, 30.0);
    // (the declination of date is 0.1 degree off the catalogue's: precession)
    assert!((ev.transit_altitude_deg.unwrap() - 50.0).abs() < 0.3);
    assert_eq!(
        fixed_events(3.0, 0.0, mid, t0, 55.0).visibility,
        Visibility::NeverRises
    );
}

#[test]
fn polar_summer_has_no_astronomical_night_and_polar_winter_has_no_sunrise() {
    let site = Site::new(70.0, 20.0);
    let noon = local_noon(t(2026, 6, 21, 0, 0), site.lon_east_deg);
    let lim = sun_limit(site, noon, ASTRONOMICAL_DEG);
    assert_eq!(
        lim.visibility,
        Visibility::AlwaysAbove,
        "no astronomical night"
    );
    assert!(lim.down.is_none() && lim.up.is_none());
    assert!(sun_dark_intervals(site, noon, noon + 86400.0, ASTRONOMICAL_DEG).is_empty());
    assert!(dark_windows(
        Target::fixed(2.53, 89.26),
        site,
        noon,
        noon + 86400.0,
        10.0,
        ASTRONOMICAL_DEG
    )
    .is_empty());
    assert_eq!(
        sun_limit(site, noon, SUNRISE_DEG).visibility,
        Visibility::AlwaysAbove,
        "midnight sun"
    );
    let winter = local_noon(t(2026, 12, 21, 0, 0), site.lon_east_deg);
    assert_eq!(
        sun_limit(site, winter, SUNRISE_DEG).visibility,
        Visibility::NeverRises,
        "polar night"
    );
    // in the polar night the sky IS dark for a part of the day, and Polaris is above 10 degrees all of it
    let dark = dark_windows(
        Target::fixed(2.53, 89.26),
        site,
        winter,
        winter + 86400.0,
        10.0,
        ASTRONOMICAL_DEG,
    );
    assert_eq!(dark.len(), 1);
    assert!(dark[0].seconds() > 6.0 * 3600.0);
    let mid = 0.5 * (dark[0].start + dark[0].end);
    assert!(sun_altitude(site, mid) < ASTRONOMICAL_DEG);
    assert!(
        sun_altitude(site, dark[0].start - 60.0) > ASTRONOMICAL_DEG
            && sun_altitude(site, dark[0].end + 60.0) > ASTRONOMICAL_DEG
    );
}

#[test]
fn a_normal_night_has_dusk_before_dawn_and_the_dark_window_is_inside_both_conditions() {
    let site = Site::new(40.0, -100.0);
    let noon = local_noon(t(2026, 9, 23, 0, 0), site.lon_east_deg);
    let order: Vec<_> = twilights(site, noon)
        .iter()
        .map(|(_, l)| (l.down.unwrap(), l.up.unwrap()))
        .collect();
    for (down, up) in &order {
        assert!(*down > noon && up > down && *up < noon + 86400.0);
    }
    // sunset, civil, nautical, astronomical dusk follow each other; the dawns in the reverse order
    assert!(order[0].0 < order[1].0 && order[1].0 < order[2].0 && order[2].0 < order[3].0);
    assert!(order[0].1 > order[1].1 && order[1].1 > order[2].1 && order[2].1 > order[3].1);
    // at the autumn equinox the day is about 12 hours and 7 minutes long
    let day = order[0].1 - order[0].0;
    assert!((86400.0 - day - 12.0 * 3600.0 - 7.0 * 60.0).abs() < 10.0 * 60.0);
    let target = Target::fixed(1.5, 20.0);
    let w = dark_windows(target, site, noon, noon + 86400.0, 30.0, ASTRONOMICAL_DEG);
    assert!(!w.is_empty());
    for iv in &w {
        assert!(iv.start >= order[3].0 - 1.0 && iv.end <= order[3].1 + 1.0);
        for x in [iv.start + 1.0, 0.5 * (iv.start + iv.end), iv.end - 1.0] {
            assert!(
                sun_altitude(site, x) < ASTRONOMICAL_DEG + 1e-3
                    && target.alt_az(site, x).0 > 30.0 - 1e-3
            );
        }
        for x in [iv.start - 5.0, iv.end + 5.0] {
            assert!(
                sun_altitude(site, x) > ASTRONOMICAL_DEG - 1e-3
                    || target.alt_az(site, x).0 < 30.0 + 1e-3
            );
        }
    }
    // a night computed once serves every object, with the same answer as the whole function
    let night = sun_dark_intervals(site, noon, noon + 86400.0, ASTRONOMICAL_DEG);
    assert_eq!(object_windows(target, site, &night, 30.0), w);
}

#[test]
fn the_altitude_curve_is_sampled_evenly_and_peaks_at_the_transit() {
    let site = Site::new(40.0, -100.0);
    let t0 = local_noon(t(2026, 12, 21, 0, 0), site.lon_east_deg);
    let target = Target::fixed(5.9, 7.4);
    let ev = rise_transit_set(target, site, t0, 0.0);
    let curve = altitude_curve(target, site, t0, t0 + 86400.0, 289);
    assert_eq!(curve.len(), 289);
    assert_eq!(curve[0].0, t0);
    assert_eq!(curve[288].0, t0 + 86400.0);
    assert!(curve
        .windows(2)
        .all(|w| (w[1].0 - w[0].0 - 300.0).abs() < 1e-6));
    let (peak_t, peak_alt) =
        curve
            .iter()
            .cloned()
            .fold((0.0, -99.0), |b, p| if p.1 > b.1 { p } else { b });
    assert!((peak_t - ev.transit.unwrap()).abs() <= 300.0);
    assert!((peak_alt - ev.transit_altitude_deg.unwrap()).abs() < 0.05);
    // two points at least, even when asked for fewer
    assert_eq!(altitude_curve(target, site, t0, t0 + 10.0, 0).len(), 2);
}

#[test]
fn separations() {
    assert_eq!(separation_deg(3.0, 20.0, 3.0, 20.0), 0.0);
    assert!((separation_deg(0.0, 0.0, 12.0, 0.0) - 180.0).abs() < 1e-9);
    assert!((separation_deg(0.0, 90.0, 5.0, -90.0) - 180.0).abs() < 1e-9);
    assert!((separation_deg(0.0, 0.0, 6.0, 0.0) - 90.0).abs() < 1e-9);
    assert!(
        (separation_deg(0.0, 89.0, 12.0, 89.0) - 2.0).abs() < 1e-9,
        "over the pole"
    );
    // one arcsecond is resolved (the arc cosine form would give 0 or 0.0008 here)
    let one = separation_deg(5.0, 30.0, 5.0, 30.0 + 1.0 / 3600.0);
    assert!((one * 3600.0 - 1.0).abs() < 1e-6, "{}", one * 3600.0);
    // symmetric, and the triangle inequality
    let (a, b, c) = ((1.0, 10.0), (4.0, -30.0), (9.0, 55.0));
    let s = |p: (f64, f64), q: (f64, f64)| separation_deg(p.0, p.1, q.0, q.1);
    assert!((s(a, b) - s(b, a)).abs() < 1e-12);
    assert!(s(a, c) <= s(a, b) + s(b, c) + 1e-9);
    // the Sun is 0 from itself, and the Moon is far from the Sun at the full Moon of 2026-12-24
    let site = Site::new(40.0, -100.0);
    let u = t(2026, 12, 21, 18, 0);
    let (sra, sdec) = Target::Sun.apparent(site, u);
    assert!(
        sun_separation_deg(Target::fixed(sra, sdec), site, u) < 0.5,
        "J2000 against of date differ by the precession, 0.4 degree"
    );
    let full = t(2026, 12, 24, 1, 0);
    let moon = Target::Body(Body::Moon).apparent(site, full);
    let sun = Target::Sun.apparent(site, full);
    assert!(separation_deg(moon.0, moon.1, sun.0, sun.1) > 150.0);
}

#[test]
fn the_sun_and_moon_are_those_of_the_tracking_crate() {
    // one model of where they are: our alt/az of the Moon is `bodies::altitude_azimuth` to the sidereal time used: the tracking crate's alt_az takes the MEAN one, this crate the apparent (up to 16 arcseconds, 0.0045 degree)
    let site = Site::new(40.0, -100.0);
    for u in [
        t(2026, 3, 20, 3, 0),
        t(2026, 12, 21, 18, 30),
        t(2028, 2, 29, 9, 0),
    ] {
        let (_, _, alt, az) = skyctl_tracking::bodies::altitude_azimuth(
            Body::Moon,
            u,
            site.lat_deg,
            site.lon_east_deg,
        );
        let (a, z) = Target::Body(Body::Moon).alt_az(site, u);
        assert!(
            (a - alt).abs() < 0.005 && ((z - az + 180.0).rem_euclid(360.0) - 180.0).abs() < 0.005,
            "{a} {alt} {z} {az}"
        );
        let (sra, sdec) = skyctl_tracking::solar::sun_equatorial(u);
        assert_eq!(Target::Sun.apparent(site, u), (sra, sdec));
    }
}

#[test]
fn the_moon_has_at_most_one_rise_and_one_set_a_day_and_none_of_them_on_one_day_a_month() {
    let site = Site::new(40.0, -100.0);
    let mut without_rise = 0;
    for day in 0..30 {
        let t0 = local_noon(t(2026, 12, 1 + day, 0, 0), site.lon_east_deg);
        let ev = rise_transit_set(Target::Body(Body::Moon), site, t0, STANDARD_HORIZON_DEG);
        assert_eq!(ev.visibility, Visibility::Crosses);
        match (ev.rise, ev.set) {
            (Some(r), Some(s)) => assert!(r > t0 && s > t0 && r < t0 + 86400.0 && s < t0 + 86400.0),
            (None, Some(_)) | (Some(_), None) => without_rise += 1,
            (None, None) => panic!("neither rise nor set on day {day}"),
        }
        if let Some(tr) = ev.transit {
            assert!(ev.transit_altitude_deg.unwrap() > -10.0 && tr > t0);
        }
    }
    assert!(without_rise <= 4, "{without_rise}");
}

#[test]
fn the_crossing_finder_finds_what_is_there() {
    let c = crossings(|x| (x / 100.0).sin(), 10.0, 2000.0, 30.0);
    assert_eq!(c.len(), 6);
    assert!((c[0].t - 100.0 * std::f64::consts::PI).abs() < 0.02 && !c[0].rising);
    assert!(intervals_where_positive(|x| x - 5.0, 0.0, 10.0, 1.0)[0].start - 5.0 < 0.02);
    assert!(intervals_where_positive(|_| -1.0, 0.0, 10.0, 1.0).is_empty());
    assert_eq!(intervals_where_positive(|_| 1.0, 0.0, 10.0, 1.0).len(), 1);
}
