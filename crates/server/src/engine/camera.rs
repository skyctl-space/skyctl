use super::*;

/// The target out of view this long after the slew and the flip stops waiting for it.
/// A camera that opened and failed without one picture this many times in a row is not reconnected any more (issue #329).
pub(super) const MAX_EMPTY_OPENS: u32 = 3;

/// The key of the saved read mode in the per-camera settings (`camera_controls`), beside the control values.
pub(super) const READ_MODE_KEY: &str = "read_mode";

/// The choices a camera offers for the status: its read modes as one select (none for a camera that has no read mode at all; one mode is listed too, and the page greys it).
pub(super) fn choices_of(cam: &dyn skyctl_core::Camera) -> Vec<skyctl_core::ChoiceDesc> {
    let modes = cam.read_modes();
    if modes.is_empty() {
        return vec![];
    }
    vec![skyctl_core::ChoiceDesc { id: skyctl_core::camera::CHOICE_READ_MODE.into(), label: "Read mode".into(), options: modes.into_iter().map(|m| m.name).collect(), value: cam.read_mode() }]
}

/// What opening a camera reads from it for the engine (everything that was read from the box right after `open` before the camera could run on a thread).
pub(super) struct Opened {
    pub info: skyctl_core::CameraInfo,
    pub controls: Vec<skyctl_core::ControlDesc>,
    pub pixel_um: Option<f64>,
    pub bayer: Option<&'static str>,
    pub binning: u32,
    pub binning_modes: Vec<u32>,
    pub choices: Vec<skyctl_core::ChoiceDesc>,
}

/// Puts a camera that was just opened where it was left: the read mode the user chose for it, then the control values saved for it (`saved` is the
/// settings file's `camera_controls`), and reads what the engine needs to show it. Runs wherever the camera was opened.
pub(super) fn init_camera(cam: &mut Box<dyn Camera>, saved_all: &serde_json::Map<String, Value>) -> Result<Opened, String> {
    let info = cam.info();
    // The read mode the user chose for this camera comes first: it changes the frame size and the ranges of the controls read next. A refusal is a log line, not a failure.
    if cam.read_modes().len() > 1 {
        if let Some(i) = saved_all.get(&format!("{}/{}", info.driver, info.id)).and_then(|v| v.get(READ_MODE_KEY)).and_then(|v| v.as_u64()) {
            if let Err(e) = cam.set_read_mode(i as usize) {
                log::warn!("camera {}: the saved read mode {i} was not applied: {e}", info.name);
            }
        }
    }
    let mut controls = cam.controls().map_err(|e| e.to_string())?;
    // Re-apply what was last set on this camera (exposure, gain, ...), so a reboot comes back as it was.
    if let Some(saved) = saved_all.get(&format!("{}/{}", info.driver, info.id)).and_then(|v| v.as_object()) {
        let mut ids: Vec<&String> = saved.keys().collect();
        ids.sort_by_key(|k| k.as_str() != "high_bit_depth"); // the output format first: it can change the others' limits
        for id in ids {
            if let (Some(v), Some(c)) = (saved[id].as_f64(), controls.iter_mut().find(|c| &c.id == id)) {
                let v = v.clamp(c.min, c.max);
                if cam.set_control(id, v).is_ok() {
                    c.value = v;
                }
            }
        }
    }
    let pixel_um = cam.pixel_size_um();
    let bayer = cam.bayer().map(|b| b.name());
    let (binning, binning_modes) = (cam.binning(), cam.binning_modes());
    let choices = choices_of(cam.as_ref());
    Ok(Opened { info, controls, pixel_um, bayer, binning, binning_modes, choices })
}

impl Engine {
    /// Re-reads the region of interest from the camera into the status.
    pub(super) fn refresh_roi(&mut self) {
        self.out.status.roi = (|| {
            let (r, (sw, sh)) = (self.cam.camera.roi()?, self.cam.camera.sensor_size()?);
            Some(RoiStatus { x: r.x, y: r.y, width: r.width, height: r.height, sensor_width: sw, sensor_height: sh, limits: self.cam.camera.roi_limits() })
        })();
    }

