//! Park, unpark and the park position (ADR 0074, issue #718). Park is not Home: a parked mount does not track and refuses moves until it is
//! unparked. A mount with a park of its own (`Mount::native_park`, the ZWO mounts) is told to park; every other mount is parked by the box, with a
//! Go to the position the box keeps and then tracking off, and the box remembers that it is parked (across a restart too). Either way the box keeps
//! the position (hour angle and declination) it was set at, so that the forbidden positions of the optical setup and the Sun guard can be judged
//! before anything moves.
//!
//! The sequencer's end actions use the same three commands: `MountPark`, then `status.mount.park` going from `parking` to `parked` (or back to
//! `unparked` with `status.error`, the park failed), and `MountStop` to give it up.

use super::*;

/// A park takes as long as a Go to at most.
const PARK_TIMEOUT: Duration = Duration::from_secs(300);
/// A mount that has not been seen to move this long after it was told to is not going to.
const PARK_START: Duration = Duration::from_secs(10);
/// A box park that ends this far (degrees) from where it was sent did not arrive (stopped by hand, or a limit of the mount's own).
const BOX_PARK_TOLERANCE_DEG: f64 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    /// Going home first, for a mount whose park starts there.
    Homing,
    /// The mount's own park is running.
    Native,
    /// The box's Go to is running: the target, RA hours and Dec degrees.
    Box { ra: f64, dec: f64 },
}

#[derive(Clone, Debug)]
pub(super) struct ParkOp {
    stage: Stage,
    started: Instant,
    last_check: Instant,
    moved: bool,
}

/// What the box keeps about parking this mount (`mount_park` in the settings file, by mount model).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct ParkRecord {
    /// The park position: hour angle (hours, east negative) and declination (degrees).
    pub(super) position: Option<(f64, f64)>,
    /// The box parked a mount that has no park of its own.
    pub(super) box_parked: bool,
}

#[derive(Default)]
pub(super) struct ParkUnit {
    pub(super) op: Option<ParkOp>,
    pub(super) record: ParkRecord,
}

impl Engine {
    pub(super) fn load_park_record(&mut self) {
        self.park.op = None;
        self.park.record = ParkRecord::default();
        let Some(key) = self.mount_rate_key() else { return };
        let Some(v) = crate::config::read(self.storage.config_file()).get("mount_park").and_then(|v| v.get(&key)).cloned() else { return };
        let position = v.get("ha_hours").and_then(Value::as_f64).zip(v.get("dec_deg").and_then(Value::as_f64));
        self.park.record = ParkRecord { position, box_parked: v.get("box_parked").and_then(Value::as_bool).unwrap_or(false) };
    }

    fn save_park_record(&mut self) -> Result<(), String> {
        let key = self.mount_rate_key().ok_or("no mount connected")?;
        let r = self.park.record;
        let mut all = crate::config::read(self.storage.config_file()).get("mount_park").and_then(|v| v.as_object().cloned()).unwrap_or_default();
        all.insert(key, json!({ "ha_hours": r.position.map(|p| p.0), "dec_deg": r.position.map(|p| p.1), "box_parked": r.box_parked }));
        crate::config::set(self.storage.config_file(), "mount_park", Value::Object(all)).map_err(|e| e.to_string())
    }

    /// The position is in doubt (issue #600): a park under way is given up and a park the box remembers is forgotten, on disk too (the doubt does not
    /// outlive a restart, so the memory must not either). "Parked" reads as safe (a run's end, an armed power off) and nobody knows where the mount is
    /// now. The park position is kept; nothing is sent to the mount.
    pub(super) fn forget_box_park(&mut self) {
        self.cancel_park();
        if !self.park.record.box_parked { return; }
        self.park.record.box_parked = false;
        if let Err(e) = self.save_park_record() {
            log::warn!("could not record that the mount is no longer known to be parked: {e}");
        }
        self.event("park_forgotten", json!({ "why": "position_untrusted" }));
    }

