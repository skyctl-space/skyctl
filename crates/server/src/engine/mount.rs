use super::*;

/// How old the mount's position may be for learning the pointing offset: twice the interval it is read at, never under 3 s.
pub(super) fn pointing_max_age(every_ms: u64) -> Duration {
    Duration::from_millis((2 * every_ms).max(3_000))
}

/// How often the mount is asked where it points, in ms (see `Engine::read_mount_pointing`): an iOptron whose position reads answer quickly is asked
/// every second while the pad moves it, every 2 s while it slews and every 10 s at rest; one that is slow to answer every 5 s and 30 s; any other mount every 2 s while it slews and 5 s otherwise.
pub(super) fn pointing_every_ms(ioptron: bool, pad: bool, slewing: bool, slow_reply: bool) -> u64 {
    if !ioptron {
        return if slewing { 2_000 } else { 5_000 };
    }
    match (pad, slewing, slow_reply) {
        (true, _, false) => 1_000,
        (true, _, true) => 5_000,
        (false, true, false) => 2_000,
        (false, true, true) => 5_000,
        (false, false, false) => 10_000,
        (false, false, true) => 30_000,
    }
}

impl Engine {
    /// The dead-man lease of a held pad move (issue #446): an axis whose lease ran out without a renewal is stopped like a release (a stop of ours,
    /// confirmed through the stop watch only when the pad moves nothing else), and an event and a notice say so. The flag and the lease are
    /// cleared even when the mount does not take the command: the stop watch then resends it. A lease touches nothing but the pad (a Go to, a
    /// flip, a pulse and a calibration are refused while the pad moves, and have no lease).
    pub(super) fn step_pad_lease(&mut self) {
        if self.sync_quiet() { return; } // a lease that runs out in the window sends its stop right after it (the next turn)
        let now = self.now();
        for axis_no in 0..2 {
            let Some((deadline, lease_ms)) = self.pad.lease[axis_no] else { continue };
            if now < deadline {
                continue;
            }
            self.pad.lease[axis_no] = None;
            self.pad.speed[axis_no] = 0.0;
            let was_moving = self.pad.axes[axis_no];
            self.pad.axes[axis_no] = false;
            if !was_moving {
                continue;
            }
            // A Go to, a flip, a pulse or a calibration took the mount over since the press: a zero-speed command now would cut into it. The lease only ever stops its own pad move.
            if self.motion_owners(now).blocks_lease_stop() {
                continue;
            }
            let axis = if axis_no == 0 { Axis::Primary } else { Axis::Secondary };
            let sent = self.now();
            let error = match self.mnt.mount.port() {
                Some(mut m) => m.slew(axis, SlewSpeed::zero()).err().map(|e| e.to_string()),
                None => Some("no mount connected".into()),
            };
            self.pad.manual_slew_until = self.now() + Duration::from_secs(3);
            if !self.pad.axes.iter().any(|a| *a) {
                self.pad.stop_watch.arm(sent, self.now());
                self.mnt.intent.end(); // our stop was sent: the record goes
            }
            let silent_s = ((now.saturating_duration_since(deadline).as_secs_f64() + lease_ms as f64 / 1000.0) * 10.0).round() / 10.0;
            self.event("pad_lease_expired", json!({ "axis": if axis_no == 0 { "primary" } else { "secondary" }, "lease_s": lease_ms as f64 / 1000.0, "silent_s": silent_s, "error": error }));
            self.notice_key("warning", "notice.the_pad_button_was_held_but_the_page", &[]);
            self.publish();
        }
    }

    /// The mount says it is in alt-az mode (`MountState::alt_az`); a mount that does not say counts as equatorial.
    pub(super) fn alt_az(&self) -> bool { self.mnt.state.alt_az == Some(true) }

    /// Altitude (degrees) of where an alt-az mount points (of the target while its position is not read). None on any other mount, or with no site.
    pub(super) fn altaz_altitude(&self) -> Option<f64> {
        if !self.alt_az() { return None; }
        let st = self.site_time.site?;
        let now = skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        let (ra, dec) = self.mnt.pointing.filter(|(_, at)| at.elapsed() <= Duration::from_secs(60)).map(|p| p.0)
            .or_else(|| self.target_equatorial(self.target_body(), now))?;
        Some(skyctl_tracking::solar::alt_az(ra, dec, now, st.latitude, st.longitude).0)
    }

