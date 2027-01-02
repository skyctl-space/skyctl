use super::*;

/// The low-battery stop that has run: when, and when the computer is to be powered off (when that is switched on).
pub(super) struct LowBatteryStop {
    pub(super) at: Instant,
    pub(super) poweroff_at: Option<Instant>,
}

/// Powering the Pi off when a recording finishes by itself: the mount goes home, the stacking finishes, a countdown the owner can cancel, then
/// `systemctl poweroff` (allowed by the package's polkit rule, for that action only). Never after a stopped or failed recording, never with the camera's
/// cooler on (the cooler is the owner's), and not left armed for ever.
pub(super) struct PowerOff {
    pub(super) armed_at: Instant,
    /// When it was armed, in Unix seconds: kept across a restart so that its 24 hours do not start over.
    pub(super) armed_unix: u64,
    pub(super) phase: PowerOffPhase,
    pub(super) since: Instant,
    pub(super) countdown_until: Option<Instant>,
}

#[derive(Copy, Clone, PartialEq)]
pub(super) enum PowerOffPhase { Armed, WaitingMount, WaitingStacker, Countdown }

pub(super) const POWER_OFF_ARMED_FOR: Duration = Duration::from_secs(24 * 3600);

pub(super) const POWER_OFF_MOUNT_WAIT: Duration = Duration::from_secs(10 * 60);

pub(super) const POWER_OFF_STACKER_WAIT: Duration = Duration::from_secs(3 * 3600);

/// The countdown before the power-off: 60 s (2 s in tests; `SKYCTL_POWER_OFF_COUNTDOWN_S` sets it, for the browser tests).
pub(super) fn power_off_countdown() -> Duration {
    if cfg!(test) { return Duration::from_secs(2); }
    Duration::from_secs(std::env::var("SKYCTL_POWER_OFF_COUNTDOWN_S").ok().and_then(|v| v.parse().ok()).unwrap_or(60))
}

/// `SKYCTL_POWER_OFF_DRY_RUN` set: the power-off is announced and not done (the browser tests run the whole flow on it).
pub(super) fn power_off_dry_run() -> bool { std::env::var_os("SKYCTL_POWER_OFF_DRY_RUN").is_some() }

/// Calls of the power-off in tests (it is counted, never run).
#[cfg(test)]
pub(crate) static POWER_OFF_CALLS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The settings file of each engine that powered off in a test, so that a test can ask about its own box and not about the whole process.
#[cfg(test)]
pub(crate) static POWER_OFF_FROM: std::sync::Mutex<Vec<std::path::PathBuf>> = std::sync::Mutex::new(Vec::new());

/// The permission to power the Pi off is there: the polkit rule the package installs.
pub(super) fn power_off_available() -> bool {
    if cfg!(test) || power_off_dry_run() {
        return true;
    }
    // Asked of polkit itself: the rules folder is not readable by the account that runs the recorder, so the rule file cannot be looked for.
    // A yes is kept; a no is asked again after a minute (polkit may not have loaded the package's rule yet when the server starts).
    static ASKED: std::sync::Mutex<Option<(Instant, bool)>> = std::sync::Mutex::new(None);
    let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, ok)) = *asked {
        if ok || at.elapsed() < Duration::from_secs(60) {
            return ok;
        }
    }
    let ok = std::process::Command::new("pkcheck")
        .args(["--action-id", "org.freedesktop.login1.power-off", "--process", &std::process::id().to_string()])
        .stdin(std::process::Stdio::null())
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    *asked = Some((Instant::now(), ok));
    ok
}

impl Engine {
    /// Stops waiting to power the Pi off (the owner switched it off, or something said not to), with a notice when there is a reason to give.
    pub(super) fn power_off_disarm(&mut self, why: Option<&str>) {
        if self.power.off.take().is_some() {
            self.event("power_off_cancelled", json!({ "why": why }));
            if let Some(w) = why { self.notice("warning", w.to_string()); }
            self.out.status.power_off = None;
            self.sync_power_off_record();
            self.publish();
        }
    }

    /// The mount's link was lost while the power-off waited for it to reach home or park: the power-off is cancelled, with a notice and a journal event.
    fn power_off_cancel_mount_lost(&mut self) {
        if self.power.off.take().is_some() {
            self.event("power_off_cancelled", json!({ "why": "mount_link_lost" }));
            self.notice_key("error", "notice.power_off_cancelled_the_mount_link_was_lost", &[]);
            self.out.status.power_off = None;
            self.sync_power_off_record();
            self.publish();
        }
    }

