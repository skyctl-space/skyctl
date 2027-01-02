//! What is coming up in the sky, worked out offline from the ephemeris the box already uses (no network, no table of dates): the phases of the Moon,
//! the oppositions of the outer planets, the greatest elongations of Mercury and Venus, the close meeting of two planets and of the Moon with a
//! bright planet, the eclipses of the Sun and of the Moon (the dates and kind anywhere on Earth: how one looks from a place is the tracker's,
//! `skyctl_tracking::eclipse::next_eclipse`, issue #141, which the route that serves this list asks, so nothing is duplicated), and the peaks of eight
//! major meteor showers (a small static table, below). Pure: a function of a Unix time (UTC).
//!
//! **Positions** are the ones of the rest of the crate: the Moon of ELP2000-82B (`lunar::geocentric`), the Sun of VSOP87 (`solar::sun_equatorial`) and the
//! planets of the JPL approximate Keplerian elements (`bodies::equatorial`, a few arcminutes, 1800 to 2050). That is plenty for the DAY of a planetary
//! event (a planet moves under 1 degree a day) and it is why a time is given to the minute for a Moon phase and to the hour for the rest; an event
//! near a threshold may differ from an almanac by a few hours.
//!
//! **Thresholds** (decisions, in one place): a *conjunction* of two planets counts when their centres come within [`PLANET_PAIR_MAX_SEP_DEG`] (1 degree)
//! in the sky, the Moon with Venus, Mars, Jupiter or Saturn within [`MOON_PLANET_MAX_SEP_DEG`] (3 degrees, geocentric: from a place the Moon moves up
//! to a degree), and neither when the planet is within [`MIN_ELONGATION_DEG`] (15 degrees) of the Sun (lost in its glare). The time of a conjunction is
//! when the two have the same ecliptic longitude, as the almanacs give it. An *opposition* is the planet opposite the Sun in ecliptic longitude.
//!
//! **Eclipses**: at each new Moon the Moon's centre and the Sun's closest approach decides: the shadow axis passes `gamma` Earth radii from the Earth's
//! centre (the Moon's distance times the sine of the least separation); under 0.9972 it hits the Earth (`total` when the Moon looks larger than the Sun
//! from the nearest point of the axis, else `annular`), under 1.55 it grazes (`partial`), else there is none. At each full Moon the Moon's centre against the
//! Earth's shadow with Danjon's enlargement of 1.02: `total`, `partial` (the umbra touches the disc) or `penumbral`. Good to the day and the kind
//! (the unit tests are the eclipses of 2025 to 2027); hybrid eclipses are called by the position of the axis alone.
//!
//! **Meteor showers** (`SHOWERS`): the day of the maximum is when the Sun's apparent longitude (the equinox of J2000, the epoch the tables use: the
//! longitude of date less the precession in longitude, 1.397 degrees a century) reaches the shower's `sun_lon_deg`. The longitudes and the usual
//! zenithal hourly rates are those of the International Meteor Organization's calendar and working list of visual meteor showers
//! (https://www.imo.net/calendar/, Rendtel, J., "Meteor Shower Workbook", IMO 2014; Molau and Rendtel 2009, WGN 37, 98); they are facts, the table is
//! ours. A shower's maximum varies from year to year by a few hours (and some, like the Quadrantids, are over in six hours), so the time is the
//! predicted mean one: use it as the night to plan for. (Checked to the minute against the IMO's stated prediction for the Quadrantids of 2027, 03:30 UT
//! on 4 January, and to a few hours against the Perseids of 2024; the IMO's "peak night" labels of some late-year showers sit a day from what the
//! same longitudes give, so the time here is a planning aid, not the last word.) The illuminated fraction of the Moon at the peak is added: moonlight is what spoils a shower.

use crate::phase::moon_phase;
use skyctl_tracking::bodies::{self, Body};
use skyctl_tracking::lunar;
use skyctl_tracking::solar::{angular_separation_deg, sun_equatorial};

pub const PLANET_PAIR_MAX_SEP_DEG: f64 = 1.0;
pub const MOON_PLANET_MAX_SEP_DEG: f64 = 3.0;
pub const MIN_ELONGATION_DEG: f64 = 15.0;
/// The planets the Moon's conjunctions are listed for: the ones a person looks for.
const MOON_PLANETS: [Body; 4] = [Body::Venus, Body::Mars, Body::Jupiter, Body::Saturn];
const OUTER: [Body; 5] = [Body::Mars, Body::Jupiter, Body::Saturn, Body::Uranus, Body::Neptune];
const PLANETS: [Body; 7] = [Body::Mercury, Body::Venus, Body::Mars, Body::Jupiter, Body::Saturn, Body::Uranus, Body::Neptune];