    /// A mount whose motors answered that they take no guide pulse is used for tracking and the pad only.
    pub(super) fn require_guide_pulses(&self) -> Result<(), String> {
        if self.mnt.mount.guide_refused() { return Err(crate::msg::keyed("error.guide.no_pulses", &[])); }
        Ok(())
    }

    /// Long exposures (star guiding, deep-sky runs) need an equatorial mount: an alt-az one turns the field while they run.
    pub(super) fn require_no_field_rotation(&self) -> Result<(), String> {
        if self.alt_az() { return Err(crate::msg::keyed("error.alt_az_field_rotation", &[])); }
        Ok(())
    }

    /// The mount's own hour angle (hours) and minutes to its meridian from its last reading of where it points, when that is recent.
    pub(super) fn mount_meridian(&self) -> Option<(f64, f64)> {
        let ((ra, _), at) = self.mnt.pointing?;
        let st = self.site_time.site?;
        if at.elapsed() > Duration::from_secs(60) { return None; }
        let now = skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        Some(skyctl_tracking::flip::meridian_timing(ra, skyctl_tracking::solar::local_sidereal_hours(now, st.longitude)))
    }

    /// A Go to or a flip is only sent when the mount's idea of where it points can be trusted: not on a mount without absolute encoders whose link
    /// was lost since it was last synced (issue #600; it may have been switched on again somewhere else, and then its model is wrong).
    pub(super) fn require_position_trusted(&self) -> Result<(), String> {
        if self.mnt.power_on_doubt == PowerOnDoubt::Position {
            return Err(crate::msg::keyed("error.the_mount_s_position_is_not_trusted", &[]));
        }
        Ok(())
    }

    /// A sync made the mount's pointing model right again; Home still goes to the position it was switched on at.
    pub(super) fn synced_after_doubt(&mut self) {
        if self.mnt.power_on_doubt == PowerOnDoubt::Position {
            self.mnt.power_on_doubt = PowerOnDoubt::HomeOnly;
            self.event("position_trusted_after_sync", json!({}));
            // "sync it before a Go to" is not true any more; what is left to say is about Home
            self.drop_power_on_notices();
            self.notice_key("info", "notice.the_mount_is_synced_home_still_goes", &[]);
        }
    }

    /// The doubt is gone or smaller: the notices that said what it was leave the screen (they stay in the log).
    pub(super) fn drop_power_on_notices(&mut self) {
        self.out.status.notices.retain(|n| !matches!(n.key.as_deref(), Some("notice.the_mount_came_back_but_it_may" | "notice.the_mount_is_synced_home_still_goes")));
    }

    /// Whether the mount is at home, as far as anything may say or assume it: not known while the position it was switched on at is in doubt
    /// (a mount without absolute encoders reads "home" wherever it was switched on, issue #600).
    pub(super) fn mount_at_home(&self) -> Option<bool> {
        if self.mnt.power_on_doubt != PowerOnDoubt::None { return None; }
        self.mnt.state.at_home
    }

    pub(super) fn require_not_parked(&self) -> Result<(), String> {
        match self.mnt.state.park {
            Some(ParkState::Parked) | Some(ParkState::Parking) => Err(crate::msg::keyed("error.the_mount_is_parked_unpark_it", &[])),
            _ => Ok(()),
        }
    }

    /// Reads the mount's real state every couple of seconds: it can be changed from outside (its own park
    /// button, another app), so the app must not assume it is still doing what we last told it.
    /// Asks the mount where it points: every 5 s (2 s while it slews). An iOptron's stop and tracking commands take 300 to 600 ms, but its position
    /// read (`:GEP#`) answered in 14 to 30 ms on a real HAE69C (2026-12-10): it is asked every second while the pad moves it (and for 3 s after
    /// the stop), every 5 s while it slews and every 10 s at rest, and every 30 s only if a read takes longer than 150 ms, because the engine
    /// thread waits for the reply. (Every 30 s it showed a stale position: a 1 degree pad move looked like no move at all.)
    pub(super) fn pointing_every_ms(&self) -> u64 {
        let ioptron = self.mnt.mount.info().is_some_and(|i| i.to_lowercase().contains("ioptron"));
        let pad = self.pad.axes.iter().any(|a| *a) || self.now() < self.pad.manual_slew_until;
        let slewing = self.mnt.state.slewing == Some(true);
        let slow_reply = self.mnt.pointing_read_ms.is_some_and(|ms| ms > 150);
        pointing_every_ms(ioptron, pad, slewing, slow_reply)
    }