    /// A recording finished by itself: if powering off is armed, the mount goes home (once, if the recording was not already asked to), and the Pi waits
    /// for it and for the stacking, then counts down. Not with the camera's cooler on.
    pub(super) fn power_off_after_capture(&mut self, home_done: bool) {
        // the cooler: when either the power-off or the cooler switch is armed, a cooler that is on is switched off at once
        let cooler_on = self.out.status.camera.as_ref().is_some_and(|c| c.cooler.available && c.cooler.on);
        let cooler_only = self.power.cooler_off_armed.take().is_some();
        if (cooler_only || self.power.off.is_some()) && cooler_on {
            let r = self.handle(Command::SetCooler { req: skyctl_core::CoolerRequest { on: Some(false), target_c: None, fan: None, heater: None } });
            match r {
                Ok(_) => {
                    self.event("cooler_off_when_done", json!({}));
                    self.notice_key("info", "notice.the_recording_is_finished_the_camera", &[]);
                }
                Err(e) => {
                    self.notice_key("error", "notice.the_recording_is_finished_but_the", &[("e", e.to_string())]);
                    if self.power.off.is_some() { self.power_off_disarm(Some("The Pi was not powered off: the cooler is still on.")); }
                    return;
                }
            }
        }
        if self.power.off.is_none() { return; }
        let now = self.now();
        let phase = if self.mnt.mount.connected() {
            if !home_done { self.home_after_capture(); }
            PowerOffPhase::WaitingMount
        } else {
            PowerOffPhase::WaitingStacker
        };
        if let Some(p) = self.power.off.as_mut() { p.phase = phase; p.since = now; }
        self.event("power_off_waiting", json!({ "phase": match phase { PowerOffPhase::WaitingMount => "mount", _ => "stacker" } }));
        self.step_power_off();
    }

    /// Moves the power-off along: the cooler off, the mount home, the stacking done, the countdown, then the power-off itself.
    pub(super) fn step_power_off(&mut self) {
        if self.power.cooler_off_armed.is_some_and(|t| t.elapsed() > POWER_OFF_ARMED_FOR) {
            self.power.cooler_off_armed = None;
            self.notice_key("warning", "notice.switching_the_cooler_off_was_armed", &[]);
        }
        let cooler_armed = self.power.cooler_off_armed.is_some();
        if self.out.status.cooler_off_when_done != cooler_armed { self.out.status.cooler_off_when_done = cooler_armed; self.publish(); }
        self.sync_power_off_record(); // the phase and whether a recording runs are what a restart would need
        let Some(po) = self.power.off.as_ref() else {
            if self.out.status.power_off.is_some() { self.out.status.power_off = None; }
            let available = power_off_available();
            if self.out.status.power_off_available != available { self.out.status.power_off_available = available; self.publish(); }
            return;
        };
        let now = self.now();
        let (phase, since, armed_at, until) = (po.phase, po.since, po.armed_at, po.countdown_until);
        if now.duration_since(armed_at) > POWER_OFF_ARMED_FOR {
            self.power_off_disarm(Some("Powering the Pi off was armed for 24 hours and no recording finished: it is switched off again."));
            return;
        }
        match phase {
            PowerOffPhase::Armed => {}
            PowerOffPhase::WaitingMount => {
                // WaitingMount is only entered with a connected mount (power_off_after_capture), so a mount that is not connected now lost its link
                // while we waited: it may not be home or parked, and a computer powered off with the mount tracking is what nobody wants.
                if !self.mnt.mount.connected() {
                    self.power_off_cancel_mount_lost();
                    return;
                }
                let home = self.out.status.mount.as_ref().is_some_and(|m| m.at_home == Some(true) || matches!(m.park, Some(ParkState::Parked)));
                if home {
                    if let Some(p) = self.power.off.as_mut() { p.phase = PowerOffPhase::WaitingStacker; p.since = now; }
                } else if now.duration_since(since) > POWER_OFF_MOUNT_WAIT {
                    self.power_off_disarm(Some("The mount did not reach home in 10 minutes, so the Pi was not powered off."));
                    return;
                }
            }
            PowerOffPhase::WaitingStacker => {
                let idle = matches!(self.capture.job, Job::Idle) && self.capture.draining.is_none() && self.after.jobs.is_empty();
                if idle {
                    if let Some(p) = self.power.off.as_mut() { p.phase = PowerOffPhase::Countdown; p.countdown_until = Some(now + power_off_countdown()); }
                    self.notice_key("warning", "notice.pi_powers_off_countdown", &[("seconds", power_off_countdown().as_secs().to_string())]);
                } else if now.duration_since(since) > POWER_OFF_STACKER_WAIT {
                    self.power_off_disarm(Some("The stacking did not finish in 3 hours, so the Pi was not powered off."));
                    return;
                }
            }
            PowerOffPhase::Countdown => {
                if !matches!(self.capture.job, Job::Idle) {
                    self.power_off_disarm(Some("A new recording started: the Pi will not be powered off."));
                    return;
                }
                if until.is_some_and(|u| now >= u) {
                    self.power_off_now();
                    return;
                }
            }
        }
        let po = self.power.off.as_ref().unwrap();
        let st = match po.phase {
            PowerOffPhase::Armed => PowerOffStatus { phase: "armed", seconds_left: None, message: "Armed: when a recording finishes by itself the mount goes home, the stacking finishes and the Pi powers off.".into() },
            PowerOffPhase::WaitingMount => PowerOffStatus { phase: "waiting_mount", seconds_left: None, message: "The recording finished: waiting for the mount to reach home.".into() },
            PowerOffPhase::WaitingStacker => PowerOffStatus { phase: "waiting_stacker", seconds_left: None, message: "Waiting for the stacking and the files to be written.".into() },
            PowerOffPhase::Countdown => {
                let left = po.countdown_until.map_or(0.0, |u| u.saturating_duration_since(now).as_secs_f64()).ceil() as u32;
                PowerOffStatus { phase: "countdown", seconds_left: Some(left), message: format!("The Pi powers off in {left} s.") }
            }
        };
        let available = power_off_available();
        if self.out.status.power_off.as_ref() != Some(&st) || self.out.status.power_off_available != available {
            self.out.status.power_off = Some(st);
            self.out.status.power_off_available = available;
            self.publish();
        }
    }

