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

/// See `ORIENTED`.
pub fn set_sim_goto_error_oriented(sky: &SimSky, dra_deg: f64, ddec_deg: f64, px_per_deg: f64) {
    set_sim_goto_error(sky, dra_deg, ddec_deg, px_per_deg);
    let mut l = ORIENTED.lock().unwrap_or_else(|e| e.into_inner());
    if !l.contains(&sky.id()) { l.push(sky.id()); }
}

/// Test hook: the simulated mounts of these skies have no park of their own, so the box keeps it (the simulator has one by default, like a ZWO).
static NO_NATIVE_PARK: std::sync::Mutex<Vec<u64>> = std::sync::Mutex::new(Vec::new());

/// Makes the simulated mount of this `sky` one without a park of its own (call before it is connected).
pub fn set_sim_no_native_park(sky: &SimSky) {
    NO_NATIVE_PARK.lock().unwrap_or_else(|e| e.into_inner()).push(sky.id());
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

pub struct SimMount {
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
}

impl SimMount {
    /// The sky's clock in whole seconds: the system clock, or in a test that fixed its sky's clock (`SimSky::set_clock_offset_s`) the instant it chose.
    fn sky_unix(&self) -> i64 { now_unix() + self.sky.clock_offset_s().round() as i64 }

    pub fn new(sky: SimSky) -> Self {
        // a newly connected simulated mount finds the simulated Sun at the frame centre: the shared sky drifts 15 px/s while nothing tracks,
        // so after a slow stretch (a long wait, a loaded CI runner) the Sun would otherwise be out of the frame for whatever runs next
        sky.recentre();
        SimMount { clock: SimClock::default(), sky, tracking: false, guide: [0.0; 2], slew: [0.0; 2], goto_until: None, pointing: (15.8, -19.9), at_home: false, truth: None, parked_from: None }
    }
    fn take_hook(&mut self) {
        if let Some(c) = PENDING_CLOCK.lock().unwrap_or_else(|e| e.into_inner()).take() {
            self.clock = c;
        }
    }
    fn push(&self) {
        self.sky.set_axis_rates(self.guide[0] + self.slew[0], self.guide[1] + self.slew[1]);
    }
}

impl Mount for SimMount {
    fn info(&self) -> String { "Simulated mount".into() }

    fn state(&mut self) -> Result<MountState> {
        Ok(MountState { tracking: Some(self.tracking), slewing: Some(self.goto_until.is_some_and(|t| std::time::Instant::now() < t)), at_home: Some(self.at_home && !self.goto_until.is_some_and(|t| std::time::Instant::now() < t)), park: Some(match self.parked_from { None => ParkState::Unparked, Some(t) if std::time::Instant::now() < t => ParkState::Parking, Some(_) => ParkState::Parked }), alt_az: Some(false) })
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
        if let Some(p) = take_pending(&PENDING_POINTING, &self.sky) { self.pointing = p; }
        Ok(Some(self.pointing))
    }

    /// A sync moves nothing: where the mount says it points becomes the given position.
    fn sync_equatorial(&mut self, ra: f64, dec: f64) -> Result<()> {
        self.pointing = (ra, dec);
        Ok(())
    }

    fn can_sync(&self) -> bool { true }

    fn guide_sky_signs(&self) -> Option<(f64, f64)> { ORIENTED.lock().unwrap_or_else(|e| e.into_inner()).contains(&self.sky.id()).then_some((1.0, 1.0)) }

    fn goto_equatorial(&mut self, ra: f64, dec: f64) -> Result<()> {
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
        self.at_home = false;
        self.goto_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(3));
        self.set_tracking(false)
    }

    fn go_home(&mut self) -> Result<()> {
        self.stop()?;
        self.goto_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(2)); // it takes a moment to get there
        self.at_home = true;
        self.set_tracking(false) // like the real mount, it does not track at home
    }

    fn set_tracking(&mut self, enabled: bool) -> Result<()> {
        if enabled { self.at_home = false; }
        self.tracking = enabled;
        self.sky.set_tracking(enabled);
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
        match axis { Axis::Primary => self.slew[0] = mult, Axis::Secondary => self.slew[1] = mult }
        self.push();
        Ok(())
    }

    fn slewing_speed_supported(&self, _speed: RadPerSec) -> bool { true }

    fn stop(&mut self) -> Result<()> {
        if self.parked_from.is_some_and(|t| std::time::Instant::now() < t) { self.parked_from = None; } // a park under way is given up
        self.guide = [0.0; 2];
        self.slew = [0.0; 2];
        self.push();
        Ok(())
    }
}

fn take_truth(sky: &SimSky) -> Option<(f64, f64, f64)> {
    let mut l = PENDING_TRUTH.lock().unwrap_or_else(|e| e.into_inner());
    let i = l.iter().position(|(id, _)| *id == sky.id())?;
    Some(l.remove(i).1)
}

fn now_unix() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
