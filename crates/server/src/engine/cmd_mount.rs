use super::*;

impl Engine {
    pub(super) fn cmd_mount_slew(&mut self, axis: Axis, speed: f64, lease_ms: Option<u64>, renew: bool) -> Reply {
        let lease_ms = if speed != 0.0 { lease_ms } else { None }; // a release needs no lease
        if let Some(l) = lease_ms {
            if !(PAD_LEASE_MIN_MS..=PAD_LEASE_MAX_MS).contains(&l) {
                return Err(crate::msg::keyed("error.lease_ms_must_be_between_min_and_max", &[("min", PAD_LEASE_MIN_MS.to_string()), ("max", PAD_LEASE_MAX_MS.to_string())]));
            }
        }
        let axis_no = if axis == Axis::Primary { 0 } else { 1 };
        // A renewal (the same speed on an axis that holds a lease) only moves the deadline: it does not restart the move or touch the stop watch.
        // With `renew` it must never START a move: a stale renewal after a release, a STOP or an expiry, or with another speed, sends nothing.
        if let Some(l) = lease_ms {
            let running = self.pad_axes[axis_no] && self.pad_lease[axis_no].is_some() && self.pad_speed[axis_no] == speed;
            if running {
                self.pad_lease[axis_no] = Some((Instant::now() + Duration::from_millis(l), l));
                return Ok(if renew { json!({ "renewed": true }) } else { json!({}) });
            }
            if renew {
                return Ok(json!({ "renewed": false }));
            }
        }
        self.manual_slew_until = Instant::now() + Duration::from_secs(if speed != 0.0 { 3600 } else { 3 });
        if speed != 0.0 && self.goto.is_some() {
            return Err(crate::msg::keyed("error.a_goto_is_running_press_stop", &[]));
        }
        if speed != 0.0 {
            self.require_not_parked()?;
        }
        if !matches!(self.guide, GuideState::Off) {
            return Err(crate::msg::keyed("error.stop_guiding_before_slewing_manually", &[]));
        }
        let m = self.mount.as_mut().ok_or("no mount connected")?;
        if speed == 0.0 {
            let sent = Instant::now();
            self.pad_lease[axis_no] = None;
            m.slew(axis, SlewSpeed::zero()).map_err(s)?;
            self.pad_axes[axis_no] = false;
            // Confirm the release (stopwatch.rs), but only when the pad moves nothing else: a resent `:Q#` would stop the other axis too.
            if !self.pad_axes.iter().any(|a| *a) {
                self.stop_watch.arm(sent, Instant::now());
            }
        } else {
            self.pad_axes[axis_no] = true;
            self.stop_watch.disarm();
            let rate = RadPerSec(speed * SIDEREAL_RATE.0);
            if !m.slewing_speed_supported(RadPerSec(rate.0.abs())) {
                return Err(crate::msg::keyed("error.slew_speed_x_sidereal_not_supported", &[("abs", speed.abs().to_string())]));
            }
            m.slew(axis, SlewSpeed::Specific(rate)).map_err(s)?;
            self.pad_speed[axis_no] = speed;
            self.pad_lease[axis_no] = lease_ms.map(|l| (Instant::now() + Duration::from_millis(l), l));
        }
        Ok(json!({}))
    }
    pub(super) fn cmd_mount_stop(&mut self) -> Reply {
        self.goto = None; // STOP also cancels a GoTo
        self.cancel_flip("stopped");
        self.stop_guiding_quietly();
        let sent = Instant::now();
        self.mount.as_mut().ok_or("no mount connected")?.stop().map_err(s)?;
        self.own_stop_until = Some(Instant::now() + Duration::from_secs(10)); // a mount whose stop also ends its tracking is not "stopped by itself"
        self.pad_axes = [false; 2];
        self.pad_lease = [None; 2];
        self.stop_watch.arm(sent, Instant::now()); // read the slewing flag shortly after and resend if the stop did not take (stopwatch.rs)
        Ok(json!({}))
    }
    pub(super) fn cmd_mount_home(&mut self) -> Reply {
        self.goto = None;
        self.require_idle()?;
        self.require_not_parked()?;
        self.stop_guiding_quietly();
        self.stop_watch.disarm();
        self.mount.as_mut().ok_or("no mount connected")?.go_home().map_err(s)?;
        self.mount_tracking = false; // the mount stops tracking to go home; the next poll confirms
        self.manual_slew_until = Instant::now() + Duration::from_secs(60); // going home takes about 30 s and the mount reports "not tracking" meanwhile
        Ok(json!({}))
    }
    pub(super) fn cmd_mount_search_home(&mut self) -> Reply {
        self.goto = None;
        self.require_idle()?;
        self.require_not_parked()?;
        self.stop_guiding_quietly();
        self.stop_watch.disarm();
        let m = self.mount.as_mut().ok_or("no mount connected")?;
        if !m.can_search_home() {
            return Err(crate::msg::keyed("error.this_mount_cannot_search_for_its", &[]));
        }
        m.search_home().map_err(s)?;
        self.mount_tracking = false;
        self.manual_slew_until = Instant::now() + Duration::from_secs(120); // the search moves both axes to their sensors and takes a while
        self.event("search_home", json!({}));
        Ok(json!({}))
    }
}