    pub(super) fn power_off_now(&mut self) {
        self.event("power_off", json!({}));
        log::warn!("the recording finished by itself and powering off was armed: powering the Pi off");
        self.power.off = None;
        self.out.status.power_off = None;
        self.sync_power_off_record();
        #[cfg(test)]
        {
            POWER_OFF_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            POWER_OFF_FROM.lock().unwrap_or_else(|e| e.into_inner()).push(self.storage.config_file().to_path_buf());
        }
        #[cfg(not(test))]
        if power_off_dry_run() {
            self.notice_key("warning", "notice.dry_run_the_pi_would_be", &[]);
        } else {
            match std::process::Command::new("systemctl").arg("poweroff").output() {
                Ok(o) if o.status.success() => {}
                Ok(o) => self.notice_key("error", "notice.pi_power_off_failed", &[("reason", String::from_utf8_lossy(&o.stderr).trim().to_string())]),
                Err(e) => self.notice_key("error", "notice.the_pi_could_not_be_powered", &[("e", e.to_string())]),
            }
        }
        self.publish();
    }

    /// Writes what a restart of the service (an update, a crash) would need to put tracking and guiding back (`resume` in the config), every 20 seconds
    /// while a real camera tracks a target: never for the simulator, so a test or a demo is not resumed. Anything the user does to stop clears it.
    /// Every two seconds: the power readings become the status, and three rules run. A Raspberry Pi's under-voltage is said once per episode and counted;
    /// a falling battery is warned about (15 and 10 percent) and, at the chosen level while it discharges, the recording is stopped and flushed (and the
    /// computer powered off, if that is switched on); and the computer is kept awake when the settings and the machine call for it.
    pub(super) fn step_power(&mut self, force: bool) {
        if !force && self.power.last_step.elapsed() < Duration::from_secs(2) { return; }
        self.power.last_step = self.now();
        let now = self.now();
        let snap = self.power.override_.clone().unwrap_or_else(|| self.power.src.lock().map(|g| g.clone()).unwrap_or_default());
        let sdk = self.power.sdk_src.lock().map(|g| g.clone()).unwrap_or_default();
        if sdk != self.out.status.camera_sdk {
            if let Some(p) = sdk.first() { self.event("camera_sdk_problem", json!({ "driver": p.driver, "kind": p.kind, "product": p.product })); }
            self.out.status.camera_sdk = sdk;
        }
        let toup = crate::sdkcheck::toupcam_info();
        if toup != self.out.status.toupcam_sdk { self.out.status.toupcam_sdk = toup; }
        let qhy = crate::sdkcheck::qhy_info();
        if qhy != self.out.status.qhy_sdk { self.out.status.qhy_sdk = qhy; }
        let recording = !matches!(self.capture.job, Job::Idle);

        // the supply
        let uv = snap.pi.as_ref().is_some_and(|p| p.undervoltage_now);
        if uv && !self.power.uv_prev {
            self.power.uv_events += 1;
            self.power.uv_since = Some(now);
            self.power.uv_stopped = false;
            self.event("undervoltage_start", json!({ "input_v": snap.pi.as_ref().and_then(|p| p.input_v), "recording": recording }));
            self.notice_key("warning", "notice.the_power_supply_is_too_weak", &[]);
        } else if !uv && self.power.uv_prev {
            self.event("undervoltage_end", json!({ "seconds": self.power.uv_since.map(|t| t.elapsed().as_secs()) }));
            self.power.uv_since = None;
        }
        self.power.uv_prev = uv;
        if let Some(v) = snap.pi.as_ref().and_then(|p| p.input_v) { self.power.lowest_v = Some(self.power.lowest_v.map_or(v, |l| l.min(v))); }
        let uv_stop_s = self.power.settings.undervoltage_stop_s;
        if uv && uv_stop_s > 0.0 && !self.power.uv_stopped && recording && self.power.uv_since.is_some_and(|t| t.elapsed().as_secs_f64() >= uv_stop_s) {
            self.power.uv_stopped = true;
            self.event("undervoltage_stop", json!({ "after_s": uv_stop_s }));
            self.abort_job("under-voltage");
            self.notice_key("error", "notice.the_power_supply_stayed_too_weak", &[("uv_stop_s", format!("{:.0}", uv_stop_s))]);
        }

        // the battery
        if let Some(level) = self.power.batt_warn.next(snap.battery.as_ref()) {
            let pct = snap.battery.as_ref().map_or(0.0, |b| b.percent);
            self.event("battery_low", json!({ "percent": pct, "warning": level }));
            self.notice(if level <= 10 { "error" } else { "warning" }, format!("The battery is at {pct:.0}% and not charging. Plug in the computer, or the recording will be stopped and saved when it is nearly empty{}.", if self.power.settings.low_battery_stop { format!(" ({:.0}%)", self.power.settings.low_battery_percent) } else { " (that is switched off in More, Power)".to_string() }));
        }
        let level = self.power.settings.low_battery_percent;
        if self.power.low_stop.is_none() && self.power.low_batt.stop_now(self.power.settings.low_battery_stop, level, snap.battery.as_ref()) {
            let pct = snap.battery.as_ref().map_or(0.0, |b| b.percent);
            let poweroff = self.power.settings.low_battery_poweroff;
            self.event("low_battery_stop", json!({ "percent": pct, "recording": recording, "power_off": poweroff }));
            if recording { self.abort_job("battery"); }
            self.notice("error", format!("The battery is at {pct:.0}%: {}{}", if recording { "the recording was stopped and flushed to the drive to protect it." } else { "nothing was recording." }, if poweroff { " The computer powers off in 20 seconds." } else { "" }));
            self.power.low_stop = Some(LowBatteryStop { at: now, poweroff_at: poweroff.then(|| now + Duration::from_secs(20)) });
        }
        let charged = snap.battery.as_ref().is_some_and(|b| b.charging || b.on_ac || b.percent > level + 5.0);
        if charged && self.power.low_stop.is_some() {
            // power is back: a power-off that was scheduled is cancelled, and a second fall can stop again
            if self.power.low_stop.as_ref().is_some_and(|l| l.poweroff_at.is_some()) {
                self.event("power_off_cancelled", json!({ "why": "power is back" }));
                self.notice_key("info", "notice.power_is_back_the_computer_will", &[]);
            }
            self.power.low_stop = None;
        }
        if let Some(at) = self.power.low_stop.as_ref().and_then(|l| l.poweroff_at) {
            let flushed = self.out.status.capture.buffer_queued == 0 && matches!(self.capture.job, Job::Idle);
            if now >= at && (flushed || self.power.low_stop.as_ref().is_some_and(|l| l.at.elapsed() > Duration::from_secs(60))) {
                if let Some(l) = self.power.low_stop.as_mut() { l.poweroff_at = None; }
                self.low_battery_poweroff();
            }
        }

        // the computer is kept awake
        let busy = recording || self.sun.tracker.is_some() || matches!(self.guide.state, GuideState::Guiding(_) | GuideState::Calibrating(_));
        let want = crate::power::want_awake(&self.power.settings.keep_awake, busy, snap.can_sleep, snap.has_lid);
        if want && self.power.awake.is_none() && now >= self.power.awake_retry {
            let taken = if self.power.override_.is_some() { Ok(crate::power::AwakeLock::fake()) } else { crate::power::AwakeLock::take("SkyCtl is recording, tracking or guiding") };
            match taken {
                Ok(l) => { self.power.awake = Some(l); self.power.awake_error = None; self.event("awake_on", json!({ "mode": self.power.settings.keep_awake })); }
                Err(e) => { self.power.awake_error = Some(e); self.power.awake_retry = now + Duration::from_secs(30); }
            }
        } else if !want && self.power.awake.is_some() {
            self.power.awake = None;
            self.event("awake_off", json!({}));
        }
        if !want { self.power.awake_error = None; }

        // the status, published only when something in it changed
        let ps = PowerStatus {
            is_pi: snap.is_pi, pi: snap.pi.clone(), battery: snap.battery.clone(), can_sleep: snap.can_sleep, has_lid: snap.has_lid,
            settings: self.power.settings.clone(), awake_held: self.power.awake.is_some(), awake_error: self.power.awake_error.clone(),
            undervoltage_events: self.power.uv_events, lowest_input_v: self.power.lowest_v,
            low_battery_action: self.power.low_stop.as_ref().map(|l| if l.poweroff_at.is_some() { "poweroff" } else { "stopped" }),
        };
        let sig = serde_json::to_string(&ps).unwrap_or_default();
        if sig != self.power.sig {
            self.power.sig = sig;
            self.out.status.power = ps;
            self.publish();
        }
    }

