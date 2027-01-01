//! `MountPort` (plan section 3.4): the only code of the engine that calls a method of the mount. PR 20a: the reads, as methods on `MountUnit`.
//! PR 20b: the moves and the reads held across a move, through `MountPort`, a handle on the open mount that has the mount's methods by
//! the same names and signatures (`self.mnt.mount.port()` where the engine had `self.mnt.mount.as_mut()`), so that a function keeps
//! its calls, their order and their arguments. `MountReader` is the same for the getters of the status literal.
//!
//! It is an `impl` on `Mounted`, which owns the handle (`self.mnt.mount`), so a read borrows the handle and nothing else of the engine. Every method is the
//! call the engine made before, on the same handle, with an owned result: `None` is "no mount connected" (the callers keep their own
//! wording of that error). In-thread, no new thread, the same calls in the same order: the mount trace does not change.
use super::*;

/// The error of a mount call (the one the drivers return).
pub(super) type MountError = Error;

impl Mounted {
    pub(super) fn connected(&self) -> bool { self.h.is_some() }
    pub(super) fn info(&self) -> Option<String> { self.h.as_ref().map(|m| m.info()) }
    pub(super) fn link(&self) -> Option<skyctl_core::LinkInfo> { self.h.as_ref().and_then(|m| m.link()) }
    pub(super) fn raw_flags(&self) -> Option<String> { self.h.as_ref().and_then(|m| m.raw_flags()) }
    pub(super) fn can_sync(&self) -> Option<bool> { self.h.as_ref().map(|m| m.can_sync()) }
    pub(super) fn can_set_site_time(&self) -> bool { self.h.as_ref().is_some_and(|m| m.can_set_site_time()) }
    pub(super) fn native_park(&self) -> Option<skyctl_core::NativePark> { self.h.as_ref().and_then(|m| m.native_park()) }
    pub(super) fn guide_sky_signs(&self) -> Option<(f64, f64)> { self.h.as_ref().and_then(|m| m.guide_sky_signs()) }
    pub(super) fn guide_refused(&self) -> bool { self.h.as_ref().is_some_and(|m| m.guide_refused()) }
    pub(super) fn goto_preview(&self, ra_hours: f64, dec_deg: f64) -> Option<skyctl_core::GotoPreview> { self.h.as_ref().and_then(|m| m.goto_preview(ra_hours, dec_deg)) }
    pub(super) fn tracking_rate_on_hand_control(&self) -> bool { self.h.as_ref().is_some_and(|m| m.tracking_rate_on_hand_control()) }
    pub(super) fn site_time_locked(&self) -> bool { self.h.as_ref().is_some_and(|m| m.site_time_locked()) }
    pub(super) fn dec_guide_follows_pier(&self) -> bool { self.h.as_ref().is_some_and(|m| m.dec_guide_follows_pier()) }
    pub(super) fn position_starts_at_power_on(&self) -> bool { self.h.as_ref().is_some_and(|m| m.position_starts_at_power_on()) }
    /// What the mount says it is doing now (`None`: no mount).
    pub(super) fn state(&mut self) -> Option<Result<MountState, MountError>> { self.h.as_mut().map(|m| m.state()) }
    /// Where the mount says it points, RA hours and Dec degrees of date (`Ok(None)`: it does not report it).
    pub(super) fn equatorial(&mut self) -> Option<Result<Option<(f64, f64)>, MountError>> { self.h.as_mut().map(|m| m.equatorial()) }
    /// The same, as the engine uses it where a failed read is the same as no position.
    pub(super) fn equatorial_ok(&mut self) -> Option<(f64, f64)> { self.h.as_mut().and_then(|m| m.equatorial().ok().flatten()) }
    pub(super) fn tracking_rate(&mut self) -> Option<Result<Option<TrackingRate>, MountError>> { self.h.as_mut().map(|m| m.tracking_rate()) }
    pub(super) fn why_not_tracking(&mut self) -> Option<String> { self.h.as_mut().and_then(|m| m.why_not_tracking()) }
    pub(super) fn read_site_time(&mut self) -> Option<Result<Option<skyctl_core::MountSiteTime>, MountError>> { self.h.as_mut().map(|m| m.read_site_time()) }
    /// A raw query (the debug route).
    pub(super) fn can_speed_test(&self) -> bool { self.h.as_ref().is_some_and(|m| m.can_speed_test()) }
    pub(super) fn query(&mut self, what: &str) -> Option<Result<String, MountError>> { self.h.as_mut().map(|m| m.query(what)) }
}

/// A handle on the open mount, for the calls that move it or that are made between two moves (same names and signatures as the trait).
pub(super) struct MountPort<'a> { m: &'a mut dyn Mount }

/// The open mount, if any: the only owner of the handle (its field is private to this file, so nothing else of the engine can call the mount).
#[derive(Default)]
pub(super) struct Mounted { h: Option<Box<dyn Mount>> }

