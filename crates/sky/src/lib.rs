//! Sky maths for the planetarium: where an object is, when it is up, when the sky is dark. Pure functions of a Unix time (UTC) and a site: no I/O,
//! no clock, no network. Accuracy and conventions: `README.md` of this crate.
//!
//! Conventions in one place: right ascension in HOURS (0 to 24), declination, altitude, azimuth (from north through east) and hour angle in DEGREES,
//! longitude in degrees EAST positive, time as Unix seconds UTC (leap seconds not counted), altitudes geometric (no refraction).

pub mod apparent;
pub mod catalogue;
pub mod coming;
pub mod curve;
pub mod darkness;
pub mod events;
pub mod framing;
pub mod galilean;
pub mod horizon;
pub mod look;
pub mod mars;
pub mod magnetic;
pub mod moonterm;
pub mod moonview;
pub mod mosaic;
pub mod nutation;
pub mod overlay;
pub mod pack;
pub mod phase;
pub mod saturnian;
pub mod polar;
pub mod setup;
pub mod separation;
pub mod target;
pub mod testpack;
pub mod time;
pub mod twilight;
pub mod visibility;

pub use apparent::{apparent_place, Epoch};
pub use curve::altitude_curve;
pub use events::{rise_transit_set, Events, Visibility, DEFAULT_LIMIT_DEG, STANDARD_HORIZON_DEG};
pub use horizon::{alt_az, hour_angle_deg, Site};
pub use phase::{moon_phase, MoonPhase};
pub use separation::{moon_separation_deg, separation_deg, sun_separation_deg};
pub use target::Target;
pub use time::{gast_deg, gmst_deg};
pub use twilight::{dark_windows, sun_altitude, twilights, Interval, SunLimit, Twilight};
