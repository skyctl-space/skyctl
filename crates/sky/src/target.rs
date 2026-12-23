//! What can be asked about: a fixed object (J2000), the Sun, or the Moon and a planet.
//!
//! The Sun, the Moon and the planets come from `skyctl-tracking` (`solar::sun_equatorial`, `bodies::equatorial`): ONE model of where they are. This
//! crate has no second estimator of them.

use crate::apparent::Epoch;
use crate::horizon::{self, Site};
use skyctl_tracking::bodies::{self, Body};

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Target {
    /// A star or deep-sky object at its J2000 place (RA in hours, Dec in degrees). Proper motion is not applied.
    Fixed {
        ra_j2000_hours: f64,
        dec_j2000_deg: f64,
    },
    /// The Sun, geocentric apparent place.
    Sun,
    /// The Moon (topocentric) or a planet.
    Body(Body),
}

impl Target {
    pub fn fixed(ra_j2000_hours: f64, dec_j2000_deg: f64) -> Target {
        Target::Fixed {
            ra_j2000_hours,
            dec_j2000_deg,
        }
    }

    /// A sampler for the neighbourhood of `around_unix` (a fixed object's apparent place is computed once, for that instant, and held: it drifts by
    /// under 0.2 arcsecond in 12 hours).
    pub fn sampler(&self, site: Site, around_unix: f64) -> Sampler {
        let kind = match *self {
            Target::Fixed {
                ra_j2000_hours,
                dec_j2000_deg,
            } => {
                let (ra, dec) = Epoch::new(around_unix).apparent(ra_j2000_hours, dec_j2000_deg);
                Kind::Frozen(ra, dec)
            }
            Target::Sun => Kind::Sun,
            Target::Body(b) => Kind::Body(b),
        };
        Sampler { kind, site }
    }

    /// The apparent place of date (RA hours, Dec degrees) at `unix`.
    pub fn apparent(&self, site: Site, unix: f64) -> (f64, f64) {
        self.sampler(site, unix).radec(unix)
    }

    /// Altitude and azimuth in degrees (geometric) at `unix`.
    pub fn alt_az(&self, site: Site, unix: f64) -> (f64, f64) {
        let (ra, dec) = self.apparent(site, unix);
        horizon::alt_az(ra, dec, unix, site)
    }

    /// The apparent diameter of the disc in arcseconds at `unix`, from the ephemeris distance and the body's radius; `None` for a star or a deep-sky
    /// object. Saturn is the globe alone, without its rings. With a `site` the Moon is as the observer there sees it (up to 1.7 % larger than from the
    /// Earth's centre); without one it is geocentric.
    pub fn angular_diameter_arcsec(&self, site: Option<Site>, unix: f64) -> Option<f64> {
        /// The Sun's semidiameter at 1 AU (the almanac's value), arcseconds.
        const SUN_ARCSEC_AT_1_AU: f64 = 959.63;
        const AU_KM: f64 = 149_597_870.7;
        let radius = match (*self, site) {
            (Target::Fixed { .. }, _) => return None,
            (Target::Sun, _) => SUN_ARCSEC_AT_1_AU * AU_KM / skyctl_tracking::ephemeris::sun_distance_km(unix),
            (Target::Body(Body::Moon), Some(s)) => bodies::moon_radius_arcsec_topocentric(unix, s.lat_deg, s.lon_east_deg),
            (Target::Body(b), _) => bodies::angular_radius_arcsec(b, unix),
        };
        Some(2.0 * radius)
    }

    /// True for an object whose place does not change within a day (rise, transit and set have a closed form).
    pub fn is_fixed(&self) -> bool {
        matches!(self, Target::Fixed { .. })
    }
}

#[derive(Copy, Clone, Debug)]
enum Kind {
    Frozen(f64, f64),
    Sun,
    Body(Body),
}

/// A target prepared for many evaluations over a few hours.
#[derive(Copy, Clone, Debug)]
pub struct Sampler {
    kind: Kind,
    site: Site,
}

impl Sampler {
    pub fn radec(&self, unix: f64) -> (f64, f64) {
        match self.kind {
            Kind::Frozen(ra, dec) => (ra, dec),
            Kind::Sun => skyctl_tracking::solar::sun_equatorial(unix),
            Kind::Body(b) => bodies::equatorial(b, unix, self.site.lat_deg, self.site.lon_east_deg),
        }
    }

    pub fn altitude(&self, unix: f64) -> f64 {
        let (ra, dec) = self.radec(unix);
        horizon::altitude(ra, dec, unix, self.site)
    }

    /// Altitude and azimuth, degrees.
    pub fn alt_az(&self, unix: f64) -> (f64, f64) {
        let (ra, dec) = self.radec(unix);
        horizon::alt_az(ra, dec, unix, self.site)
    }

    pub fn hour_angle(&self, unix: f64) -> f64 {
        horizon::hour_angle_deg(self.radec(unix).0, unix, self.site)
    }
}
