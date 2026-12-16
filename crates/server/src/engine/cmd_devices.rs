use super::*;

impl Engine {
    pub(super) fn cmd_list_cameras(&mut self) -> Reply {
        let mut list = vec![];
        for d in &self.drivers {
            match d.enumerate() {
                Ok(c) => list.extend(c),
                Err(e) => log::warn!("driver {}: {e}", d.name()),
            }
        }
        Ok(json!(list))
    }
    pub(super) fn cmd_open_camera(&mut self, driver: String, id: String) -> Reply {
        self.require_idle()?;
        self.open_camera(&driver, &id)?;
        // opened by hand: the count of empty openings starts again, and reconnecting by itself is allowed again
        self.empty_opens = 0;
        self.camera_gave_up = false;
        self.status.camera_gave_up = None;
        if driver != "simulator" {
            self.startup.camera = Some((driver, id));
            self.save_startup();
        }
        Ok(json!({}))
    }
    pub(super) fn cmd_close_camera(&mut self) -> Reply {
        self.require_idle()?;
        self.close_camera();
        self.startup.camera = None; // closing on purpose: do not reopen it by itself
        self.save_startup();
        Ok(json!({}))
    }
    pub(super) fn cmd_set_control(&mut self, id: String, value: f64) -> Reply {
        // a dark or flat run holds what its master is taken with: another client could otherwise mix two settings into one master
        if matches!(id.as_str(), CTRL_EXPOSURE_US | "gain" | "offset" | "high_bit_depth") {
            self.require_not_calibrating()?;
        }
        let cam = self.camera.as_mut().ok_or("no camera open")?;
        cam.set_control(&id, value).map_err(s)?;
        if id == CTRL_EXPOSURE_US || id == "gain" {
            // The darkness tests keep their references across a change: they are held per unit of sensitivity (exposure times gain) and
            // what light to expect is worked out for the setting in force (see `light_expected`). Starting them again here made a picture
            // that is dark because the Moon covers the Sun look normal at the lower exposure that is set a few seconds before third contact,
            // and the tracker then took the corona for the Sun (found by the exposure-change eclipse test, issue #134).
            self.last_exposure_change = Instant::now();
        }
        if let Some(c) = self.status.camera.as_mut().and_then(|c| c.controls.iter_mut().find(|c| c.id == id)) {
            c.value = value.clamp(c.min, c.max);
        }
        if !id.starts_with("sim_") {
            if let Some(cs) = self.status.camera.as_ref() {
                let key = format!("{}/{}", cs.driver, cs.id);
                let entry = self.camera_controls.entry(key).or_insert_with(|| json!({}));
                if let Some(o) = entry.as_object_mut() {
                    o.insert(id.clone(), json!(value.clamp(cs.controls.iter().find(|c| c.id == id).map_or(f64::MIN, |c| c.min), cs.controls.iter().find(|c| c.id == id).map_or(f64::MAX, |c| c.max))));
                }
                self.controls_dirty = Some(Instant::now()); // written to disk a moment later, not per slider tick
            }
        }
        Ok(json!({}))
    }
    pub(super) fn cmd_set_cooler(&mut self, req: skyctl_core::CoolerRequest) -> Reply {
        let cam = self.camera.as_mut().ok_or("no camera open")?;
        cam.cooler().ok_or("this camera has no cooler")?;
        let temp = cam.temperature_c();
        cam.set_cooler(&req).map_err(s)?;
        if let Some(c) = self.status.camera.as_mut() { c.temperature_c = temp.or(c.temperature_c); }
        self.refresh_cooler();
        self.remember_cooler();
        Ok(json!({}))
    }
    pub(super) fn cmd_set_roi(&mut self, fraction: Option<f64>, region: Option<skyctl_core::Roi>) -> Reply {
        self.require_idle()?;
        self.require_not_flats()?;
        let cam = self.camera.as_mut().ok_or("no camera open")?;
        let sensor = cam.sensor_size().ok_or("this camera cannot report its sensor size, so a region of interest is not available")?;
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
        let roi = skyctl_core::fit_roi(want, sensor, &cam.roi_limits())?;
        cam.set_roi(roi).map_err(s)?;
        // The frame geometry changed: positions, flats and darks no longer line up, so tracking starts over.
        self.stop_guiding_quietly();
        self.tracker = None;
        self.sun_model.reset();
        self.occluder.reset();
        self.status.occluder = None;
        self.status.tracking = None;
        self.status.sun = None;
        self.last_frame = None;
        self.refresh_roi();
        Ok(json!({ "width": roi.width, "height": roi.height, "x": roi.x, "y": roi.y }))
    }
    pub(super) fn cmd_set_binning(&mut self, bin: u32) -> Reply {
        self.require_idle()?;
        self.require_not_flats()?;
        let cam = self.camera.as_mut().ok_or("no camera open")?;
        if cam.binning() == bin { return Ok(json!({ "binning": bin })); }
        cam.set_binning(bin).map_err(s)?;
        let (modes, bayer) = (cam.binning_modes(), cam.bayer().map(|b| b.name()));
        // The frame geometry and the scale changed: positions, flats and darks no longer line up, so tracking starts over.
        self.stop_guiding_quietly();
        self.tracker = None;
        self.sun_model.reset();
        self.occluder.reset();
        self.status.occluder = None;
        self.status.tracking = None;
        self.status.sun = None;
        self.last_frame = None;
        if let Some(c) = self.status.camera.as_mut() { c.binning = bin; c.binning_modes = modes; c.bayer = bayer; c.width = 0; c.height = 0; }
        self.refresh_roi();
        self.event("binning", json!({ "binning": bin }));
        self.load_calibration_for_camera();
        self.publish();
        Ok(json!({ "binning": bin }))
    }
    pub(super) fn cmd_set_read_mode(&mut self, index: usize) -> Reply {
        self.require_idle()?;
        self.require_not_flats()?;
        let cam = self.camera.as_mut().ok_or("no camera open")?;
        if cam.read_modes().len() < 2 {
            return Err(crate::msg::keyed("error.this_camera_has_no_read_mode_to", &[]));
        }
        if cam.read_mode() == index { return Ok(json!({ "read_mode": index })); }
        cam.set_read_mode(index).map_err(s)?;
        let (controls, choices) = (cam.controls().map_err(s)?, choices_of(cam.as_ref()));
        let (modes, bayer) = (cam.binning_modes(), cam.bayer().map(|b| b.name()));
        let name = cam.read_modes().get(index).map(|m| m.name.clone()).unwrap_or_default();
        // The frame size may have changed: positions, flats and darks no longer line up, so tracking starts over (as for the binning).
        self.stop_guiding_quietly();
        self.tracker = None;
        self.sun_model.reset();
        self.occluder.reset();
        self.status.occluder = None;
        self.status.tracking = None;
        self.status.sun = None;
        self.last_frame = None;
        if let Some(c) = self.status.camera.as_mut() { c.controls = controls; c.choices = choices; c.binning = 1; c.binning_modes = modes; c.bayer = bayer; c.width = 0; c.height = 0; }
        if let Some(cs) = self.status.camera.as_ref() {
            let key = format!("{}/{}", cs.driver, cs.id);
            if let Some(o) = self.camera_controls.entry(key).or_insert_with(|| json!({})).as_object_mut() {
                o.insert(READ_MODE_KEY.into(), json!(index));
            }
            self.controls_dirty = Some(Instant::now());
        }
        self.refresh_roi();
        self.event("read_mode", json!({ "read_mode": index, "name": name }));
        self.load_calibration_for_camera();
        self.publish();
        Ok(json!({ "read_mode": index }))
    }
}