    /// What the box knows about a park, over what the mount says: a park of ours under way, and the box's own parked state.
    pub(super) fn overlay_park(&self, st: &mut MountState) {
        if self.park.op.is_some() {
            st.park = Some(ParkState::Parking);
        } else if self.park.record.box_parked {
            st.park = Some(ParkState::Parked);
        }
    }

    /// Reads the mount's state now, with the box's part in it (after a park command: the screen must not wait for the next poll).
    fn refresh_park_state(&mut self) {
        if let Some(Ok(mut st)) = self.mnt.mount.state() {
            self.overlay_park(&mut st);
            self.mnt.tracking = st.tracking.unwrap_or(false);
            self.mnt.state = st;
        }
        self.publish();
    }

    pub(super) fn park_status(&self) -> ParkStatus {
        let native = self.mnt.mount.native_park().is_some();
        ParkStatus {
            kind: if native { "mount" } else { "box" },
            unavailable: (native && self.mnt.state.alt_az == Some(true)).then_some("alt_az"),
            position: self.park.record.position.map(|(ha_hours, dec_deg)| ParkPosition { ha_hours, dec_deg }),
        }
    }

    /// What every park command needs: no capture, a mount, a trusted position and nothing else moving it.
    fn park_preflight(&mut self) -> Result<(), String> {
        self.require_idle()?;
        if !self.mnt.mount.connected() { return Err(crate::msg::keyed("error.no_mount_connected", &[])); }
        self.require_position_trusted()?;
        if self.goto.state.is_some() || self.flip.state.is_some() || self.mnt.state.slewing == Some(true) || self.pad.axes.iter().any(|a| *a) {
            return Err(crate::msg::keyed("error.park.the_mount_is_moving", &[]));
        }
        if self.mnt.mount.native_park().is_some() && self.mnt.state.alt_az == Some(true) {
            return Err(crate::msg::keyed("error.park.alt_az", &[]));
        }
        Ok(())
    }

    /// The park position judged as a Go to's target is: the optical setup's forbidden positions (the target and the straight line there) and the
    /// Sun guard. Returns the target now (RA hours, Dec degrees), none when the box does not know the position (a mount's own park, never set here).
    fn park_guard(&mut self, native: bool) -> Result<Option<(f64, f64)>, String> {
        let limited = self.cam.setups.active_setup().is_some_and(|s| s.limits.is_some());
        let Some((ha, dec)) = self.park.record.position else {
            return match (native, limited) {
                (false, _) => Err(crate::msg::keyed("error.park.no_position", &[])),
                (true, true) => Err(crate::msg::keyed("error.park.position_unknown_with_limits", &[])),
                (true, false) => Ok(None),
            };
        };
        let site = self.site_time.site.ok_or("set your site first: Settings > Site and clock (latitude and longitude)")?;
        let now = unix_now_f64();
        let ra = (skyctl_tracking::solar::local_sidereal_hours(now, site.longitude) - ha).rem_euclid(24.0);
        // where the mount is now, for the way there
        if let Some(p) = self.mnt.mount.equatorial_ok() { self.mnt.pointing = Some((p, self.now())); }
        self.limits_guard(ra, dec, now)?;
        if let Some(guard) = self.goto.guard_deg {
            let (sra, sdec) = skyctl_tracking::solar::sun_equatorial(now);
            let (sun_alt, _) = skyctl_tracking::solar::alt_az(sra, sdec, now, site.latitude, site.longitude);
            let sep = skyctl_tracking::solar::angular_separation_deg(ra, dec, sra, sdec);
            if sun_alt > -1.0 && sep < guard {
                return Err(crate::msg::keyed("error.park.near_the_sun", &[("sep", format!("{sep:.0}"))]));
            }
        }
        Ok(Some((ra, dec)))
    }

