use skyctl_core::sim::SimSky;
use skyctl_core::{Axis, Mount, MountSiteTime, MountState, NativePark, ParkState, RadPerSec, Result, SiteTime, SlewSpeed, TrackingRate, SIDEREAL_RATE};

/// Test hook: what the simulated mount should hold as its site and clock, applied by the next simulated mount that reads or is written to.
/// (The engine owns the mount behind a trait object, so the hook is a process-wide value; only the simulator reads it.)
static PENDING_CLOCK: std::sync::Mutex<Option<SimClock>> = std::sync::Mutex::new(None);

/// Test hook: where the simulated mount believes it points (a wrong pointing model on purpose), applied the next time it is read.
/// Kept per simulated sky (each engine has its own), so a mount of another test running side by side cannot take it.
static PENDING_POINTING: std::sync::Mutex<Vec<(u64, (f64, f64))>> = std::sync::Mutex::new(Vec::new());

fn set_pending(list: &std::sync::Mutex<Vec<(u64, (f64, f64))>>, sky: &SimSky, v: (f64, f64)) {
    let mut l = list.lock().unwrap_or_else(|e| e.into_inner());
    l.retain(|(id, _)| *id != sky.id());
    l.push((sky.id(), v));
}

fn take_pending(list: &std::sync::Mutex<Vec<(u64, (f64, f64))>>, sky: &SimSky) -> Option<(f64, f64)> {
    let mut l = list.lock().unwrap_or_else(|e| e.into_inner());
    let i = l.iter().position(|(id, _)| *id == sky.id())?;
    Some(l.remove(i).1)
}

/// Makes the simulated mount report that it points at (`ra_hours`, `dec_deg`) from now on, so a sync has something to correct.
/// Only the mount made with this `sky` (the engine's) takes it.
pub fn set_sim_pointing(sky: &SimSky, ra_hours: f64, dec_deg: f64) {
    set_pending(&PENDING_POINTING, sky, (ra_hours, dec_deg));
}

/// Test hook: the next simulated Go to stops short of the target by this much (RA hours, Dec degrees), like a mount that lands off.
static PENDING_SHORTFALL: std::sync::Mutex<Vec<(u64, (f64, f64))>> = std::sync::Mutex::new(Vec::new());

/// Makes the next simulated Go to stop `(dra_hours, ddec_deg)` away from where it was sent; the one after lands exactly.
pub fn set_sim_goto_shortfall(sky: &SimSky, dra_hours: f64, ddec_deg: f64) {
    set_pending(&PENDING_SHORTFALL, sky, (dra_hours, ddec_deg));
}

/// Test hook: the simulated Sun is NOT where the next Go to sends the mount but `(dra_deg, ddec_deg)` away from it (east on the sky, north), and from then
/// on every Go to puts the Sun's image at that distance from where it was sent, `px_per_deg` pixels to the degree: a pointing error that a search can find
/// (the 2026-12-15 flip landed 1.1 degrees off). Kept per simulated sky; the first Go to after it defines where the Sun is.
static PENDING_TRUTH: std::sync::Mutex<Vec<(u64, (f64, f64, f64))>> = std::sync::Mutex::new(Vec::new());

/// See `PENDING_TRUTH`.
pub fn set_sim_goto_error(sky: &SimSky, dra_deg: f64, ddec_deg: f64, px_per_deg: f64) {
    let mut l = PENDING_TRUTH.lock().unwrap_or_else(|e| e.into_inner());
    l.retain(|(id, _)| *id != sky.id());
    l.push((sky.id(), (dra_deg, ddec_deg, px_per_deg)));
}

/// As `set_sim_goto_error`, but the image of the Sun follows the picture's own axes (the simulated guide axes, `axis_dirs`), as a real mount's does: the
/// Sun `east` degrees east of where the mount points shows `-k * east` pixels along the primary axis, and the mount tells the app so
/// (`guide_sky_signs`), so a correction worked out from the guiding calibration lands the Sun where it should.
static ORIENTED: std::sync::Mutex<Vec<u64>> = std::sync::Mutex::new(Vec::new());

/// The simulated mounts of this sky say what their guide axes do on the sky (`guide_sky_signs`), without any pointing error.
pub fn set_sim_oriented(sky: &SimSky) {
    let mut l = ORIENTED.lock().unwrap_or_else(|e| e.into_inner());
    if !l.contains(&sky.id()) { l.push(sky.id()); }
}

/// See `ORIENTED`.
pub fn set_sim_goto_error_oriented(sky: &SimSky, dra_deg: f64, ddec_deg: f64, px_per_deg: f64) {
    set_sim_goto_error(sky, dra_deg, ddec_deg, px_per_deg);
    let mut l = ORIENTED.lock().unwrap_or_else(|e| e.into_inner());
    if !l.contains(&sky.id()) { l.push(sky.id()); }
}

/// Test hook: the simulated mounts of these skies say their declination guide command follows the pier side (`Mount::dec_guide_follows_pier`), as
/// the ZWO AM3 does. Call before the mount is connected.
static DEC_FOLLOWS_PIER: std::sync::Mutex<Vec<u64>> = std::sync::Mutex::new(Vec::new());