    /// Reads the cooler into the status (an uncooled camera gets `available: false`).
    pub(super) fn refresh_cooler(&mut self) {
        let st = self.cam.camera.cooler();
        let (warmup, last, minutes) = (self.warmup_view(), self.cam.warmup_last.clone(), self.warmup_minutes_for_camera());
        let Some(c) = self.out.status.camera.as_mut() else { return };
        c.cooler = match st {
            Some(s) => CoolerView {
                available: true, on: s.on, target_c: s.target_c, target_min_c: s.target_min_c, target_max_c: s.target_max_c,
                power_pct: s.power_pct, temp_c: c.temperature_c, fan: s.fan, heater: s.heater,
                warmup, warmup_last: last, warmup_minutes: minutes,
            },
            None => CoolerView::default(),
        };
    }

    /// Writes changed camera control values to the settings file once they have settled for a moment.
    pub(super) fn flush_controls(&mut self) {
        if self.cam.controls_dirty.is_some_and(|t| t.elapsed() >= Duration::from_millis(1500)) {
            self.cam.controls_dirty = None;
            let _ = crate::config::set(self.storage.config_file(), "camera_controls", Value::Object(self.cam.controls.clone()));
        }
    }

    pub(super) fn close_camera(&mut self) {
        self.eclipse.rehearsal = None;
        self.out.status.rehearsal = None;
        self.sun.model.reset();
        self.eclipse.occluder.reset();
        self.out.status.occluder = None;
        if self.cam.warmup.is_some() { self.stop_warmup("camera_closed"); }
        self.cam.warmup_last = None;
        self.cam.camera.close();
        self.focus.state = None;
        self.collim_close();
        self.out.status.focus = FocusStatus::default();
        self.out.status.roi = None;
        self.cam.pixel_um = None;
        self.out.status.camera = None;
        self.cam.last_frame = None;
        self.sun.tracker = None;
        self.out.status.tracking = None;
        self.stop_guiding_quietly();
    }

    /// A control set on the simulated camera by the engine itself (a rehearsal): the status copy of its value follows, as it does for `SetControl`.
    pub(super) fn remember_sim_control(&mut self, id: &str, value: f64) {
        if let Some(c) = self.out.status.camera.as_mut().and_then(|c| c.controls.iter_mut().find(|c| c.id == id)) { c.value = value; }
    }

    /// Counts a USB problem that was SEEN (a camera that stopped answering, a capture drive that vanished or failed a write) and says so once
    /// with what is known: never a prediction from how the ports are used. `kind` is `camera` or `drive`.
    pub(super) fn note_usb_trouble(&mut self, kind: &'static str, why: &str) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        self.hk.usb_events.push((now, kind));
        let count = |k: &str, since: u64| self.hk.usb_events.iter().filter(|(t, kk)| *kk == k && *t >= since).count() as u32;
        let hour = now.saturating_sub(3600);
        let drive_link = self.storage.info().link_mbps;
        let camera_link = self.out.status.camera.as_ref().and_then(|c| c.usb.as_ref()).map(|u| u.speed_mbps);
        let t = crate::status::UsbTroubleStatus {
            camera_drops: count("camera", 0), camera_drops_hour: count("camera", hour),
            drive_losses: count("drive", 0), drive_losses_hour: count("drive", hour),
            last_at: now, last_what: format!("{}: {why}", if kind == "camera" { "camera stopped answering" } else { "capture drive" }),
            drive_link_mbps: drive_link, camera_link_mbps: camera_link.or(self.out.status.usb_trouble.as_ref().and_then(|u| u.camera_link_mbps)),
        };
        self.event("usb_trouble", json!({ "kind": kind, "why": why, "camera_drops": t.camera_drops, "drive_losses": t.drive_losses, "drive_link_mbps": t.drive_link_mbps, "camera_link_mbps": t.camera_link_mbps }));
        self.out.status.usb_trouble = Some(t);
    }

