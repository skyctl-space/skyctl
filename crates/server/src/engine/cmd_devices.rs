use super::*;

impl Engine {
    pub(super) fn cmd_list_cameras(&mut self) -> Reply {
        let mut list = vec![];
        for d in &self.cam.drivers {
            match d.enumerate() {
                Ok(c) => list.extend(c),
                Err(e) => log::warn!("driver {}: {e}", d.name()),
            }
        }
        Ok(json!(list))
    }
    pub(super) fn cmd_open_camera(&mut self, driver: String, id: String) -> Reply {
        self.require_idle()?;
        self.forget_device_lost("camera");
        self.open_camera(&driver, &id)?;
        // opened by hand: the count of empty openings starts again, and reconnecting by itself is allowed again
        self.cam.empty_opens = 0;
        self.cam.camera_gave_up = false;
        self.out.status.camera_gave_up = None;
        if driver != "simulator" {
            self.cam.startup.camera = Some((driver, id));
            self.save_startup();
        }
        Ok(json!({}))
    }
    pub(super) fn cmd_close_camera(&mut self) -> Reply {
        self.require_idle()?;
        // ADR 0099: closing a camera with its cooler on leaves the cooler as it is (the app never changes it on its own) and says so, until a camera opens
        if let Some(c) = self.out.status.camera.as_ref().filter(|c| c.cooler.available && c.cooler.on) {
            let left = crate::status::CoolerLeftOn { at_unix_ms: unix_now() * 1000, temp_c: c.temperature_c, driver: c.driver.clone() };
            self.event("camera_disconnected_cooler_on", json!({ "camera": format!("{}/{}", c.driver, c.id), "driver": c.driver, "temp_c": c.temperature_c, "power_pct": c.cooler.power_pct }));
            self.out.status.camera_closed_cooler_on = Some(left);
        }
        self.close_camera();
        self.forget_device_lost("camera");
        self.cam.startup.camera = None; // closing on purpose: do not reopen it by itself
        self.save_startup();
        Ok(json!({}))
    }
    pub(super) fn cmd_set_control(&mut self, id: String, value: f64) -> Reply {
        // a dark or flat run holds what its master is taken with: another client could otherwise mix two settings into one master
        if matches!(id.as_str(), CTRL_EXPOSURE_US | "gain" | "offset" | "high_bit_depth") {
            self.require_not_calibrating()?;
        }
        self.cam.camera.ensure_open()?;
        self.cam.camera.set_control(&id, value).map_err(s)?;
        if id == CTRL_EXPOSURE_US || id == "gain" {
            // The darkness tests keep their references across a change: they are held per unit of sensitivity (exposure times gain) and
            // what light to expect is worked out for the setting in force (see `light_expected`). Starting them again here made a picture
            // that is dark because the Moon covers the Sun look normal at the lower exposure that is set a few seconds before third contact,
            // and the tracker then took the corona for the Sun (found by the exposure-change eclipse test, issue #134).
            self.sun.last_exposure_change = self.now();
        }
        if let Some(c) = self.out.status.camera.as_mut().and_then(|c| c.controls.iter_mut().find(|c| c.id == id)) {
            c.value = value.clamp(c.min, c.max);
        }
        if !id.starts_with("sim_") {
            if let Some(cs) = self.out.status.camera.as_ref() {
                let key = format!("{}/{}", cs.driver, cs.id);
                let entry = self.cam.controls.entry(key).or_insert_with(|| json!({}));
                if let Some(o) = entry.as_object_mut() {
                    o.insert(id.clone(), json!(value.clamp(cs.controls.iter().find(|c| c.id == id).map_or(f64::MIN, |c| c.min), cs.controls.iter().find(|c| c.id == id).map_or(f64::MAX, |c| c.max))));
                }
                self.cam.controls_dirty = Some(self.now()); // written to disk a moment later, not per slider tick
                self.note_control_choice(&id, value);
            }
        }
        Ok(json!({}))
    }
    pub(super) fn cmd_set_cooler(&mut self, req: skyctl_core::CoolerRequest) -> Reply {
        // a new target or Off is the person taking over from a warm-up (ADR 0099)
        if self.cam.warmup.is_some() && (req.on.is_some() || req.target_c.is_some()) {
            self.cancel_warmup(if req.on == Some(false) { "off" } else { "new_target" });
        }
        self.apply_cooler(req)
    }
    /// The cooler request itself: the person's, the restore's or a step of a warm-up.
    pub(super) fn apply_cooler(&mut self, req: skyctl_core::CoolerRequest) -> Reply {
        self.cam.camera.ensure_open()?;
        let now = self.cam.camera.cooler().ok_or("this camera has no cooler")?;
        // a target outside the range the camera gives is never sent: it is brought into the range and the person is told (the reply and a notice)
        let mut req = req;
        let mut clamped = None;
        if let (Some(t), Some(lo), Some(hi)) = (req.target_c.filter(|t| t.is_finite()), now.target_min_c, now.target_max_c) {
            let applied = t.round().clamp(lo, hi);
            if (applied - t.round()).abs() > 0.0 {
                clamped = Some((t.round(), applied));
                req.target_c = Some(applied);
            }
        }
        let temp = self.cam.camera.temperature_c();
        let before = self.out.status.camera.as_ref().map(|c| (c.cooler.on, c.cooler.power_pct));
        self.cam.camera.set_cooler(&req).map_err(s)?;
        if let (Some((was_on, power)), Some(true)) = (before, req.on) { self.remember_uncooled_temperature(was_on, temp, power); }
        if let Some((asked, applied)) = clamped {
            self.notice_key("info", "notice.cooler_target_limited", &[("asked", format!("{asked:.0}")), ("applied", format!("{applied:.0}"))]);
        }
        if let Some(c) = self.out.status.camera.as_mut() { c.temperature_c = temp.or(c.temperature_c); }
        self.refresh_cooler();
        if self.cam.warmup.is_none() { // a step of a warm-up is not a target to put back after a restart
            self.remember_cooler();
            if let Some(on) = self.out.status.camera.as_ref().map(|c| c.cooler.on) { self.remember_cooler_on(on); }
        }
        Ok(match clamped {
            Some((asked, applied)) => json!({ "target_clamped": { "asked_c": asked, "applied_c": applied } }),
            None => json!({}),
        })
    }
    pub(super) fn cmd_set_roi(&mut self, fraction: Option<f64>, region: Option<skyctl_core::Roi>) -> Reply {
        self.require_idle()?;
        self.require_not_flats()?;
        self.cam.camera.ensure_open()?;
        let sensor = self.cam.camera.sensor_size().ok_or("this camera cannot report its sensor size, so a region of interest is not available")?;
        let want = match (fraction, region) {
            (_, Some(r)) => r,
            (Some(f), None) => {
                if !(0.1..=1.0).contains(&f) {
                    return Err(crate::msg::keyed("error.region_must_be_10_to_100", &[]));
                }
                skyctl_core::centred_roi(sensor, f)
            }
            (None, None) => return Err(crate::msg::keyed("error.give_a_fraction_or_a_region", &[])),
        };
        let roi = skyctl_core::fit_roi(want, sensor, &self.cam.camera.roi_limits())?;
        self.cam.camera.set_roi(roi).map_err(s)?;
        // The frame geometry changed: positions, flats and darks no longer line up, so tracking starts over.
        self.stop_guiding_quietly();
        self.sun.tracker = None;
        self.sun.model.reset();
        self.eclipse.occluder.reset();
        self.out.status.occluder = None;
        self.out.status.tracking = None;
        self.out.status.sun = None;
        self.cam.last_frame = None;
        self.refresh_roi();
        self.remember_camera_state();
        Ok(json!({ "width": roi.width, "height": roi.height, "x": roi.x, "y": roi.y }))
    }
    pub(super) fn cmd_set_binning(&mut self, bin: u32) -> Reply {
        self.require_idle()?;
        self.require_not_flats()?;
        self.cam.camera.ensure_open()?;
        if self.cam.camera.binning() == Some(bin) { return Ok(json!({ "binning": bin })); }
        self.cam.camera.set_binning(bin).map_err(s)?;
        let (modes, bayer) = (self.cam.camera.binning_modes(), self.cam.camera.bayer().map(|b| b.name()));
        // The frame geometry and the scale changed: positions, flats and darks no longer line up, so tracking starts over.
        self.stop_guiding_quietly();
        self.sun.tracker = None;
        self.sun.model.reset();
        self.eclipse.occluder.reset();
        self.out.status.occluder = None;
        self.out.status.tracking = None;
        self.out.status.sun = None;
        self.cam.last_frame = None;
        if let Some(c) = self.out.status.camera.as_mut() { c.binning = bin; c.binning_modes = modes; c.bayer = bayer; c.width = 0; c.height = 0; }
        self.refresh_roi();
        self.event("binning", json!({ "binning": bin }));
        self.load_calibration_for_camera();
        self.remember_camera_state();
        self.publish();
        Ok(json!({ "binning": bin }))
    }
    pub(super) fn cmd_set_read_mode(&mut self, index: usize) -> Reply {
        self.require_idle()?;
        self.require_not_flats()?;
        self.cam.camera.ensure_open()?;
        if self.cam.camera.read_modes().len() < 2 {
            return Err(crate::msg::keyed("error.this_camera_has_no_read_mode_to", &[]));
        }
        if self.cam.camera.read_mode() == index { return Ok(json!({ "read_mode": index })); }
        self.cam.camera.set_read_mode(index).map_err(s)?;
        let (controls, choices) = (self.cam.camera.controls().map_err(s)?, self.cam.camera.choices());
        let (modes, bayer) = (self.cam.camera.binning_modes(), self.cam.camera.bayer().map(|b| b.name()));
        let name = self.cam.camera.read_modes().get(index).map(|m| m.name.clone()).unwrap_or_default();
        // The frame size may have changed: positions, flats and darks no longer line up, so tracking starts over (as for the binning).
        self.stop_guiding_quietly();
        self.sun.tracker = None;
        self.sun.model.reset();
        self.eclipse.occluder.reset();
        self.out.status.occluder = None;
        self.out.status.tracking = None;
        self.out.status.sun = None;
        self.cam.last_frame = None;
        if let Some(c) = self.out.status.camera.as_mut() { c.controls = controls; c.choices = choices; c.binning = 1; c.binning_modes = modes; c.bayer = bayer; c.width = 0; c.height = 0; }
        if let Some(cs) = self.out.status.camera.as_ref() {
            let key = format!("{}/{}", cs.driver, cs.id);
            if let Some(o) = self.cam.controls.entry(key).or_insert_with(|| json!({})).as_object_mut() {
                o.insert(READ_MODE_KEY.into(), json!(index));
            }
            self.cam.controls_dirty = Some(self.now());
        }
        self.refresh_roi();
        self.remember_camera_state();
        self.event("read_mode", json!({ "read_mode": index, "name": name }));
        self.load_calibration_for_camera();
        self.publish();
        Ok(json!({ "read_mode": index }))
    }
    pub(super) fn cmd_list_focusers(&mut self) -> Reply {
        self.warn_shared_adapters(); // two adapters with one name are told apart by their port and by what they answer
        let mut list = vec![];
        for d in &self.focus.drivers {
            match d.enumerate() {
                Ok(f) => list.extend(f),
                Err(e) => log::debug!("focuser driver {}: {e}", d.name()),
            }
        }
        Ok(json!(list))
    }
    pub(super) fn cmd_open_focuser(&mut self, driver: String, id: String) -> Reply {
        self.close_focuser();
        self.forget_device_lost("focuser");
        self.open_focuser(&driver, &id)?;
        if driver != "simulator" {
            self.cam.startup.focuser = Some((driver, id));
            self.save_startup();
        }
        Ok(json!({}))
    }
    pub(super) fn cmd_close_focuser(&mut self) -> Reply {
        self.close_focuser();
        self.cam.startup.focuser = None; // closing on purpose: do not reopen it by itself
        self.save_startup();
        Ok(json!({}))
    }
    pub(super) fn cmd_focuser_save_position(&mut self) -> Reply {
        let name = self.cam.setups.active.clone().ok_or("no optical setup is active: choose or save one first (More, Optical setup)")?;
        let f = self.focus.focuser.as_mut().ok_or("no focuser open")?;
        let pos = f.dev.state().map_err(s)?.position;
        let mut next = self.cam.setups.clone();
        next.set_focuser_position(&name, pos)?;
        next.persist(self.storage.config_file())?;
        self.cam.setups = next;
        self.event("focuser_position_saved", json!({ "setup": name, "position": pos }));
        self.refresh_focuser_status();
        self.publish();
        Ok(json!({ "setup": name, "position": pos }))
    }
    /// `mode` `find` (the default for `{}`), `refocus` or `sweep` (the plain single sweep; the default when `span`, `points` or `bursts` is given
    /// without a mode, so the scripts that call it that way run as they did).
    pub(super) fn cmd_autofocus_start(&mut self, span: Option<u32>, points: Option<u32>, bursts: Option<u32>, mode: Option<String>) -> Reply {
        let mode = match mode.as_deref() {
            None if span.is_some() || points.is_some() || bursts.is_some() => AfMode::Sweep,
            None | Some("find") => AfMode::Find,
            Some("refocus") => AfMode::Refocus,
            Some("sweep") => AfMode::Sweep,
            Some(other) => return Err(crate::msg::keyed("error.autofocus_mode", &[("mode", other.to_string())])),
        };
        if mode != AfMode::Sweep {
            self.start_gated_autofocus(mode, span, points, bursts, false)?;
            return Ok(json!({ "mode": mode.name() }));
        }
        self.require_no_recording("autofocus does not start")?;
        if self.focus.autofocus.is_some() { return Err(crate::msg::keyed("error.autofocus_is_already_running", &[])); }
        if !self.cam.camera.is_open() { return Err(crate::msg::keyed("error.no_camera_open_autofocus_judges_the", &[])); }
        let f = self.focus.focuser.as_mut().ok_or("no focuser open")?;
        if f.state.hand_control { return Err(crate::msg::keyed("error.the_focuser_is_being_turned_by", &[])); }
        let span = span.unwrap_or(400).clamp(20, 5000);
        let n = points.unwrap_or(9).clamp(5, 21) as usize;
        let pos = f.dev.state().map_err(s)?.position;
        let lo = pos.saturating_sub(span);
        let hi = (pos + span).min(f.settings.max_step);
        if hi <= lo { return Err(crate::msg::keyed("error.there_is_no_room_to_sweep", &[])); }
        let mut plan: Vec<u32> = (0..n).map(|i| lo + ((hi - lo) as f64 * i as f64 / (n - 1) as f64).round() as u32).collect();
        plan.dedup();
        let margin = f.settings.backlash.max(100);
        let mut moves = std::collections::VecDeque::new();
        if lo > 0 { moves.push_back(lo.saturating_sub(margin)); }
        moves.push_back(plan[0]);
        // a fresh scoring window at every start: the Sun may have moved since the score was switched on
        self.fresh_focus_session();
        self.event("autofocus_start", json!({ "from": pos, "lo": plan[0], "hi": plan[plan.len() - 1], "points": plan.len() }));
        self.focus.autofocus = Some(AutoFocus { start: pos, plan, idx: 0, phase: AfPhase::Moving, moves, points: vec![], t0: 0.0, phase_since: self.now(), best: None, message: String::new(), message_key: None, message_params: None, home: None, restore: None, hold_until: None, mode: AfMode::Sweep, pass: 1, passes: 1, pass_from: 0, from_flip: false, fine_span: 0, fine_bursts: 0, score_before: None, score_after: None, bursts: bursts.map_or(AF_BURSTS, |b| (b as usize).clamp(1, 12)), gate: None });
        if let Some(mut a) = self.focus.autofocus.take() { a.set(say("autofocus.moving_to_start", &[])); self.take_reference_exposure(&mut a); self.focus.autofocus = Some(a); }
        self.focus.autofocus_result = None;
        self.refresh_focuser_status();
        self.publish();
        Ok(json!({ "mode": "sweep" }))
    }
    /// Stop puts the focuser back where the run started (a second Stop, while it is on its way back, leaves it where it is).
    pub(super) fn cmd_autofocus_stop(&mut self) -> Reply {
        let Some(a) = self.focus.autofocus.take() else { return Err(crate::msg::keyed("error.autofocus_is_not_running", &[])) };
        let here = self.focus.focuser.as_ref().map_or(a.start, |f| f.state.position);
        let can_move = self.focus.focuser.as_ref().is_some_and(|f| !f.state.hand_control) && a.home.is_none();
        if can_move {
            let done = say("autofocus.stopped_back", &[("start", a.start.to_string())]);
            self.go_home(a, "stopped", done);
        } else {
            if let Some(f) = self.focus.focuser.as_mut() { let _ = f.dev.halt(); f.target = None; }
            self.focus.autofocus = Some(a);
            self.finish_autofocus("stopped", say("autofocus.stopped_stays", &[("position", here.to_string())]));
        }
        Ok(json!({}))
    }
    pub(super) fn cmd_focuser_move(&mut self, to: Option<u32>, by: Option<i32>) -> Reply {
        self.require_no_recording("the focuser does not move")?;
        if self.focus.autofocus.is_some() { return Err(crate::msg::keyed("error.autofocus_is_running_stop_it_first", &[])); }
        let f = self.focus.focuser.as_mut().ok_or("no focuser open")?;
        if f.state.hand_control { return Err(crate::msg::keyed("error.the_focuser_is_being_turned_by", &[])); }
        let from = f.dev.state().map_err(s)?.position;
        let target = match (to, by) {
            (Some(t), None) => t,
            (None, Some(b)) => (from as i64 + b as i64).clamp(0, f.settings.max_step as i64) as u32,
            _ => return Err(crate::msg::keyed("error.say_where_to_to_or_how", &[])),
        };
        f.dev.move_to(target).map_err(s)?;
        f.target = Some(target);
        f.state.moving = true;
        self.event("focuser_move", json!({ "from": from, "to": target }));
        self.focus.last_poll = self.now() - Duration::from_secs(10);
        self.refresh_focuser_status();
        Ok(json!({ "from": from, "target": target }))
    }
    pub(super) fn cmd_focuser_halt(&mut self) -> Reply {
        // the pad's Stop during an autofocus is the autofocus's Stop (it goes back to where it started)
        if self.focus.autofocus.is_some() { return self.cmd_autofocus_stop(); }
        let f = self.focus.focuser.as_mut().ok_or("no focuser open")?;
        f.dev.halt().map_err(s)?;
        let (target, near) = (f.target.take(), f.state.position);
        self.event("focuser_halt", json!({ "target": target, "position": near }));
        self.focus.last_poll = self.now() - Duration::from_secs(10);
        Ok(json!({}))
    }
    pub(super) fn cmd_focuser_settings(&mut self, max_step: Option<u32>, backlash: Option<u32>, reverse: Option<bool>, beep: Option<bool>, position: Option<u32>) -> Reply {
        if position.is_some() { self.require_no_recording("a new zero is not set")?; }
        let f = self.focus.focuser.as_mut().ok_or("no focuser open")?;
        let mut want = f.settings;
        if let Some(v) = max_step { want.max_step = v; }
        if let Some(v) = backlash { want.backlash = v; }
        if let Some(v) = reverse { want.reverse = v; }
        if let Some(v) = beep { want.beep = v; }
        if want != f.settings {
            f.dev.set_settings(&want).map_err(s)?;
            f.settings = f.dev.settings().map_err(s)?;
        }
        if let Some(p) = position {
            f.dev.set_position(p).map_err(s)?;
            self.event("focuser_zero", json!({ "position": p }));
        }
        self.focus.last_poll = self.now() - Duration::from_secs(10);
        self.poll_focuser();
        self.refresh_focuser_status(); // the settings changed even when the position did not
        self.publish();
        Ok(json!({}))
    }
    pub(super) fn cmd_set_optics(&mut self, focal_length_mm: Option<f64>, focal_multiplier: f64, pixel_size_um: Option<f64>, binning: u32) -> Reply {
        self.set_optics(OpticsSettings { focal_length_mm, focal_multiplier, pixel_size_um, binning })?;
        Ok(json!({}))
    }
    pub(super) fn cmd_optics_sampling(&mut self, seeing: String) -> Reply {
        let o = &self.out.status.optics;
        let cam = self.out.status.camera.as_ref();
        let input = crate::sampling::Input {
            focal_mm: o.effective_focal_mm,
            pixel_um: o.pixel_size_um,
            binning: o.binning.max(1),
            aperture_mm: self.cam.setups.active_setup().and_then(|s| s.aperture_mm),
            profile: self.profile.as_str().to_string(),
            frame: cam.map(|c| (c.width, c.height)),
            target: o.target_radius_arcsec.map(|r| (match self.profile { Profile::Moon => "Moon", Profile::Planet => "planet", _ => "Sun" }.to_string(), 2.0 * r)),
            seeing,
            cameras: crate::sampling::catalogue_cameras(),
            camera_name: cam.map(|c| c.name.clone()),
        };
        Ok(crate::sampling::report(&input))
    }
    pub(super) fn cmd_save_setup(&mut self, name: String, body: Value) -> Reply {
        let cur = self.current_use();
        let mut next = self.cam.setups.clone();
        let saved = next.save(&name, &body, &cur)?;
        next.persist(self.storage.config_file())?;
        self.cam.setups = next;
        self.refresh_guide_status();
        self.event("optics_setup_saved", json!({ "name": saved.name }));
        Ok(json!({ "saved": saved, "active": self.cam.setups.active, "modified": self.cam.setups.modified(&cur) }))
    }
    pub(super) fn cmd_delete_setup(&mut self, name: String) -> Reply {
        let mut next = self.cam.setups.clone();
        let gone = next.delete(&name)?;
        next.persist(self.storage.config_file())?;
        self.cam.setups = next;
        self.refresh_guide_status();
        self.event("optics_setup_deleted", json!({ "name": gone.name }));
        Ok(json!({ "deleted": gone.name, "active": self.cam.setups.active }))
    }
    /// Keeps a setup's own drawing. A refused one answers `Ok` with `refused` and the problems (the API makes it a 400), nothing is stored.
    pub(super) fn cmd_save_drawing(&mut self, name: String, text: String) -> Reply {
        let mut next = self.cam.setups.clone();
        let (drawing, ignored) = match next.set_drawing(&name, &text) {
            Ok(v) => v,
            Err(crate::setups::DrawingError::Setup(e)) => return Err(e),
            Err(crate::setups::DrawingError::Refused(r)) => return Ok(json!({ "refused": true, "problems": r.problems, "ignored": r.ignored })),
        };
        next.persist(self.storage.config_file())?;
        self.cam.setups = next;
        self.event("optics_drawing_saved", json!({ "name": name.trim() }));
        Ok(json!({ "name": name.trim(), "drawing": drawing, "ignored": ignored }))
    }
    pub(super) fn cmd_reset_drawing(&mut self, name: String) -> Reply {
        let mut next = self.cam.setups.clone();
        next.reset_drawing(&name)?;
        next.persist(self.storage.config_file())?;
        self.cam.setups = next;
        self.event("optics_drawing_reset", json!({ "name": name.trim() }));
        Ok(json!({ "name": name.trim(), "drawing": null }))
    }
    /// Keeps the guide camera's offset from the main camera for a setup, given as numbers or measured from two positions (issue #1334). Moves nothing.
    pub(super) fn cmd_set_guide_offset(&mut self, name: String, body: Value) -> Reply {
        let side = match body.get("side") { None | Some(Value::Null) => None, Some(Value::String(s)) => Some(s.clone()), Some(_) => return Err("side must be east or west".into()) };
        let pos = |k: &str| -> Result<Option<(f64, f64)>, String> {
            match body.get(k) {
                None | Some(Value::Null) => Ok(None),
                Some(v) => match (v.get("ra_hours").and_then(|x| x.as_f64()), v.get("dec_deg").and_then(|x| x.as_f64())) {
                    (Some(r), Some(d)) => Ok(Some((r, d))),
                    _ => Err(format!("{k} needs ra_hours and dec_deg")),
                },
            }
        };
        let now = Some(unix_now());
        let offset = match (pos("guide")?, pos("main")?) {
            (Some(g), Some(m)) => crate::guideoffset::measure(g, m, side, now)?,
            (None, None) => {
                let num = |k: &str| body.get(k).and_then(|x| x.as_f64()).ok_or_else(|| format!("give {k}, or the guide and main positions"));
                crate::guideoffset::GuideOffset { east_arcmin: num("east_arcmin")?, north_arcmin: num("north_arcmin")?, side, measured_unix: now }.validate()?
            }
            _ => return Err("give both guide and main positions, or east_arcmin and north_arcmin".into()),
        };
        let mut next = self.cam.setups.clone();
        let kept = next.set_guide_offset(&name, Some(offset))?;
        next.persist(self.storage.config_file())?;
        self.cam.setups = next;
        self.event("optics_guide_offset_set", json!({ "name": name.trim() }));
        Ok(json!({ "name": name.trim(), "guide_offset": kept }))
    }
    pub(super) fn cmd_clear_guide_offset(&mut self, name: String) -> Reply {
        let mut next = self.cam.setups.clone();
        next.set_guide_offset(&name, None)?;
        next.persist(self.storage.config_file())?;
        self.cam.setups = next;
        self.event("optics_guide_offset_cleared", json!({ "name": name.trim() }));
        Ok(json!({ "name": name.trim(), "guide_offset": null }))
    }
    pub(super) fn cmd_correct_guide_solve(&mut self, name: String, ra_hours: f64, dec_deg: f64, side: Option<String>) -> Reply {
        if !ra_hours.is_finite() || !(0.0..24.0).contains(&ra_hours) || !dec_deg.is_finite() || !(-90.0..=90.0).contains(&dec_deg) {
            return Err("ra_hours is 0 to 24 and dec_deg -90 to 90".into());
        }
        let setup = self.cam.setups.get(&name)?;
        let offset = setup.guide_offset.clone().ok_or_else(|| format!("the optical setup {} has no guide offset yet", setup.name))?;
        let (ra, dec) = crate::guideoffset::correct(&offset, (ra_hours, dec_deg), side.as_deref());
        Ok(json!({ "name": setup.name, "ra_hours": ra, "dec_deg": dec, "offset_arcmin": { "east": offset.for_side(side.as_deref()).0, "north": offset.for_side(side.as_deref()).1 } }))
    }
    pub(super) fn cmd_set_profile(&mut self, id: String) -> Reply {
        let Some(p) = Profile::from_id(&id) else { return Err(format!("unknown profile {id} (use {})", crate::status::PROFILES.join(", "))) };
        if p != self.profile && !(p.is_sun() && self.profile.is_sun()) {
            // another target: the radius learned for the last one does not apply
            self.sun.radius_samples.clear();
            self.sun.measured_radius = None;
            self.sun.disc_radius = None;
            if self.sun.tracker.is_none() {
                // and so does the model's estimate: it would refuse a target of another size (the gates are fractions of the radius)
                self.sun.model.reset();
        self.eclipse.occluder.reset();
        self.out.status.occluder = None;
        self.sun.bright_ref = 0.0;
        self.sun.bright_cov = 0.0;
        self.sun.good_level = None;
                self.out.status.sun = None;
                self.out.corona.lock().unwrap().sun = None;
            }
        }
        if matches!(p, Profile::DeepSky | Profile::Other) && self.sun.tracker.is_none() {
            // nothing is assumed about the target: the Sun's outline, mask and chips go away with the detector
            self.sun.model.reset();
        self.eclipse.occluder.reset();
        self.out.status.occluder = None;
            self.out.status.sun = None;
            self.out.corona.lock().unwrap().sun = None;
        }
        self.profile = p;
        self.out.status.profile = p.as_str();
        self.sun.model.set_gate_floor(p.gate_floor());
        self.out.peak_stretch.store(p == Profile::Planet, std::sync::atomic::Ordering::Relaxed);
        crate::config::set(self.storage.config_file(), "profile", json!(p.as_str()))?;
        self.event("profile", json!({ "profile": p.as_str() }));
        self.apply_deep_sky_camera();
        Ok(json!({}))
    }
    pub(super) fn cmd_set_colour(&mut self, mode: String, r: f64, b: f64) -> Reply {
        let mode: &'static str = match mode.as_str() { "off" => "off", "auto" => "auto", "manual" => "manual", o => return Err(crate::msg::keyed("error.unknown_white_balance_mode_use_off", &[("o", o.to_string())])) };
        if !(0.25..=4.0).contains(&r) || !(0.25..=4.0).contains(&b) {
            return Err(crate::msg::keyed("error.gains_must_be_between_0_25", &[]));
        }
        {
            let mut c = self.out.colour.lock().unwrap();
            c.mode = mode;
            c.r = r;
            c.b = b;
            c.applied = [1.0; 3];
            c.saved = [1.0; 3];
            c.pending = None;
        }
        crate::config::set(self.storage.config_file(), "colour", json!({ "mode": mode, "r": r, "b": b }))?;
        Ok(json!({}))
    }
    pub(super) fn cmd_get_tags(&mut self) -> Reply {
        // the open camera and every saved setup have a tag from now on (it is given the first time a name is seen)
        if let Some(c) = self.out.status.camera.as_ref().map(|c| c.name.clone()) {
            self.tag("camera", &c, &crate::layout::camera_tag_base(&c));
        }
        for name in self.cam.setups.list.iter().map(|x| x.name.clone()).collect::<Vec<_>>() {
            self.tag("setup", &name, &crate::layout::slug(&name, 24));
        }
        let tags = crate::config::read(self.storage.config_file()).get("tags").cloned().unwrap_or(json!({}));
        let list = |scope: &str| tags.get(scope).and_then(|b| b.as_object()).map(|b| b.iter().map(|(full, tag)| json!({ "full": full, "tag": tag })).collect::<Vec<_>>()).unwrap_or_default();
        Ok(json!({ "camera": list("camera"), "setup": list("setup") }))
    }
    pub(super) fn cmd_set_tag(&mut self, scope: String, full: String, tag: String) -> Reply {
        if scope != "camera" && scope != "setup" {
            return Err(crate::msg::keyed("error.the_scope_is_camera_or_setup", &[]));
        }
        let tag = tag.trim().to_string();
        if tag.is_empty() || crate::layout::slug(&tag, 24) != tag {
            return Err(crate::msg::keyed("error.a_tag_is_1_to_24", &[]));
        }
        let file = self.storage.config_file();
        let mut tags = crate::config::read(file).get("tags").and_then(|v| v.as_object().cloned()).unwrap_or_default();
        let mut book = tags.get(&scope).and_then(|v| v.as_object().cloned()).unwrap_or_default();
        if !book.contains_key(&full) {
            return Err(crate::msg::keyed("error.no_named_has_a_tag_yet", &[("scope", crate::msg::term(&scope)), ("full", full.to_string())]));
        }
        if book.iter().any(|(k, v)| k != &full && v.as_str() == Some(tag.as_str())) {
            return Err(crate::msg::keyed("error.another_already_uses_the_tag", &[("scope", crate::msg::term(&scope)), ("tag", tag.to_string())]));
        }
        book.insert(full.clone(), Value::String(tag.clone()));
        tags.insert(scope.clone(), Value::Object(book));
        crate::config::set(file, "tags", Value::Object(tags))?;
        self.event("tag_set", json!({ "scope": scope, "full": full, "tag": tag }));
        Ok(json!({ "tag": tag }))
    }
}