    pub(super) fn cmd_mount_park(&mut self) -> Reply {
        if self.park.op.is_some() || matches!(self.mnt.state.park, Some(ParkState::Parked) | Some(ParkState::Parking)) {
            return Ok(json!({ "already": true }));
        }
        self.park_preflight()?;
        let native = self.mnt.mount.native_park();
        let target = self.park_guard(native.is_some())?;
        self.stop_guiding_quietly();
        self.pad.stop_watch.disarm();
        let at_home = self.mount_at_home() == Some(true);
        let mut m = self.mnt.mount.port().ok_or("no mount connected")?;
        let stage = match (native, target) {
            (Some(n), _) if n.starts_from_home && !at_home => {
                let _ = m.set_tracking(false);
                self.mnt.intent.begin("park", true);
                let mut m = self.mnt.mount.port().ok_or("no mount connected")?;
                if let Err(e) = m.go_home() { self.mnt.intent.end(); return Err(e.to_string()); }
                Stage::Homing
            }
            (Some(_), _) => {
                let _ = m.set_tracking(false);
                self.mnt.intent.begin("park", true);
                let mut m = self.mnt.mount.port().ok_or("no mount connected")?;
                if let Err(e) = m.park() { self.mnt.intent.end(); return Err(e.to_string()); }
                Stage::Native
            }
            (None, Some((ra, dec))) => {
                let site = self.site_time.site.ok_or("set your site first: Settings > Site and clock (latitude and longitude)")?;
                let st = SiteTime { latitude_deg: site.latitude, longitude_east_deg: site.longitude, unix_secs: unix_now_f64() as i64, utc_offset_minutes: local_offset_minutes() };
                m.set_site_time(&st).map_err(s)?;
                self.site_time.sent = Some(st.unix_secs);
                self.mnt.intent.begin("park", true);
                let mut m = self.mnt.mount.port().ok_or("no mount connected")?;
                if let Err(e) = m.goto_equatorial(ra, dec) { self.mnt.intent.end(); return Err(e.to_string()); }
                Stage::Box { ra, dec }
            }
            (None, None) => return Err(crate::msg::keyed("error.park.no_position", &[])),
        };
        self.mnt.tracking = false;
        self.mnt.state.park = Some(ParkState::Parking);
        self.park.op = Some(ParkOp { stage, started: self.now(), last_check: self.now(), moved: false });
        self.event("park_started", json!({ "kind": if native.is_some() { "mount" } else { "box" } }));
        self.publish();
        Ok(json!({}))
    }

    pub(super) fn cmd_mount_unpark(&mut self) -> Reply {
        if self.park.op.is_some() { return Err(crate::msg::keyed("error.park.a_park_is_running", &[])); }
        if !self.mnt.mount.connected() { return Err(crate::msg::keyed("error.no_mount_connected", &[])); }
        let was_box = self.park.record.box_parked;
        if was_box {
            self.park.record.box_parked = false;
            self.save_park_record()?;
        }
        let by_mount = matches!(self.mnt.mount.state(), Some(Ok(MountState { park: Some(ParkState::Parked) | Some(ParkState::Parking), .. })));
        if by_mount {
            if self.mnt.mount.native_park().is_none() { return Err(crate::msg::keyed("error.park.unpark_it_on_the_mount", &[])); }
            self.mnt.mount.port().ok_or("no mount connected")?.unpark().map_err(s)?;
        }
        if was_box || by_mount { self.event("unparked", json!({})); }
        self.refresh_park_state();
        Ok(json!({}))
    }

    /// Where the mount points now becomes the park position. Nothing moves.
    pub(super) fn cmd_mount_set_park_position(&mut self) -> Reply {
        self.park_preflight()?;
        self.require_not_parked()?;
        let site = self.site_time.site.ok_or("set your site first: Settings > Site and clock (latitude and longitude)")?;
        let (ra, dec) = self.mnt.mount.equatorial_ok().ok_or_else(|| crate::msg::keyed("error.park.position_not_reported", &[]))?;
        let now = unix_now_f64();
        self.mnt.pointing = Some(((ra, dec), self.now()));
        self.limits_guard(ra, dec, now)?; // a forbidden position is not stored
        if self.mnt.mount.native_park().is_some() {
            self.mnt.mount.port().ok_or("no mount connected")?.set_park_position().map_err(s)?;
        }
        let ha = hour_angle_wrapped(skyctl_tracking::solar::local_sidereal_hours(now, site.longitude), ra);
        self.park.record.position = Some((ha, dec));
        self.save_park_record()?;
        self.event("park_position_set", json!({ "ha_hours": ha, "dec_deg": dec }));
        self.publish();
        Ok(json!({ "ha_hours": ha, "dec_deg": dec }))
    }