/// See `DEC_FOLLOWS_PIER`.
pub fn set_sim_dec_follows_pier(sky: &SimSky) {
    let mut l = DEC_FOLLOWS_PIER.lock().unwrap_or_else(|e| e.into_inner());
    if !l.contains(&sky.id()) { l.push(sky.id()); }
}

/// Test hook: how far past its meridian (minutes) a target must be for a simulated Go to to turn the telescope over, per sky. A target closer than that keeps
/// the pose the mount had, as the Sky-Watcher's counterweight rule does (`Mount::pier_pose`); `f64::INFINITY` is a mount that never turns over. Without it
/// a Go to to a target past its meridian (or within three seconds of it: the tracking crate's sidereal time and this one differ by less) turns the mount over. Call before the mount is connected or between Go tos.
static FLIP_MARGIN_MIN: std::sync::Mutex<Vec<(u64, f64)>> = std::sync::Mutex::new(Vec::new());

/// See `FLIP_MARGIN_MIN`.
pub fn set_sim_flip_margin_min(sky: &SimSky, minutes: f64) {
    let mut l = FLIP_MARGIN_MIN.lock().unwrap_or_else(|e| e.into_inner());
    l.retain(|(id, _)| *id != sky.id());
    l.push((sky.id(), minutes));
}

/// Test hook: the simulated mounts of these skies have no park of their own, so the box keeps it (the simulator has one by default, like a ZWO).
static NO_NATIVE_PARK: std::sync::Mutex<Vec<u64>> = std::sync::Mutex::new(Vec::new());

/// Makes the simulated mount of this `sky` one without a park of its own (call before it is connected).
pub fn set_sim_no_native_park(sky: &SimSky) {
    NO_NATIVE_PARK.lock().unwrap_or_else(|e| e.into_inner()).push(sky.id());
}

// ---- a simulated polar axis (PA-1, docs/project/deep-sky/polar-alignment-engine-plan.md) ----

/// What the simulated mount's polar axis is, for the polar alignment's closed-loop tests. While it is set (`set_sim_polar`) the simulated mount (1) really turns
/// when an axis is slewed (its position reading follows the slew at the commanded speed, in real time, and drifts at the sidereal rate while tracking is off),
/// and (2) looks along a direction that turns about an axis which is `alt_error_arcmin` too high and `az_error_arcmin` east of the pole the measurement aims at
/// (the TRUE pole; `aim_refracted_pole` makes it the refracted one, `/api/polar/measure`'s default), both as angles on the sky, plus what the "screws" have moved since (`screw_*`). The simulated plate solve
/// is computed from that geometry (`polar::simulated_fix` in the server), with `solve_noise_arcsec` of noise on each coordinate. The site is the one the
/// geometry is computed for. Process-global, like the other simulator hooks: a test that sets it holds the solve tests' lock.
#[derive(Copy, Clone, Debug, PartialEq, Default)]
pub struct SimPolar {
    pub alt_error_arcmin: f64,
    pub az_error_arcmin: f64,
    pub solve_noise_arcsec: f64,
    pub screw_alt_arcmin: f64,
    pub screw_az_arcmin: f64,
    pub latitude_deg: f64,
    pub longitude_east_deg: f64,
    /// The pole the errors above are measured from: the TRUE pole (the default, the engine plan's decision Q7) or, when set, the refracted one (what
    /// `/api/polar/measure` aims at by default).
    pub aim_refracted_pole: bool,
    /// Only the simulated mount of the sky with this id has the axis (a test, so mounts of other tests running side by side are left alone); `None`: every
    /// simulated mount (the server's, which has one).
    pub for_sky: Option<u64>,
}

static POLAR: std::sync::Mutex<Option<SimPolar>> = std::sync::Mutex::new(None);

/// Sets (or clears, with `None`) the simulated polar axis.
pub fn set_sim_polar(p: Option<SimPolar>) {
    *POLAR.lock().unwrap_or_else(|e| e.into_inner()) = p;
    if p.is_none() { *MOTION.lock().unwrap_or_else(|e| e.into_inner()) = None; }
}

/// The simulated polar axis, when there is one.
pub fn sim_polar() -> Option<SimPolar> { *POLAR.lock().unwrap_or_else(|e| e.into_inner()) }

/// One degree of the sidereal rate in hours of right ascension per second (15.041 arcseconds of sky a second).
const SIDEREAL_HOURS_PER_S: f64 = 360.985_647_366_29 / 86400.0 / 15.0;
const SIDEREAL_DEG_PER_S: f64 = 360.985_647_366_29 / 86400.0;

/// Where the simulated mount reads, and how it is moving, at an instant: so the simulated solve can ask for the position at ANY moment without the engine
/// having polled it.
#[derive(Copy, Clone, Debug)]
struct Motion { ra_hours: f64, dec_deg: f64, at: std::time::Instant, ra_rate_h_s: f64, dec_rate_deg_s: f64 }

