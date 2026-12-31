//! How dark the sky of the site is, and what that does to the ranking of Tonight. A person says it in four words (city, suburb, rural, dark) or says
//! nothing (`Unknown`): with nothing said nothing here changes anything, and Tonight ranks exactly as it did before the setting existed.
//!
//! **The levels** are a zenith sky brightness in magnitudes per square arcsecond (what a sky quality meter, SQM, reads): City 18.0, Suburb 19.5, Rural
//! 21.0, Dark 21.7 (rounded places on the Bortle scale, J. E. Bortle, "Gauging Light Pollution", Sky & Telescope, February 2001: city 8 to 9, suburb 5 to 6,
//! rural 3 to 4, dark 1 to 2; the naked-eye limits are the scale's). A person who has a meter gives its reading and it replaces the level
//! ([`Sky`]). They are numbers to rank by, not measurements.
//!
//! **The penalty** ([`penalty`]), the model of docs/project/mockups-sky-ideas-2026-12-31: with the object's mean surface brightness
//! `SB = m + 2.5 log10(pi/4 a b)` (a and b in arcseconds; no size is a 2 arcsecond point), `lp = s(kind) * clamp((SB - sky + 2) / 4, 0, 1) * 0.8`, where
//! `s(kind)` is the Moon penalty's own sensitivity of the kind (the caller passes it: narrowband 0.3, clusters 0.5, broadband 1.0). An object with no magnitude
//! has no brightness to judge: 0. It joins the Moon's discount as two separate losses ([`combine`]). Not set is exactly zero, to the bit.

/// The most of an object's hours a bright sky can take away in the ranking (the object is still listed: this only moves it down).
pub const MAX_PENALTY: f64 = 0.8;
/// The darkest sky the scale models (magnitudes per square arcsecond): zero glow.
const DARK_SKY_MAG: f64 = 21.7;
/// A city sky: full glow.
const CITY_SKY_MAG: f64 = 18.0;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum Darkness {
    /// Not said: the ranking is the one Tonight always had.
    #[default]
    Unknown,
    City,
    Suburb,
    Rural,
    Dark,
}

impl Darkness {
    pub const ALL: [Darkness; 5] = [Darkness::Unknown, Darkness::City, Darkness::Suburb, Darkness::Rural, Darkness::Dark];

    /// The word of the API and of the settings file.
    pub fn word(self) -> &'static str {
        match self {
            Darkness::Unknown => "unknown",
            Darkness::City => "city",
            Darkness::Suburb => "suburb",
            Darkness::Rural => "rural",
            Darkness::Dark => "dark",
        }
    }

    pub fn from_word(w: &str) -> Option<Darkness> {
        Darkness::ALL.into_iter().find(|d| d.word() == w)
    }

    /// The Bortle classes it stands for, for the page to show next to the word.
    pub fn bortle(self) -> Option<&'static str> {
        match self {
            Darkness::Unknown => None,
            Darkness::City => Some("8-9"),
            Darkness::Suburb => Some("5-6"),
            Darkness::Rural => Some("3-4"),
            Darkness::Dark => Some("1-2"),
        }
    }

    /// The faintest star a good eye sees overhead, magnitudes.
    pub fn naked_eye_limit_mag(self) -> Option<f64> {
        match self {
            Darkness::Unknown => None,
            Darkness::City => Some(4.5),
            Darkness::Suburb => Some(5.5),
            Darkness::Rural => Some(6.4),
            Darkness::Dark => Some(7.1),
        }
    }

    /// The sky's surface brightness, magnitudes per square arcsecond (a sky quality meter's reading).
    pub fn sky_mag_arcsec2(self) -> Option<f64> {
        match self {
            Darkness::Unknown => None,
            Darkness::City => Some(CITY_SKY_MAG),
            Darkness::Suburb => Some(19.5),
            Darkness::Rural => Some(21.0),
            Darkness::Dark => Some(DARK_SKY_MAG),
        }
    }
}

/// The mean surface brightness of an extended object, magnitudes per square arcsecond (an ellipse of the two diameters, in arcminutes).
pub fn surface_brightness(mag: f64, major_arcmin: f64, minor_arcmin: Option<f64>) -> f64 {
    let (a, b) = (major_arcmin.max(0.0) * 60.0, minor_arcmin.unwrap_or(major_arcmin).max(0.0) * 60.0);
    mag + 2.5 * (std::f64::consts::FRAC_PI_4 * a * b).log10()
}

/// The sky of a site: a level, or a meter's reading that replaces it.
#[derive(Copy, Clone, Debug, PartialEq, Default)]
pub struct Sky {
    pub level: Darkness,
    /// An SQM reading, magnitudes per square arcsecond, 15 to 23.
    pub sqm: Option<f64>,
}

impl Sky {
    pub fn is_set(&self) -> bool {
        self.sky_mag().is_some()
    }

    /// The sky brightness the ranking uses: the reading if there is one, else the level's.
    pub fn sky_mag(&self) -> Option<f64> {
        self.sqm.or(self.level.sky_mag_arcsec2())
    }
}