    /// Gives a park up: STOP, a lost mount. Whatever was sent to the mount is the caller's to stop.
    pub(super) fn cancel_park(&mut self) {
        if self.park.op.take().is_some() {
            self.mnt.state.park = None; // the next poll says what the mount says
            self.event("park_cancelled", json!({}));
        }
    }

    fn park_failed(&mut self, why: &str) {
        self.park.op = None;
        self.mnt.intent.end();
        self.out.status.error = Some(crate::msg::keyed(&format!("error.park.failed_{why}"), &[]));
        self.event("park_failed", json!({ "why": why }));
        self.refresh_park_state();
    }

    fn parked(&mut self) {
        self.park.op = None;
        self.mnt.intent.end();
        self.event("parked", json!({}));
        self.refresh_park_state();
    }

    /// Follows a park, once a second.
    pub(super) fn step_park(&mut self) {
        let (stage, started, moved) = match self.park.op.as_mut() {
            Some(op) if op.last_check.elapsed() >= Duration::from_secs(1) => {
                op.last_check = Instant::now();
                (op.stage, op.started, op.moved)
            }
            _ => return,
        };
        let Some(mut m) = self.mnt.mount.port() else { self.park.op = None; return };
        let Ok(st) = m.state() else {
            if started.elapsed() > PARK_TIMEOUT { self.park_failed("no_answer"); }
            return;
        };
        let moved = moved || st.slewing == Some(true) || st.park == Some(ParkState::Parking);
        if let Some(op) = self.park.op.as_mut() { op.moved = moved; }
        if started.elapsed() > PARK_TIMEOUT {
            let _ = self.send_our_stop();
            self.park_failed("too_long");
            return;
        }
        let still = st.slewing != Some(true) && st.park != Some(ParkState::Parking);
        match stage {
            Stage::Homing => {
                if st.at_home == Some(true) && still {
                    self.mnt.intent.begin("park", true);
                    let sent = self.mnt.mount.port().map(|mut m| m.park());
                    match sent {
                        Some(Ok(())) => {
                            if let Some(op) = self.park.op.as_mut() { *op = ParkOp { stage: Stage::Native, started: Instant::now(), last_check: Instant::now(), moved: false }; }
                        }
                        _ => self.park_failed("refused"),
                    }
                } else if still && !moved && started.elapsed() > PARK_START {
                    self.park_failed("did_not_start");
                }
            }
            Stage::Native => {
                if st.park == Some(ParkState::Parked) {
                    self.parked();
                } else if still && started.elapsed() > PARK_START {
                    self.park_failed("not_parked");
                }
            }
            Stage::Box { ra, dec } => {
                if !(st.slewing == Some(false) && (moved || started.elapsed() > Duration::from_secs(8))) { return; }
                let Some(mut m) = self.mnt.mount.port() else { return };
                // the sky has turned during the slew: the hour angle is what is compared
                if let Some((mra, mdec)) = m.equatorial().ok().flatten() {
                    if skyctl_tracking::solar::angular_separation_deg(mra, mdec, ra, dec) > BOX_PARK_TOLERANCE_DEG {
                        self.park_failed("not_there");
                        return;
                    }
                }
                let off = m.set_tracking(false).is_ok() && matches!(m.state(), Ok(MountState { tracking: Some(false) | None, .. }));
                if !off {
                    self.park_failed("still_tracking");
                    return;
                }
                self.mnt.tracking = false;
                self.park.record.box_parked = true;
                if let Err(e) = self.save_park_record() {
                    log::warn!("could not record that the mount is parked: {e}");
                }
                self.parked();
            }
        }
    }
}
