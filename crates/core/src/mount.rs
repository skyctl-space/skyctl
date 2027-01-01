//! Mount abstraction. Types adapted from Vidoxide's `mount` module (MIT).

use crate::Result;
use serde::{Deserialize, Serialize};

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    /// RA / azimuth.
    Primary,
    /// Dec / altitude.
    Secondary,
}

pub const SECONDS_PER_DAY: f64 = 86164.09065;

/// Angular speed in radians per second.
#[derive(Copy, Clone, Debug, PartialEq, PartialOrd)]
pub struct RadPerSec(pub f64);

impl RadPerSec {
    pub fn is_zero(&self) -> bool { self.0 == 0.0 }
}

pub const SIDEREAL_RATE: RadPerSec = RadPerSec(2.0 * std::f64::consts::PI / SECONDS_PER_DAY);

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum SlewSpeed {
    Specific(RadPerSec),
    /// `true` = positive direction.
    Max(bool),
}

impl SlewSpeed {
    pub fn zero() -> SlewSpeed { SlewSpeed::Specific(RadPerSec(0.0)) }
    pub fn is_zero(&self) -> bool {
        matches!(self, SlewSpeed::Specific(s) if s.0 == 0.0)
    }
    pub fn positive(&self) -> bool {
        match self { SlewSpeed::Specific(s) => s.0 > 0.0, SlewSpeed::Max(p) => *p }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum TrackingRate {
    Sidereal,
    Solar,
    Lunar,
}

/// Park state: as the mount reports it, or, for a mount with no park of its own, as the computer keeps it (`status.mount.park_info.kind`). Park is not
/// Home (ADR 0074): a parked mount does not track and refuses moves until it is unparked.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ParkState {
    Unparked,
    Parking,
    Parked,
}

/// A mount's own park (`Mount::native_park`). A mount without one is parked by the box (a Go to the position it keeps, then tracking off).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct NativePark {
    /// The park is to be started from the home position: the engine sends Home first and `park` once the mount is there.
    pub starts_from_home: bool,
}

/// The Go to speed setting of a mount (a multiple of sidereal, 0 is the board's own top speed).
#[derive(Copy, Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct GotoSpeed {
    /// The speed in force now.
    pub x: f64,
    /// The driver's default for this board.
    pub default: f64,
    /// The cap: a Go to is never asked for more.
    pub max: f64,
    /// Whether the driver sends the speed to the board at all (false: the board's command set has no such argument in use here).
    pub applies: bool,
}

/// What a Go to would do to the mount's own axes, where the driver knows it before sending anything (`Mount::goto_preview`).
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct GotoPreview {
    /// How far the right-ascension axis would turn, degrees (never negative). Not the distance on the sky: across the meridian it is near 180.
    pub ra_axis_deg: f64,
    /// How far the declination axis would turn, degrees (never negative).
    pub dec_axis_deg: f64,
    /// The telescope would end on the other side of the pier (a meridian flip).
    pub flip: bool,
}

/// What the mount itself says it is doing. Fields are `None` when the driver cannot tell. The mount can be
/// changed from outside (its own buttons, another app), so this is read back, never assumed.
#[derive(Copy, Clone, Debug, Default, PartialEq, Serialize, schemars::JsonSchema)]
pub struct MountState {
    pub tracking: Option<bool>,
    pub slewing: Option<bool>,
    pub at_home: Option<bool>,
    pub park: Option<ParkState>,
    /// Alt-azimuth mode (field rotation; park is not available).
    pub alt_az: Option<bool>,
}

/// How the mount is connected and whether that link is still alive (a Bluetooth link can drop at any time).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct LinkInfo {
    /// `"usb"` or `"ble"`.
    pub kind: &'static str,
    pub up: bool,
}

/// Observer site and clock, as the mount needs them to turn sky coordinates into a pointing.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SiteTime {
    pub latitude_deg: f64,
    /// East positive (a site west of Greenwich is negative).
    pub longitude_east_deg: f64,
    pub unix_secs: i64,
    /// Local time minus UTC, minutes (UTC-6 is -360).
    pub utc_offset_minutes: i32,
}

/// What the mount itself holds as its site and clock. Every field is `None` when the mount does not say (a ZWO mount reports its clock
/// but, as far as the repo's protocol notes go, not its site).
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct MountSiteTime {
    pub latitude_deg: Option<f64>,
    /// East positive.
    pub longitude_east_deg: Option<f64>,
    /// The mount's clock as seconds since the Unix epoch (UTC).
    pub unix_secs: Option<i64>,
    /// Local time minus UTC, minutes, as the mount holds it (no daylight saving added).
    pub utc_offset_minutes: Option<i32>,
}

