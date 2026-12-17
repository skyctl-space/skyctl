//! The observing setup the sky is shown for: the place, the time, the field of view the optics give and what is imaged. Pure arithmetic over numbers the
//! caller read from its own status; this crate reads no status and no file.
//!
//! The field of view is the flat-sky rectangle `2 atan(s / 2f)` of the sensor's sides (exact for a gnomonic projection, which is what a telescope gives
//! to a part in a million at these sizes).

use crate::horizon::Site;
use crate::time::last_hours;

/// What the optics and the camera say.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Optics {
    /// Effective focal length in millimetres (the telescope's with a Barlow or reducer).
    pub focal_mm: f64,
    /// The sensor's pixel size in micrometres, before binning.
    pub pixel_um: f64,
    /// The frame in pixels AS READ OUT (after binning).
    pub width_px: u32,
    pub height_px: u32,
    pub binning: u32,
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Fov {
    /// Arcseconds per (binned) pixel.
    pub scale_arcsec_px: f64,
    pub width_deg: f64,
    pub height_deg: f64,
    pub diagonal_deg: f64,
}

/// The field of view, or `None` when a number is missing, not finite or not positive.
pub fn fov(o: &Optics) -> Option<Fov> {
    let ok = |v: f64| v.is_finite() && v > 0.0;
    if !ok(o.focal_mm) || !ok(o.pixel_um) || o.width_px == 0 || o.height_px == 0 || o.binning == 0 {
        return None;
    }
    let pixel_mm = o.pixel_um * o.binning as f64 / 1000.0;
    let side = |px: u32| 2.0 * (px as f64 * pixel_mm / 2.0 / o.focal_mm).atan().to_degrees();
    let (w, h) = (side(o.width_px), side(o.height_px));
    let diag_mm = ((o.width_px as f64).powi(2) + (o.height_px as f64).powi(2)).sqrt() * pixel_mm;
    Some(Fov {
        scale_arcsec_px: (pixel_mm / o.focal_mm).atan().to_degrees() * 3600.0,
        width_deg: w,
        height_deg: h,
        diagonal_deg: 2.0 * (diag_mm / 2.0 / o.focal_mm).atan().to_degrees(),
    })
}

/// Where the camera's angle on the sky comes from.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum AngleSource {
    /// A rotator that is open: its sky position angle.
    Rotator(f64),
    /// The last plate solve's rotation.
    Solve(f64),
    None,
}

impl AngleSource {
    /// The rotator wins, then the solve, then none.
    pub fn choose(rotator_sky_pa_deg: Option<f64>, solve_rotation_deg: Option<f64>) -> AngleSource {
        let ok = |v: &f64| v.is_finite();
        match (rotator_sky_pa_deg.filter(ok), solve_rotation_deg.filter(ok)) {
            (Some(a), _) => AngleSource::Rotator(a.rem_euclid(360.0)),
            (None, Some(a)) => AngleSource::Solve(a.rem_euclid(360.0)),
            _ => AngleSource::None,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            AngleSource::Rotator(_) => "rotator",
            AngleSource::Solve(_) => "solve",
            AngleSource::None => "none",
        }
    }

    pub fn angle_deg(self) -> Option<f64> {
        match self {
            AngleSource::Rotator(a) | AngleSource::Solve(a) => Some(a),
            AngleSource::None => None,
        }
    }
}

/// The local apparent sidereal time in hours at the site, or `None` without one.
pub fn sidereal_hours(site: Option<Site>, unix: f64) -> Option<f64> {
    site.map(|s| last_hours(unix, s.lon_east_deg))
}
