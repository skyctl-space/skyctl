//! The Moon's terminator now: the Sun's selenographic colongitude and the notable features near the line between day and night.
//!
//! **Colongitude** `c0` is 90 degrees minus the selenographic longitude of the sub-solar point (east positive): 0 when the morning terminator lies on the
//! 0 meridian (about first quarter), 90 at full Moon, 180 when the evening terminator lies on it (about last quarter), 270 at new Moon. It is worked out as
//! Meeus does in chapter 53 ("Ephemeris for physical observations of the Moon"): the optical libration formula applied to the direction of the Earth and of
//! the Sun as seen from the Moon (geocentric Moon of ELP2000-82B and the Sun of VSOP87, `skyctl-tracking`, no second model); the physical libration
//! (under 0.04 degree) and the Sun's tiny ecliptic latitude seen from the Moon are left out. Measured against JPL Horizons' sub-solar longitude it is within
//! 0.15 degree (the unit test `colongitude_agrees_with_jpl_horizons`), i.e. a few minutes of the terminator's drift of 0.51 degree an hour.
//!
//! **Features** (`FEATURES`): named features chosen for what is worth pointing at: the Gazetteer's craters of 100 km and more, every mare and sinus, mons and montes
//! of 40 km and more, rupes and paludes, and some 70 smaller well-known ones (Linné, Messier, Hyginus, the bright rays' craters...) by name; only the near
//! side (within 100 degrees of the centre meridian) and nothing within 10 degrees of a pole, with their centre (selenographic latitude and longitude in degrees, east positive, -180 to 180) and size (diameter, km) from the
//! IAU Gazetteer of Planetary Nomenclature. The Gazetteer is in the public domain (its FAQ: "Everything in the Gazetteer of Planetary Nomenclature is in
//! the public domain"; cite: International Astronomical Union Working Group for Planetary System Nomenclature, "Gazetteer of Planetary Nomenclature",
//! https://planetarynames.wr.usgs.gov/, accessed 2026-12-31); the list is a selection of ours, the numbers are the Gazetteer's (rounded to 0.01 degree).
//!
//! **Near the terminator** means the Sun stands between -2 and +[`WINDOW_DEG`] degrees over the feature's horizon: the Sun's height over a point at
//! latitude `b` and longitude `l` is `asin(cos b cos(l - l0))` for the sub-solar longitude `l0` (the sub-solar latitude, at most 1.5 degrees, is left out).
//! A feature is `rising` (the morning terminator: the Sun gets higher, the shadows shorten) when it lies west of the sub-solar point.

use crate::time::centuries_tt;
use skyctl_tracking::lunar::geocentric;
use skyctl_tracking::solar::sun_equatorial;

/// A named feature of the Moon.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Feature {
    pub name: &'static str,
    /// `crater`, `mare`, `mons`, `rima`, `rupes`, `vallis`, `sinus`, `lacus`, `palus`, `catena`, `dorsum`, `promontorium`.
    pub kind: &'static str,
    pub lat_deg: f64,
    /// East positive, -180 to 180.
    pub lon_deg: f64,
    pub diameter_km: f64,
}

/// How high the Sun may stand over a feature for it to count as near the terminator, degrees.
pub const WINDOW_DEG: f64 = 12.0;
/// And how far below the horizon (the feature is about to be lit, or has just gone dark), degrees.
pub const BELOW_DEG: f64 = 2.0;

/// Features nearer a pole than this are never listed: the Sun skims their horizon all month and the sub-solar latitude (up to 1.5 degrees), which the
/// height ignores, decides what it does there.
pub const POLAR_DEG: f64 = 80.0;

/// The licence line the notice carries.
pub const SOURCE: &str = "IAU Gazetteer of Planetary Nomenclature (USGS Astrogeology Science Center), public domain";

const AU_KM: f64 = 149_597_870.7;
/// Inclination of the mean lunar equator to the ecliptic, degrees (Meeus).
const INCLINATION_DEG: f64 = 1.54242;

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Terminator {
    /// 0 to 360.
    pub colongitude_deg: f64,
    /// East positive, -180 to 180: where the Sun is overhead.
    pub subsolar_lon_deg: f64,
    /// East positive, -180 to 180: where the Earth is overhead (the libration in longitude).
    pub subearth_lon_deg: f64,
}

pub fn wrap180(d: f64) -> f64 {
    (d + 180.0).rem_euclid(360.0) - 180.0
}

/// Selenographic longitude (degrees) of the sub-point of a direction given by its ecliptic longitude and latitude seen FROM the Earth to the Moon's centre
/// (Meeus 53: for the Earth that direction is the Moon's own), `w`-corrected by the node and the mean argument of latitude.
fn selenographic_lon(lon_deg: f64, lat_deg: f64, node_deg: f64, f_deg: f64) -> f64 {
    let (w, b, i) = ((lon_deg - node_deg).to_radians(), lat_deg.to_radians(), INCLINATION_DEG.to_radians());
    let l = (w.sin() * b.cos() * i.cos() - b.sin() * i.sin()).atan2(w.cos() * b.cos()).to_degrees() - f_deg;
    wrap180(l)
}