    /// The camera opened and sent nothing `MAX_EMPTY_OPENS` times in a row (issue #329): it stays closed and ONE notice says why. A sequence that was
    /// waiting for the camera is given up with its own notice (nothing starts into a closed camera, and nothing loops); tracking is not resumed either.
    pub(super) fn camera_given_up(&mut self, e: Error, stopped: &[&str]) {
        let tries = self.cam.empty_opens;
        self.note_usb_trouble("camera", &format!("{e}"));
        self.seq_after_drop();
        self.abort_job("camera error");
        self.close_camera();
        self.plan.resume_after_drop = None;
        self.cam.camera_gave_up = true;
        self.cam.auto_until = None;
        self.out.status.camera_gave_up = Some(crate::status::CameraGaveUpStatus { last_error: format!("{e}"), tries, at: unix_now() });
        self.event("camera_gave_up", json!({ "tries": tries, "last_error": format!("{e}") }));
        self.seq_give_up("error", "the camera opened but sent no picture, so it was not reconnected".into());
        self.out.status.error = Some(crate::msg::keyed("error.camera_error", &[("e", e.to_string())]));
        self.notice("error", format!(
            "The camera opened {tries} times in a row but sent no picture ({e}), so it is not reconnected any more.{} Check the USB cable, the port and any hub.{} Open the camera again (Camera tab) to try again.",
            if stopped.is_empty() { String::new() } else { format!(" Stopped with it: {}.", stopped.join(", ")) },
            // the Linux-only tuning is said only where it applies
            if cfg!(target_os = "linux") { " On Linux, a frame over 8 MiB also needs usbfs_memory_mb raised, and the kernel log (dmesg) says what the USB link did." } else { "" },
        ));
        self.publish();
    }

    pub(super) fn camera_failed(&mut self, e: Error) {
        log::error!("camera failed: {e}");
        // say what the drop took with it before it is gone: the recording, the tracker and the guiding all stop, and the Sun is no longer held
        // what the drop took with it, as the ids of the catalog's terms (`term.drop_*`): the page writes them in its language
        let was = [
            match &self.capture.job { Job::Capture(_) => Some("drop_recording"), Job::Darks(_) => Some("drop_darks"), Job::Flats(_) => Some("drop_flats"), Job::Prominence(_) => Some("drop_prominence"), _ => None },
            self.sun.tracker.is_some().then_some("drop_tracking"),
            matches!(self.guide.state, GuideState::Guiding(_) | GuideState::Calibrating(_)).then_some("drop_guiding"),
        ];
        let stopped: Vec<&str> = was.into_iter().flatten().collect();
        // Issue #329: a camera that opens and never gives a picture is not reopened for ever. Openings in a row that failed without a frame are
        // counted (a frame resets the count, and so does opening the camera by hand); the third one stops the reconnecting.
        if !self.cam.frame_since_open { self.cam.empty_opens += 1; }
        let give_up = self.cam.startup.enabled && self.cam.startup.camera.is_some() && self.cam.empty_opens >= MAX_EMPTY_OPENS;
        let reconnect = self.cam.startup.enabled && self.cam.startup.camera.is_some() && !give_up;
        // tracking (not an anchor, which needs a place) and guiding come back by themselves once the picture is back and the target is found
        let resume = self.out.status.tracking.as_ref().filter(|t| t.mode != "anchor").map(|t| {
            ResumeAfterDrop { since: self.now(), mode: t.mode, radius: t.radius, guide: self.guide_was_centred(), anchor: None, last_try: self.now() }
        });
        // a schedule of bursts goes on with the next burst; a single take (one burst, no interval) has no next one and is recorded again whole, as a new file
        let single = matches!(self.plan.last_capture, Some(ResumeSpec::Bursts { interval_s: None, .. }));
        // one key for the whole sentence (ADR 0053): the tail says what happens next, and the count says how many things the drop stopped
        let in_sequence = matches!(self.capture.job, Job::Capture(_)) && self.plan.current.is_some() && self.plan.seq_on;
        let tail = if !reconnect { "off" } else if in_sequence { if single { "seq_single" } else { "seq_next" } } else if resume.is_some() { "resume" } else { "reconnect" };
        if give_up { return self.camera_given_up(e, &stopped); }
        let key = camera_drop_key(tail, stopped.len());
        let mut params: Vec<(&str, String)> = vec![("e", e.to_string())];
        for (name, id) in ["a", "b", "c"].into_iter().zip(&stopped) { params.push((name, crate::msg::term(id))); }
        let text = crate::msg::render(key, &params);
        self.note_usb_trouble("camera", &format!("{e}"));
        if reconnect { self.note_device_lost("camera"); }
        self.seq_after_drop();
        self.abort_job("camera error");
        self.close_camera();
        self.plan.resume_after_drop = resume;
        if self.cam.startup.enabled && self.cam.startup.camera.is_some() {
            self.cam.auto_until = Some(self.now() + Duration::from_secs(60));
        }
        self.out.status.error = Some(crate::msg::keyed("error.camera_error", &[("e", e.to_string())]));
        self.push_notice("error", text, Some(key.to_string()), Some(crate::msg::params_object(&params)));
        self.publish();
    }