    /// Powers the computer off after the low-battery stop has flushed what was recording (same permission and dry run as the power-off of a finished recording).
    pub(super) fn low_battery_poweroff(&mut self) {
        self.event("power_off", json!({ "why": "battery" }));
        #[cfg(test)]
        {
            POWER_OFF_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            POWER_OFF_FROM.lock().unwrap_or_else(|e| e.into_inner()).push(self.storage.config_file().to_path_buf());
        }
        #[cfg(not(test))]
        if power_off_dry_run() {
            self.notice_key("warning", "notice.dry_run_the_computer_would_be", &[]);
        } else if !power_off_available() {
            self.notice_key("error", "notice.the_battery_is_nearly_empty_and", &[]);
        } else {
            match std::process::Command::new("systemctl").arg("poweroff").output() {
                Ok(o) if o.status.success() => {}
                Ok(o) => self.notice_key("error", "notice.computer_power_off_failed", &[("reason", String::from_utf8_lossy(&o.stderr).trim().to_string())]),
                Err(e) => self.notice_key("error", "notice.the_computer_could_not_be_powered", &[("e", e.to_string())]),
            }
        }
    }

    /// The recording finished by itself and the owner asked for the mount to go home afterwards: stop guiding and send it.
    pub(super) fn home_after_capture(&mut self) {
        if !self.mnt.mount.connected() {
            return;
        }
        if self.flip.state.is_some() || self.goto.state.is_some() {
            self.out.status.error = Some(crate::msg::keyed("error.the_recording_finished_but_a_flip", &[]));
            return;
        }
        if let Err(e) = self.require_not_parked() {
            self.event("home_when_done_skipped", json!({ "why": e }));
            return;
        }
        if self.mnt.power_on_doubt != PowerOnDoubt::None {
            // the link was lost and the mount may have been switched on away from home: Home would go to where it was switched on (#600)
            self.event("home_when_done_skipped", json!({ "why": "the mount's link was lost since it was switched on: its zero is not trusted" }));
            self.notice_key("warning", "notice.the_recording_finished_but_the_mount_was_not_sent_home", &[]);
            return;
        }
        self.stop_guiding_quietly();
        if self.mnt.mount.connected() { self.mnt.intent.begin("home", true); }
        self.settle_sync_readback(); // home at the end of a recording: not into a sync's window
        match self.mnt.mount.port().map(|mut m| m.go_home().map_err(s)) {
            Some(Ok(())) => {
                self.mnt.tracking = false; // the mount stops tracking to go home; the next poll confirms
                // this slew is ours, like the one from the Home button: without it the stop watch took it for a motion of somebody else's
                // ("mount_moving_not_ours" in the log after every end-of-session home, 2026-12-13)
                self.pad.stop_watch.disarm();
                self.pad.manual_slew_until = self.now() + Duration::from_secs(60);
                self.event("home_when_done", json!({}));
                log::info!("recording finished: sending the mount home");
            }
            Some(Err(e)) => {
                self.mnt.intent.end();
                self.event("home_when_done_failed", json!({ "why": e }));
                self.out.status.error = Some(crate::msg::keyed("error.the_recording_finished_but_the_mount", &[("e", e.to_string())]));
            }
            None => {}
        }
    }
}