/// The Moon's terminator at a Unix time (UTC).
pub fn terminator(unix: f64) -> Terminator {
    let t = centuries_tt(unix);
    // Meeus chapter 47: the mean argument of latitude F and the mean longitude of the ascending node, degrees
    let f = (93.2720950 + 483202.0175233 * t - 0.0036539 * t * t).rem_euclid(360.0);
    let node = (125.0445479 - 1934.1362891 * t + 0.0020754 * t * t).rem_euclid(360.0);
    let dpsi = crate::nutation::nutation(t).dpsi_arcsec / 3600.0;
    let (mlon, mlat, dist_km) = geocentric(unix);
    // the geocentric longitude is apparent (it carries the nutation in longitude); the node is the mean one, so take the nutation out
    let earth = selenographic_lon(mlon - dpsi, mlat, node, f);
    // the Sun as seen from the Moon: its apparent longitude from the Earth, shifted by the parallax of the Moon's distance (up to 0.15 degree)
    let (sra, sdec) = sun_equatorial(unix);
    let eps = (23.4392911 - 0.0130042 * t).to_radians();
    let (ra, dec) = ((sra * 15.0).to_radians(), sdec.to_radians());
    let slon = (ra.sin() * eps.cos() + dec.tan() * eps.sin()).atan2(ra.cos()).to_degrees().rem_euclid(360.0);
    let delta = (dist_km / AU_KM).to_degrees() * (slon - mlon).to_radians().sin();
    let sun = selenographic_lon(slon + delta + 180.0 - dpsi, 0.0, node, f);
    let subsolar = wrap180(sun);
    Terminator { colongitude_deg: (90.0 - subsolar).rem_euclid(360.0), subsolar_lon_deg: subsolar, subearth_lon_deg: earth }
}

/// The Sun's colongitude (degrees, 0 to 360) at a Unix time.
pub fn colongitude_deg(unix: f64) -> f64 {
    terminator(unix).colongitude_deg
}

/// A feature near the terminator.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Near {
    pub feature: Feature,
    /// The Sun's height over the feature's horizon, degrees (negative: not yet lit, or already dark).
    pub sun_alt_deg: f64,
    /// Morning terminator: the Sun is getting higher.
    pub rising: bool,
    /// How many degrees of longitude the terminator is past the feature, on the lit side positive: 2 means the line passed it 2 degrees ago (negative: the
    /// line has not reached it yet).
    pub past_line_deg: f64,
}

impl Near {
    /// Low Sun, long shadows: the line has passed the feature by 1 to 4 degrees of longitude.
    pub fn best(&self) -> bool {
        (1.0..=4.0).contains(&self.past_line_deg)
    }
}

/// The Sun's height over a point of the Moon with a sub-solar longitude.
pub fn sun_alt_deg(lat_deg: f64, lon_deg: f64, subsolar_lon_deg: f64) -> f64 {
    (lat_deg.to_radians().cos() * wrap180(lon_deg - subsolar_lon_deg).to_radians().cos()).clamp(-1.0, 1.0).asin().to_degrees()
}

/// The features whose Sun is between `-BELOW_DEG` and `window_deg` degrees high, the closest to the terminator first (the largest first on a tie), at most `limit`.
pub fn near_terminator(subsolar_lon_deg: f64, window_deg: f64, limit: usize) -> Vec<Near> {
    let mut v: Vec<Near> = FEATURES
        .iter()
        .filter(|f| f.lat_deg.abs() <= POLAR_DEG)
        .filter_map(|f| {
            let alt = sun_alt_deg(f.lat_deg, f.lon_deg, subsolar_lon_deg);
            (alt >= -BELOW_DEG && alt <= window_deg).then(|| {
                let d = wrap180(f.lon_deg - subsolar_lon_deg);
                Near { feature: *f, sun_alt_deg: alt, rising: d < 0.0, past_line_deg: if d < 0.0 { 90.0 + d } else { 90.0 - d } }
            })
        })
        .collect();
    v.sort_by(|a, b| b.best().cmp(&a.best()).then(a.sun_alt_deg.abs().total_cmp(&b.sun_alt_deg.abs())).then(b.feature.diameter_km.total_cmp(&a.feature.diameter_km)).then(a.feature.name.cmp(b.feature.name)));
    v.truncate(limit);
    v
}