/// The share of the dark hours a bright sky takes from an object: 0 when the sky is not set, or the object has no magnitude. `sensitivity` is the kind's
/// (the Moon penalty's table).
pub fn penalty(sky: Sky, sensitivity: f64, mag: Option<f64>, major_arcmin: Option<f64>, minor_arcmin: Option<f64>) -> f64 {
    let (Some(sky_mag), Some(m)) = (sky.sky_mag(), mag) else { return 0.0 };
    // no size, or a size under a 2 arcsecond disc, is a point of 2 arcseconds
    let sb = match major_arcmin {
        Some(a) if a * 60.0 > 2.0 => surface_brightness(m, a, minor_arcmin),
        _ => m + 2.5 * (std::f64::consts::FRAC_PI_4 * 4.0).log10(),
    };
    sensitivity * ((sb - sky_mag + 2.0) / 4.0).clamp(0.0, 1.0) * MAX_PENALTY
}

/// Two discounts of the same hours (the Moon's and the sky's): what is left of each multiplies. With no sky penalty the Moon's is returned
/// untouched, to the bit, so that an unset darkness ranks as it did.
pub fn combine(moon_penalty: f64, darkness_penalty: f64) -> f64 {
    if darkness_penalty <= 0.0 {
        moon_penalty
    } else {
        1.0 - (1.0 - moon_penalty) * (1.0 - darkness_penalty)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_round_trip_and_the_scale_runs_from_city_to_dark() {
        for d in Darkness::ALL {
            assert_eq!(Darkness::from_word(d.word()), Some(d));
        }
        assert_eq!(Darkness::from_word("Dark"), None);
        assert_eq!(Darkness::default(), Darkness::Unknown);
        let mags: Vec<f64> = [Darkness::City, Darkness::Suburb, Darkness::Rural, Darkness::Dark].iter().map(|d| d.sky_mag_arcsec2().unwrap()).collect();
        assert_eq!(mags, vec![18.0, 19.5, 21.0, 21.7]);
        assert_eq!(Darkness::Unknown.sky_mag_arcsec2(), None);
        let sky = Sky { level: Darkness::City, sqm: Some(20.3) };
        assert_eq!(sky.sky_mag(), Some(20.3), "a reading replaces the level");
        assert!(!Sky::default().is_set() && Sky { level: Darkness::Dark, sqm: None }.is_set());
    }

    #[test]
    fn not_set_takes_nothing_away_and_the_moon_is_returned_to_the_bit() {
        for sens in [0.3, 0.5, 1.0] {
            for (mag, size) in [(Some(9.0), Some(20.0)), (Some(5.0), Some(0.2)), (None, Some(30.0)), (None, None), (Some(14.0), None)] {
                assert_eq!(penalty(Sky::default(), sens, mag, size, size), 0.0);
            }
        }
        // no magnitude, no judgement, even in a city
        assert_eq!(penalty(Sky { level: Darkness::City, sqm: None }, 1.0, None, Some(30.0), None), 0.0);
        for m in [0.0, 0.1, 0.123456789, 0.9] {
            assert_eq!(combine(m, 0.0).to_bits(), m.to_bits());
        }
        assert!((combine(0.5, 0.5) - 0.75).abs() < 1e-12);
    }

    #[test]
    fn a_faint_galaxy_pays_for_a_bright_sky_and_a_bright_cluster_barely_does() {
        // M 33: mag 5.7 over 70 x 42 arcmin: a surface brightness near 23, the faintest kind of target; M 13: mag 5.8 over 20 arcmin: bright core
        let city = Sky { level: Darkness::City, sqm: None };
        let sub = Sky { level: Darkness::Suburb, sqm: None };
        let dark = Sky { level: Darkness::Dark, sqm: None };
        let m33 = |s| penalty(s, 1.0, Some(5.7), Some(70.8), Some(41.7));
        let m13 = |s| penalty(s, 0.5, Some(5.8), Some(20.0), Some(20.0));
        assert!((surface_brightness(5.7, 70.8, Some(41.7)) - 23.0).abs() < 1.0, "{}", surface_brightness(5.7, 70.8, Some(41.7)));
        assert!(m33(city) >= m33(sub) && m33(sub) >= m33(dark) && m33(dark) > 0.0);
        assert!((m33(city) - 0.8).abs() < 1e-9, "the faintest galaxy loses the most: {}", m33(city));
        assert!(m13(city) <= 0.5 * m33(city) + 1e-9 && m13(dark) < 0.2 * m33(dark), "{} {}", m13(city), m33(city));
        // a point of magnitude 6 is no worse for a city
        assert_eq!(penalty(city, 0.5, Some(6.0), None, None), 0.0);
        // never above the cap
        for s in [city, sub, dark] {
            assert!(penalty(s, 1.0, Some(30.0), Some(0.5), None) <= MAX_PENALTY);
        }
        // the formula, by hand: SB 22, suburb 19.5, broadband: (22 - 19.5 + 2) / 4 = 1.125 -> 1, times 0.8
        assert!((penalty(sub, 1.0, Some(22.0 - 2.5 * (std::f64::consts::FRAC_PI_4 * 600.0 * 600.0f64).log10()), Some(10.0), Some(10.0)) - 0.8).abs() < 1e-9);
    }
}