    pub(super) fn read_mount_pointing(&mut self) {
        let every_ms = self.pointing_every_ms();
        if self.mnt.last_pointing_read.is_some_and(|t| t.elapsed() < Duration::from_millis(every_ms)) {
            return;
        }
        self.mnt.last_pointing_read = Some(self.now());
        // one failed read (a slow mount that answered late) keeps the last position, whose age grows; a driver that has none reports nothing
        let t = self.now();
        let moving_now = self.motion_owners(t).pointing_read_is_moving();
        match self.mnt.mount.equatorial() {
            Some(Ok(p)) => { self.mnt.pointing = p.map(|p| (p, self.now())); self.mnt.pointing_read_moving = moving_now; }
            Some(Err(_)) => {}
            None => self.mnt.pointing = None,
        }
        self.mnt.pointing_read_ms = Some(t.elapsed().as_millis());
        // with no camera, or in Still mode, nothing else publishes between commands: the new reading (and its age) would not reach the status
        if !self.cam.camera.is_open() || self.cam.manual_exposure { self.publish(); }
    }

    pub(super) fn poll_mount(&mut self) {
        // the 400 ms after a sync: nothing asks the mount anything (a position read now would be the old model with a fresh time, the stop watch and the
        // driver's pulse watch may send, the automatic site and time sync writes). One rule for all of them.
        if self.sync_quiet() { return; }
        self.check_link();
        self.persist_mount_rate();
        self.maybe_learn_pointing();
        self.maybe_learn_after_goto();
        self.maybe_learn_after_flip();
        self.maybe_learn_jump();
        self.maybe_restore_calibration();
        // a driver that confirms the end of its own pulses (ZWO) says what it found: `guide_pulse_stuck`, `mount_moving_not_ours`
        let notes = self.mnt.mount.port().map(|mut m| m.pulse_watch(Instant::now())).unwrap_or_default();
        for n in notes { self.event(n.kind, json!({ "ran_ms": n.ran_ms, "ended_by": n.ended_by })); }
        // while a stop of ours is being confirmed the mount is read at the shortest gap the HAE69C can take (stopwatch::MIN_GAP), not every 2 s
        let every = if self.pad.stop_watch.is_armed() { crate::stopwatch::MIN_GAP } else { Duration::from_secs(2) };
        if !self.mnt.mount.connected() || self.mnt.last_poll.elapsed() < every {
            return;
        }
        self.mnt.last_poll = self.now();
        if self.site_time.last_read.is_none_or(|t| t.elapsed() >= crate::sitetime::READ_INTERVAL) {
            self.read_mount_site_time();
            self.maybe_auto_sync_site_time();
        }
        self.read_mount_pointing();
        match self.mnt.mount.state() {
            Some(Ok(mut st)) => {
                self.overlay_park(&mut st);
                self.mnt.poll_failures = 0;
                if let Some(t) = st.tracking {
                    // A move we made ourselves (the slew pad, a Go to, a flip, going home, guiding pulses, calibration) makes the AM3 report
                    // "not tracking" for as long as it lasts, and it tracks again by itself afterwards. That is not "the mount stopped":
                    // follow it silently. A stop with no move of ours behind it is reported after a few seconds, with the mount's reason.
                    let now = self.now();
                    let owners = self.motion_owners(now);
                    let own_stop = owners.has(motion::MotionOwner::OwnStopWindow);
                    let moving = owners.explains_tracking_off();
                    if t == self.mnt.tracking || t || moving {
                        if t != self.mnt.tracking {
                            log::info!("mount tracking is now {}{}", if t { "on" } else { "off" }, if own_stop { " (after our own stop)" } else if moving { " (it is moving)" } else { " (changed outside SkyCtl)" });
                        }
                        self.mnt.tracking = t;
                        self.mnt.tracking_off_since = None;
                        self.mnt.tracking_off_noticed = false;
                        if t && self.drop_tracking_off_notice() {
                            self.publish();
                        }
                    } else {
                        let since = *self.mnt.tracking_off_since.get_or_insert(now);
                        if now.duration_since(since) >= Duration::from_secs(6) && !self.mnt.tracking_off_noticed {
                            self.mnt.tracking_off_noticed = true;
                            let why = self.mnt.mount.why_not_tracking();
                            if why.as_deref() == Some("it is tracking") {
                                self.mnt.tracking_off_since = None; // the flag was a blip: the mount says it tracks
                            } else {
                                log::info!("mount tracking is now off (changed outside SkyCtl): {}", why.as_deref().unwrap_or("no reason given"));
                                self.event("mount_stopped_tracking", json!({ "why": why }));
                                if !matches!(self.guide.state, GuideState::Off) {
                                    self.stop_guiding_quietly();
                                    self.out.status.error = Some(crate::msg::keyed("error.the_mount_stopped_tracking_changed_on", &[]));
                                }
                                self.notice_key("warning", "notice.mount_stopped_tracking", &[("reason", why.unwrap_or_else(|| "it gave no reason".into()))]);
                                self.mnt.tracking = false;
                            }
                        }
                    }
                }
                let changed = st != self.mnt.state;
                // Home and search home open a window (`pad.manual_slew_until`, 60 s and 120 s) because the mount reports "not tracking" while it goes; when the
                // move is seen finished the window goes too, or the next move (a pad press, the speed test) is refused for the rest of it (issue #367).
                if matches!(self.mnt.intent.observe_slewing(st.slewing).as_deref(), Some("home" | "search_home")) {
                    self.pad.manual_slew_until = self.now();
                }
                if changed {
                    self.journal_mount_changes(&st);
                }
                self.mnt.state = st;
                self.verify_our_stop(st.slewing);
                if changed {
                    self.publish(); // the state can change under us; show it now, not at the next command
                }
            }
            Some(Err(e)) => {
                self.mnt.poll_failures += 1;
                if self.mnt.poll_failures == 3 {
                    // A dead link (e.g. the mount re-enumerated on USB and our handle is stale): drop it and keep
                    // retrying the remembered device, instead of showing a mount that no longer answers.
                    log::warn!("lost contact with the mount: {e}");
                    // a mount that takes its position at power-on may have been switched off and on again: its zero and model are not trusted until synced (#600)
                    let power_on = self.mnt.mount.position_starts_at_power_on();
                    if power_on { self.mnt.power_on_doubt = PowerOnDoubt::Position; }
                    self.event("mount_link_lost", json!({ "link": "usb_or_serial", "position_untrusted": power_on }));
                    if power_on { self.forget_box_park(); } // while the mount can still be named
                    self.mnt.link_was_lost = true;
                    self.stop_guiding_quietly();
                    self.mnt.mount.detach();
                    self.mnt.tracking = false;
                    self.mnt.state = MountState::default();
                    self.mnt.poll_failures = 0;
                    self.out.status.error = Some(crate::msg::keyed("error.lost_contact_with_the_mount_reconnecting", &[("e", e.to_string())]));
                    if self.cam.startup.enabled && self.cam.startup.mount.is_some() {
                        self.cam.auto_until = Some(self.now() + Duration::from_secs(600));
                    }
                    self.publish(); // the screen stops showing a mount that no longer answers at once, not at the next change
                }
            }
            None => {}
        }
    }