static MOTION: std::sync::Mutex<Option<Motion>> = std::sync::Mutex::new(None);

/// The position the simulated mount reads now (RA hours of date, Dec degrees), extrapolated from its last known motion. `None` without a simulated polar
/// axis or before the mount has said where it is.
pub fn sim_mount_reading() -> Option<(f64, f64)> {
    sim_polar()?;
    let m = (*MOTION.lock().unwrap_or_else(|e| e.into_inner()))?;
    Some(extrapolate(&m, m.at.elapsed().as_secs_f64()))
}

fn extrapolate(m: &Motion, dt: f64) -> (f64, f64) {
    ((m.ra_hours + m.ra_rate_h_s * dt).rem_euclid(24.0), (m.dec_deg + m.dec_rate_deg_s * dt).clamp(-90.0, 90.0))
}

/// A simulated mount's own site and clock: `time_offset_s` is the mount's clock minus the real one.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct SimClock {
    pub time_offset_s: i64,
    pub latitude_deg: Option<f64>,
    pub longitude_east_deg: Option<f64>,
}

/// Makes the simulated mount hold `clock` from now on (so the Aim tab and the tests can exercise "the mount's time or place differs").
pub fn set_sim_clock(clock: SimClock) {
    *PENDING_CLOCK.lock().unwrap_or_else(|e| e.into_inner()) = Some(clock);
}

/// Test hook: the simulated mounts of these skies are alt-az ones. `SKYCTL_SIM_MOUNT_ALTAZ=1` does the same for every simulated mount of the
/// server; `SKYCTL_SIM_ALTAZ_BACKLASH_PX` sets the altitude gears' play (15 px).
static ALT_AZ: std::sync::Mutex<Vec<u64>> = std::sync::Mutex::new(Vec::new());

/// Makes the simulated mount of this `sky` an alt-az one (call before it is connected).
pub fn set_sim_alt_az(sky: &SimSky) {
    ALT_AZ.lock().unwrap_or_else(|e| e.into_inner()).push(sky.id());
}

const SIM_ALTAZ_BACKLASH_PX: f64 = 15.0;

/// Test hook: the simulated mounts of these skies answer as one that takes no guide pulses and keeps its rate to its hand control.
static TRACKING_ONLY: std::sync::Mutex<Vec<u64>> = std::sync::Mutex::new(Vec::new());

/// See `TRACKING_ONLY`.
pub fn set_sim_tracking_only(sky: &SimSky) {
    TRACKING_ONLY.lock().unwrap_or_else(|e| e.into_inner()).push(sky.id());
}

pub struct SimMount {
    /// In alt-az mode: the altitude gears' play in pixels. None: equatorial.
    alt_az: Option<f64>,
    clock: SimClock,
    sky: SimSky,
    tracking: bool,
    guide: [f64; 2],
    slew: [f64; 2],
    /// A simulated GoTo keeps the mount "slewing" until this moment.
    goto_until: Option<std::time::Instant>,
    /// Where the simulated mount believes it points (RA hours, Dec degrees).
    pointing: (f64, f64),
    /// At the home position (after `go_home`, until it moves again).
    at_home: bool,
    /// Where the Sun is on the sky (RA hours, Dec degrees) and the picture's pixels to the degree, once `set_sim_goto_error` was used.
    truth: Option<((f64, f64), f64)>,
    /// The simulated park: parking until that moment, then parked.
    parked_from: Option<std::time::Instant>,
    /// The pose of the telescope (`Mount::pier_pose`): `-1` before the meridian, `1` after a Go to that turned it over.
    pose: Option<i8>,
    /// The last moment `pointing` was brought up to date with the slew (with a simulated polar axis).
    advanced_at: std::time::Instant,
}

impl SimMount {
    /// The sky's clock in whole seconds: the system clock, or in a test that fixed its sky's clock (`SimSky::set_clock_offset_s`) the instant it chose.
    fn sky_unix(&self) -> i64 { now_unix() + self.sky.clock_offset_s().round() as i64 }