    pub(super) fn set_exposure(&mut self, us: f64) {
        self.sun.last_exposure_change = self.now();
        self.event("exposure", json!({ "us": us }));
        if self.cam.camera.is_open() {
            if self.cam.camera.set_control(CTRL_EXPOSURE_US, us).is_ok() {
                if let Some(c) = self.out.status.camera.as_mut().and_then(|c| c.controls.iter_mut().find(|c| c.id == CTRL_EXPOSURE_US)) {
                    c.value = us.clamp(c.min, c.max);
                }
            }
        }
    }

    /// Sets the gain and keeps the status (and so the calibration key) in step, as `set_exposure` does.
    pub(super) fn set_gain(&mut self, gain: f64) {
        if self.cam.camera.is_open() && self.cam.camera.set_control("gain", gain).is_ok() {
            if let Some(c) = self.out.status.camera.as_mut().and_then(|c| c.controls.iter_mut().find(|c| c.id == "gain")) {
                c.value = gain.clamp(c.min, c.max);
            }
        }
    }

    pub(super) fn gain(&self) -> Option<f64> {
        self.out.status.camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == "gain")).map(|c| c.value)
    }

    pub(super) fn exposure(&self) -> f64 {
        self.out.status.camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == CTRL_EXPOSURE_US)).map(|c| c.value).unwrap_or(0.0)
    }

    /// The sensor temperature now and the cooler's target (only while the cooler is on), for the FITS header and the notes file: darks must be matched to
    /// the temperature the lights were taken at.
    pub(super) fn sensor_temps(&self) -> (Option<f64>, Option<f64>) {
        let Some(c) = self.out.status.camera.as_ref() else { return (None, None) };
        let temp = c.temperature_c.or(c.cooler.temp_c);
        let target = if c.cooler.available && c.cooler.on { c.cooler.target_c } else { None };
        (temp, target)
    }
}

/// The key of the notice for a camera that stopped answering: `tail` is `off`, `reconnect`, `resume`, `seq_next` or `seq_single`, `n` the things it stopped (0 to 3).
fn camera_drop_key(tail: &str, n: usize) -> &'static str {
    macro_rules! keys { ($($t:literal),*) => { match (tail, n.min(3)) { $( ($t, 0) => concat!("notice.camera_stopped_answering_", $t, "_0"), ($t, 1) => concat!("notice.camera_stopped_answering_", $t, "_1"), ($t, 2) => concat!("notice.camera_stopped_answering_", $t, "_2"), ($t, _) => concat!("notice.camera_stopped_answering_", $t, "_3"), )* _ => "notice.camera_stopped_answering_reconnect_0" } } }
    keys!("off", "reconnect", "resume", "seq_next", "seq_single")
}