/// Something a driver saw by itself while watching its own pulses (`Mount::pulse_watch`): the engine puts it in the journal.
#[derive(Clone, Debug, PartialEq)]
pub struct MountNote {
    /// The journal event name (`guide_pulse_stuck`, `mount_moving_not_ours`).
    pub kind: &'static str,
    /// How long the move had run when it ended or was noticed.
    pub ran_ms: u64,
    /// What ended it (`stop_series_again`, `Q`), or None if nothing did / nothing was sent.
    pub ended_by: Option<&'static str>,
}

/// The signed speeds a driver that works from `guide`'s speeds gives for a signed-milliseconds pulse: the sign of each length is the direction,
/// `rate` (its size) the speed, 0 ms is a zero speed (`Mount::pulse_guide`).
pub fn pulse_speeds(axis1_ms: i32, axis2_ms: i32, rate: RadPerSec) -> (RadPerSec, RadPerSec) {
    let r = rate.0.abs();
    (RadPerSec(r * axis1_ms.signum() as f64), RadPerSec(r * axis2_ms.signum() as f64))
}

/// What a debug speed test of one axis measured (`Mount::speed_test`, issue #367): counts are the driver's own, signed, as `j1`/`j2` read them.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SpeedTestReading {
    /// `primary` (RA) or `secondary` (Dec).
    pub axis: Axis,
    /// The multiple of sidereal that was asked.
    pub requested_multiple: u32,
    /// The length of the move that was asked, seconds.
    pub requested_s: f64,
    /// From the speed command to the stop command, seconds.
    pub measured_s: f64,
    /// Degrees per count of this axis.
    pub deg_per_count: f64,
    pub counts_before: i64,
    /// The last reading taken before the stop was sent.
    pub counts_at_stop: i64,
    /// The reading after the axis was at rest again (`None` when the link did not answer).
    pub counts_after: Option<i64>,
    /// The speed from the first reading in the second half of the move to the last before the stop, which leaves the start-up out
    /// (`None` when fewer than two readings, 0.2 s apart, fall there).
    pub steady_deg_per_s: Option<f64>,
    pub steady_multiple: Option<f64>,
    /// The speed from the start to the last reading before the stop, start-up included.
    pub average_deg_per_s: f64,
    pub average_multiple: f64,
    /// How far the axis went after the stop was sent (what it needed to stop), degrees.
    pub stop_overrun_deg: Option<f64>,
    /// Every reading: seconds since the speed command, and counts.
    pub samples: Vec<(f64, i64)>,
}