    pub fn new(sky: SimSky) -> Self {
        // a newly connected simulated mount finds the simulated Sun at the frame centre: the shared sky drifts 15 px/s while nothing tracks,
        // so after a slow stretch (a long wait, a loaded CI runner) the Sun would otherwise be out of the frame for whatever runs next
        sky.recentre();
        let alt_az = (std::env::var("SKYCTL_SIM_MOUNT_ALTAZ").is_ok_and(|v| v == "1") || ALT_AZ.lock().unwrap_or_else(|e| e.into_inner()).contains(&sky.id()))
            .then(|| std::env::var("SKYCTL_SIM_ALTAZ_BACKLASH_PX").ok().and_then(|v| v.parse().ok()).unwrap_or(SIM_ALTAZ_BACKLASH_PX));
        sky.set_alt_az(None);
        SimMount { alt_az, clock: SimClock::default(), sky, tracking: false, guide: [0.0; 2], slew: [0.0; 2], goto_until: None, pointing: (15.8, -19.9), at_home: false, truth: None, parked_from: None, pose: None, advanced_at: std::time::Instant::now() }
    }
    /// In alt-az mode, puts the axes of the sky as they are where the mount points now: without a site (none sent yet) the gain is 1 and the
    /// altitude axis does not move.
    fn apply_alt_az(&self) {
        let Some(backlash_px) = self.alt_az else { return };
        let (mut primary_gain, mut secondary_track) = (1.0, 0.0);
        if let (Some(lat), Some(lon)) = (self.clock.latitude_deg, self.clock.longitude_east_deg) {
            let (alt, az) = sim_alt_az(self.pointing, (self.sky_unix() + self.clock.time_offset_s) as f64, lat, lon);
            primary_gain = alt.to_radians().cos().max(0.05);
            secondary_track = lat.to_radians().cos() * az.to_radians().sin(); // how fast the altitude rises, in sidereal rates: falling past the meridian
        }
        self.sky.set_alt_az(Some(skyctl_core::sim::SimAltAz { primary_gain, secondary_track, backlash_px }));
    }
    /// The pose a Go to to this right ascension ends in: before the meridian the first, past it the other, unless the target is within the flip margin of the
    /// sky's hook (`set_sim_flip_margin_min`; three seconds before the meridian without it), where the pose it had is kept. Without a site the mount cannot tell and keeps what it had.
    fn choose_pose(&mut self, ra_hours: f64) {
        if let Some(p) = self.pose_for(ra_hours) { self.pose = Some(p); }
    }
    /// The pose a Go to to this right ascension would end in (`choose_pose` without the change); `None` without a site.
    fn pose_for(&self, ra_hours: f64) -> Option<i8> {
        let lon = self.clock.longitude_east_deg?;
        let unix = (self.sky_unix() + self.clock.time_offset_s) as f64;
        let gmst_h = (280.460_618_37 + 360.985_647_366_29 * (unix / 86400.0 + 2_440_587.5 - 2_451_545.0)) / 15.0;
        let ha = ((gmst_h + lon / 15.0 - ra_hours + 12.0).rem_euclid(24.0)) - 12.0;
        let margin = self.flip_margin().unwrap_or(-0.05);
        let past_min = ha * 60.0;
        Some(if past_min < -0.05 { -1 } else if past_min > margin { 1 } else { self.pose.unwrap_or(-1) })
    }
    /// The flip margin of this sky's hook (`set_sim_flip_margin_min`), if it has one.
    fn flip_margin(&self) -> Option<f64> {
        FLIP_MARGIN_MIN.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(id, _)| *id == self.sky.id()).map(|(_, m)| *m)
    }
    fn take_hook(&mut self) {
        if let Some(c) = PENDING_CLOCK.lock().unwrap_or_else(|e| e.into_inner()).take() {
            self.clock = c;
        }
    }
    /// With a simulated polar axis the position reading follows the slew (primary: right ascension, east is positive; secondary: declination) and, while
    /// tracking is off, drifts at the sidereal rate; without one it stays as it was (what the other tests expect).
    fn has_polar(&self) -> bool { sim_polar().is_some_and(|p| p.for_sky.is_none_or(|id| id == self.sky.id())) }
    fn advance_by(&mut self, dt: f64) {
        if !self.has_polar() { return; }
        let (dra, ddec) = self.rates();
        self.pointing = ((self.pointing.0 + dra * dt).rem_euclid(24.0), (self.pointing.1 + ddec * dt).clamp(-90.0, 90.0));
    }
    fn rates(&self) -> (f64, f64) {
        (self.slew[0] * SIDEREAL_HOURS_PER_S + if self.tracking { 0.0 } else { SIDEREAL_HOURS_PER_S }, self.slew[1] * SIDEREAL_DEG_PER_S)
    }
    /// Brings the reading up to date and tells the solve where the mount is and how it moves. Call before any change of the slew or of tracking.
    fn advance(&mut self) {
        let now = std::time::Instant::now();
        let dt = now.duration_since(self.advanced_at).as_secs_f64();
        self.advanced_at = now;
        self.advance_by(dt);
        self.publish_motion();
    }
    fn publish_motion(&self) {
        if !self.has_polar() { return; }
        let (ra_rate_h_s, dec_rate_deg_s) = self.rates();
        *MOTION.lock().unwrap_or_else(|e| e.into_inner()) = Some(Motion { ra_hours: self.pointing.0, dec_deg: self.pointing.1, at: self.advanced_at, ra_rate_h_s, dec_rate_deg_s });
    }
    fn push(&self) {
        self.sky.set_axis_rates(self.guide[0] + self.slew[0], self.guide[1] + self.slew[1]);
    }
}

/// Like the real drivers, which stop the mount when they are dropped (the engine detaches the mount on a panic and on a clean stop).
impl Drop for SimMount {
    fn drop(&mut self) { let _ = Mount::stop(self); }
}

impl Mount for SimMount {
    fn info(&self) -> String { "Simulated mount".into() }