    /// Confirms a stop WE sent (MountStop, the slew pad's release): see stopwatch.rs for the observations, the hypothesis and the two rules.
    /// Observed on the HAE69C: a stop is not always obeyed while the mount moves, and every command takes 300 to 600 ms. HYPOTHESIS: a
    /// command that arrives while the firmware is busy is dropped. So: inside a 5 s window after our own stop, while the mount still says
    /// "slewing", send `:Q#` again (3 times at most, 700 ms apart), and log every step. Outside that window, and for a motion we did not start
    /// (a hand controller, ASIAIR, the iOptron app on the same mount), NOTHING is sent: stopping someone else's move would be a worse bug
    /// than the one fixed here. Keep the window and the "not ours" rule when changing this. Pulses (guiding, calibration) are not part of it.
    pub(super) fn verify_our_stop(&mut self, slewing: Option<bool>) {
        use crate::stopwatch::Verdict;
        let now = self.now();
        // anything of ours that moves the mount now: a stop to confirm is then void (we started a new move), and "not ours" does not apply
        let owners = self.motion_owners(now);
        let new_motion = owners.voids_stop_confirmation();
        if new_motion {
            self.pad.stop_watch.disarm();
        }
        let ours = owners.is_ours();
        match self.pad.stop_watch.observe(now, slewing, ours) {
            Verdict::Nothing => {}
            Verdict::Confirmed { latency_ms, retries } => self.event("mount_stop_confirmed", json!({ "latency_ms": latency_ms, "retries": retries })),
            Verdict::Retry { attempt, since_ms } => {
                let reply = self.mnt.mount.port().map(|mut m| m.stop_again().map_err(|e| e.to_string()));
                let (reply, error) = match reply { Some(Ok(r)) => (Some(r), None), Some(Err(e)) => (None, Some(e)), None => (None, None) };
                self.event("mount_stop_retry", json!({ "attempt": attempt, "since_stop_ms": since_ms, "reply": reply, "error": error }));
            }
            Verdict::Unconfirmed { retries, since_ms } => {
                self.event("mount_stop_unconfirmed", json!({ "retries": retries, "since_stop_ms": since_ms }));
                self.notice_key("warning", "notice.the_mount_still_reports_moving_after", &[]);
                self.publish();
            }
            Verdict::NotOurs => self.event("mount_moving_not_ours", json!({ "note": "the mount reports slewing and nothing of ours is moving it: nothing is sent" })),
        }
    }

