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
            let running = self.pad.axes[axis_no] && self.pad.lease[axis_no].is_some() && self.pad.speed[axis_no] == speed;
            if running {
                self.pad.lease[axis_no] = Some((self.now() + Duration::from_millis(l), l));
                return Ok(if renew { json!({ "renewed": true }) } else { json!({}) });
            }
            if renew {
                return Ok(json!({ "renewed": false }));
            }
        }
        if speed != 0.0 && self.goto.state.is_some() {
            return Err(crate::msg::keyed("error.a_goto_is_running_press_stop", &[]));
        }
        if speed != 0.0 {
            self.require_not_parked()?;
        }
        if !matches!(self.guide.state, GuideState::Off) {
            return Err(crate::msg::keyed("error.stop_guiding_before_slewing_manually", &[]));
        }
        if speed == 0.0 && self.mnt.mount.connected() && self.motion_owners(self.now()).blocks_lease_stop() {
            // A Go to or a flip took the mount over since the press: a zero-speed command now would cut into it (the lease expiry guards against
            // the same). The release only ends the pad's own state.
            self.pad.axes[axis_no] = false;
            self.pad.lease[axis_no] = None;
            self.pad.speed[axis_no] = 0.0;
            return Ok(json!({}));
        }
        let now = self.now();
        let mut m = self.mnt.mount.port().ok_or("no mount connected")?;
        if speed == 0.0 {
            let sent = now;
            self.pad.lease[axis_no] = None;
            let r = m.slew(axis, SlewSpeed::zero());
            // Whatever the mount answered, the axis is no longer held by us and the release is confirmed (stopwatch.rs), but only when the pad
            // moves nothing else: a resent `:Q#` would stop the other axis too. (A release that returned at the error left the axis "held", armed
            // nothing, and the mount went on moving with nothing resending the stop, as the lease expiry does.)
            self.pad.axes[axis_no] = false;
            if !self.pad.axes.iter().any(|a| *a) {
                self.pad.stop_watch.arm(sent, now);
                self.mnt.intent.end(); // the last held axis was released: our stop was sent
            }
            self.pad.manual_slew_until = now + Duration::from_secs(3);
            r.map_err(s)?;
        } else {
            self.pad.axes[axis_no] = true;
            self.pad.stop_watch.disarm();
            let rate = RadPerSec(speed * SIDEREAL_RATE.0);
            if !m.slewing_speed_supported(RadPerSec(rate.0.abs())) {
                return Err(crate::msg::keyed("error.slew_speed_x_sidereal_not_supported", &[("abs", speed.abs().to_string())]));
            }
            // the window opens when the press is accepted (it used to open, for an hour, before the refusals)
            self.pad.manual_slew_until = now + Duration::from_secs(3600);
            self.mnt.intent.begin("pad", false); // written down (off-thread) before the move starts
            if let Err(e) = m.slew(axis, SlewSpeed::Specific(rate)) {
                if !self.pad.axes.iter().enumerate().any(|(i, a)| *a && i != axis_no) { self.mnt.intent.end(); }
                return Err(s(e));
            }
            self.pad.speed[axis_no] = speed;
            self.pad.lease[axis_no] = lease_ms.map(|l| (self.now() + Duration::from_millis(l), l));
        }
        Ok(json!({}))
    }
    /// Stop motion (#481, plan section 3.4): the focuser's halt and the rotator's halt when one is open, THEN the mount's stop (ADR 0030's
    /// confirmation, and what `MountStop` cancels: a Go to, a flip, guiding). The halts come first and do not depend on the mount: a missing
    /// mount ("no mount connected") or a slow one (an iOptron stop takes 300 to 600 ms) does not keep them from happening. A rotator may be
    /// halted during a recording (ADR 0045's one exception). The answer is the mount's. Only the user's Stop motion comes here: the stops the
    /// engine gives itself (a timeout, the pad's lease) are `send_our_stop`, the mount alone.
    pub(super) fn stop_now(&mut self) -> Reply {
        if self.focus.focuser.is_some() { let _ = self.cmd_focuser_halt(); }
        if self.rotator.rotator.is_some() { let _ = self.cmd_rotator_halt(); }
        self.cmd_mount_stop()
    }
    pub(super) fn cmd_mount_stop(&mut self) -> Reply {
        self.polar_cancel(); // a polar turn ends as stopped once this stop is confirmed
        self.goto.state = None; // STOP also cancels a GoTo
        self.cancel_park();
        self.cancel_flip("stopped");
        self.cancel_hand_search("stopped");
        // what a camera drop would put back by itself (tracking, guiding) is cancelled too, as by Stop guiding: guiding must not start again on its own
        // when the camera comes back, on a mount that was just stopped
        self.plan.resume_after_drop = None;
        self.plan.last_resume_save = self.now() - Duration::from_secs(3600); // the record says "not guiding" at the next tick
        self.stop_guiding_quietly();
        self.send_our_stop().map_err(s)?;
        Ok(json!({}))
    }
    /// Our stop of the mount, and what goes with it, whatever the mount answered: a stop that returned an error must still be confirmed (the
    /// engine reads the slewing flag and resends it, stopwatch.rs) and must still count as ours, or the move it was meant to end becomes
    /// "not ours" and nothing is sent to it. Without a mount there is nothing to bookkeep.
    pub(super) fn send_our_stop(&mut self) -> Result<(), String> {
        let sent = self.now();
        let r = self.mnt.mount.port().ok_or("no mount connected")?.stop();
        self.mnt.own_stop_until = Some(self.now() + Duration::from_secs(10)); // a mount whose stop also ends its tracking is not "stopped by itself"
        self.pad.axes = [false; 2];
        self.pad.lease = [None; 2];
        self.mnt.intent.end(); // our stop was sent (whatever the mount answered): the record goes
        self.pad.manual_slew_until = self.now(); // a STOP ends the pad's window (and a Go home's, a search home's): nothing of ours moves it now
        self.pad.stop_watch.arm(sent, self.now()); // read the slewing flag shortly after and resend if the stop did not take (stopwatch.rs)
        r.map_err(|e| e.to_string())
    }
    pub(super) fn cmd_mount_home(&mut self, switched_on_at_home: bool) -> Reply {
        self.goto.state = None;
        self.require_idle()?;
        self.require_not_parked()?;
        if self.mnt.power_on_doubt != PowerOnDoubt::None {
            // the link was lost and the mount has no absolute encoders: Home is the position it was switched on at, which may not be home (#600)
            if !switched_on_at_home {
                self.event("home_refused_power_on", json!({ "doubt": format!("{:?}", self.mnt.power_on_doubt) }));
                return Err(crate::msg::keyed("error.home_would_go_to_the_position_the_mount", &[]));
            }
            self.mnt.power_on_doubt = PowerOnDoubt::None;
            self.event("power_on_home_confirmed", json!({}));
            self.drop_power_on_notices();
        }
        self.stop_guiding_quietly();
        self.pad.stop_watch.disarm();
        self.mnt.mount.port().ok_or("no mount connected")?;
        self.mnt.intent.begin("home", true);
        if let Err(e) = self.mnt.mount.port().ok_or("no mount connected")?.go_home() { self.mnt.intent.end(); return Err(s(e)); }
        self.event("home", json!({ "switched_on_at_home": switched_on_at_home }));
        self.mnt.tracking = false; // the mount stops tracking to go home; the next poll confirms
        self.pad.manual_slew_until = self.now() + Duration::from_secs(60); // going home takes about 30 s and the mount reports "not tracking" meanwhile
        Ok(json!({}))
    }
    pub(super) fn cmd_mount_search_home(&mut self) -> Reply {
        self.goto.state = None;
        self.require_idle()?;
        self.require_not_parked()?;
        self.stop_guiding_quietly();
        self.pad.stop_watch.disarm();
        let mut m = self.mnt.mount.port().ok_or("no mount connected")?;
        if !m.can_search_home() {
            return Err(crate::msg::keyed("error.this_mount_cannot_search_for_its", &[]));
        }
        self.mnt.intent.begin("search_home", true);
        if let Err(e) = m.search_home() { self.mnt.intent.end(); return Err(s(e)); }
        self.mnt.tracking = false;
        self.pad.manual_slew_until = self.now() + Duration::from_secs(120); // the search moves both axes to their sensors and takes a while
        self.event("search_home", json!({}));
        Ok(json!({}))
    }
    pub(super) fn cmd_mount_goto(&mut self, target: String, allow_unsynced_clock: bool, allow_below_horizon: bool) -> Reply {
        self.cmd_mount_goto_g(target, allow_unsynced_clock, allow_below_horizon, false)
    }
    /// `near_sun_ok`: a ticket for this very target was used (ADR 0070, R4); without it a planet or the Moon within 15 degrees of the Sun is refused.
    pub(super) fn cmd_mount_goto_g(&mut self, target: String, allow_unsynced_clock: bool, allow_below_horizon: bool, near_sun_ok: bool) -> Reply {
        self.require_idle()?;
        self.require_not_parked()?;
        self.require_position_trusted()?;
        if !self.mnt.mount.connected() {
            return Err(crate::msg::keyed("error.no_mount_connected", &[]));
        }
        self.goto.last_point = None; // a body is named by the profile, not by the point gone to before
        let body = if target == "sun" { None } else { Some(skyctl_tracking::bodies::Body::from_id(&target).ok_or(format!("unknown target {target}"))?) };
        let (_, id, rate) = match body {
            None => ("the Sun", "sun", TrackingRate::Solar),
            Some(b) => (b.name(), b.id(), if b == skyctl_tracking::bodies::Body::Moon { TrackingRate::Lunar } else { TrackingRate::Sidereal }),
        };
        let site = self.site_time.site.ok_or("set your site first: Settings > Site and clock (latitude and longitude)")?;
        self.check_ntp_now();
        if self.site_time.ntp_sync == Some(false) && !allow_unsynced_clock {
            return Err(crate::msg::keyed("error.the_pi_s_clock_is_not_2", &[("name", crate::msg::term(id))]));
        }
        let now = skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        let (ra, dec) = match body {
            None => skyctl_tracking::solar::sun_equatorial(now),
            Some(b) => skyctl_tracking::bodies::equatorial(b, now, site.latitude, site.longitude),
        };
        let (alt, _az) = skyctl_tracking::solar::alt_az(ra, dec, now, site.latitude, site.longitude);
        if alt < -1.0 && (body.is_none() || !allow_below_horizon) {
            return Err(crate::msg::keyed("error.is_below_the_horizon_altitude_degrees", &[("name", crate::msg::term(id)), ("alt", format!("{:.0}", alt))]));
        }
        self.body_sun_guard(id, near_sun_ok)?;
        self.limits_guard(ra, dec, now)?;
        self.stop_guiding_quietly();
        self.stop_tracker_for_goto(Some(id), None);
        // the mount's own coordinates are off the sky's by what was learned for the side it will take (ADR 0047)
        let ((ra, dec), pointing_used) = self.with_pointing_offset((ra, dec), now);
        let st = SiteTime { latitude_deg: site.latitude, longitude_east_deg: site.longitude, unix_secs: now as i64, utc_offset_minutes: chrono::Local::now().offset().local_minus_utc() / 60 };
        let mut m = self.mnt.mount.port().ok_or("no mount connected")?;
        let from = match self.mnt.pointing {
            Some((p, at)) if at.elapsed() < Duration::from_secs(10) => Some(p),
            _ => m.equatorial().ok().flatten(),
        };
        m.set_site_time(&st).map_err(s)?;
        self.site_time.sent = Some(st.unix_secs);
        let mut m = self.mnt.mount.port().ok_or("no mount connected")?;
        self.mnt.intent.begin("goto", true);
        if let Err(e) = m.goto_equatorial(ra, dec) { self.mnt.intent.end(); return Err(s(e)); }
        self.mnt.tracking = false; // the mount stops for the slew; tracking is switched on at arrival
        if let Some(b) = body.filter(|b| *b != skyctl_tracking::bodies::Body::Moon) {
            self.goto.planet_target = Some(b); // the planet profile's flip follows this one
            let _ = crate::config::set(self.storage.config_file(), "planet_target", json!(b.id()));
        }
        self.goto.state = Some(GotoState { started: self.now(), moved: false, last_check: self.now(), target: id, rate, body, attempt: 0, from, to: (ra, dec), name: None });
        self.mnt.sync_ha_ref = Some(hour_angle_wrapped(skyctl_tracking::solar::local_sidereal_hours(now, site.longitude), ra)); // the side the mount takes for this target
        self.event("goto", json!({ "target": id, "ra_hours": ra, "dec_deg": dec, "altitude_deg": alt, "pointing_offset": pointing_used }));
        Ok(json!({ "target": id, "ra_hours": ra, "dec_deg": dec, "altitude_deg": alt }))
    }
    pub(super) fn cmd_mount_sync(&mut self, target: String, allow_unsynced_clock: bool, centred: bool) -> Reply {
        self.require_not_parked()?;
        let can = self.mnt.mount.can_sync().ok_or("no mount connected")?;
        if !can { return Err(crate::msg::keyed("error.this_mount_s_driver_cannot_sync", &[])); }
        if self.goto.state.is_some() || self.flip.state.is_some() || self.mnt.state.slewing == Some(true) || self.now() < self.pad.manual_slew_until {
            return Err(crate::msg::keyed("error.the_mount_is_moving_sync_when", &[]));
        }
        let body = if target == "sun" { None } else { Some(skyctl_tracking::bodies::Body::from_id(&target).ok_or(format!("unknown target {target}"))?) };
        // `centred`: the person says the middle of the picture is the Moon's centre (the Moon fills the field, so there is no limb to find; #218)
        if centred && body != Some(skyctl_tracking::bodies::Body::Moon) {
            return Err(crate::msg::keyed("error.the_middle_of_the_picture_is_only_for_the_moon", &[]));
        }
        let name = match body { None => "the Sun", Some(skyctl_tracking::bodies::Body::Moon) => "the Moon", Some(b) => b.name() };
        let site = self.site_time.site.ok_or("set your site first: Settings > Site and clock (latitude and longitude)")?;
        self.check_ntp_now();
        if self.site_time.ntp_sync == Some(false) && !allow_unsynced_clock {
            return Err(crate::msg::keyed("error.the_pi_s_clock_is_not_3", &[("name", crate::msg::term(if body.is_none() { "sun" } else { target.as_str() }))]));
        }
        let now = skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        let (ra, dec) = match body {
            None => skyctl_tracking::solar::sun_equatorial(now),
            Some(b) => skyctl_tracking::bodies::equatorial(b, now, site.latitude, site.longitude),
        };
        let (alt, _) = skyctl_tracking::solar::alt_az(ra, dec, now, site.latitude, site.longitude);
        if alt < 0.0 { return Err(crate::msg::keyed("error.is_below_the_horizon_altitude_degrees_2", &[("name", crate::msg::term(if body.is_none() { "sun" } else { target.as_str() })), ("alt", format!("{:.0}", alt))])); }
        // the object has to be in the picture, and on the optical axis (the middle of the sensor: a region of interest is not the axis)
        let loc_pos = if centred {
            // what the person says is the Moon's centre: the middle of the frame (with a region of interest that is not the optical axis: the correction below handles it)
            let cam = self.out.status.camera.as_ref().ok_or("no camera open")?;
            Vec2::new(cam.width as f64 / 2.0, cam.height as f64 / 2.0)
        } else {
            self.object_in_view().ok_or("no object is found in the picture: open the camera, choose the profile and centre the object first")?.pos
        };
        let g = self.region_geometry().ok_or("no camera open")?;
        let (sw, sh) = (g.sensor_w, g.sensor_h);
        let p = g.to_sensor(loc_pos);
        let off_px = ((p.x - sw / 2.0).powi(2) + (p.y - sh / 2.0).powi(2)).sqrt();
        let off_arcmin = self.out.status.optics.scale_arcsec_per_px.map(|a| off_px * a / 60.0);
        let (mut ra, mut dec) = (ra, dec);
        let mut off_centre: Option<f64> = None; // degrees the sync was corrected by for an object off the axis
        if off_px > 0.08 * sw.min(sh) {
            let refuse = format!("{name} is {:.0} px{} from the middle of the sensor (the optical axis): centre it first with the pad or Start guiding, then sync", off_px, off_arcmin.map_or(String::new(), |a| format!(" ({a:.1}')")));
            // a mount that reports its guide directions, with a calibration for THIS side of the pier (ADR 0047): the optical axis points at the object's
            // true position minus where the object is from the axis, and that is what the mount is told
            let can_correct = self.mnt.mount.guide_sky_signs().is_some() && self.guide.calibration.is_some();
            let side = self.pointing_side().filter(|side| can_correct && self.guide.cal_side == Some(*side)).ok_or(refuse)?;
            let d_frame = Vec2::new((p.x - sw / 2.0) / g.scale, (p.y - sh / 2.0) / g.scale);
            let (e, n) = self.off_centre_correction(d_frame, off_px, side, "centre it first with the pad or Start guiding, then sync")?;
            (ra, dec) = crate::pointing::apply((ra, dec), -e, -n);
            off_centre = Some((e * e + n * n).sqrt());
        }
        // the meridian rule of the mount's own protocol: not after it has tracked across the meridian since it was positioned
        let lst = skyctl_tracking::solar::local_sidereal_hours(now, site.longitude);
        let ha_now = hour_angle_wrapped(lst, ra);
        if let Some(r) = self.mnt.sync_ha_ref {
            if crossed_meridian(r, ha_now) {
                return Err(crate::msg::keyed("error.the_mount_has_tracked_across_the_meridian", &[("then", format!("{r:+.2}")), ("now", format!("{ha_now:+.2}")), ("name", crate::msg::term(if body.is_none() { "sun" } else { target.as_str() }))]));
            }
        }
        let unknown_side = self.mnt.sync_ha_ref.is_none();
        // how far the mount's own idea of where it points is from the object, before and after
        let mut m = self.mnt.mount.port().ok_or("no mount connected")?;
        let before = m.equatorial().ok().flatten().map(|(r, d)| skyctl_tracking::solar::angular_separation_deg(r, d, ra, dec) * 60.0);
        // no limit on how far off the mount was: the owner centres the object by eye and the sync is the answer to "the mount is wrong" (a mount far off after a bad Go to, a wrong clock or epoch); the distance is reported instead
        let st = SiteTime { latitude_deg: site.latitude, longitude_east_deg: site.longitude, unix_secs: now as i64, utc_offset_minutes: chrono::Local::now().offset().local_minus_utc() / 60 };
        m.set_site_time(&st).map_err(s)?;
        self.site_time.sent = Some(st.unix_secs);
        let mut m = self.mnt.mount.port().ok_or("no mount connected")?;
        m.sync_equatorial(ra, dec).map_err(s)?;
        self.mnt.sync_ha_ref = Some(ha_now);
        self.synced_after_doubt();
        self.mnt.position_synced_at = Some((ra, dec));
        // a sync changes the mount's own model: what was learned about its offsets no longer holds
        self.forget_pointing_offsets("mount_sync");
        // the mount needs a moment to take the new model before its position says anything: the engine does not sleep for it (it used to sleep 400 ms
        // here, and the guider, the tracker and every other command waited too). The read-back, the event, the notice and the reply follow when it is
        // due (`step_sync_readback`); `dispatch` holds the reply of the request that made the sync until then, and NOTHING else talks to the mount in
        // the window (`sync_quiet`, `settle_sync_readback`).
        self.mnt.sync_readback = Some(SyncReadback { due: self.now() + SYNC_READBACK_AFTER, target, name: name.to_string(), ra, dec, before, off_px, off_centre, unknown_side, centred, origin: self.mnt.dispatching, reply: None, request_id: crate::journal::current_request() });
        Ok(json!({}))
    }
    /// Does this command move, stop, point, connect or ask the mount, or start something that does? It completes a parked sync read-back first. An
    /// exhaustive `match`: a command added later does not compile until somebody has decided which it is.
    pub(super) fn touches_mount(cmd: &Command) -> bool {
        use Command::*;
        match cmd {
            PolarTurn(_) | PolarStart(_) | PolarContinue | PolarReturn { .. } | PolarMeasureAgain { .. } | PolarUpdates { .. } | PolarFinish | PolarStop | HandSearchStart { .. } | HandSearchStop => true,
            MountSync { .. } | MountTracking { .. } | MountSlew { .. } | MountStop | MountHome { .. } | MountSearchHome | MountPark | MountUnpark | MountSetParkPosition | MountGoto { .. } | MountGotoSky(_) | ConnectMount { .. }
            | DisconnectMount | SyncSiteTime | SimMountClock { .. } | StartFlip { .. } | FlipAnswer { .. } | ClearFlipJump | SolveSync { .. } | PointingOffset { .. } | MountQuery { .. } | MountSpeedTest { .. }
            | StartTracking { .. } | StopTracking | Calibrate | StartGuiding { .. } | StopGuiding | StarGuideStart { .. } | StarGuideStop | StarGuideCalibrate | StarGuideDither { .. } | GuideAssistantStart { .. } | GuideAssistantStop | SetAutoFlip { .. } | CaptureStop | CloseCamera => true,
            ListCameras | GuideCameraList | GuideCameraConnect { .. } | GuideCameraDisconnect | GuideCameraSettings { .. } | SimGuideCameraDrop | StarGuideSettings(_) | StarGuideFlipped | GuideAssistant | ListFilterWheels | OpenFilterWheel { .. } | CloseFilterWheel | FilterWheelSelect { .. } | FilterWheelSettings { .. } | ListRotators
            | OpenRotator { .. } | CloseRotator | RotatorMove { .. } | RotatorHalt | RotatorSettings { .. } | RotatorSync { .. } | ListFlatCovers
            | OpenFlatCover { .. } | CloseFlatCover | FlatCoverCap { .. } | FlatCoverLight { .. } | ListFocusers | OpenFocuser { .. } | CloseFocuser
            | FocuserMove { .. } | FocuserHalt | FocuserSavePosition | AutofocusStart { .. } | AutofocusStop | AutofocusUndo | SetFocusRanges { .. } | StarFocusSpan { .. } | SetRefocusRecording { .. } | SetEclipse { .. } | EclipseNext { .. }
            | PlateSolve { .. } | SolveCancel | SimSolveScale { .. } | SimSolveDelay { .. } | SimReset | SolverSettings { .. } | SolverDownload { .. } | SetPowerOff { .. } | PowerOffAfterRun
            | SetCoolerOffWhenDone { .. } | EclipseRehearsal { .. } | FocuserSettings { .. } | OpenCamera { .. } | SetControl { .. } | SetCooler { .. } | WarmUp { .. } | CancelWarmUp
            | SetSite { .. } | SetAutoSiteSync { .. } | SetGotoSpeed { .. } | SimCameraDrop | SimCameraSilent { .. } | SetSequenceResume { .. } | CancelSequenceResume
            | SimPower { .. } | SetPowerSettings { .. } | DebugState
            | CalibrationLibrary | CalibrationCheck { .. } | DebugSnapshot | LastFrame(_) | SetLostFrames { .. } | SetKeepCalibrationFrames { .. } | SetFlipRotation { .. } | SetFlipAutofocus { .. } | SetRoi { .. }
            | SetBinning { .. } | SetReadMode { .. } | SetManualExposure { .. } | Expose | SaveLastExposure { .. } | SetSessionLog { .. } | CaptureProminence { .. }
            | CaptureDarks { .. } | CaptureDarkSeries { .. } | CaptureFlatDarks { .. } | SetDarkApplied { .. } | SetCoronagraph { .. } | SetProfile { .. } | SetColour { .. }
            | SetFocus { .. } | Collimation(_) | RefreshCatalog { .. } | ExportCatalog { .. } | GetTags { .. } | SetTag { .. } | SetGuideParams { .. } | SetGuideRealPulses { .. } | SetFlatApplied { .. }
            | CaptureSingle { .. } | CaptureLanes { .. } | CaptureBursts { .. } | SetBuffer { .. } | SetAfterBurst { .. } | SetDirectIo { .. } | AckNotices { .. } | PostNotice { .. }
            | SetStartup { .. } | CaptureFlats { .. } | CapturePause | CaptureResume | SetOptics { .. } | ListSetups | OpticsSampling { .. } | SaveSetup { .. }
            | DeleteSetup { .. } | SaveDrawing { .. } | ResetDrawing { .. } | SetGuideOffset { .. } | ClearGuideOffset { .. } | CorrectGuideSolve { .. } | ApplySetup { .. } => false,
            #[cfg(test)]
            TestStarCalibration(_) | TestStarCalibrationSide(..) | TestStarCalResult(_) | TestSimGuideBacklash(_) | TestSimGuideHidePrimary | TestSimGuideBlank(_) | TestSimGuideSensor(..) | TestSimGuideFrames | TestFlipSearch { .. } | TestFlipLevel { .. } | TestFlipHoldUntilSighted | TestFlipFraming { .. } | TestSliver { .. } | TestPointingStore(_) | TestHoldDrain(_) | TestCalibrateOverPulse | TestMotion { .. } | TestIntent => false,
        }
    }
    /// The window after a sync in which nothing may talk to the mount (the read-back is parked and not yet due).
    pub(super) fn sync_quiet(&self) -> bool {
        self.mnt.sync_readback.as_ref().is_some_and(|p| self.now() < p.due)
    }
    /// A sync waiting for its read-back that is due is finished (with or without a request waiting for its answer).
    pub(super) fn step_sync_readback(&mut self) {
        if self.mnt.sync_readback.as_ref().is_some_and(|p| self.now() >= p.due) {
            self.finish_sync_readback();
        }
    }
    /// Finishes a parked sync now, waiting out what is left of the 400 ms the mount needs: for anything that is about to move or stop the mount, so
    /// that, as with the old blocking sleep, nothing touches the mount between the sync and its read-back. Costs at most the old 400 ms, and only when
    /// something would have run in that window.
    pub(super) fn settle_sync_readback(&mut self) {
        let Some(due) = self.mnt.sync_readback.as_ref().map(|p| p.due) else { return };
        std::thread::sleep(due.saturating_duration_since(self.now()));
        self.finish_sync_readback();
    }
    /// Something of ours is about to move the mount without being asked (`MotionOwners::may_move_by_itself`).
    pub(super) fn mount_may_move_by_itself(&self) -> bool { self.motion_owners(self.now()).may_move_by_itself() }
    /// Reads where the mount points after a sync, tells the journal and the screen, and answers the request that waited for it.
    pub(super) fn finish_sync_readback(&mut self) {
        let Some(p) = self.mnt.sync_readback.take() else { return };
        let SyncReadback { target, name, ra, dec, before, off_px, off_centre, unknown_side, centred, reply, request_id, .. } = p;
        // the events of the read-back carry the request of the sync; the request that is running now gets its id back afterwards
        let running = crate::journal::current_request();
        crate::journal::set_current_request(request_id);
        let after = self.mnt.mount.equatorial_ok().map(|(r, d)| skyctl_tracking::solar::angular_separation_deg(r, d, ra, dec) * 60.0);
        self.event("mount_sync", json!({ "target": target, "before_arcmin": before, "after_arcmin": after, "centre_offset_px": off_px, "off_centre_px": off_centre.map(|_| off_px), "corrected_deg": off_centre, "ra_hours": ra, "dec_deg": dec, "side_known": !unknown_side, "centred": centred }));
        let framed = off_centre.map_or(String::new(), |d| format!(", which was {off_px:.0} px off the centre (the sync was corrected by {d:.2} degrees for that)"));
        self.notice("info", format!("The mount is synced to {name}{}{framed}{}.", if centred { " (the middle of the picture taken as its centre)" } else { "" }, before.map_or(String::new(), |b| if b >= 120.0 { format!(" (its model was {:.1} degrees off)", b / 60.0) } else { format!(" (its model was {b:.1}' off)") })));
        self.publish();
        crate::journal::set_current_request(running);
        let out = json!({ "target": target, "before_arcmin": before, "after_arcmin": after, "centre_offset_px": off_px, "off_centre_px": off_centre.map(|_| off_px), "corrected_deg": off_centre, "side_known": !unknown_side, "centred": centred });
        if let Some(r) = reply { let _ = r.send(Ok(out)); }
    }
    pub(super) fn cmd_pointing_offset(&mut self, learn: bool, clear: bool) -> Reply {
        if clear {
            self.pointing.prompt_after = None;
            self.pointing.store.clear();
            self.save_pointing();
            self.pointing.used = None;
            self.event("pointing_offset_cleared", json!({}));
            self.publish();
            return Ok(json!({ "cleared": true }));
        }
        if learn {
            let l = self.learn_pointing(true, self.now())?;
            self.publish();
            let mut r = json!({ "learned": true, "offset": l.used });
            if let (Some(o), Some((px, (e, n)))) = (r.as_object_mut(), l.off_centre) {
                let deg = (e * e + n * n).sqrt();
                o.insert("off_centre_px".into(), json!(px));
                o.insert("corrected_deg".into(), json!(deg));
                o.insert("message".into(), json!(format!("The object was {px:.0} px from the middle of the sensor: the offset was corrected for that by {deg:.2} degrees ({:.2} east, {:.2} north) using the guiding calibration.", e, n)));
            }
            return Ok(r);
        }
        Err(crate::msg::keyed("error.say_learn_or_clear", &[]))
    }
    pub(super) fn cmd_start_flip(&mut self, record_only: bool, restore: bool) -> Reply {
        if self.alt_az() { return Err(crate::msg::keyed("error.flip.alt_az", &[])); }
        // the automatic flip does not wait for the writer to empty its buffer (it has paused the recording); a person's flip does
        if !(self.flip.is_auto && matches!(self.capture.job, Job::Idle)) { self.require_idle()?; }
        self.require_not_parked()?;
        if self.flip.state.is_some() || self.goto.state.is_some() {
            return Err(crate::msg::keyed("error.a_goto_or_flip_is_already", &[]));
        }
        if !record_only {
            self.require_position_trusted()?;
        }
        let now_unix = skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        let pre = if restore {
            self.flip.last_flip.as_ref().and_then(|v| v.get("pre")).cloned().ok_or("no recorded position: record one before the flip")?
        } else {
            self.snapshot_pre(now_unix)?
        };
        if record_only {
            self.flip.last_flip = Some(json!({ "pre": pre }));
            let _ = crate::config::set(self.storage.config_file(), "last_flip", self.flip.last_flip.clone().unwrap_or_default());
            return Ok(json!({ "recorded": true }));
        }
        let f = |k: &str| pre.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
        // the position was recorded for a target (the Sun unless it says otherwise): carry the pointing by that target's own motion
        let pre_body = pre.get("target").and_then(|v| v.as_str()).and_then(skyctl_tracking::bodies::Body::from_id);
        let rate = rate_of_body(pre_body);
        let target_now = self.target_equatorial(Some(pre_body), now_unix).unwrap_or_else(|| skyctl_tracking::solar::sun_equatorial(now_unix));
        let base = skyctl_tracking::flip::carried_target((f("ra_hours"), f("dec_deg")), (f("sun_ra_hours"), f("sun_dec_deg")), target_now);
        let mount_ha_h = self.mount_meridian().map(|v| v.0);
        // The flip jump (ADR 0079) is what this mount moved by, at the same framing, the last times it flipped here: for a framing off the middle of the
        // sensor it is the best aim (it needs no picture direction); for a centred one it is the fallback when no offset of the new side is known.
        // Never invented: with none known the flip aims where the mount was, and searches.
        let from_side = mount_ha_h.map(crate::flipjump::side_before);
        let jump = self.flip.jump.zip(from_side);
        let framed_off = self.recorded_off_centre(&pre).is_some();
        let (mut target, flip_offset, framing) = if framed_off && jump.is_some() { (base, None, Value::Null) } else { self.flip_target_with_offset(base, target_now, &pre) };
        let mut jump_used = None;
        if let (None, Some((j, side))) = (flip_offset, jump) {
            let (jra, jdec) = j.from(side);
            target = crate::pointing::apply(base, jra, jdec);
            jump_used = Some(json!({ "dra_deg": jra, "ddec_deg": jdec, "n": j.n, "learned_unix": j.at, "from": side.word(), "aim_ra_hours": target.0, "aim_dec_deg": target.1 }));
        }
        let pre_offset = { let (sra, sdec) = (f("sun_ra_hours"), f("sun_dec_deg")); (pre.get("sun_ra_hours").is_some() && pre.get("ra_hours").is_some()).then(|| crate::pointing::measure((f("ra_hours"), f("dec_deg")), (sra, sdec))) };
        self.mnt.sync_ha_ref = self.site_time.site.map(|st| hour_angle_wrapped(skyctl_tracking::solar::local_sidereal_hours(now_unix, st.longitude), target.0)); // the side the mount takes now
        if flip_offset.is_some() || !framing.is_null() { self.event("flip_pointing_offset", json!({ "offset": flip_offset, "framing": framing })); }
        if let Some(j) = &jump_used { self.event("flip_jump_used", j.clone()); }
        let flags_before = self.mnt.mount.raw_flags();
        let auto = std::mem::take(&mut self.flip.is_auto);
        let was_guiding = matches!(self.guide.state, GuideState::Guiding(_));
        self.stop_guiding_quietly();
        if let Some(st) = self.site_time.site {
            let st = SiteTime { latitude_deg: st.latitude, longitude_east_deg: st.longitude, unix_secs: now_unix as i64, utc_offset_minutes: chrono::Local::now().offset().local_minus_utc() / 60 };
            if self.mnt.mount.port().ok_or("no mount connected")?.set_site_time(&st).is_ok() {
                self.site_time.sent = Some(st.unix_secs);
            }
        }
        self.mnt.mount.port().ok_or("no mount connected")?;
        self.flip.help = None;
        self.mnt.intent.begin("flip", true);
        if let Err(e) = self.mnt.mount.port().ok_or("no mount connected")?.goto_equatorial(target.0, target.1) { self.mnt.intent.end(); return Err(s(e)); }
        self.mnt.tracking = false;
        self.flip.last_flip = Some(json!({ "pre": pre, "started_unix": now_unix, "mount_hour_angle_h": mount_ha_h}));
        self.flip.state = Some(FlipState { started: self.now(), pre, moved: false, last_check: self.now(), slew_done_at: None, slew_s: None, phase: "slewing", centre: None, good_since: None, was_guiding, cal_gen: 0, rate,
            mount_ha_h, turned: None, cal_gen0: self.guide.cal_generation, not_in_view_since: None, flags_before, auto, sent: target, search: None, searched: None,
            pre_offset, from_side, jump_used, centring_since: None, nudges: 0, nudge_off: false, nudge: None, nudge_err: None, nudge_seen: Vec::new(), nudge_wait_since: None, hold_fixed: false, cal_from_centring: false });
        Ok(json!({ "target_ra_hours": target.0, "target_dec_deg": target.1 }))
    }
    pub(super) fn cmd_set_flip_rotation(&mut self, rotate_recordings: Option<bool>, rotate_live: Option<bool>) -> Reply {
        if let Some(on) = rotate_recordings { self.flip.rotate_recordings = on; }
        if let Some(on) = rotate_live { self.flip.rotate_live = on; }
        crate::config::set(self.storage.config_file(), "flip_rotation", json!({ "rotate_recordings": self.flip.rotate_recordings, "rotate_live": self.flip.rotate_live }))?;
        self.event("flip_rotation_settings", json!({ "rotate_recordings": self.flip.rotate_recordings, "rotate_live": self.flip.rotate_live, "active": self.flip.rotation.is_some() }));
        self.publish();
        Ok(json!({ "rotate_recordings": self.flip.rotate_recordings, "rotate_live": self.flip.rotate_live, "active": self.flip.rotation.is_some() }))
    }
    pub(super) fn cmd_set_auto_flip(&mut self, enabled: bool, record_min: f64, flip_min: f64) -> Reply {
        if !(1.0..=60.0).contains(&record_min) || !(0.0..=60.0).contains(&flip_min) {
            return Err(crate::msg::keyed("error.record_1_to_60_minutes_before", &[]));
        }
        if enabled && self.alt_az() { return Err(crate::msg::keyed("error.flip.alt_az", &[])); }
        self.flip.auto = AutoFlip { enabled, record_min, flip_min };
        if !enabled { self.flip.auto_pre = None; }
        self.flip.auto_done = false;
        self.flip.auto_late = false;
        crate::config::set(self.storage.config_file(), "auto_flip", json!(self.flip.auto))?;
        Ok(json!({}))
    }
    pub(super) fn cmd_start_tracking(&mut self, mode: String, x: Option<f64>, y: Option<f64>, radius: Option<f64>) -> Reply {
        self.require_not_flats()?;
        let f = self.cam.last_frame.as_ref().ok_or("no frame received yet")?;
        // a whole Sun in the frame says its own size (within 5 percent of the optics'): the fits of an arc later on (an eclipse, a cut disc) use it
        let disc = (mode == "limb" && radius.is_none() && self.profile.is_sun() && self.sun.measured_radius.is_none() && self.out.status.occluder.is_none())
            .then(|| skyctl_tracking::whole_disc_radius(f))
            .flatten()
            .filter(|r| self.sun.expected_radius.is_some_and(|e| (r / e - 1.0).abs() <= 0.05));
        let t = match mode.as_str() {
            "sun_disc" => Tracker::sun_disc(f),
            "limb" if self.profile == Profile::Moon => Tracker::limb_near(f, radius.or(self.moon_measured_radius()).or(self.sun.expected_radius), self.sun.expected_radius, super::sun::MOON_RADIUS_TOLERANCE),
            "limb" => Tracker::limb(f, radius.or(disc).or(self.sun.measured_radius).or(self.sun.expected_radius)),
            "planet" => Tracker::planet(f),
            "anchor" => Tracker::anchor(f, Vec2::new(x.ok_or("anchor needs x,y")?, y.ok_or("anchor needs x,y")?)),
            other => return Err(crate::msg::keyed("error.unknown_tracking_mode", &[("other", other.to_string())])),
        }
        .map_err(s)?;
        self.stop_guiding_quietly();
        let p = t.position();
        self.sun.tracker = Some(t);
        self.sun.disc_radius = disc;
        self.sun.model.reset();
        self.eclipse.occluder.reset();
        self.out.status.occluder = None; // the tracker's circle starts the model afresh
        self.sun.lost = false;
        Ok(json!({}))
    }
    pub(super) fn cmd_stop_tracking(&mut self) -> Reply {
        self.clear_resume();
        self.stop_guiding_quietly();
        self.sun.tracker = None;
        self.out.status.tracking = None;
        Ok(json!({}))
    }
    pub(super) fn cmd_calibrate(&mut self) -> Reply {
        self.require_ready_to_guide(false)?;
        self.guide.gdiag.cal_take(); // a fresh trace for this calibration
        self.begin_calibration();
        Ok(json!({}))
    }
    pub(super) fn cmd_start_guiding(&mut self, center: bool) -> Reply {
        self.require_ready_to_guide(true)?;
        // a driver that keeps the tracking rate itself puts its own on the first guide command: never when nobody knows what the mount runs
        if self.mnt.rate_source == RateSource::Unknown && self.mnt.tracking {
            return Err(crate::msg::keyed("error.the_tracking_rate_of_this_mount_is_not_known", &[]));
        }
        let pos = if center {
            let f = self.cam.last_frame.as_ref().ok_or("no frame received yet")?;
            Vec2::new(f.width as f64 / 2.0, f.height as f64 / 2.0)
        } else {
            self.sun.tracker.as_ref().unwrap().position().pos
        };
        self.out.status.guiding.target = Some((pos.x, pos.y));
        self.guide.gdiag.clear();
        let (q, ctx) = (self.guide_quality(), self.guide_mount_context());
        self.event("guiding_start", json!({ "target": [pos.x, pos.y], "centred": center, "quality": q, "mount": ctx,
            "calibration": self.guide.calibration.map(|c| json!({ "primary_dir": [c.primary_dir.x, c.primary_dir.y], "secondary_dir": [c.secondary_dir.x, c.secondary_dir.y], "rate": c.rate })) }));
        self.guide.state = GuideState::Guiding(SolarGuider::boxed(pos, self.guide.calibration.unwrap(), self.effective_guide_params()));
        self.guide.centring = center;
        self.guide.held_since = None;
        self.guide.forced = false;
        self.guide.drift_model.clear();
        self.guide.dead = None;
        Ok(json!({}))
    }
    pub(super) fn cmd_stop_guiding(&mut self) -> Reply {
        self.plan.resume_after_drop = None;
        self.plan.last_resume_save = self.now() - Duration::from_secs(3600); // the record says "not guiding" at the next tick
        self.stop_guiding_quietly();
        Ok(json!({}))
    }
    pub(super) fn cmd_set_guide_params(&mut self, window_s: f64, deadband_px: f64, gain: f64, speed: f64, fast_speed: f64, fast_above_px: f64, pause_while_recording: Option<bool>) -> Reply {
        let ok = (2.0..=60.0).contains(&window_s) && (0.0..=30.0).contains(&deadband_px) && (0.05..=1.0).contains(&gain) && (0.1..=0.9).contains(&speed) && (0.1..=0.9).contains(&fast_speed) && (2.0..=200.0).contains(&fast_above_px);
        if !ok {
            return Err(crate::msg::keyed("error.out_of_range_window_2_60", &[]));
        }
        self.guide.params = GuideParams { window: Duration::from_secs_f64(window_s), deadband_px, gain, speed, fast_speed, fast_above_px, ..self.guide.params };
        if let Some(p) = pause_while_recording { self.guide.pause_while_recording = p; }
        // a running guider takes the new numbers at its next judgement (the profile's own tuning and the optics floors on top, as at its start)
        let effective = self.effective_guide_params();
        if let GuideState::Guiding(g) = &mut self.guide.state { g.set_params(effective); }
        self.event("guide_params_set", json!({ "pause_while_recording": self.guide.pause_while_recording }));
        crate::config::set(self.storage.config_file(), "guide", json!({ "window_s": window_s, "deadband_px": deadband_px, "gain": gain, "speed": speed, "fast_speed": fast_speed, "fast_above_px": fast_above_px, "pause_while_recording": self.guide.pause_while_recording, "real_pulses": self.guide.params.real_pulses }))?;
        Ok(json!({}))
    }
    /// The setting "real-length pulses" (issue #540). Kept in the settings file with the other guide numbers; a running guider takes it at its next judgement.
    pub(super) fn cmd_set_guide_real_pulses(&mut self, enabled: bool) -> Reply {
        self.guide.params.real_pulses = enabled;
        let effective = self.effective_guide_params();
        if let GuideState::Guiding(g) = &mut self.guide.state { g.set_params(effective); }
        let gp = self.guide.params;
        self.event("guide_params_set", json!({ "pause_while_recording": self.guide.pause_while_recording, "real_pulses": enabled }));
        crate::config::set(self.storage.config_file(), "guide", json!({ "window_s": gp.window.as_secs_f64(), "deadband_px": gp.deadband_px, "gain": gp.gain, "speed": gp.speed, "fast_speed": gp.fast_speed, "fast_above_px": gp.fast_above_px, "pause_while_recording": self.guide.pause_while_recording, "real_pulses": enabled }))?;
        Ok(json!({ "real_pulses": enabled }))
    }
    pub(super) fn cmd_connect_mount(&mut self, driver: String, device: Option<String>) -> Reply {
        if self.mnt.connecting.is_some() {
            return Err(crate::msg::keyed("error.a_mount_connection_is_already_being", &[]));
        }
        // a real mount is opened on a thread of its own (`step_mount_connect` finishes it and answers): the engine keeps turning meanwhile
        if let Some(open) = self.mount_opener(&driver, device.as_deref()) {
            if self.mnt.pending.is_some() {
                // the automatic attempt goes on on its own thread until it ends; what it brings is closed there (and logged)
                log::info!("a mount connection was asked for while an automatic Bluetooth attempt was running: that attempt is given up");
                self.event("mount_reconnect_discarded", json!({ "driver": "bluetooth", "why": "a connection the person asked for replaced it" }));
            }
            self.disconnect_mount();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::Builder::new().name("mount-connect".into()).spawn(move || { let _ = tx.send(open()); }).map_err(|e| e.to_string())?;
            self.mnt.connecting = Some(MountConnecting { rx, driver, device, origin: self.mnt.dispatching, reply: None, request_id: crate::journal::current_request() });
            return Ok(json!({}));
        }
        self.connect_mount(&driver, device.as_deref())?;
        self.remember_connected_mount(driver, device);
        Ok(json!({}))
    }
    fn remember_connected_mount(&mut self, driver: String, device: Option<String>) {
        if driver != "simulator" {
            self.cam.startup.mount = Some((driver, device));
            self.save_startup();
        }
    }
    /// Finishes a connection `cmd_connect_mount` started on its own thread, once that thread has answered: the mount is adopted on the engine
    /// thread (all its calls from here on are the engine's), the startup choice is saved and the held reply is sent.
    pub(super) fn step_mount_connect(&mut self) {
        let Some(c) = &self.mnt.connecting else { return };
        let got = match c.rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(crate::msg::keyed("error.the_mount_connection_ended_without_an", &[])),
        };
        let Some(c) = self.mnt.connecting.take() else { return };
        crate::journal::set_current_request(c.request_id.clone());
        let res = got.map(|m| {
            self.disconnect_mount();
            self.adopt_mount(m);
            self.remember_connected_mount(c.driver, c.device);
            json!({})
        });
        if res.is_ok() { self.out.status.error = None; }
        self.check_link();
        self.publish();
        crate::journal::set_current_request(None);
        if let Some(reply) = c.reply { let _ = reply.send(res); }
    }
    /// How a mount is opened off the engine thread, or `None` for one that opens at once on it (the simulator, the tests' mock mounts).
    fn mount_opener(&self, driver: &str, device: Option<&str>) -> Option<Box<dyn FnOnce() -> Result<Box<dyn Mount>, String> + Send>> {
        #[cfg(test)]
        {
            if let Some((m, delay)) = crate::stopwatch::test_support::take_slow(driver) {
                return Some(Box::new(move || { std::thread::sleep(delay); Ok(m) }));
            }
            if crate::stopwatch::test_support::is_put(driver) { return None; }
        }
        if driver == "simulator" { return None; }
        let opts = skyctl_mount::ConnectOptions { ble_token: crate::config::read(self.storage.config_file()).get("zwo_ble_token").and_then(|v| v.as_str()).map(String::from) };
        let (sky, driver, device) = (self.cam.sky.clone(), driver.to_string(), device.map(String::from));
        Some(Box::new(move || skyctl_mount::connect_with(&driver, device.as_deref(), &sky, &opts).map_err(|e| e.to_string())))
    }
    pub(super) fn cmd_disconnect_mount(&mut self) -> Reply {
        // a connection still being opened is given up: its mount is closed when its thread finds nobody waiting
        if let Some(c) = self.mnt.connecting.take() {
            if let Some(reply) = c.reply { let _ = reply.send(Err(crate::msg::keyed("error.the_mount_connection_was_given_up", &[]))); }
        }
        self.disconnect_mount();
        self.cam.startup.mount = None;
        self.save_startup();
        Ok(json!({}))
    }
    pub(super) fn cmd_mount_query(&mut self, what: String) -> Reply {
        let reply = self.mnt.mount.query(&what).ok_or("no mount connected")?.map_err(s)?;
        Ok(json!({ "what": what, "reply": reply }))
    }
    /// DEBUG ONLY (issue #367, `POST /api/debug/mount/speed-test`, tag `moves`, not in the app): one axis of a Sky-Watcher at 400x to 800x sidereal for
    /// 0.5 to 3 s, to measure the rate a board really gives (the Wave 150i's 800x runs 2.24 times too fast). It runs ON the engine thread (nothing else
    /// can touch the mount meanwhile, the longest wait is the move plus the stop), and our stop is ALWAYS sent afterwards, success or not, through
    /// `send_our_stop`, so the stop is confirmed as every other stop of ours (stopwatch.rs) and a mount still moving is stopped again.
    pub(super) fn cmd_mount_speed_test(&mut self, axis: Axis, multiple: i64, duration_s: f64, unloaded: bool) -> Reply {
        if !unloaded { return Err(crate::msg::keyed("error.speed_test.unloaded", &[])); }
        if !(i64::from(skyctl_mount::skywatcher::SPEED_TEST_MIN)..=i64::from(skyctl_mount::skywatcher::SPEED_TEST_MAX)).contains(&multiple) {
            return Err(crate::msg::keyed("error.speed_test.multiple", &[("min", skyctl_mount::skywatcher::SPEED_TEST_MIN.to_string()), ("max", skyctl_mount::skywatcher::SPEED_TEST_MAX.to_string())]));
        }
        if !(skyctl_mount::skywatcher::SPEED_TEST_MIN_S..=skyctl_mount::skywatcher::SPEED_TEST_MAX_S).contains(&duration_s) {
            return Err(crate::msg::keyed("error.speed_test.duration", &[("min", skyctl_mount::skywatcher::SPEED_TEST_MIN_S.to_string()), ("max", skyctl_mount::skywatcher::SPEED_TEST_MAX_S.to_string())]));
        }
        if !self.mnt.mount.connected() { return Err(crate::msg::keyed("error.no_mount_connected", &[])); }
        if let Some(key) = self.speed_test_facts().refusal() { return Err(crate::msg::keyed(key, &[])); }
        if !self.mnt.mount.can_speed_test() { return Err(crate::msg::keyed("error.speed_test.not_skywatcher", &[])); }
        self.event("speed_test_start", json!({ "axis": if axis == Axis::Primary { "ra" } else { "dec" }, "multiple": multiple, "duration_s": duration_s }));
        // the engine's own bookkeeping says a move of ours runs (so a reading of the mount meanwhile is not "not ours"), and our stop ends it
        self.pad.manual_slew_until = self.now() + Duration::from_secs_f64(duration_s + 10.0);
        self.mnt.intent.begin("speed_test", false);
        let result = self.mnt.mount.port().ok_or("no mount connected")?.speed_test(axis, multiple as u32, Duration::from_secs_f64(duration_s));
        let stop = self.send_our_stop();
        match (result, stop) {
            (Ok(r), Ok(())) => {
                self.event("speed_test_done", json!({ "steady_multiple": r.steady_multiple, "average_multiple": r.average_multiple, "counts_before": r.counts_before, "counts_at_stop": r.counts_at_stop, "counts_after": r.counts_after }));
                Ok(serde_json::to_value(&r).map_err(s)?)
            }
            (Ok(_), Err(e)) => { self.event("speed_test_stop_failed", json!({ "error": e })); Err(format!("the speed test ran, but our final stop failed: {e}: switch the mount off if it keeps moving")) }
            (Err(e), stop) => { self.event("speed_test_failed", json!({ "error": e.to_string(), "stop_error": stop.err() })); Err(s(e)) }
        }
    }
    pub(super) fn speed_test_facts(&self) -> SpeedTestFacts {
        SpeedTestFacts {
            recording: !matches!(self.capture.job, Job::Idle) || self.capture.draining.is_some(),
            run: self.plan.current.is_some() || self.plan.seq_pending.is_some() || self.plan.paused.is_some() || self.plan.resume_at.is_some(),
            guiding: !matches!(self.guide.state, GuideState::Off) || !matches!(self.star.phase, star_guide::StarPhase::Off),
            slewing: self.mnt.state.slewing == Some(true) || self.goto.state.is_some() || self.park.op.is_some() || self.flip.state.is_some()
                || self.pad.axes.iter().any(|a| *a) || self.now() < self.pad.manual_slew_until || self.polar.turn.as_ref().is_some_and(|t| t.running()),
            tracking_target: self.sun.tracker.is_some(),
            parked: matches!(self.mnt.state.park, Some(ParkState::Parked) | Some(ParkState::Parking)),
            doubt: self.mnt.power_on_doubt != PowerOnDoubt::None,
        }
    }
    pub(super) fn cmd_set_site(&mut self, latitude: f64, longitude: f64) -> Reply {
        if !(-90.0..=90.0).contains(&latitude) || !(-180.0..=180.0).contains(&longitude) {
            return Err(crate::msg::keyed("error.latitude_must_be_90_90_and", &[]));
        }
        self.site_time.site = Some(Site { latitude, longitude });
        crate::config::set(self.storage.config_file(), "site", json!({ "latitude": latitude, "longitude": longitude }))?;
        Ok(json!({}))
    }
    pub(super) fn cmd_sync_site_time(&mut self) -> Reply {
        self.sync_site_time_now(false)?;
        self.publish();
        Ok(json!({ "site_time": self.out.status.mount.as_ref().and_then(|m| m.site_time.clone()) }))
    }
    /// The Go to top speed of the open mount (issue #678): the driver judges it (a refusal is the answer), it is kept for this model of mount and
    /// taken again when the mount connects. A Go to already running is not changed.
    pub(super) fn cmd_set_goto_speed(&mut self, x: f64) -> Reply {
        let key = self.mount_rate_key().ok_or_else(|| crate::msg::keyed("error.no_mount_connected", &[]))?;
        {
            let mut m = self.mnt.mount.port().ok_or_else(|| crate::msg::keyed("error.no_mount_connected", &[]))?;
            m.set_goto_speed(x).map_err(|e| e.to_string())?;
        }
        let mut all = crate::config::read(self.storage.config_file()).get("mount_goto_speed").and_then(|v| v.as_object().cloned()).unwrap_or_default();
        all.insert(key, json!(x));
        crate::config::set(self.storage.config_file(), "mount_goto_speed", serde_json::Value::Object(all))?;
        self.event("mount_goto_speed", json!({ "x": x }));
        self.publish();
        Ok(json!({}))
    }
    pub(super) fn cmd_set_auto_site_sync(&mut self, enabled: bool) -> Reply {
        crate::config::set(self.storage.config_file(), "auto_sync_site_time", json!(enabled))?;
        self.site_time.auto_sync_pref = enabled;
        if enabled {
            self.site_time.auto_sync_done = false; // the next read may send them
        }
        self.event("auto_sync_site_time", json!({ "enabled": enabled }));
        self.publish();
        Ok(json!({}))
    }
}

/// What keeps the debug speed test from moving the mount (issue #367): the first that holds gives its refusal, in this order.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct SpeedTestFacts {
    pub(super) recording: bool,
    pub(super) run: bool,
    pub(super) guiding: bool,
    pub(super) slewing: bool,
    pub(super) tracking_target: bool,
    pub(super) parked: bool,
    pub(super) doubt: bool,
}

impl SpeedTestFacts {
    pub(super) fn refusal(self) -> Option<&'static str> {
        if self.recording { Some("error.speed_test.recording") }
        else if self.run { Some("error.speed_test.run") }
        else if self.guiding { Some("error.speed_test.guiding") }
        else if self.slewing { Some("error.speed_test.slewing") }
        else if self.tracking_target { Some("error.speed_test.tracking_target") }
        else if self.parked { Some("error.speed_test.parked") }
        else if self.doubt { Some("error.speed_test.doubt") }
        else { None }
    }
}