    fn state(&mut self) -> Result<MountState> {
        self.apply_alt_az();
        Ok(MountState { tracking: Some(self.tracking), slewing: Some(self.goto_until.is_some_and(|t| std::time::Instant::now() < t)), at_home: Some(self.at_home && !self.goto_until.is_some_and(|t| std::time::Instant::now() < t)), park: Some(match self.parked_from { None => ParkState::Unparked, Some(t) if std::time::Instant::now() < t => ParkState::Parking, Some(_) => ParkState::Parked }), alt_az: Some(self.alt_az.is_some()) })
    }

    fn can_set_site_time(&self) -> bool { true }

    fn native_park(&self) -> Option<NativePark> {
        (!NO_NATIVE_PARK.lock().unwrap_or_else(|e| e.into_inner()).contains(&self.sky.id())).then_some(NativePark { starts_from_home: true })
    }

    fn park(&mut self) -> Result<()> {
        self.stop()?;
        self.set_tracking(false)?;
        self.parked_from = Some(std::time::Instant::now() + std::time::Duration::from_secs(2));
        Ok(())
    }

    fn unpark(&mut self) -> Result<()> {
        self.parked_from = None;
        Ok(())
    }

    fn set_park_position(&mut self) -> Result<()> { Ok(()) }

    fn set_site_time(&mut self, st: &SiteTime) -> Result<()> {
        self.take_hook();
        self.clock = SimClock { time_offset_s: st.unix_secs - self.sky_unix(), latitude_deg: Some(st.latitude_deg), longitude_east_deg: Some(st.longitude_east_deg) };
        Ok(())
    }

    fn read_site_time(&mut self) -> Result<Option<MountSiteTime>> {
        self.take_hook();
        Ok(Some(MountSiteTime { latitude_deg: self.clock.latitude_deg, longitude_east_deg: self.clock.longitude_east_deg, unix_secs: Some(self.sky_unix() + self.clock.time_offset_s), utc_offset_minutes: Some(0) }))
    }

    fn equatorial(&mut self) -> Result<Option<(f64, f64)>> {
        self.advance();
        if let Some(p) = take_pending(&PENDING_POINTING, &self.sky) { self.pointing = p; self.publish_motion(); }
        Ok(Some(self.pointing))
    }

    /// A sync moves nothing: where the mount says it points becomes the given position.
    fn sync_equatorial(&mut self, ra: f64, dec: f64) -> Result<()> {
        self.advance();
        self.pointing = (ra, dec);
        self.publish_motion();
        Ok(())
    }

    fn can_sync(&self) -> bool { true }

    fn pier_pose(&self) -> Option<i8> { self.pose }

    /// Only for a sky with a flip margin (`set_sim_flip_margin_min`, the Sky-Watcher's case): whether a Go to there would turn the telescope over. The simulated mount
    /// of any other sky says nothing (its pages show the distance on the sky, as before), and it turns over at the meridian anyway. The axis turns are not simulated.
    fn goto_preview(&self, ra_hours: f64, _dec_deg: f64) -> Option<skyctl_core::GotoPreview> {
        self.flip_margin()?;
        let (now, then) = (self.pose?, self.pose_for(ra_hours)?);
        Some(skyctl_core::GotoPreview { ra_axis_deg: 0.0, dec_axis_deg: 0.0, flip: now != then })
    }

    fn guide_refused(&self) -> bool { TRACKING_ONLY.lock().unwrap_or_else(|e| e.into_inner()).contains(&self.sky.id()) }

    fn tracking_rate_on_hand_control(&self) -> bool { self.guide_refused() }

    fn dec_guide_follows_pier(&self) -> bool { DEC_FOLLOWS_PIER.lock().unwrap_or_else(|e| e.into_inner()).contains(&self.sky.id()) }

    fn guide_sky_signs(&self) -> Option<(f64, f64)> { (self.alt_az.is_none() && ORIENTED.lock().unwrap_or_else(|e| e.into_inner()).contains(&self.sky.id())).then_some((1.0, 1.0)) }