    /// A mount that comes back after a loss stays as it is (a power-cycled one is not tracking): say so, once, so a solve is not taken with trailed stars (#613).
    pub(super) fn say_tracking_is_off_after_reconnect(&mut self) {
        if !self.mnt.tracking && self.mnt.mount.connected() {
            self.notice_key("info", "notice.mount_back_tracking_off", &[]);
        }
    }

    /// Tracking is seen on again: the "tracking is off" notice of a reconnect is not true any more and leaves the screen (it stays in the log).
    fn drop_tracking_off_notice(&mut self) -> bool {
        let before = self.out.status.notices.len();
        self.out.status.notices.retain(|n| n.key.as_deref() != Some("notice.mount_back_tracking_off"));
        before != self.out.status.notices.len()
    }

    /// The mount is back: the "lost contact, reconnecting" message was true a moment ago and is not any more.
    pub(super) fn clear_lost_mount_message(&mut self) {
        if self.out.status.error.as_deref().is_some_and(|e| e.starts_with("lost contact with the mount")) {
            self.out.status.error = None;
        }
    }

    /// A Bluetooth link that dropped: stop guiding, drop the driver (which sends a stop where the link still allows
    /// it) and let the auto-reconnect retry. The mount is never left believed-connected while the link is gone.
    /// What the mount's own state changed since the last read, said once each (the journal, ADR 0054): a client that was away learns it.
    pub(super) fn journal_mount_changes(&self, st: &MountState) {
        let old = &self.mnt.state;
        if old.slewing == Some(true) && st.slewing == Some(false) {
            self.event("mount_slew_finished", json!({}));
        }
        if old.tracking.is_some() && st.tracking.is_some() && old.tracking != st.tracking {
            self.event("mount_tracking_changed", json!({ "tracking": st.tracking, "ours": self.goto.state.is_some() || self.flip.state.is_some() || self.guide.pulse.running() }));
        }
        if self.mnt.power_on_doubt == PowerOnDoubt::None && old.at_home.is_some() && st.at_home.is_some() && old.at_home != st.at_home {
            self.event("mount_home_changed", json!({ "at_home": st.at_home }));
        }
    }

    pub(super) fn check_link(&mut self) {
        let lost = self.mnt.mount.link().is_some_and(|l| l.kind == "ble" && !l.up);
        if !lost {
            return;
        }
        log::warn!("Bluetooth link to the mount lost");
        self.event("mount_link_lost", json!({ "link": "ble" }));
        self.stop_guiding_quietly();
        if let Some(mut m) = self.mnt.mount.port() {
            let _ = m.stop();
        }
        self.disconnect_mount();
        self.mnt.link_was_lost = true;
        self.out.status.error = Some(crate::msg::keyed("error.the_bluetooth_link_to_the_mount", &[]));
        if self.cam.startup.enabled && self.cam.startup.mount.is_some() {
            self.cam.auto_until = Some(self.now() + Duration::from_secs(600));
            self.cam.last_auto_try = self.now() - Duration::from_secs(5);
        }
        self.publish();
    }

    pub(super) fn connect_mount(&mut self, driver: &str, device: Option<&str>) -> Result<(), String> {
        self.disconnect_mount();
        let opts = skyctl_mount::ConnectOptions { ble_token: crate::config::read(self.storage.config_file()).get("zwo_ble_token").and_then(|v| v.as_str()).map(String::from) };
        #[cfg(test)]
        if let Some(m) = crate::stopwatch::test_support::take(driver) {
            self.adopt_mount(m);
            return Ok(());
        }
        let m = skyctl_mount::connect_with(driver, device, &self.cam.sky, &opts).map_err(s)?;
        self.adopt_mount(m);
        Ok(())
    }