/// What kind of event it is; the word is the API's.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `value` unused; `phase` says which (`new`, `first_quarter`, `full`, `last_quarter`).
    MoonPhase,
    /// A planet opposite the Sun: the best time to see it.
    Opposition,
    /// Mercury or Venus farthest from the Sun in the sky; `value` is the angle, `side` `east` (evening sky) or `west` (morning sky).
    GreatestElongation,
    /// Two planets close together; `value` is the separation at the time.
    Conjunction,
    /// The Moon close to a bright planet; `value` is the separation.
    MoonConjunction,
    /// The peak of a meteor shower; `name` is its id.
    MeteorShower,
    /// `phase` is `partial`, `annular` or `total`; `value` is the shadow axis's distance from the Earth's centre in Earth radii (gamma).
    SolarEclipse,
    /// `phase` is `penumbral`, `partial` or `total`; `value` is the umbral magnitude (negative when the umbra misses the disc).
    LunarEclipse,
}

impl Kind {
    pub const ALL: [Kind; 8] = [Kind::MoonPhase, Kind::Opposition, Kind::GreatestElongation, Kind::Conjunction, Kind::MoonConjunction, Kind::MeteorShower, Kind::SolarEclipse, Kind::LunarEclipse];

    pub fn word(self) -> &'static str {
        match self {
            Kind::MoonPhase => "moon_phase",
            Kind::Opposition => "opposition",
            Kind::GreatestElongation => "greatest_elongation",
            Kind::Conjunction => "conjunction",
            Kind::MoonConjunction => "moon_conjunction",
            Kind::MeteorShower => "meteor_shower",
            Kind::SolarEclipse => "solar_eclipse",
            Kind::LunarEclipse => "lunar_eclipse",
        }
    }

    pub fn from_word(w: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.word() == w)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// Unix seconds, UTC.
    pub t: f64,
    pub kind: Kind,
    /// The body (`Body::id`) the event is about: the planet, the first of a pair, `moon` for a phase.
    pub body: Option<&'static str>,
    /// The second body of a conjunction.
    pub other: Option<&'static str>,
    /// `new`, `first_quarter`, `full`, `last_quarter` for a Moon phase; `east` or `west` for a greatest elongation.
    pub phase: Option<&'static str>,
    /// A shower's id.
    pub name: Option<&'static str>,
    /// A separation or an elongation, degrees.
    pub value: Option<f64>,
    /// A shower's usual zenithal hourly rate.
    pub zhr: Option<u32>,
    /// The illuminated fraction of the Moon (0 to 1) at a meteor shower's peak.
    pub moon_illuminated: Option<f64>,
}

impl Event {
    fn at(t: f64, kind: Kind) -> Event {
        Event { t, kind, body: None, other: None, phase: None, name: None, value: None, zhr: None, moon_illuminated: None }
    }
}

fn wrap180(d: f64) -> f64 {
    (d + 180.0).rem_euclid(360.0) - 180.0
}

/// Ecliptic longitude and latitude of date (degrees) of an equatorial place of date (RA hours, Dec degrees).
fn ecliptic_of(ra_hours: f64, dec_deg: f64, t: f64) -> (f64, f64) {
    let c = (t / 86400.0 + 2440587.5 - 2451545.0) / 36525.0;
    let eps = (23.4392911 - 0.0130042 * c).to_radians();
    let (a, d) = ((ra_hours * 15.0).to_radians(), dec_deg.to_radians());
    let lon = (a.sin() * eps.cos() + d.tan() * eps.sin()).atan2(a.cos()).to_degrees().rem_euclid(360.0);
    let lat = (d.sin() * eps.cos() - d.cos() * eps.sin() * a.sin()).asin().to_degrees();
    (lon, lat)
}

/// A body as seen from the Earth's centre: ecliptic longitude and latitude of date. The planets have no place of their own.
fn ecl(body: Body, t: f64) -> (f64, f64) {
    match body {
        Body::Moon => {
            let (lon, lat, _) = lunar::geocentric(t);
            (lon, lat)
        }
        _ => {
            let (ra, dec) = bodies::equatorial(body, t, 0.0, 0.0);
            ecliptic_of(ra, dec, t)
        }
    }
}