    fn goto_equatorial(&mut self, ra: f64, dec: f64) -> Result<()> {
        self.advance();
        let (sr, sd) = take_pending(&PENDING_SHORTFALL, &self.sky).unwrap_or((0.0, 0.0));
        self.pointing = (ra + sr, dec + sd);
        if let Some((de, dn, k)) = take_truth(&self.sky) {
            self.truth = Some(((ra + de / (15.0 * dec.to_radians().cos().abs().max(0.05)), dec + dn), k));
        }
        if let Some(((tra, tdec), k)) = self.truth {
            // the image of the Sun: its distance from where the mount points, east and north on the sky, as x and y
            let (px, py) = (self.pointing.0, self.pointing.1);
            let (e, n) = ((tra - px) * 15.0 * tdec.to_radians().cos(), tdec - py);
            let (dx, dy) = if ORIENTED.lock().unwrap_or_else(|x| x.into_inner()).contains(&self.sky.id()) {
                let (p, q) = skyctl_core::sim::axis_dirs();
                (-k * (e * p.x + n * q.x), -k * (e * p.y + n * q.y))
            } else { (e * k, n * k) };
            self.sky.recentre();
            self.sky.nudge(skyctl_core::Vec2::new(dx, dy));
        }
        self.choose_pose(ra);
        self.at_home = false;
        self.goto_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(3));
        self.publish_motion();
        self.set_tracking(false)
    }

    fn go_home(&mut self) -> Result<()> {
        self.stop()?;
        self.goto_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(2)); // it takes a moment to get there
        self.at_home = true;
        self.set_tracking(false) // like the real mount, it does not track at home
    }

    fn set_tracking(&mut self, enabled: bool) -> Result<()> {
        self.advance();
        if enabled { self.at_home = false; }
        self.tracking = enabled;
        self.sky.set_tracking(enabled);
        self.publish_motion(); // the new drift rate: the solve extrapolates with it
        Ok(())
    }

    fn set_tracking_rate(&mut self, _rate: TrackingRate) -> Result<()> { Ok(()) }

    fn guide(&mut self, a1: RadPerSec, a2: RadPerSec) -> Result<()> {
        if !(a1.is_zero() && a2.is_zero()) && !self.tracking {
            return Err(skyctl_core::Error::Mount("cannot guide when tracking is disabled".into()));
        }
        self.guide = [a1.0 / SIDEREAL_RATE.0, a2.0 / SIDEREAL_RATE.0];
        self.push();
        Ok(())
    }

    /// Exact: the image moves by the guide speed times the length, at once (no clock, no stop to arrive late).
    fn pulse_guide(&mut self, axis1_ms: i32, axis2_ms: i32, rate: RadPerSec) -> Result<()> {
        if (axis1_ms != 0 || axis2_ms != 0) && !self.tracking {
            return Err(skyctl_core::Error::Mount("cannot guide when tracking is disabled".into()));
        }
        let m = rate.0.abs() / SIDEREAL_RATE.0;
        self.sky.pulse(m * axis1_ms as f64 / 1000.0, m * axis2_ms as f64 / 1000.0);
        Ok(())
    }

    fn slew(&mut self, axis: Axis, speed: SlewSpeed) -> Result<()> {
        let mult = match speed {
            SlewSpeed::Specific(s) => s.0 / SIDEREAL_RATE.0,
            SlewSpeed::Max(p) => if p { 1440.0 } else { -1440.0 },
        };
        self.advance();
        match axis { Axis::Primary => self.slew[0] = mult, Axis::Secondary => self.slew[1] = mult }
        self.publish_motion();
        self.push();
        Ok(())
    }

    fn slewing_speed_supported(&self, _speed: RadPerSec) -> bool { true }

    /// Only while a simulated polar axis is on (`PUT /api/debug/sim-polar`, the test hook of the polar alignment run): the run turns the axis at a slow speed
    /// the driver must name, and a mount that names none is refused. Everywhere else the simulator states none, as before.
    fn slew_speeds(&self) -> Vec<f64> { if sim_polar().is_some() { vec![1.0, 8.0, 60.0, 256.0, 720.0] } else { Vec::new() } }

    fn stop(&mut self) -> Result<()> {
        if self.parked_from.is_some_and(|t| std::time::Instant::now() < t) { self.parked_from = None; } // a park under way is given up
        self.advance();
        self.guide = [0.0; 2];
        self.slew = [0.0; 2];
        self.publish_motion();
        self.push();
        Ok(())
    }
}

fn take_truth(sky: &SimSky) -> Option<(f64, f64, f64)> {
    let mut l = PENDING_TRUTH.lock().unwrap_or_else(|e| e.into_inner());
    let i = l.iter().position(|(id, _)| *id == sky.id())?;
    Some(l.remove(i).1)
}

/// (altitude, azimuth from north through east), degrees, of (RA hours, Dec degrees): the simulator needs no more than a tenth of a degree.
fn sim_alt_az(pos: (f64, f64), unix: f64, latitude_deg: f64, longitude_east_deg: f64) -> (f64, f64) {
    let gmst_deg = 280.460_618_37 + 360.985_647_366_29 * (unix / 86400.0 + 2_440_587.5 - 2_451_545.0);
    let ha = (gmst_deg + longitude_east_deg - pos.0 * 15.0).to_radians();
    let (dec, lat) = (pos.1.to_radians(), latitude_deg.to_radians());
    let alt = (lat.sin() * dec.sin() + lat.cos() * dec.cos() * ha.cos()).clamp(-1.0, 1.0).asin();
    let az = (-dec.cos() * ha.sin()).atan2(dec.sin() * lat.cos() - dec.cos() * lat.sin() * ha.cos());
    (alt.to_degrees(), az.to_degrees().rem_euclid(360.0))
}