    /// What the engine found when it took a mount over, for the log: the mount's tracking and the rate with where it comes from. (The line used to say
    /// "tracking stays off", which has not been true since a restart stopped forcing it: the state is read back, #585.)
    pub(super) fn connected_summary(&self) -> String {
        let rate = if self.mnt.rate_source == RateSource::Unknown { "unknown".to_string() } else { rate_word(self.mnt.rate).to_string() };
        format!("tracking {}, rate {} ({})", if self.mnt.tracking { "on" } else { "off" }, rate, self.mnt.rate_source.word())
    }

    /// The key the rate record of the connected mount goes under: its model, as the guiding calibration is keyed.
    pub(super) fn mount_rate_key(&self) -> Option<String> {
        self.mnt.mount.info().map(|i| crate::calstore::mount_model(&i))
    }

    /// The rate the app last set for this mount, and when, if the record is not older than a week.
    pub(super) fn recorded_mount_rate(&self) -> Option<(TrackingRate, i64)> {
        let key = self.mount_rate_key()?;
        let rec = crate::config::read(self.storage.config_file()).get("mount_rates")?.get(&key)?.clone();
        let rate: TrackingRate = serde_json::from_value(rec.get("rate")?.clone()).ok()?;
        let at = rec.get("at")?.as_i64()?;
        ((0..=7 * 86400).contains(&(chrono::Utc::now().timestamp() - at))).then_some((rate, at))
    }

    /// The Star rate a deep-sky box holds by default: under the Deep sky profile, on a mount that is not tracking, until a rate is set by the app or
    /// the person after the connect. It is only what is shown and what goes out WITH the person's tracking switch: nothing is sent for it on its own.
    pub(super) fn default_rate(&self) -> Option<TrackingRate> {
        // every set of ours leaves `rate_persisted` empty until `persist_mount_rate` has noted it
        let untouched = !self.mnt.rate_chosen && self.mnt.rate_persisted.is_some();
        (self.profile == Profile::DeepSky && !self.mnt.tracking && untouched).then_some(TrackingRate::Sidereal)
    }

    /// Writes the rate the app has set to the record when it changed, so that a mount that cannot report it shows it after a restart. A change
    /// also ends the "this is the app's own record" note, since the owner or the app has just set it again.
    pub(super) fn persist_mount_rate(&mut self) {
        let Some(key) = self.mount_rate_key() else { return };
        if self.mnt.rate_persisted == Some(self.mnt.rate) { return; }
        self.mnt.rate_persisted = Some(self.mnt.rate);
        self.mnt.rate_chosen = true;
        self.mnt.rate_record = None;
        let mut all = crate::config::read(self.storage.config_file()).get("mount_rates").and_then(|v| v.as_object().cloned()).unwrap_or_default();
        all.insert(key, json!({ "rate": self.mnt.rate, "at": chrono::Utc::now().timestamp() }));
        let _ = crate::config::set(self.storage.config_file(), "mount_rates", Value::Object(all));
    }

    /// Gives a newly connected mount the Go to speed saved for its model (issue #678); a refused value (the cap changed) leaves the driver's default.
    fn load_goto_speed(&mut self) {
        let Some(key) = self.mount_rate_key() else { return };
        let Some(x) = crate::config::read(self.storage.config_file()).get("mount_goto_speed").and_then(|v| v.get(&key)).and_then(|v| v.as_f64()) else { return };
        let ok = self.mnt.mount.port().map(|mut m| m.set_goto_speed(x).is_ok()).unwrap_or(false);
        self.event("mount_goto_speed_loaded", json!({ "x": x, "ok": ok }));
    }