pub trait Mount: Send {
    /// Whether `speed_test` is offered (a Sky-Watcher motor controller only).
    fn can_speed_test(&self) -> bool { false }
    /// DEBUG ONLY (issue #367): runs one axis at a multiple of sidereal, 400 to 800 (whole numbers), for 0.5 to 3 s, ALWAYS ends with the driver's
    /// normal stop (also when a read fails), and reports what the axis counted. The engine refuses it unless nothing else moves the mount.
    fn speed_test(&mut self, _axis: Axis, _multiple: u32, _duration: std::time::Duration) -> Result<SpeedTestReading> { Err(crate::Error::Unsupported("speed test".into())) }
    /// Called by the engine on every turn with the clock: a driver whose mount may not end a guide pulse when told to confirms it here (reads
    /// the mount's own flag shortly after the stop, sends the stop again, then the mount's stop) and says what it found. Only moves of OURS are
    /// ever stopped. Default: nothing to watch.
    fn pulse_watch(&mut self, _now: std::time::Instant) -> Vec<MountNote> { Vec::new() }
    /// How many guide pulses did not end when told to since this driver started (shown in the mount status).
    fn pulses_stuck(&self) -> u32 { 0 }
    /// The mount's motors have answered that they take no timed guide pulse: guiding is not offered on it (the pad and tracking still work).
    fn guide_refused(&self) -> bool { false }
    /// The tracking rate is chosen on the mount's own hand control and cannot be read or set from here (a Celestron in alt-az): `set_tracking_rate`
    /// does nothing, so that switching tracking on still works.
    fn tracking_rate_on_hand_control(&self) -> bool { false }
    /// The mount's site and clock are not to be changed now (a Celestron that is aligned): `set_site_time` does nothing.
    fn site_time_locked(&self) -> bool { false }
    /// Reads the site and the clock the mount holds (read-only: never changes the mount). `None`: this driver cannot read them.
    fn read_site_time(&mut self) -> Result<Option<MountSiteTime>> { Ok(None) }
    /// Tells the mount where and when it is (the official app does this on every connect).
    fn set_site_time(&mut self, _st: &SiteTime) -> Result<()> { Err(crate::Error::Unsupported("set site/time".into())) }
    /// Whether [`Mount::set_site_time`] is implemented: the UI offers "Send site and time" on it, and a mount that takes them but cannot report them
    /// (`read_site_time` gives `None`, a Sky-Watcher board) is sent them after connecting without comparing.
    fn can_set_site_time(&self) -> bool { false }
    /// Starts a GoTo slew to equatorial coordinates of date (RA in hours, Dec in degrees). Moves the mount.
    fn goto_equatorial(&mut self, _ra_hours: f64, _dec_deg: f64) -> Result<()> { Err(crate::Error::Unsupported("goto".into())) }
    /// What [`Mount::goto_equatorial`] to these coordinates would do to the axes. SENDS NOTHING: it works from what the driver last read. `None`: not
    /// known (the mount chooses the side of the pier itself, or nothing was read yet). Only a driver that chooses the pose itself overrides it.
    fn goto_preview(&self, _ra_hours: f64, _dec_deg: f64) -> Option<GotoPreview> { None }
    /// Tells the mount that where it points now is these equatorial coordinates of date (RA hours, Dec degrees): its pointing model is corrected there, so that later
    /// GoTos land closer. A sync moves nothing. The caller has the object centred on the optical axis, and the mount on the right side of the pier for it.
    fn sync_equatorial(&mut self, _ra_hours: f64, _dec_deg: f64) -> Result<()> { Err(crate::Error::Unsupported("sync".into())) }
    /// Whether `sync_equatorial` exists on this mount's driver.
    fn can_sync(&self) -> bool { false }
    /// Which of the two poses of the telescope the mount is in, as `1` or `-1` (`None`: this driver cannot tell, or the telescope is at the pole where it is on
    /// neither). Only ever compared with itself: a meridian flip that turned the mount over changes it, and a Go to that kept the counterweight side does not
    /// (the Sky-Watcher's keeps its pose within 95 degrees of the counterweight position, so a flip a few minutes past the meridian may not turn it over).
    /// Read from what the driver last read: it sends nothing.
    fn pier_pose(&self) -> Option<i8> { None }
    /// Whether this mount's declination GUIDE command changes sense with the pier side (so after a meridian flip it moves the picture the same way as
    /// before, the half turn of the picture and the reversal of the command cancelling). Measured on the ZWO AM3; unknown for the others, which keep
    /// the plain rule (both directions reversed by the half turn).
    fn dec_guide_follows_pier(&self) -> bool { false }
    /// The transport and its health; `None` for drivers without a physical link (the simulator).
    fn link(&self) -> Option<LinkInfo> { None }
    /// Asks the mount for its current state (read-only).
    fn state(&mut self) -> Result<MountState> { Ok(MountState::default()) }
    /// Where the mount says it is pointing: (RA hours, Dec degrees). `None` if the driver cannot tell. Read-only.
    fn equatorial(&mut self) -> Result<Option<(f64, f64)>> { Ok(None) }
    /// A read-only question to the mount by name (for example `GAT`, why tracking is off), answered as the mount's own text. Only a short
    /// list of getters is allowed. For diagnosing a mount that does something unexpected.
    fn query(&mut self, _what: &str) -> Result<String> { Err(crate::Error::Unsupported("query".into())) }
    /// Why the mount is not tracking, in words, if it can tell (the ZWO mounts can: below the horizon, past the meridian limit...).
    fn why_not_tracking(&mut self) -> Option<String> { None }
    /// The mount's own status flags as it last reported them, verbatim (a ZWO `:GU#` reply such as `NGM010000211`), for the debug state and the
    /// flip's log: one of its characters changes when the mount turns over the pier, but which one is not documented, so nothing decides on it.
    fn raw_flags(&self) -> Option<String> { None }
    /// The mount has no absolute encoders: it takes the position it is switched on at as its zero (Sky-Watcher). After a power cycle its home and
    /// its pointing model are then wherever it was switched on, so the app must not trust them again on its own (issue #600).
    fn position_starts_at_power_on(&self) -> bool { false }
    /// Moves to the home (zero) position. Moves the mount.
    fn go_home(&mut self) -> Result<()> { Err(crate::Error::Unsupported("go home".into())) }

    /// The mount's own park, if it has one. `None`: the box keeps the park position and parks by a Go to (ADR 0074).
    fn native_park(&self) -> Option<NativePark> { None }
    /// Moves to the mount's own park position, after which the mount reports itself parked (`state().park`). Moves the mount.
    fn park(&mut self) -> Result<()> { Err(crate::Error::Unsupported("park".into())) }
    /// Releases the mount's own parked state. Moves nothing.
    fn unpark(&mut self) -> Result<()> { Err(crate::Error::Unsupported("unpark".into())) }
    /// Makes where the mount points now its own park position. Moves nothing.
    fn set_park_position(&mut self) -> Result<()> { Err(crate::Error::Unsupported("set park position".into())) }