fn now_unix() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `Mount::pier_pose` of the simulated mount: the first pose before the meridian, the other one after a Go to past it, and the first one kept by a Go
    /// that is within the sky's flip margin (a Sky-Watcher's counterweight rule, `set_sim_flip_margin_min`).
    #[test]
    fn the_pose_turns_over_past_the_meridian_unless_the_flip_margin_keeps_it() {
        let lst_h = |m: &SimMount| {
            let unix = (m.sky_unix() + m.clock.time_offset_s) as f64;
            ((280.460_618_37 + 360.985_647_366_29 * (unix / 86400.0 + 2_440_587.5 - 2_451_545.0) + m.clock.longitude_east_deg.unwrap()) / 15.0).rem_euclid(24.0)
        };
        for (margin, want_after) in [(None, 1i8), (Some(15.0), -1)] {
            let sky = SimSky::default();
            if let Some(m) = margin { set_sim_flip_margin_min(&sky, m) }
            let mut m = SimMount::new(sky);
            assert_eq!(m.pier_pose(), None, "no Go to yet");
            m.set_site_time(&SiteTime { latitude_deg: 40.0, longitude_east_deg: 10.0, unix_secs: now_unix(), utc_offset_minutes: 0 }).unwrap();
            m.goto_equatorial((lst_h(&m) + 1.0).rem_euclid(24.0), 20.0).unwrap();
            assert_eq!(m.pier_pose(), Some(-1), "an hour before the meridian");
            m.goto_equatorial((lst_h(&m) - 5.0 / 60.0).rem_euclid(24.0), 20.0).unwrap();
            assert_eq!(m.pier_pose(), Some(want_after), "five minutes past it, margin {margin:?}");
            m.goto_equatorial((lst_h(&m) - 1.0).rem_euclid(24.0), 20.0).unwrap();
            assert_eq!(m.pier_pose(), Some(1), "an hour past it the mount turns over whatever the margin");
        }
    }

    /// The preview of a Go to (only for a sky with a flip margin): says whether the telescope would turn over, without moving it.
    #[test]
    fn a_sky_with_a_flip_margin_previews_whether_a_go_to_would_turn_the_telescope_over() {
        let lst_h = |m: &SimMount| {
            let unix = (m.sky_unix() + m.clock.time_offset_s) as f64;
            ((280.460_618_37 + 360.985_647_366_29 * (unix / 86400.0 + 2_440_587.5 - 2_451_545.0) + m.clock.longitude_east_deg.unwrap()) / 15.0).rem_euclid(24.0)
        };
        let sky = SimSky::default();
        set_sim_flip_margin_min(&sky, 15.0);
        let mut m = SimMount::new(sky);
        m.set_site_time(&SiteTime { latitude_deg: 40.0, longitude_east_deg: 10.0, unix_secs: now_unix(), utc_offset_minutes: 0 }).unwrap();
        assert_eq!(m.goto_preview(1.0, 20.0), None, "no pose yet: nothing to compare with");
        m.goto_equatorial((lst_h(&m) + 1.0).rem_euclid(24.0), 20.0).unwrap();
        let at = |m: &SimMount, minutes_past: f64| m.goto_preview((lst_h(m) - minutes_past / 60.0).rem_euclid(24.0), 20.0).map(|p| p.flip);
        assert_eq!(at(&m, -30.0), Some(false), "before the meridian");
        assert_eq!(at(&m, 5.0), Some(false), "inside the margin");
        assert_eq!(at(&m, 20.0), Some(true), "past it");
        assert_eq!(m.pier_pose(), Some(-1), "a preview moves nothing");
        // a sky without the hook says nothing
        let mut plain = SimMount::new(SimSky::default());
        plain.set_site_time(&SiteTime { latitude_deg: 40.0, longitude_east_deg: 10.0, unix_secs: now_unix(), utc_offset_minutes: 0 }).unwrap();
        plain.goto_equatorial((lst_h(&plain) + 1.0).rem_euclid(24.0), 20.0).unwrap();
        assert_eq!(plain.goto_preview(1.0, 20.0), None);
    }

    #[test]
    fn a_timed_pulse_moves_the_image_by_exactly_rate_times_length() {
        let sky = SimSky::default();
        let mut m = SimMount::new(sky.clone());
        assert!(m.pulse_guide(1000, 0, RadPerSec(0.5 * SIDEREAL_RATE.0)).is_err(), "needs tracking");
        m.set_tracking(true).unwrap();
        let moved = |m: &mut SimMount, a: i32, b: i32| {
            let o0 = sky.offset();
            m.pulse_guide(a, b, RadPerSec(0.5 * SIDEREAL_RATE.0)).unwrap();
            let o1 = sky.offset();
            ((o1.x - o0.x), (o1.y - o0.y))
        };
        let (x1, y1) = moved(&mut m, 1000, 0);
        let (x2, y2) = moved(&mut m, 2000, 0);
        let (xr, yr) = moved(&mut m, -1000, 0);
        assert!(x1.hypot(y1) > 0.1, "it moved");
        assert!((x2.hypot(y2) / x1.hypot(y1) - 2.0).abs() < 0.01, "twice as long, twice as far");
        assert!((xr + x1).abs() < 0.01 * x1.abs().max(y1.abs()) + 1e-6 && (yr + y1).abs() < 0.01 * x1.abs().max(y1.abs()) + 1e-6, "the sign is the direction");
        let (x0, y0) = moved(&mut m, 0, 0);
        assert!(x0.abs() < 1e-3 && y0.abs() < 1e-3, "0 ms moves nothing");
    }

    #[test]
    fn the_hook_sets_what_the_simulated_mount_reports_and_a_sync_corrects_it() {
        let mut m = SimMount::new(SimSky::default());
        set_sim_clock(SimClock { time_offset_s: 180, latitude_deg: Some(10.0), longitude_east_deg: Some(-80.0) });
        let r = m.read_site_time().unwrap().unwrap();
        assert!((r.unix_secs.unwrap() - now_unix() - 180).abs() <= 1);
        assert_eq!((r.latitude_deg, r.longitude_east_deg), (Some(10.0), Some(-80.0)));
        m.set_site_time(&SiteTime { latitude_deg: 40.0, longitude_east_deg: -105.0, unix_secs: now_unix(), utc_offset_minutes: 0 }).unwrap();
        let r = m.read_site_time().unwrap().unwrap();
        assert!((r.unix_secs.unwrap() - now_unix()).abs() <= 1);
        assert_eq!((r.latitude_deg, r.longitude_east_deg), (Some(40.0), Some(-105.0)));
    }

    /// The tests that set the simulated polar axis share the process-global hook.
    static POLAR_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn with_a_polar_axis_a_slew_turns_the_reading_and_without_one_nothing_moves() {
        let _g = POLAR_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        set_sim_polar(None);
        let mut m = SimMount::new(SimSky::default());
        m.sync_equatorial(5.0, 20.0).unwrap();
        m.set_tracking(true).unwrap();
        m.slew(Axis::Primary, SlewSpeed::Specific(RadPerSec(60.0 * SIDEREAL_RATE.0))).unwrap();
        m.advance_by(100.0);
        assert_eq!(m.equatorial().unwrap(), Some((5.0, 20.0)), "no simulated axis: the old behaviour, the reading does not follow the slew");
        set_sim_polar(Some(SimPolar::default()));
        m.stop().unwrap();
        m.set_tracking(true).unwrap();
        m.sync_equatorial(5.0, 20.0).unwrap();
        m.slew(Axis::Primary, SlewSpeed::Specific(RadPerSec(60.0 * SIDEREAL_RATE.0))).unwrap();
        // 30 degrees at 60x takes 119.7 s (the engine plan's number for an AM3): 100 s of it, in one step, is 25.06 degrees = 1.671 hours
        m.advance_by(100.0);
        let (ra, dec) = m.pointing;
        assert!((ra - 5.0 - 60.0 * SIDEREAL_HOURS_PER_S * 100.0).abs() < 1e-9 && (ra - 5.0 - 1.6713).abs() < 1e-3, "{ra}");
        assert_eq!(dec, 20.0, "the declination is not touched");
        // not tracking: the reading drifts east at the sidereal rate (the axis stands still on the ground)
        m.stop().unwrap();
        m.set_tracking(false).unwrap();
        let before = m.pointing.0;
        m.advance_by(3600.0);
        assert!((m.pointing.0 - before - SIDEREAL_HOURS_PER_S * 3600.0).abs() < 1e-9);
        set_sim_polar(None);
    }

    /// A solve made between a change of tracking and the next position read must not carry on with the old drift (15 arcseconds a second).
    #[test]
    fn a_change_of_tracking_changes_the_rate_the_solve_extrapolates_with_at_once() {
        let _g = POLAR_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        set_sim_polar(Some(SimPolar::default()));
        let mut m = SimMount::new(SimSky::default());
        m.set_tracking(false).unwrap();
        assert!((MOTION.lock().unwrap().unwrap().ra_rate_h_s - SIDEREAL_HOURS_PER_S).abs() < 1e-12);
        m.set_tracking(true).unwrap();
        assert_eq!(MOTION.lock().unwrap().unwrap().ra_rate_h_s, 0.0);
        set_sim_polar(None);
    }

    #[test]
    fn the_solve_can_ask_where_the_mount_is_at_any_moment() {
        let _g = POLAR_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(sim_mount_reading(), None);
        set_sim_polar(Some(SimPolar::default()));
        let mut m = SimMount::new(SimSky::default());
        m.set_tracking(true).unwrap();
        m.sync_equatorial(7.0, -10.0).unwrap();
        assert_eq!(sim_mount_reading().map(|r| (r.0.round(), r.1)), Some((7.0, -10.0)));
        m.slew(Axis::Primary, SlewSpeed::Specific(RadPerSec(256.0 * SIDEREAL_RATE.0))).unwrap();
        let motion = MOTION.lock().unwrap().unwrap();
        assert!((motion.ra_rate_h_s - 256.0 * SIDEREAL_HOURS_PER_S).abs() < 1e-12, "the rate the solve extrapolates with");
        let (ra, _) = extrapolate(&motion, 28.05);
        assert!((ra - 7.0 - 2.0).abs() < 1e-3, "30 degrees at 256x takes 28 s: {ra}");
        set_sim_polar(None);
        assert_eq!(sim_mount_reading(), None);
    }
}