    pub(super) fn adopt_mount(&mut self, m: Box<dyn Mount>) {
        // a different kind of mount than the one that was lost: nothing to doubt; the same kind: the doubt stays until a sync or the owner's word
        if !m.position_starts_at_power_on() {
            self.mnt.power_on_doubt = PowerOnDoubt::None;
            self.drop_power_on_notices();
        } else if self.mnt.power_on_doubt != PowerOnDoubt::None {
            self.event("mount_position_untrusted", json!({ "doubt": format!("{:?}", self.mnt.power_on_doubt) }));
            self.drop_power_on_notices(); // one is enough, and it says what holds now
            if self.mnt.power_on_doubt == PowerOnDoubt::Position {
                self.notice_key("warning", "notice.the_mount_came_back_but_it_may", &[]);
            } else {
                self.notice_key("info", "notice.the_mount_is_synced_home_still_goes", &[]);
            }
        }
        self.mnt.mount.attach(m);
        self.mnt.reconnect_log = Default::default(); // connected: what the automatic attempts counted starts over
        self.mnt.intent.mount_info = self.mnt.mount.info();
        self.load_park_record();
        self.load_goto_speed();
        self.recover_intent(); // a move of ours that a previous process left running is stopped before anything else is done with the mount
        // Connecting never changes the mount's tracking; read back what it is actually doing.
        self.mnt.tracking = false;
        self.mnt.state = MountState::default();
        if let Some(Ok(mut st)) = self.mnt.mount.state() {
            self.overlay_park(&mut st);
            self.mnt.tracking = st.tracking.unwrap_or(false);
            self.mnt.state = st;
        }
        // the rate the mount holds, not the engine's default (a reconnect used to show Solar while the mount was on the lunar rate, #216)
        self.mnt.rate_record = None;
        self.mnt.rate_chosen = false;
        self.mnt.rate_source = RateSource::Set;
        if let Some(Ok(Some(r))) = self.mnt.mount.tracking_rate() {
            self.mnt.rate = r;
            self.mnt.rate_source = RateSource::Read;
        } else if let Some((r, at)) = self.recorded_mount_rate() {
            // a mount that cannot report its rate (Sky-Watcher, OnStep): the last rate the app set for it, kept across a restart (#368). The mount is not
            // written to: a driver that holds the rate itself is only told, so that the guider's retiming does not put another one.
            self.mnt.rate = r;
            self.mnt.rate_source = RateSource::Record;
            self.mnt.rate_record = Some((r, at));
            if let Some(mut m) = self.mnt.mount.port() { m.adopt_tracking_rate(r); }
            self.event("mount_rate_from_record", json!({ "rate": rate_word(r), "at": at }));
        } else if self.mnt.tracking {
            // found tracking (the service restarted under it), at a rate it cannot tell and the app never recorded: a rate shown would be a guess (#368, #585)
            self.mnt.rate_source = RateSource::Unknown;
        }
        self.event("mount_rate_at_connect", json!({ "source": self.mnt.rate_source.word(), "rate": rate_word(self.mnt.rate), "tracking": self.mnt.tracking }));
        self.mnt.rate_persisted = Some(self.mnt.rate); // only a change from here on is written
        self.load_pointing();
        // A link that was lost may have been a power cycle, and a power-cycled mount starts again from its own default model; a re-plug of the
        // same mount cannot be told from it by anything we can read (its position after a power cycle is "home", but so is a parked mount's), so
        // every reconnection after a loss forgets what was learned (#612). A first connection and one the person asked for keep it.
        if std::mem::take(&mut self.mnt.link_was_lost) {
            self.forget_pointing_offsets("mount_reconnected_after_link_loss");
        }
        self.site_time.mount = None;
        self.site_time.mount_reports = None;
        self.site_time.sent = None;
        self.site_time.last_read = None;
        self.site_time.auto_sync_done = false;
        self.read_mount_site_time();
        self.maybe_auto_sync_site_time();
    }