fn sun_lon(t: f64) -> f64 {
    let (ra, dec) = sun_equatorial(t);
    ecliptic_of(ra, dec, t).0
}

/// The angle between two ecliptic places, degrees.
fn separation((l1, b1): (f64, f64), (l2, b2): (f64, f64)) -> f64 {
    let (l1, b1, l2, b2) = (l1.to_radians(), b1.to_radians(), l2.to_radians(), b2.to_radians());
    let (dl, db) = (l1 - l2, b1 - b2);
    // haversine
    let h = (db / 2.0).sin().powi(2) + b1.cos() * b2.cos() * (dl / 2.0).sin().powi(2);
    (2.0 * h.sqrt().min(1.0).asin()).to_degrees()
}

/// The angle of a planet from the Sun in the sky, degrees.
fn elongation(body: Body, t: f64) -> f64 {
    let (ra, dec) = bodies::equatorial(body, t, 0.0, 0.0);
    let (sra, sdec) = sun_equatorial(t);
    angular_separation_deg(ra, dec, sra, sdec)
}

/// The times in `[t0, t1]` the wrapped angle `f` (in -180..180) goes through zero (a jump at the wrap is not a zero), found on a `step` grid and
/// refined by bisection to a second.
fn zeros(f: impl Fn(f64) -> f64, t0: f64, t1: f64, step: f64) -> Vec<f64> {
    let mut out = Vec::new();
    let (mut ta, mut fa) = (t0, f(t0));
    let n = ((t1 - t0) / step).ceil().max(1.0) as usize;
    for i in 1..=n {
        let tb = (t0 + i as f64 * step).min(t1);
        let fb = f(tb);
        if (fa < 0.0) != (fb < 0.0) && fa != fb && (fa - fb).abs() < 90.0 {
            let (mut a, mut b, mut fa2) = (ta, tb, fa);
            while b - a > 1.0 {
                let m = 0.5 * (a + b);
                let fm = f(m);
                if (fm < 0.0) == (fa2 < 0.0) {
                    a = m;
                    fa2 = fm;
                } else {
                    b = m;
                }
            }
            out.push(0.5 * (a + b));
        }
        ta = tb;
        fa = fb;
    }
    out
}

/// A shower of the table.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Shower {
    pub id: &'static str,
    /// The Sun's longitude at the maximum, degrees, equinox J2000.
    pub sun_lon_deg: f64,
    /// The usual zenithal hourly rate at the maximum (IMO).
    pub zhr: u32,
}

/// The eight major showers (longitudes and rates as the IMO calendar and working list of visual meteor showers give them; the IAU Meteor Data Center's list of
/// established showers names the same showers). The names are the interface's: `sky.event.shower.<id>`.
pub static SHOWERS: [Shower; 8] = [
    Shower { id: "quadrantids", sun_lon_deg: 283.15, zhr: 80 },
    Shower { id: "lyrids", sun_lon_deg: 32.32, zhr: 18 },
    Shower { id: "eta_aquariids", sun_lon_deg: 45.5, zhr: 50 },
    Shower { id: "southern_delta_aquariids", sun_lon_deg: 125.0, zhr: 25 },
    Shower { id: "perseids", sun_lon_deg: 140.0, zhr: 100 },
    Shower { id: "orionids", sun_lon_deg: 208.0, zhr: 20 },
    Shower { id: "leonids", sun_lon_deg: 235.27, zhr: 15 },
    Shower { id: "geminids", sun_lon_deg: 262.2, zhr: 150 },
];

/// Precession in ecliptic longitude, degrees per Julian century (the constant `skyctl-tracking` uses for the planets).
const PRECESSION_DEG_PER_CENTURY: f64 = 1.3969713;

fn sun_lon_j2000(t: f64) -> f64 {
    let c = (t / 86400.0 + 2440587.5 - 2451545.0) / 36525.0;
    (sun_lon(t) - PRECESSION_DEG_PER_CENTURY * c).rem_euclid(360.0)
}