#[rustfmt::skip]
pub static FEATURES: [Feature; 307] = {
    const fn mk(name: &'static str, kind: &'static str, lat_deg: f64, lon_deg: f64, diameter_km: f64) -> Feature { Feature { name, kind, lat_deg, lon_deg, diameter_km } }
    [
        mk("Poczobutt", "crater", 57.27, -99.23, 212.4),
        mk("Lorentz", "crater", 34.59, -97.19, 378.4),
        mk("Montes Rook", "mons", -19.49, -94.95, 682.3),
        mk("Montes Cordillera", "mons", -19.44, -94.93, 963.5),
        mk("Mare Orientale", "mare", -19.87, -94.67, 294.2),
        mk("Nernst", "crater", 35.57, -94.64, 121.5),
        mk("Röntgen", "crater", 32.88, -91.42, 128.4),
        mk("Einstein", "crater", 16.6, -88.65, 181.5),
        mk("Hausen", "crater", -65.11, -88.49, 163.2),
        mk("Brianchon", "crater", 74.75, -88.36, 137.3),
        mk("Drygalski", "crater", -79.57, -87.18, 162.5),
        mk("Volta", "crater", 53.9, -84.77, 117.1),
        mk("Xenophanes", "crater", 57.49, -82.01, 117.6),
        mk("Repsold", "crater", 51.31, -78.41, 108.7),
        mk("Struve", "crater", 23.41, -76.65, 164.3),
        mk("Hedin", "crater", 2.87, -76.57, 157.4),
        mk("Le Gentil", "crater", -74.27, -76.02, 125.4),
        mk("Russell", "crater", 26.51, -75.55, 103.4),
        mk("Riccioli", "crater", -2.9, -74.42, 155.7),
        mk("Rimae Riccioli", "rima", -1.52, -73.07, 250.0),
        mk("Krafft", "crater", 16.56, -72.72, 51.1),
        mk("Cardanus", "crater", 13.27, -72.5, 49.6),
        mk("Eddington", "crater", 21.5, -72.02, 120.1),
        mk("Lagrange", "crater", -32.6, -71.45, 162.2),
        mk("Pascal", "crater", 74.36, -70.63, 108.2),
        mk("Lamarck", "crater", -23.12, -70.06, 114.7),
        mk("Darwin", "crater", -19.93, -69.21, 122.2),
        mk("Bailly", "crater", -66.82, -68.9, 300.6),
        mk("Grimaldi", "crater", -5.38, -68.36, 235.0),
        mk("Piazzi", "crater", -36.16, -68.01, 102.6),
        mk("Lichtenberg", "crater", 31.85, -67.72, 19.5),
        mk("Hevelius", "crater", 2.2, -67.46, 113.9),
        mk("Lohrmann", "crater", -0.44, -67.38, 31.3),
        mk("Cavalerius", "crater", 5.1, -66.93, 59.3),
        mk("Seleucus", "crater", 21.09, -66.66, 45.0),
        mk("Rimae Hevelius", "rima", 0.81, -66.38, 180.0),
        mk("Rimae Grimaldi", "rima", -6.18, -63.9, 162.0),
        mk("Pythagoras", "crater", 63.68, -62.98, 144.6),
        mk("Galilaei", "crater", 10.48, -62.83, 16.0),
        mk("Rimae Sirsalis", "rima", -15.01, -61.36, 405.0),
        mk("Sirsalis", "crater", -12.49, -60.51, 44.2),
        mk("Wargentin", "crater", -49.53, -60.44, 84.7),
        mk("Mons Rümker", "mons", 40.76, -58.38, 73.2),
        mk("Babbage", "crater", 59.56, -57.38, 146.6),
        mk("Phocylides", "crater", -52.79, -57.31, 115.2),
        mk("Oceanus Procellarum", "mare", 20.67, -56.68, 2592.2),
        mk("Schickard", "crater", -44.38, -55.11, 212.2),
        mk("Montes Agricola", "mons", 29.06, -54.07, 159.8),
        mk("Mons Hua", "mons", 45.71, -52.26, 65.0),
        mk("Hansteen", "crater", -11.53, -52.06, 45.0),
        mk("Vallis Schröteri", "vallis", 26.16, -51.58, 185.3),
        mk("Anaximander", "crater", 66.97, -51.44, 68.7),
        mk("South", "crater", 57.58, -50.94, 119.0),
        mk("Sinus Roris", "sinus", 50.26, -50.86, 195.0),
        mk("Marius", "crater", 11.9, -50.84, 40.1),
        mk("Zucchius", "crater", -61.38, -50.65, 63.2),
        mk("Herodotus", "crater", 23.25, -49.84, 35.9),
        mk("Rupes Toscanelli", "rupes", 26.97, -47.53, 50.1),
        mk("Aristarchus", "crater", 23.73, -47.49, 40.0),
        mk("Rupes Liebig", "rupes", -25.14, -45.92, 144.8),
        mk("Flamsteed", "crater", -4.49, -44.34, 19.3),
        mk("Harpalus", "crater", 52.73, -43.49, 39.8),
        mk("Letronne", "crater", -10.5, -42.49, 117.6),
        mk("J. Herschel", "crater", 62.31, -41.86, 154.4),
        mk("Montes Harbinger", "mons", 26.89, -41.29, 92.7),
        mk("Sinus Viscositatis", "sinus", 35.25, -40.99, 68.0),
        mk("Mons Gruithuisen Gamma", "mons", 36.56, -40.72, 19.7),
        mk("Gassendi", "crater", -17.55, -39.96, 111.4),
        mk("Gruithuisen", "crater", 32.89, -39.78, 15.0),
        mk("Schiller", "crater", -51.72, -39.78, 179.4),
        mk("Mons Gruithuisen Delta", "mons", 36.07, -39.59, 27.2),
        mk("Mare Humorum", "mare", -24.48, -38.57, 419.7),
        mk("Kepler", "crater", 8.12, -38.01, 29.5),
        mk("Vitello", "crater", -30.42, -37.55, 42.5),
        mk("Encke", "crater", 4.57, -36.68, 28.3),
        mk("Dorsum Arduino", "dorsum", 24.77, -36.27, 99.7),
        mk("Montes Jura", "mons", 47.49, -36.11, 420.8),
        mk("Mee", "crater", -43.63, -35.19, 134.1),
        mk("Delisle", "crater", 29.98, -34.68, 24.8),
        mk("Bianchini", "crater", 48.78, -34.37, 37.6),
        mk("Diophantus", "crater", 27.62, -34.3, 17.6),
        mk("Promontorium Heraclides", "promontorium", 40.6, -34.1, 50.0),
        mk("Rupes Boris", "rupes", 30.67, -33.6, 8.6),
        mk("Hainzel", "crater", -41.23, -33.52, 70.6),
        mk("Rupes Kelvin", "rupes", -28.03, -33.17, 85.9),
        mk("Philolaus", "crater", 72.22, -32.88, 71.4),
        mk("Kunowsky", "crater", 3.22, -32.53, 18.3),
        mk("Heis", "crater", 32.47, -31.98, 13.7),
        mk("Sinus Iridum", "sinus", 45.01, -31.67, 249.3),
        mk("Casatus", "crater", -72.7, -30.75, 102.8),
        mk("Mare Insularum", "mare", 7.79, -30.64, 511.9),
        mk("Hippalus", "crater", -24.92, -30.42, 57.4),
        mk("Euler", "crater", 23.26, -29.18, 26.0),
        mk("Campanus", "crater", -28.04, -27.9, 46.4),
        mk("Scheiner", "crater", -60.35, -27.81, 110.1),
        mk("Montes Riphaeus", "mons", -7.48, -27.6, 190.1),
        mk("Palus Epidemiarum", "palus", -32.0, -27.54, 300.4),
        mk("Capuanus", "crater", -34.09, -26.73, 59.7),
        mk("Lansberg", "crater", -0.31, -26.63, 38.7),
        mk("Klaproth", "crater", -69.85, -26.26, 121.4),
        mk("Mercator", "crater", -29.25, -26.11, 46.3),
        mk("Promontorium Laplace", "promontorium", 46.84, -25.51, 50.0),
        mk("Mons La Hire", "mons", 27.66, -25.51, 21.7),
        mk("Dorsum Zirkel", "dorsum", 29.55, -24.82, 195.2),
        mk("Montes Carpatus", "mons", 14.57, -23.62, 333.6),
        mk("Reinhold", "crater", 3.28, -22.86, 43.3),
        mk("Rupes Mercator", "rupes", -30.21, -22.84, 132.4),
        mk("Mare Cognitum", "mare", -10.53, -22.31, 350.0),
        mk("Bullialdus", "crater", -20.75, -22.26, 60.7),
        mk("Longomontanus", "crater", -49.55, -21.88, 145.5),
        mk("Rima Hesiodus", "rima", -30.54, -21.85, 251.5),
        mk("Blancanus", "crater", -63.77, -21.63, 105.8),
        mk("Lambert", "crater", 25.77, -20.99, 30.1),
        mk("Wilhelm", "crater", -43.21, -20.94, 100.8),
        mk("Pytheas", "crater", 20.57, -20.59, 18.8),
        mk("Copernicus", "crater", 9.62, -20.08, 96.1),
        mk("Montes Recti", "mons", 48.3, -19.72, 83.2),
        mk("Heinsius", "crater", -39.48, -17.82, 64.9),
        mk("Newton", "crater", -76.52, -17.44, 83.9),
        mk("Mare Nubium", "mare", -20.59, -17.29, 714.5),
        mk("Fra Mauro", "crater", -6.06, -16.97, 96.8),
        mk("Hesiodus", "crater", -29.42, -16.42, 43.2),
        mk("Mare Imbrium", "mare", 34.72, -14.91, 1145.5),
        mk("Clavius", "crater", -58.62, -14.73, 230.8),
        mk("Pitatus", "crater", -29.88, -13.53, 100.6),
        mk("Montes Teneriffe", "mons", 47.89, -13.19, 112.0),
        mk("Timocharis", "crater", 26.72, -13.1, 34.1),
        mk("Eratosthenes", "crater", 14.47, -11.32, 58.8),
        mk("Tycho", "crater", -43.3, -11.22, 85.3),
        mk("Plato", "crater", 51.62, -9.38, 100.7),
        mk("Mons Pico", "mons", 45.82, -8.87, 24.4),
        mk("Lalande", "crater", -4.46, -8.65, 23.5),
        mk("Sinus Aestuum", "sinus", 12.1, -8.34, 316.5),
        mk("Rupes Recta", "rupes", -21.67, -7.7, 115.9),
        mk("Catena Davy", "catena", -10.98, -6.27, 52.3),
        mk("Maginus", "crater", -50.03, -5.98, 155.6),
        mk("Moretus", "crater", -70.63, -5.95, 114.4),
        mk("Mösting", "crater", -0.7, -5.88, 24.4),
        mk("Deslandres", "crater", -32.55, -5.57, 227.0),
        mk("Montes Archimedes", "mons", 25.39, -5.25, 146.5),
        mk("Montes Spitzbergen", "mons", 34.47, -5.21, 59.2),
        mk("Thebit", "crater", -22.01, -4.02, 54.6),
        mk("Archimedes", "crater", 29.72, -3.99, 81.0),
        mk("Orontius", "crater", -40.37, -3.96, 121.0),
        mk("Goldschmidt", "crater", 73.04, -3.37, 115.3),
        mk("Rimae Bode", "rima", 9.54, -3.22, 233.0),
        mk("Mons Huygens", "mons", 19.92, -2.86, 42.0),
        mk("Alphonsus", "crater", -13.39, -2.85, 110.5),
        mk("Bode", "crater", 6.71, -2.45, 17.8),
        mk("Herschel", "crater", -5.69, -2.09, 39.1),
        mk("Purbach", "crater", -25.51, -2.03, 115.0),
        mk("Arzachel", "crater", -18.26, -1.93, 97.0),
        mk("Sinus Lunicus", "sinus", 32.36, -1.85, 119.2),
        mk("Ptolemaeus", "crater", -9.16, -1.84, 153.7),
        mk("Regiomontanus", "crater", -28.28, -1.09, 126.6),
        mk("Mons Piton", "mons", 40.72, -0.92, 22.5),
        mk("Montes Alpes", "mons", 48.36, -0.58, 334.5),
        mk("Mare Frigoris", "mare", 57.59, -0.01, 1446.4),
        mk("Palus Putredinis", "palus", 27.36, 0.0, 180.5),
        mk("Montes Apenninus", "mons", 19.87, 0.03, 599.7),
        mk("Nasireddin", "crater", -41.04, 0.14, 52.0),
        mk("Mons Bradley", "mons", 21.73, 0.38, 76.5),
        mk("Walther", "crater", -33.25, 0.62, 134.2),
        mk("Sinus Medii", "sinus", 1.63, 1.03, 286.7),
        mk("Aristillus", "crater", 33.88, 1.21, 54.4),
        mk("Autolycus", "crater", 30.68, 1.49, 38.9),
        mk("Promontorium Agassiz", "promontorium", 42.4, 1.77, 18.8),
        mk("Sinus Fidei", "sinus", 17.99, 2.04, 70.7),
        mk("Blanchinus", "crater", -25.32, 2.44, 59.9),
        mk("Rima Hadley", "rima", 25.72, 3.15, 116.1),
        mk("Werner", "crater", -28.03, 3.29, 70.6),
        mk("W. Bond", "crater", 65.41, 3.52, 170.5),
        mk("Triesnecker", "crater", 4.18, 3.6, 25.0),
        mk("Vallis Alpes", "vallis", 49.21, 3.63, 155.4),
        mk("Albategnius", "crater", -11.24, 4.01, 130.8),
        mk("Mare Vaporum", "mare", 13.2, 4.09, 242.5),
        mk("Mons Hadley", "mons", 26.69, 4.12, 26.4),
        mk("Cassini", "crater", 40.25, 4.64, 56.9),
        mk("Rimae Triesnecker", "rima", 5.1, 4.83, 200.0),
        mk("Hipparchus", "crater", -5.36, 4.91, 143.9),
        mk("Aliacensis", "crater", -30.6, 5.13, 79.6),
        mk("Halley", "crater", -8.05, 5.73, 34.6),
        mk("Stöfler", "crater", -41.24, 5.93, 129.9),
        mk("Hyginus", "crater", 7.76, 6.27, 8.7),
        mk("Rima Hyginus", "rima", 7.62, 6.77, 204.0),
        mk("Pickering", "crater", -2.88, 6.99, 15.4),
        mk("Hind", "crater", -7.92, 7.31, 28.5),
        mk("Apianus", "crater", -26.96, 7.87, 63.4),
        mk("Manilius", "crater", 14.45, 9.07, 38.3),
        mk("Montes Caucasus", "mons", 37.52, 9.93, 443.5),
        mk("Boscovich", "crater", 9.71, 11.01, 41.5),
        mk("Linné", "crater", 27.75, 11.8, 2.2),
        mk("Montes Haemus", "mons", 17.11, 12.03, 384.7),
        mk("Rima Ariadaeus", "rima", 6.48, 13.44, 247.4),
        mk("Abulfeda", "crater", -13.87, 13.91, 62.2),
        mk("Maurolycus", "crater", -41.77, 13.92, 115.3),
        mk("Almanon", "crater", -16.85, 15.14, 47.8),
        mk("Julius Caesar", "crater", 9.17, 15.21, 84.7),
        mk("Theon Senior", "crater", -0.81, 15.42, 18.0),
        mk("Menelaus", "crater", 16.26, 15.93, 27.1),
        mk("Eudoxus", "crater", 44.27, 16.23, 70.2),
        mk("Aristoteles", "crater", 50.24, 17.32, 87.6),
        mk("Delambre", "crater", -1.94, 17.39, 51.5),
        mk("Sinus Honoris", "sinus", 11.72, 17.87, 111.6),
        mk("Bessel", "crater", 21.73, 17.92, 15.6),
        mk("Mare Serenitatis", "mare", 27.29, 18.36, 674.3),
        mk("Tacitus", "crater", -16.2, 18.95, 39.8),
        mk("Alfraganus", "crater", -5.42, 18.97, 20.5),
        mk("Meton", "crater", 73.57, 19.63, 124.7),
        mk("Rupes Altai", "rupes", -24.32, 23.12, 545.2),
        mk("Lamont", "crater", 5.14, 23.32, 83.2),
        mk("Catharina", "crater", -17.98, 23.55, 98.8),
        mk("Plinius", "crater", 15.36, 23.61, 41.3),
        mk("Cyrillus", "crater", -13.29, 24.07, 98.1),
        mk("Dorsa Smirnov", "dorsum", 26.41, 25.53, 221.8),
        mk("Polybius", "crater", -22.46, 25.63, 40.8),
        mk("Theophilus", "crater", -11.45, 26.28, 98.6),
        mk("Manzinus", "crater", -67.51, 26.37, 96.0),
        mk("Sinus Asperitatis", "sinus", -5.41, 27.49, 219.1),
        mk("Torricelli", "crater", -4.72, 28.4, 30.9),
        mk("Mons Argaeus", "mons", 19.33, 29.01, 61.5),
        mk("Mädler", "crater", -11.04, 29.76, 27.6),
        mk("Mutus", "crater", -63.65, 29.93, 76.3),
        mk("Posidonius", "crater", 31.88, 29.99, 95.1),
        mk("Pitiscus", "crater", -50.61, 30.57, 79.8),
        mk("Mons Vitruvius", "mons", 19.33, 30.74, 44.3),
        mk("Lacus Somniorum", "lacus", 37.56, 30.8, 424.8),
        mk("Mare Tranquillitatis", "mare", 8.35, 30.83, 875.7),
        mk("Daniell", "crater", 35.42, 31.16, 28.2),
        mk("Piccolomini", "crater", -29.7, 32.2, 87.6),
        mk("Censorinus", "crater", -0.42, 32.69, 4.1),
        mk("Hommel", "crater", -54.74, 32.93, 113.6),
        mk("Fracastorius", "crater", -21.36, 33.07, 120.6),
        mk("Mare Nectaris", "mare", -15.19, 34.6, 339.4),
        mk("Gärtner", "crater", 59.24, 34.76, 101.8),
        mk("Rupes Cauchy", "rupes", 9.31, 37.08, 169.8),
        mk("Sinus Amoris", "sinus", 19.92, 37.29, 189.1),
        mk("Rima Cauchy", "rima", 10.42, 38.07, 167.0),
        mk("Vlacq", "crater", -53.39, 38.69, 89.2),
        mk("Hercules", "crater", 46.82, 39.21, 68.3),
        mk("Montes Taurus", "mons", 27.32, 40.34, 166.2),
        mk("Lyell", "crater", 13.63, 40.56, 31.2),
        mk("Janssen", "crater", -44.96, 40.82, 200.7),
        mk("Montes Pyrenaeus", "mons", -14.05, 41.51, 251.3),
        mk("Sinus Concordiae", "sinus", 10.98, 42.47, 159.0),
        mk("Montes Secchi", "mons", 2.72, 43.17, 52.5),
        mk("Santbech", "crater", -20.99, 44.06, 62.2),
        mk("Atlas", "crater", 46.74, 44.38, 88.1),
        mk("Palus Somni", "palus", 13.69, 44.72, 163.5),
        mk("Goclenius", "crater", -10.05, 45.03, 73.0),
        mk("Macrobius", "crater", 21.26, 45.97, 62.8),
        mk("Taruntius", "crater", 5.5, 46.54, 57.3),
        mk("Proclus", "crater", 16.09, 46.89, 26.9),
        mk("Rheita", "crater", -37.1, 47.17, 70.8),
        mk("Franklin", "crater", 38.73, 47.64, 55.9),
        mk("Messier", "crater", -1.9, 47.65, 13.8),
        mk("Berzelius", "crater", 36.55, 50.95, 48.5),
        mk("Vallis Rheita", "vallis", -42.51, 51.65, 509.1),
        mk("De La Rue", "crater", 59.02, 52.84, 135.2),
        mk("Mare Fecunditatis", "mare", -7.83, 53.67, 840.4),
        mk("Boussingault", "crater", -70.21, 53.73, 127.6),
        mk("Stevinus", "crater", -32.49, 54.14, 71.5),
        mk("Cleomedes", "crater", 27.6, 55.5, 130.8),
        mk("Snellius", "crater", -29.33, 55.7, 86.0),
        mk("Endymion", "crater", 53.61, 56.48, 122.1),
        mk("Geminus", "crater", 34.42, 56.66, 82.0),
        mk("Sinus Successus", "sinus", 1.12, 58.52, 126.7),
        mk("Mare Crisium", "mare", 16.18, 59.1, 555.9),
        mk("Demonax", "crater", -78.09, 59.36, 121.9),
        mk("Messala", "crater", 39.31, 60.06, 122.4),
        mk("Furnerius", "crater", -36.0, 60.54, 135.0),
        mk("Petavius", "crater", -25.39, 60.78, 184.1),
        mk("Langrenus", "crater", -8.86, 61.04, 132.0),
        mk("Vendelinus", "crater", -16.46, 61.55, 141.2),
        mk("Hase", "crater", -29.37, 62.68, 82.1),
        mk("Eimmart", "crater", 23.97, 64.8, 45.0),
        mk("Mare Spumans", "mare", 1.3, 65.3, 143.1),
        mk("Helmholtz", "crater", -68.64, 65.34, 110.2),
        mk("Promontorium Agarum", "promontorium", 13.87, 65.73, 62.5),
        mk("Mare Anguis", "mare", 22.43, 67.58, 146.0),
        mk("Mare Undarum", "mare", 7.49, 68.66, 244.8),
        mk("Balmer", "crater", -20.27, 70.22, 136.3),
        mk("Phillips", "crater", -26.57, 75.67, 104.2),
        mk("Gilbert", "crater", -3.19, 76.16, 100.2),
        mk("Kästner", "crater", -6.9, 78.94, 116.1),
        mk("Gauss", "crater", 36.01, 79.08, 170.7),
        mk("Hecataeus", "crater", -22.06, 79.68, 133.7),
        mk("Humboldt", "crater", -27.02, 80.96, 199.5),
        mk("Mare Humboldtianum", "mare", 56.92, 81.54, 230.8),
        mk("Neper", "crater", 8.76, 84.58, 144.3),
        mk("Lyot", "crater", -50.47, 84.8, 150.6),
        mk("Abel", "crater", -34.63, 85.78, 137.3),
        mk("Barnard", "crater", -29.79, 85.95, 115.7),
        mk("Mare Marginis", "mare", 12.7, 86.52, 357.6),
        mk("Mare Smythii", "mare", -1.71, 87.05, 374.0),
        mk("Riemann", "crater", 39.38, 87.18, 117.9),
        mk("Rayleigh", "crater", 29.12, 89.45, 113.8),
        mk("Bel'kovich", "crater", 61.53, 90.15, 215.1),
        mk("Mare Australe", "mare", -47.77, 91.99, 996.8),
        mk("Curie", "crater", -23.05, 92.28, 138.9),
        mk("Joliot", "crater", 25.79, 93.39, 172.8),
        mk("Hirayama", "crater", -6.01, 93.63, 145.2),
        mk("Sklodowska", "crater", -18.04, 96.15, 125.6),
        mk("Wyld", "crater", -1.42, 98.1, 103.4),
        mk("Maxwell", "crater", 29.9, 98.53, 109.2),
        mk("Harkhebi", "crater", 40.87, 98.74, 337.1),
        mk("Richardson", "crater", 30.93, 99.89, 162.6),
    ]
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::unix_from_civil;

    /// JPL Horizons (target 301, observer at the geocentre, quantities 14 and 15, fetched 2026-12-31): the sub-Earth and the sub-solar longitude, degrees east.
    const HORIZONS: [((i64, i64, i64, i64), f64, f64); 19] = [
        ((2024, 3, 1, 6), -6.479783, -68.650057),
        ((2024, 6, 6, 6), 4.379307, -171.997776),
        ((2024, 9, 11, 6), -7.207149, 82.749146),
        ((2024, 12, 17, 6), 5.891622, -18.384912),
        ((2025, 3, 24, 6), -7.503652, -118.395180),
        ((2025, 6, 29, 6), 6.505657, 137.204410),
        ((2025, 10, 4, 6), -6.275888, 32.632924),
        ((2026, 1, 9, 6), 6.344640, -67.551917),
        ((2026, 4, 16, 6), -5.475629, -168.525628),
        ((2026, 7, 22, 6), 5.430239, 86.437409),
        ((2026, 10, 27, 6), -2.659198, -17.134890),
        ((2027, 2, 1, 6), 4.329348, -116.872747),
        ((2027, 5, 9, 6), -1.398491, 141.066395),
        ((2027, 8, 14, 6), 2.758977, 35.834962),
        ((2027, 11, 19, 6), -0.165050, -66.634344),
        ((2028, 2, 24, 6), 0.637889, -166.413022),
        ((2028, 5, 31, 6), -0.337537, 90.500932),
        ((2028, 9, 5, 6), -0.919706, -14.532438),
        ((2026, 1, 1, 0), -1.283451, 32.519634),
    ];

    #[test]
    fn colongitude_agrees_with_jpl_horizons() {
        let mut worst: f64 = 0.0;
        for ((y, m, d, h), earth, sun) in HORIZONS {
            let t = terminator(unix_from_civil(y, m, d, h, 0, 0.0));
            let (de, ds) = (wrap180(t.subearth_lon_deg - earth).abs(), wrap180(t.subsolar_lon_deg - sun).abs());
            worst = worst.max(ds);
            assert!(de < 0.15, "{y}-{m}-{d}: sub-Earth {} against {earth}", t.subearth_lon_deg);
            assert!(ds < 0.15, "{y}-{m}-{d}: sub-solar {} against {sun}", t.subsolar_lon_deg);
            assert!((t.colongitude_deg - (90.0 - t.subsolar_lon_deg).rem_euclid(360.0)).abs() < 1e-9);
        }
        eprintln!("worst sub-solar error {worst:.3} degree");
    }

    #[test]
    fn apollo_11_landed_in_the_lunar_morning() {
        // 1969-07-20 20:17 UTC: JPL says the Sun was over 102.79 east; the landing site (23.47 E, 0.67 N) had the Sun about 11 degrees up
        let t = terminator(unix_from_civil(1969, 7, 20, 20, 17, 0.0));
        assert!((t.subsolar_lon_deg - 102.787).abs() < 0.3, "{t:?}");
        let alt = sun_alt_deg(0.67, 23.47, t.subsolar_lon_deg);
        assert!((alt - 10.8).abs() < 0.8, "{alt}");
        assert!(t.colongitude_deg > 340.0 && t.colongitude_deg < 355.0, "{t:?}");
    }

    #[test]
    fn the_colongitude_runs_through_the_phases() {
        // 2024: first quarter 18 Jan 03:53 UTC, full 25 Jan 17:54, last quarter 4 Jan 03:30, new 11 Jan 11:57 (the libration moves it by up to 8 degrees)
        let c = |d, h, mi| colongitude_deg(unix_from_civil(2024, 1, d, h, mi, 0.0));
        let near = |a: f64, b: f64, tol: f64| wrap180(a - b).abs() < tol;
        assert!(near(c(18, 3, 53), 0.0, 9.0), "first quarter {}", c(18, 3, 53));
        assert!(near(c(25, 17, 54), 90.0, 9.0), "full {}", c(25, 17, 54));
        assert!(near(c(4, 3, 30), 180.0, 9.0), "last quarter {}", c(4, 3, 30));
        assert!(near(c(11, 11, 57), 270.0, 9.0), "new {}", c(11, 11, 57));
        // 12.19 degrees a day, always forward
        let (a, b) = (c(10, 0, 0), c(11, 0, 0));
        assert!(near(b - a, 12.19, 1.0), "{}", b - a);
    }

    #[test]
    fn the_table_is_what_it_says() {
        for f in FEATURES.iter() {
            assert!(f.lat_deg.abs() <= 90.0 && f.lon_deg >= -180.0 && f.lon_deg <= 180.0 && f.diameter_km > 0.0, "{f:?}");
            assert!(!f.name.is_empty());
        }
        let mut names: Vec<&str> = FEATURES.iter().map(|f| f.name).collect();
        names.sort();
        let n = names.len();
        names.dedup();
        assert_eq!(names.len(), n, "a name twice");
        let get = |n: &str| *FEATURES.iter().find(|f| f.name == n).unwrap();
        // the Gazetteer's own numbers for three famous ones
        assert_eq!((get("Copernicus").lat_deg, get("Copernicus").lon_deg), (9.62, -20.08));
        assert_eq!(get("Tycho").kind, "crater");
        assert_eq!(get("Mare Crisium").kind, "mare");
    }

    #[test]
    fn what_lies_on_the_terminator_is_what_the_sun_just_reached() {
        // the Sun over 90 east: the morning terminator is on the 0 meridian (first quarter), the western edge of the lit part
        let near = near_terminator(90.0, WINDOW_DEG, 100);
        assert!(!near.is_empty());
        for n in &near {
            assert!(n.sun_alt_deg >= -BELOW_DEG && n.sun_alt_deg <= WINDOW_DEG, "{n:?}");
            assert!(n.rising, "{}: on the morning terminator", n.feature.name);
        }
        let names: Vec<&str> = near.iter().map(|n| n.feature.name).collect();
        assert!(names.contains(&"Ptolemaeus") && names.contains(&"Arzachel") && names.contains(&"Albategnius"), "{names:?}");
        assert!(!names.contains(&"Copernicus"), "Copernicus is already in the day at first quarter");
        // sorted by closeness, limited
        assert!(near.windows(2).all(|w| w[0].best() as u8 > w[1].best() as u8 || (w[0].best() == w[1].best() && w[0].sun_alt_deg.abs() <= w[1].sun_alt_deg.abs())), "best first, then the closest to the line");
        assert!(near.iter().any(|n| n.best()) && near.iter().filter(|n| n.best()).all(|n| (1.0..=4.0).contains(&n.past_line_deg)));
        assert_eq!(near_terminator(90.0, WINDOW_DEG, 3).len(), 3);
        // at full Moon (the Sun over the near side's centre) the terminator is on the far side's rim: nothing of the near side is on it
        assert!(near_terminator(0.0, WINDOW_DEG, 100).iter().all(|n| n.feature.lat_deg.abs() > 60.0 || n.feature.lon_deg.abs() > 60.0), "{:?}", near_terminator(0.0, WINDOW_DEG, 100));
        // the evening terminator: Sun over -90 (last quarter): the features on the lit/dark line are setting
        assert!(near_terminator(-90.0, WINDOW_DEG, 100).iter().all(|n| !n.rising));
    }
}