impl Mounted {
    /// A mount was opened.
    pub(super) fn attach(&mut self, m: Box<dyn Mount>) { self.h = Some(m); }
    /// The mount is dropped (a driver stops motion when it is dropped).
    pub(super) fn detach(&mut self) { self.h = None; }
    /// A handle for the calls that move the mount, borrowing only this field (so `self.mnt.tracking` can be set while a port is held).
    pub(super) fn port(&mut self) -> Option<MountPort<'_>> { self.h.as_mut().map(|m| MountPort { m: m.as_mut() }) }
}

impl MountPort<'_> {
    pub(super) fn slew(&mut self, axis: Axis, speed: SlewSpeed) -> Result<(), MountError> { self.m.slew(axis, speed) }
    pub(super) fn slewing_speed_supported(&self, speed: RadPerSec) -> bool { self.m.slewing_speed_supported(speed) }
    pub(super) fn stop(&mut self) -> Result<(), MountError> { self.m.stop() }
    pub(super) fn stop_again(&mut self) -> Result<String, MountError> { self.m.stop_again() }
    pub(super) fn go_home(&mut self) -> Result<(), MountError> { self.m.go_home() }
    pub(super) fn park(&mut self) -> Result<(), MountError> { self.m.park() }
    pub(super) fn unpark(&mut self) -> Result<(), MountError> { self.m.unpark() }
    pub(super) fn set_park_position(&mut self) -> Result<(), MountError> { self.m.set_park_position() }
    pub(super) fn can_search_home(&self) -> bool { self.m.can_search_home() }
    pub(super) fn search_home(&mut self) -> Result<(), MountError> { self.m.search_home() }
    pub(super) fn set_goto_speed(&mut self, x: f64) -> Result<(), MountError> { self.m.set_goto_speed(x) }
    pub(super) fn equatorial(&mut self) -> Result<Option<(f64, f64)>, MountError> { self.m.equatorial() }
    pub(super) fn state(&mut self) -> Result<MountState, MountError> { self.m.state() }
    pub(super) fn set_site_time(&mut self, st: &SiteTime) -> Result<(), MountError> { self.m.set_site_time(st) }
    pub(super) fn goto_equatorial(&mut self, ra_hours: f64, dec_deg: f64) -> Result<(), MountError> { self.m.goto_equatorial(ra_hours, dec_deg) }
    pub(super) fn sync_equatorial(&mut self, ra_hours: f64, dec_deg: f64) -> Result<(), MountError> { self.m.sync_equatorial(ra_hours, dec_deg) }
    pub(super) fn set_tracking(&mut self, enabled: bool) -> Result<(), MountError> { self.m.set_tracking(enabled) }
    pub(super) fn set_tracking_rate(&mut self, rate: TrackingRate) -> Result<(), MountError> { self.m.set_tracking_rate(rate) }
    pub(super) fn adopt_tracking_rate(&mut self, rate: TrackingRate) { self.m.adopt_tracking_rate(rate) }
    pub(super) fn guide(&mut self, axis1: RadPerSec, axis2: RadPerSec) -> Result<(), MountError> { self.m.guide(axis1, axis2) }
    pub(super) fn guide_for(&mut self, axis1: RadPerSec, axis2: RadPerSec, duration: Duration) -> Result<(), MountError> { self.m.guide_for(axis1, axis2, duration) }
    /// DEBUG ONLY (issue #367): see `Mount::speed_test`.
    pub(super) fn speed_test(&mut self, axis: Axis, multiple: u32, duration: Duration) -> Result<skyctl_core::SpeedTestReading, MountError> { self.m.speed_test(axis, multiple, duration) }
    pub(super) fn pulse_watch(&mut self, now: Instant) -> Vec<skyctl_core::MountNote> { self.m.pulse_watch(now) }
}

/// The getters the status literal reads, on the open mount.
pub(super) struct MountReader<'a> { m: &'a dyn Mount }

impl Mounted {
    pub(super) fn reader(&self) -> Option<MountReader<'_>> { self.h.as_ref().map(|m| MountReader { m: m.as_ref() }) }
}

impl MountReader<'_> {
    pub(super) fn info(&self) -> String { self.m.info() }
    pub(super) fn link(&self) -> Option<skyctl_core::LinkInfo> { self.m.link() }
    pub(super) fn pulses_stuck(&self) -> u32 { self.m.pulses_stuck() }
    pub(super) fn slew_speeds(&self) -> Vec<f64> { self.m.slew_speeds() }
    pub(super) fn goto_speed(&self) -> Option<skyctl_core::GotoSpeed> { self.m.goto_speed() }
    pub(super) fn can_search_home(&self) -> bool { self.m.can_search_home() }
    pub(super) fn can_sync(&self) -> bool { self.m.can_sync() }
    pub(super) fn can_set_site_time(&self) -> bool { self.m.can_set_site_time() }
    pub(super) fn guide_refused(&self) -> bool { self.m.guide_refused() }
    pub(super) fn pier_pose(&self) -> Option<i8> { self.m.pier_pose() }
    pub(super) fn tracking_rate_on_hand_control(&self) -> bool { self.m.tracking_rate_on_hand_control() }
}