const EARTH_RADIUS_KM: f64 = 6378.137;
const AU_KM: f64 = 149_597_870.7;
const MOON_K: f64 = 0.2725076;
/// The Sun's radius at 1 AU, arcseconds.
const SUN_RADIUS_ARCSEC: f64 = 959.63;
/// The Sun's equatorial horizontal parallax at 1 AU, arcseconds.
const SUN_PARALLAX_ARCSEC: f64 = 8.794;

/// Ternary search for the least of a function that is V shaped in `[a, b]`.
fn least(f: impl Fn(f64) -> f64, mut a: f64, mut b: f64) -> (f64, f64) {
    for _ in 0..50 {
        let (m1, m2) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
        if f(m1) < f(m2) {
            b = m2
        } else {
            a = m1
        }
    }
    let t = 0.5 * (a + b);
    (t, f(t))
}

/// The solar eclipse of the new Moon at `t`, if there is one anywhere on Earth.
fn solar_eclipse(t: f64) -> Option<Event> {
    let sep = |t: f64| {
        let (ml, mb, _) = lunar::geocentric(t);
        separation((ml, mb), (sun_lon(t), 0.0))
    };
    let (tm, s) = least(sep, t - 3.0 * 3600.0, t + 3.0 * 3600.0);
    let a = skyctl_tracking::ephemeris::apparent(tm);
    let norm = |v: [f64; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let dist = norm(a.moon);
    let gamma = dist * s.to_radians().sin() / EARTH_RADIUS_KM;
    if gamma >= 1.55 {
        return None;
    }
    let kind = if gamma < 0.9972 {
        let d = dist - EARTH_RADIUS_KM * (1.0 - gamma * gamma).sqrt();
        let moon_r = (MOON_K * EARTH_RADIUS_KM / d).asin();
        let sun_r = (SUN_RADIUS_ARCSEC / 3600.0f64).to_radians() * AU_KM / norm(a.sun);
        if moon_r > sun_r { "total" } else { "annular" }
    } else {
        "partial"
    };
    let mut e = Event::at(tm, Kind::SolarEclipse);
    e.body = Some("sun");
    e.phase = Some(kind);
    e.value = Some((gamma * 1000.0).round() / 1000.0);
    Some(e)
}

/// The lunar eclipse of the full Moon at `t`, if there is one.
fn lunar_eclipse(t: f64) -> Option<Event> {
    let sep = |t: f64| {
        let (ml, mb, _) = lunar::geocentric(t);
        separation((ml, mb), (sun_lon(t) + 180.0, 0.0))
    };
    let (tm, s) = least(sep, t - 3.0 * 3600.0, t + 3.0 * 3600.0);
    let a = skyctl_tracking::ephemeris::apparent(tm);
    let norm = |v: [f64; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let dist = norm(a.moon);
    let au = norm(a.sun) / AU_KM;
    let pi_m = (EARTH_RADIUS_KM / dist).asin().to_degrees();
    let (pi_s, s_s) = (SUN_PARALLAX_ARCSEC / 3600.0 / au, SUN_RADIUS_ARCSEC / 3600.0 / au);
    let (umbra, penumbra) = (1.02 * (pi_m + pi_s - s_s), 1.02 * (pi_m + pi_s + s_s));
    let r = (MOON_K * EARTH_RADIUS_KM / dist).asin().to_degrees();
    let umbral_mag = (umbra + r - s) / (2.0 * r);
    let kind = if umbral_mag >= 1.0 {
        "total"
    } else if umbral_mag > 0.0 {
        "partial"
    } else if penumbra + r - s > 0.0 {
        "penumbral"
    } else {
        return None;
    };
    let mut e = Event::at(tm, Kind::LunarEclipse);
    e.body = Some("moon");
    e.phase = Some(kind);
    e.value = Some((umbral_mag * 1000.0).round() / 1000.0);
    Some(e)
}

/// Every event in `[from, from + days days]`, oldest first. `days` is clamped to 0 to 400.
pub fn coming(from: f64, days: f64) -> Vec<Event> {
    let to = from + days.clamp(0.0, 400.0) * 86400.0;
    let mut out = Vec::new();

    // the Moon: the phase angle through 0, 90, 180, 270 (the Moon moves 12 degrees a day: a six hour step cannot miss one)
    for (target, word) in [(0.0, "new"), (90.0, "first_quarter"), (180.0, "full"), (270.0, "last_quarter")] {
        for t in zeros(|t| wrap180(moon_phase(t).age_deg - target), from, to, 6.0 * 3600.0) {
            let mut e = Event::at(t, Kind::MoonPhase);
            e.body = Some("moon");
            e.phase = Some(word);
            out.push(e);
            // an eclipse is a new Moon or a full Moon close enough to the node
            if word == "new" {
                if let Some(x) = solar_eclipse(t) {
                    out.push(x);
                }
            } else if word == "full" {
                if let Some(x) = lunar_eclipse(t) {
                    out.push(x);
                }
            }
        }
    }

    // the outer planets opposite the Sun (the Sun moves about a degree a day, a planet at most 0.8: a day's step is safe)
    for p in OUTER {
        for t in zeros(|t| wrap180(ecl(p, t).0 - sun_lon(t) - 180.0), from, to, 86400.0) {
            let mut e = Event::at(t, Kind::Opposition);
            e.body = Some(p.id());
            e.value = Some(180.0);
            out.push(e);
        }
    }

    // Mercury and Venus farthest from the Sun: where the elongation stops growing (sampled every half day, the top refined by ternary search)
    for p in [Body::Mercury, Body::Venus] {
        let step = 43200.0;
        let n = ((to - from) / step).ceil() as usize;
        let e = |t: f64| elongation(p, t);
        let mut prev = (e(from - step), e(from));
        for i in 1..=n + 1 {
            let t = from + i as f64 * step;
            let cur = e(t);
            if prev.1 > prev.0 && prev.1 >= cur {
                // the maximum is inside [t - 2 step, t]
                let (mut a, mut b) = (t - 2.0 * step, t);
                for _ in 0..50 {
                    let (m1, m2) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
                    if e(m1) < e(m2) {
                        a = m1
                    } else {
                        b = m2
                    }
                }
                let tm = 0.5 * (a + b);
                if tm >= from && tm <= to {
                    let mut ev = Event::at(tm, Kind::GreatestElongation);
                    ev.body = Some(p.id());
                    ev.value = Some(e(tm));
                    ev.phase = Some(if wrap180(ecl(p, tm).0 - sun_lon(tm)) > 0.0 { "east" } else { "west" });
                    out.push(ev);
                }
            }
            prev = (prev.1, cur);
        }
    }

    // two planets with the same ecliptic longitude and close in the sky, and not lost in the Sun's glare
    for (i, a) in PLANETS.iter().enumerate() {
        for b in &PLANETS[i + 1..] {
            for t in zeros(|t| wrap180(ecl(*a, t).0 - ecl(*b, t).0), from, to, 43200.0) {
                let sep = separation(ecl(*a, t), ecl(*b, t));
                if sep <= PLANET_PAIR_MAX_SEP_DEG && elongation(*a, t) >= MIN_ELONGATION_DEG && elongation(*b, t) >= MIN_ELONGATION_DEG {
                    let mut e = Event::at(t, Kind::Conjunction);
                    e.body = Some(a.id());
                    e.other = Some(b.id());
                    e.value = Some(sep);
                    out.push(e);
                }
            }
        }
    }

    // the Moon with a bright planet (the Moon passes a planet in about a day: a six hour step)
    for p in MOON_PLANETS {
        for t in zeros(|t| wrap180(ecl(Body::Moon, t).0 - ecl(p, t).0), from, to, 6.0 * 3600.0) {
            let sep = separation(ecl(Body::Moon, t), ecl(p, t));
            if sep <= MOON_PLANET_MAX_SEP_DEG && elongation(p, t) >= MIN_ELONGATION_DEG {
                let mut e = Event::at(t, Kind::MoonConjunction);
                e.body = Some("moon");
                e.other = Some(p.id());
                e.value = Some(sep);
                out.push(e);
            }
        }
    }

    // meteor showers: the Sun reaches the shower's longitude (a day's step: the Sun moves about a degree a day)
    for s in SHOWERS {
        for t in zeros(|t| wrap180(sun_lon_j2000(t) - s.sun_lon_deg), from, to, 86400.0) {
            let mut e = Event::at(t, Kind::MeteorShower);
            e.name = Some(s.id);
            e.zhr = Some(s.zhr);
            e.moon_illuminated = Some((moon_phase(t).illuminated * 1000.0).round() / 1000.0);
            out.push(e);
        }
    }

    out.sort_by(|a, b| a.t.total_cmp(&b.t).then(a.kind.word().cmp(b.kind.word())));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::unix_from_civil;

    fn utc(y: i64, m: i64, d: i64, h: i64, mi: i64) -> f64 {
        unix_from_civil(y, m, d, h, mi, 0.0)
    }

    fn of(v: &[Event], k: Kind) -> Vec<&Event> {
        v.iter().filter(|e| e.kind == k).collect()
    }

    #[test]
    fn the_phases_of_january_2024_to_the_minute() {
        // published (US Naval Observatory, Fred Espenak's tables): last quarter 4 Jan 03:30, new 11 Jan 11:57, first quarter 18 Jan 03:53, full 25 Jan 17:54 UTC
        let v = coming(utc(2024, 1, 1, 0, 0), 30.0);
        let phases: Vec<(&str, f64)> = of(&v, Kind::MoonPhase).iter().map(|e| (e.phase.unwrap(), e.t)).collect();
        let want = [("last_quarter", utc(2024, 1, 4, 3, 30)), ("new", utc(2024, 1, 11, 11, 57)), ("first_quarter", utc(2024, 1, 18, 3, 53)), ("full", utc(2024, 1, 25, 17, 54))];
        for (word, t) in want {
            let got = phases.iter().find(|(w, _)| *w == word).unwrap_or_else(|| panic!("{word} missing in {phases:?}"));
            assert!((got.1 - t).abs() < 180.0, "{word}: {} s off", got.1 - t);
        }
        // four a lunation, in order, and the answer has nothing before or after the window
        assert!(v.windows(2).all(|w| w[0].t <= w[1].t));
        assert!(v.iter().all(|e| e.t >= utc(2024, 1, 1, 0, 0) && e.t <= utc(2024, 1, 31, 0, 0)));
    }

    #[test]
    fn the_new_moon_of_the_year_2000_is_meeus_example() {
        // Meeus, Astronomical Algorithms, chapter 49: the new Moon of 6 January 2000 is at 18:14 UTC
        let v = coming(utc(2000, 1, 5, 0, 0), 3.0);
        let e = v.iter().find(|e| e.phase == Some("new")).unwrap();
        assert!((e.t - utc(2000, 1, 6, 18, 14)).abs() < 240.0, "{}", e.t - utc(2000, 1, 6, 18, 14));
    }

    #[test]
    fn oppositions_fall_on_the_published_days() {
        // Mars 16 Jan 2025, Saturn 21 Sep 2025, Neptune 23 Sep 2025, Uranus 21 Nov 2025, Jupiter 10 Jan 2026, Saturn 4 Oct 2026 (the days the almanacs
        // give; a planet moves under a degree a day, so a day is the honest tolerance of the approximate elements)
        let v = coming(utc(2025, 1, 1, 0, 0), 400.0);
        let opp = |b: &str| of(&v, Kind::Opposition).into_iter().filter(|e| e.body == Some(b)).map(|e| e.t).collect::<Vec<_>>();
        let near = |t: f64, d: f64| (t - d).abs() < 86400.0;
        assert!(opp("mars").iter().any(|t| near(*t, utc(2025, 1, 16, 2, 0))), "{:?}", opp("mars"));
        assert!(opp("saturn").iter().any(|t| near(*t, utc(2025, 9, 21, 12, 0))), "{:?}", opp("saturn"));
        assert!(opp("neptune").iter().any(|t| near(*t, utc(2025, 9, 23, 12, 0))), "{:?}", opp("neptune"));
        assert!(opp("uranus").iter().any(|t| near(*t, utc(2025, 11, 21, 12, 0))), "{:?}", opp("uranus"));
        assert!(opp("jupiter").iter().any(|t| near(*t, utc(2026, 1, 10, 12, 0))), "{:?}", opp("jupiter"));
        assert_eq!(opp("jupiter").len(), 1, "Jupiter had its opposition on 7 Dec 2024 and has the next on 10 Jan 2026");
        let w = coming(utc(2026, 6, 1, 0, 0), 400.0);
        let saturn: Vec<f64> = of(&w, Kind::Opposition).into_iter().filter(|e| e.body == Some("saturn")).map(|e| e.t).collect();
        assert!(saturn.iter().any(|t| near(*t, utc(2026, 10, 4, 12, 0))), "{saturn:?}");
        // the inner planets and the Moon have none
        assert!(of(&v, Kind::Opposition).iter().all(|e| !matches!(e.body, Some("mercury" | "venus" | "moon"))));
    }

    #[test]
    fn venus_and_jupiter_met_on_12_august_2025() {
        // the closest conjunction of the two brightest planets of 2025: 12 Aug, about 0.9 degree apart, in the morning sky
        let v = coming(utc(2025, 8, 1, 0, 0), 30.0);
        let c: Vec<&Event> = of(&v, Kind::Conjunction).into_iter().filter(|e| e.body == Some("venus") && e.other == Some("jupiter")).collect();
        assert_eq!(c.len(), 1, "{c:?}");
        assert!((c[0].t - utc(2025, 8, 12, 12, 0)).abs() < 86400.0, "{}", (c[0].t - utc(2025, 8, 12, 12, 0)) / 3600.0);
        assert!(c[0].value.unwrap() < 1.3 && c[0].value.unwrap() > 0.5, "{:?}", c[0].value);
    }

    #[test]
    fn venus_is_farthest_from_the_sun_when_the_almanacs_say() {
        // greatest eastern elongation 10 Jan 2025 (47.2 degrees), greatest western 1 Jun 2025 (45.9), eastern 15 Aug 2026 (45.9), western 3 Jan 2027 (46.9)
        let mut v = coming(utc(2025, 1, 1, 0, 0), 400.0);
        v.extend(coming(utc(2026, 2, 5, 0, 0), 400.0));
        let g: Vec<&Event> = of(&v, Kind::GreatestElongation).into_iter().filter(|e| e.body == Some("venus")).collect();
        for (side, d, deg) in [("east", utc(2025, 1, 10, 0, 0), 47.2), ("west", utc(2025, 6, 1, 0, 0), 45.9), ("east", utc(2026, 8, 15, 0, 0), 45.9), ("west", utc(2027, 1, 3, 0, 0), 46.9)] {
            let e = g.iter().find(|e| e.phase == Some(side) && (e.t - d).abs() < 4.0 * 86400.0).unwrap_or_else(|| panic!("{side} {}: {g:?}", d));
            assert!((e.value.unwrap() - deg).abs() < 0.6, "{side}: {:?}", e.value);
        }
        // Venus alternates, about 584 days (a synodic period) from one eastern to the next
        let east: Vec<f64> = g.iter().filter(|e| e.phase == Some("east")).map(|e| e.t).collect();
        assert!(east.len() == 2 && ((east[1] - east[0]) / 86400.0 - 584.0).abs() < 8.0, "{east:?}");
    }

    #[test]
    fn the_moon_passes_a_bright_planet_within_the_threshold_and_never_one_in_the_glare() {
        let v = coming(utc(2026, 1, 1, 0, 0), 365.0);
        let m = of(&v, Kind::MoonConjunction);
        assert!(m.len() >= 6, "a year has several: {}", m.len());
        for e in &m {
            assert!(e.value.unwrap() <= MOON_PLANET_MAX_SEP_DEG, "{e:?}");
            assert!(e.body == Some("moon") && matches!(e.other, Some("venus" | "mars" | "jupiter" | "saturn")));
        }
        // each planet's conjunctions are about a month apart at least
        for p in ["jupiter", "saturn"] {
            let ts: Vec<f64> = m.iter().filter(|e| e.other == Some(p)).map(|e| e.t).collect();
            assert!(ts.windows(2).all(|w| w[1] - w[0] > 20.0 * 86400.0), "{p}: {ts:?}");
        }
    }

    #[test]
    fn the_meteor_showers_peak_when_the_imo_calendar_says() {
        // IMO calendar 2026/2027 (https://www.imo.net/calendar/, read 2026-12-31): "Predictions for 2027 show a peak near 3:30 UT on January 4th"
        // for the Quadrantids (we say 03:30 to the minute: the same longitude, 283.15 degrees, the same precession), and the Moon at the peak
        // nights: 18 % (Quadrantids), 2 % (Eta Aquariids), 79 % (Perseids); the IMO gives the Moon for the night, we give it at the minute of
        // the peak, so a few per cent apart is the same Moon
        let v = coming(utc(2027, 1, 1, 0, 0), 365.0);
        let s = |id: &str| of(&v, Kind::MeteorShower).into_iter().find(|e| e.name == Some(id)).unwrap_or_else(|| panic!("{id}")).clone();
        assert!((s("quadrantids").t - utc(2027, 1, 4, 3, 30)).abs() < 1800.0, "{}", (s("quadrantids").t - utc(2027, 1, 4, 3, 30)) / 60.0);
        let moon = |id: &str| s(id).moon_illuminated.unwrap();
        assert!((moon("quadrantids") - 0.18).abs() < 0.1, "{}", moon("quadrantids"));
        assert!(moon("eta_aquariids") < 0.12, "{}", moon("eta_aquariids"));
        assert!((moon("perseids") - 0.79).abs() < 0.08, "{}", moon("perseids"));
        // the Perseids of 2024 peaked on 12 August about 13 UT (the IMO's prediction of that year), the Geminids on 14 December
        let w = coming(utc(2024, 1, 1, 0, 0), 365.0);
        let p = of(&w, Kind::MeteorShower).into_iter().find(|e| e.name == Some("perseids")).unwrap();
        assert!((p.t - utc(2024, 8, 12, 13, 0)).abs() < 6.0 * 3600.0, "{}", (p.t - utc(2024, 8, 12, 13, 0)) / 3600.0);
        let g = of(&w, Kind::MeteorShower).into_iter().find(|e| e.name == Some("geminids")).unwrap();
        assert!((g.t - utc(2024, 12, 14, 12, 0)).abs() < 14.0 * 3600.0);
        // every shower of the table peaks once a year, and the zenithal hourly rate comes with it
        assert_eq!(of(&v, Kind::MeteorShower).len(), SHOWERS.len());
        assert_eq!(SHOWERS.len(), 8);
        assert_eq!(s("geminids").zhr, Some(150));
    }

    #[test]
    fn the_eclipses_of_2025_to_2027_by_day_and_kind() {
        // NASA's eclipse tables: total lunar 14 Mar 2025, 7 Sep 2025, 3 Mar 2026, partial lunar 28 Aug 2026; partial solar 29 Mar and 21 Sep 2025,
        // annular 17 Feb 2026, total 12 Aug 2026, annular 6 Feb 2027, total 2 Aug 2027
        let mut v = coming(utc(2025, 1, 1, 0, 0), 400.0);
        v.extend(coming(utc(2026, 2, 5, 0, 0), 400.0));
        v.extend(coming(utc(2027, 3, 12, 0, 0), 400.0));
        let has = |k: Kind, kind: &str, d: f64| v.iter().any(|e| e.kind == k && e.phase == Some(kind) && (e.t - d).abs() < 86400.0);
        for (k, kind, d) in [
            (Kind::LunarEclipse, "total", utc(2025, 3, 14, 7, 0)), (Kind::LunarEclipse, "total", utc(2025, 9, 7, 18, 0)), (Kind::LunarEclipse, "total", utc(2026, 3, 3, 11, 30)),
            (Kind::LunarEclipse, "partial", utc(2026, 8, 28, 4, 0)),
            (Kind::SolarEclipse, "partial", utc(2025, 3, 29, 10, 0)), (Kind::SolarEclipse, "partial", utc(2025, 9, 21, 19, 0)),
            (Kind::SolarEclipse, "annular", utc(2026, 2, 17, 12, 0)), (Kind::SolarEclipse, "total", utc(2026, 8, 12, 17, 0)),
            (Kind::SolarEclipse, "annular", utc(2027, 2, 6, 16, 0)), (Kind::SolarEclipse, "total", utc(2027, 8, 2, 10, 0)),
        ] {
            assert!(has(k, kind, d), "{k:?} {kind} near {d}");
        }
        // and none that is not in the tables
        let solar = v.iter().filter(|e| e.kind == Kind::SolarEclipse && e.t < utc(2027, 9, 1, 0, 0)).count();
        assert_eq!(solar, 6, "six solar eclipses from January 2025 to August 2027 (two in each year, none spurious): {solar}");
    }

    #[test]
    fn the_table_is_sane_and_a_window_can_be_empty() {
        let mut ids: Vec<&str> = SHOWERS.iter().map(|s| s.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), SHOWERS.len());
        assert!(SHOWERS.iter().all(|s| (0.0..360.0).contains(&s.sun_lon_deg) && s.zhr > 0));
        assert!(coming(utc(2026, 6, 1, 0, 0), 0.0).is_empty());
        assert_eq!(Kind::from_word("meteor_shower"), Some(Kind::MeteorShower));
        assert_eq!(Kind::from_word("nope"), None);
    }
}