    /// Sends the Pi's saved site and clock to the mount and reads them back. Moves nothing. `auto`: the engine did it by itself on connecting.
    pub(super) fn sync_site_time_now(&mut self, auto: bool) -> Result<(), String> {
        if !self.mnt.mount.connected() {
            return Err(crate::msg::keyed("error.no_mount_connected", &[]));
        }
        let site = self.site_time.site.ok_or("set your site first: Settings > Site and clock (latitude and longitude), or Use my location on the Aim tab")?;
        self.require_not_parked()?;
        if self.mnt.state.slewing == Some(true) || self.goto.state.is_some() || self.flip.state.is_some() {
            return Err(crate::msg::keyed("error.the_mount_is_slewing_wait_until", &[]));
        }
        if self.mnt.mount.site_time_locked() {
            // by itself nothing is said: the mount keeps what it was aligned with
            return if auto { Ok(()) } else { Err(crate::msg::keyed("error.mount.site_time_locked", &[])) };
        }
        let now = unix_now_f64();
        let st = SiteTime { latitude_deg: site.latitude, longitude_east_deg: site.longitude, unix_secs: now as i64, utc_offset_minutes: local_offset_minutes() };
        let before = self.site_time.mount.map(|(m, ..)| m);
        self.mnt.mount.port().ok_or("no mount connected")?.set_site_time(&st).map_err(|e| e.to_string())?;
        self.site_time.sent = Some(st.unix_secs);
        self.read_mount_site_time();
        self.event(if auto { "mount_site_time_auto_sync" } else { "mount_site_time_sync" }, json!({ "latitude": site.latitude, "longitude_east": site.longitude, "unix": st.unix_secs, "utc_offset_minutes": st.utc_offset_minutes,
            "mount_before": before.map(|m| json!({ "latitude": m.latitude_deg, "longitude_east": m.longitude_east_deg, "unix": m.unix_secs, "utc_offset_minutes": m.utc_offset_minutes })),
            "ntp_synchronized": self.site_time.ntp_sync }));
        Ok(())
    }

    /// Once per connection, when the mount's clock or place is off and the Pi's own clock is trustworthy, sends the Pi's site and time
    /// (setting `auto_sync_site_time`, on by default). A mount without a clock battery restarts from a default time at every power-up, so it needs this
    /// every session; nothing is sent when the Pi's clock is not synchronised to a time server (it could be the wrong one), when no site is saved,
    /// or while the mount moves. These are set commands that move nothing.
    pub(super) fn maybe_auto_sync_site_time(&mut self) {
        if self.site_time.auto_sync_done || !self.mnt.mount.connected() {
            return;
        }
        if !self.site_time.auto_sync_pref {
            return;
        }
        let Some(site) = self.site_time.site else { return };
        let can_set = self.mnt.mount.can_set_site_time();
        if self.site_time.mount_reports.is_none() || (self.site_time.mount.is_none() && !can_set) {
            return; // nothing read yet (try again at the next read), or nothing that could be sent
        }
        if self.site_time.ntp_sync != Some(true) || self.mnt.state.slewing == Some(true) || self.goto.state.is_some() || self.flip.state.is_some() {
            return; // try again at the next read
        }
        self.site_time.auto_sync_done = true;
        let compared = self.site_time.mount.map(|(mst, _, at)| crate::sitetime::compare(mst, Some((site.latitude, site.longitude)), unix_now_f64(), local_offset_minutes(), at));
        let Some(why) = auto_send_why(compared) else { return };
        match self.sync_site_time_now(true) {
            Ok(()) => log::info!("mount: sent the Pi's site and time ({why})"),
            Err(e) => self.out.status.error = Some(crate::msg::keyed("error.could_not_send_the_site_and", &[("e", e.to_string())])),
        }
    }

    /// Asks the mount for its own site and clock (read-only) and keeps the answer with the Pi's clock at that moment. A mount that cannot
    /// say leaves nothing; a failed read keeps the last answer and is tried again at the next interval.
    pub(super) fn read_mount_site_time(&mut self) {
        self.site_time.last_read = Some(self.now());
        let before = unix_now_f64();
        match self.mnt.mount.read_site_time() {
            Some(Ok(Some(mst))) => {
                let after = unix_now_f64();
                self.site_time.mount = Some((mst, (before + after) / 2.0, after as i64));
                self.site_time.mount_reports = Some(true);
            }
            Some(Ok(None)) => {
                self.site_time.mount = None;
                self.site_time.mount_reports = Some(false);
            }
            Some(Err(e)) => log::warn!("reading the mount's site and time: {e}"),
            None => {}
        }
    }

    pub(super) fn disconnect_mount(&mut self) {
        self.mnt.sync_ha_ref = None;
        self.mnt.position_synced_at = None;
        self.mnt.pending = None;
        self.stop_guiding_quietly();
        self.park.op = None;
        self.mnt.mount.detach();
        // where the mount that goes pointed says nothing about the next one: kept, it was shown as the new mount's position until its first read
        self.mnt.pointing = None;
        self.mnt.last_pointing_read = None;
        self.mnt.pointing_read_ms = None;
        self.mnt.pointing_read_moving = false;
        self.mnt.tracking = false;
        self.mnt.state = MountState::default();
        self.guide.calibration = None;
        self.guide.cal_side = None;
        self.guide.cal_check = None;
    }
}
