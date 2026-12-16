//! `MountPort`, the READ side (PR 20a, plan section 3.4): the only code of the engine that calls the mount's read methods. The moves
//! (pad, stop, Go to, sync, home, pulses) follow in PR 20b.
//!
//! It is an `impl` on `MountUnit`, which owns the handle, so a read borrows the handle and nothing else of the engine. Every method is the
//! call the engine made before, on the same handle, with an owned result: `None` is "no mount connected" (the callers keep their own
//! wording of that error). In-thread, no new thread, the same calls in the same order: the mount trace does not change.
use super::*;

/// The error of a mount call (the one the drivers return).
pub(super) type MountError = Error;

impl MountUnit {
    pub(super) fn connected(&self) -> bool { self.mount.is_some() }
    pub(super) fn info(&self) -> Option<String> { self.mount.as_ref().map(|m| m.info()) }
    pub(super) fn link(&self) -> Option<skyctl_core::LinkInfo> { self.mount.as_ref().and_then(|m| m.link()) }
    pub(super) fn raw_flags(&self) -> Option<String> { self.mount.as_ref().and_then(|m| m.raw_flags()) }
    pub(super) fn can_sync(&self) -> Option<bool> { self.mount.as_ref().map(|m| m.can_sync()) }
    pub(super) fn can_set_site_time(&self) -> bool { self.mount.as_ref().is_some_and(|m| m.can_set_site_time()) }
    pub(super) fn guide_sky_signs(&self) -> Option<(f64, f64)> { self.mount.as_ref().and_then(|m| m.guide_sky_signs()) }
    pub(super) fn dec_guide_follows_pier(&self) -> bool { self.mount.as_ref().is_some_and(|m| m.dec_guide_follows_pier()) }
    pub(super) fn position_starts_at_power_on(&self) -> bool { self.mount.as_ref().is_some_and(|m| m.position_starts_at_power_on()) }
    /// What the mount says it is doing now (`None`: no mount).
    pub(super) fn state(&mut self) -> Option<Result<MountState, MountError>> { self.mount.as_mut().map(|m| m.state()) }
    /// Where the mount says it points, RA hours and Dec degrees of date (`Ok(None)`: it does not report it).
    pub(super) fn equatorial(&mut self) -> Option<Result<Option<(f64, f64)>, MountError>> { self.mount.as_mut().map(|m| m.equatorial()) }
    /// The same, as the engine uses it where a failed read is the same as no position.
    pub(super) fn equatorial_ok(&mut self) -> Option<(f64, f64)> { self.mount.as_mut().and_then(|m| m.equatorial().ok().flatten()) }
    pub(super) fn tracking_rate(&mut self) -> Option<Result<Option<TrackingRate>, MountError>> { self.mount.as_mut().map(|m| m.tracking_rate()) }
    pub(super) fn why_not_tracking(&mut self) -> Option<String> { self.mount.as_mut().and_then(|m| m.why_not_tracking()) }
    pub(super) fn read_site_time(&mut self) -> Option<Result<Option<skyctl_core::MountSiteTime>, MountError>> { self.mount.as_mut().map(|m| m.read_site_time()) }
    /// A raw query (the debug route).
    pub(super) fn query(&mut self, what: &str) -> Option<Result<String, MountError>> { self.mount.as_mut().map(|m| m.query(what)) }
}