    /// The manual slew speeds this mount offers, as multiples of the sidereal rate in ascending order; the UI builds its speed list from this
    /// (mounts differ: a speed one mount has another has not). Empty: the driver does not say.
    fn slew_speeds(&self) -> Vec<f64> { Vec::new() }
    /// The Go to speed setting of this mount, when it has one (Sky-Watcher): see [`GotoSpeed`]. `None`: the mount sets its own Go to speed.
    fn goto_speed(&self) -> Option<GotoSpeed> { None }
    /// Sets the Go to top speed, as a multiple of sidereal (0: the board's own, where the driver allows it). Refused above the driver's cap.
    fn set_goto_speed(&mut self, _x: f64) -> Result<()> { Err(crate::Error::Unsupported("go to speed".into())) }
    /// Whether `search_home` exists on this mount.
    fn can_search_home(&self) -> bool { false }
    /// Finds the mechanical zero (home) position with the mount's homing sensors and makes it the new zero. Moves the mount, and is not the same
    /// as `go_home`, which goes to the zero position the mount already has.
    fn search_home(&mut self) -> Result<()> { Err(crate::Error::Unsupported("search home".into())) }

    fn info(&self) -> String;
    fn set_tracking(&mut self, enabled: bool) -> Result<()>;
    /// Selects the sky tracking rate (the Sun needs `Solar`).
    fn set_tracking_rate(&mut self, rate: TrackingRate) -> Result<()>;
    /// The rate the mount itself is set to (read-only), so a reconnect shows what the mount holds and not a guess. `None`: this driver cannot read it.
    fn tracking_rate(&mut self) -> Result<Option<TrackingRate>> { Ok(None) }
    /// Tells a driver that keeps the tracking rate itself (Sky-Watcher: the board does not hold it) the rate the app has on record for a mount that
    /// is already tracking, so that a later retiming (the guider's) does not put another one. Sends NOTHING to the mount. A driver that does not
    /// keep the rate leaves it alone.
    fn adopt_tracking_rate(&mut self, _rate: TrackingRate) {}
    /// Sets guiding speeds on both axes (signed; zero stops). Requires tracking.
    fn guide(&mut self, axis1: RadPerSec, axis2: RadPerSec) -> Result<()>;
    /// What a positive guide speed does to the pointing on each axis: `+1` moves it east (axis 1) or north (axis 2), `-1` west or south. `None`:
    /// not known for this driver, and nothing may rely on it (the pointing offset from an off-centre object, ADR 0047).
    fn guide_sky_signs(&self) -> Option<(f64, f64)> { None }
    /// As `guide`, for a pulse the caller will end after `duration`. A mount whose command carries the length (the iOptron) is given
    /// the real one, so it ends the pulse itself and does not depend on a later stop arriving in time.
    fn guide_for(&mut self, axis1: RadPerSec, axis2: RadPerSec, _duration: std::time::Duration) -> Result<()> { self.guide(axis1, axis2) }
    /// A guide pulse that ends BY ITSELF: the mount is told the length and ends the move, so a stall of ours between two commands cannot leave it
    /// running (review finding 3, Track D2 of the stage 1 plan). `axis1_ms` and `axis2_ms` are signed: the sign is the direction (the same as the
    /// sign of the speed given to `guide`: positive axis 1 east, positive axis 2 north) and the size is the length in milliseconds; 0 leaves that
    /// axis alone (no stop is sent to it, so a pulse already running there is not cut). `rate` is the guide speed (its size; the sign is ignored),
    /// set by the caller once per guiding session. Requires tracking.
    ///
    /// REQUIRED, with no default: a driver that cannot time a pulse returns `Error::Unsupported` and says why; it NEVER falls back to an open-ended
    /// move that something else has to stop. A length the mount cannot be given is an error, never a silent shortening (a driver that has a
    /// ceiling per command chunks it itself, or says so). Nothing in the product calls it yet: the solar guider keeps `guide`/`guide_for`.
    fn pulse_guide(&mut self, axis1_ms: i32, axis2_ms: i32, rate: RadPerSec) -> Result<()>;
    /// Zero speed stops slewing (tracking is unaffected).
    fn slew(&mut self, axis: Axis, speed: SlewSpeed) -> Result<()>;
    fn slewing_speed_supported(&self, speed: RadPerSec) -> bool;
    /// Stops all motion. Does *not* change tracking.
    fn stop(&mut self) -> Result<()>;
    /// A stop sent again after the engine saw the mount still slewing (stopwatch.rs): one command if the driver can, and its reply as text.
    /// The default is `stop`. Only drivers whose mount is known to drop a stop need more.
    fn stop_again(&mut self) -> Result<String> { self.stop().map(|_| String::new()) }
}
