use super::*;

impl Engine {
    pub(super) fn cmd_debug_snapshot(&mut self) -> Reply {
        let frame = self.cam.last_frame.clone().ok_or("no frame received yet")?;
        let path = self.save_frame_note(&frame, "debug", "snapshot requested").ok_or("could not write the snapshot (storage?)")?;
        Ok(json!({ "png": format!("/files/{path}.png"), "note": format!("/files/{path}.json") }))
    }
    pub(super) fn cmd_last_frame(&mut self, tx: std::sync::mpsc::Sender<Frame>) -> Reply {
        let frame = self.cam.last_frame.clone().ok_or_else(|| crate::msg::keyed("error.starsize_no_picture", &[]))?;
        let bayer = frame.bayer.is_some();
        let seq = frame.seq;
        tx.send(frame).map_err(|_| "the caller went away".to_string())?;
        Ok(json!({ "bayer": bayer, "seq": seq }))
    }
    pub(super) fn cmd_sim_power(&mut self, battery_percent: Option<f64>, charging: bool, on_ac: bool, undervoltage: bool, input_v: Option<f64>, can_sleep: bool, has_lid: bool, clear: bool) -> Reply {
        if self.out.status.camera.as_ref().map(|c| c.driver.as_str()) != Some("simulator") {
            return Err(crate::msg::keyed("error.this_hook_is_for_the_simulated", &[]));
        }
        self.power.override_ = if clear { None } else {
            Some(crate::power::Snapshot {
                is_pi: false,
                pi: (undervoltage || input_v.is_some()).then(|| crate::power::PiPower { input_v, undervoltage_now: undervoltage, ..Default::default() }),
                battery: battery_percent.map(|p| crate::power::Battery { percent: p, charging, on_ac, minutes_left: None }),
                can_sleep,
                has_lid,
            })
        };
        // a new simulated machine starts from nothing held and no back-off: a real D-Bus attempt that failed while the hook was off (a CI machine
        // has no logind) must not keep the simulated hold waiting for 30 seconds, and a fake hold must not outlive the hook
        self.power.awake = None;
        self.power.awake_error = None;
        self.power.awake_retry = self.now();
        self.step_power(true);
        self.publish();
        Ok(json!({}))
    }
    pub(super) fn cmd_sim_camera_drop(&mut self) -> Reply {
        if self.out.status.camera.as_ref().map(|c| c.driver.as_str()) != Some("simulator") {
            return Err(crate::msg::keyed("error.this_hook_is_for_the_simulated", &[]));
        }
        self.camera_failed(Error::Camera("simulated drop".into()));
        Ok(json!({}))
    }
    pub(super) fn cmd_sim_camera_silent(&mut self, on: bool) -> Reply {
        self.cam.sim_silent = on;
        Ok(json!({}))
    }
    pub(super) fn cmd_sim_mount_clock(&mut self, time_offset_s: i64, latitude_deg: Option<f64>, longitude_east_deg: Option<f64>) -> Reply {
        if self.mnt.mount.info().as_deref() != Some("Simulated mount") {
            return Err(crate::msg::keyed("error.this_hook_is_for_the_simulated_2", &[]));
        }
        skyctl_mount::simulator::set_sim_clock(skyctl_mount::simulator::SimClock { time_offset_s, latitude_deg, longitude_east_deg });
        self.read_mount_site_time();
        self.publish();
        Ok(json!({}))
    }
    pub(super) fn cmd_sim_solve_delay(&mut self, seconds: f64) -> Reply {
        if !self.simulated_camera() && self.cam.camera.is_open() { return Err(crate::msg::keyed("error.this_hook_is_for_the_simulated", &[])); }
        crate::platesolve::set_sim_delay_ms((seconds.clamp(0.0, 120.0) * 1000.0) as u64);
        Ok(json!({}))
    }
    pub(super) fn cmd_sim_solve_scale(&mut self, scale: Option<f64>) -> Reply {
        if !self.simulated_camera() && self.cam.camera.is_open() { return Err(crate::msg::keyed("error.this_hook_is_for_the_simulated", &[])); }
        crate::platesolve::set_sim_scale(scale);
        Ok(json!({}))
    }
    pub(super) fn cmd_sim_reset(&mut self) -> Reply {
        if !self.simulated_camera() && self.cam.camera.is_open() { return Err(crate::msg::keyed("error.this_hook_is_for_the_simulated", &[])); }
        self.forget_solve();
        crate::platesolve::set_sim_delay_ms(0);
        crate::platesolve::set_sim_scale(None);
        skyctl_mount::simulator::set_sim_polar(None);
        // the planet of the last Go to (kept in the settings file): a spec that went to one would name the body for every later spec on this server
        self.goto.planet_target = None;
        let _ = crate::config::update(self.storage.config_file(), |m| { m.remove("planet_target"); });
        // the guide camera's exposure, gain and optics are kept per camera in the settings file: a spec that set them (the advice specs give the guide optics) would
        // otherwise leave a scale on the guide camera of every spec after it, which expects a new box's "Set the guide optics"
        self.forget_guide_camera_settings();
        self.publish();
        Ok(json!({}))
    }
    pub(super) fn cmd_ack_notices(&mut self, id: Option<u64>) -> Reply {
        for n in self.out.status.notices.iter_mut().filter(|n| id.map_or(true, |i| i == n.id)) {
            n.acked = true;
        }
        Ok(json!({}))
    }
    pub(super) fn cmd_refresh_catalog(&mut self, path: Option<String>) -> Reply {
        let root = self.data_dir();
        let start = match path.as_deref().filter(|p| !p.is_empty()) {
            Some(p) => crate::files::resolve(&root, p)?,
            None => root.clone(),
        };
        let mut n = 0;
        let mut stack = vec![start];
        while let Some(d) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&d) else { continue };
            let mut has_ser = false;
            for e in rd.flatten() {
                let p = e.path();
                let name = e.file_name().to_string_lossy().to_string();
                if p.is_dir() {
                    if name != "stacks" && name != "logs" && name != "calibration" && !name.starts_with('.') {
                        stack.push(p);
                    }
                } else if name.ends_with(".ser") {
                    has_ser = true;
                }
            }
            if has_ser && self.refresh_catalog(&d, true) {
                n += 1;
            }
        }
        Ok(json!({ "folders": n }))
    }
    pub(super) fn cmd_export_catalog(&mut self, path: String) -> Reply {
        let root = self.data_dir();
        let dir = crate::files::resolve(&root, &path)?;
        let cat_path = dir.join("catalog.json");
        let mut cat: Value = std::fs::read(&cat_path).ok().and_then(|b| serde_json::from_slice(&b).ok()).ok_or("this folder has no catalog.json: record something here or refresh the catalog first")?;
        let target = dir.join("calibration");
        std::fs::create_dir_all(&target).map_err(s)?;
        let (mut copied, mut bytes, mut missing) = (0u32, 0u64, Vec::<String>::new());
        let mut done: std::collections::HashMap<String, String> = Default::default();
        if let Some(recs) = cat.get_mut("recordings").and_then(|r| r.as_array_mut()) {
            for rec in recs {
                for kind in ["dark", "flat", "flat_dark"] {
                    let Some(entry) = rec.get_mut(kind) else { continue };
                    let Some(file) = entry.get("file").and_then(|f| f.as_str()).map(String::from) else { continue };
                    if file.starts_with("calibration/") && !file.starts_with("../") {
                        continue; // already a copy next to the recordings
                    }
                    let new = match done.get(&file) {
                        Some(n) => n.clone(),
                        None => {
                            // a raw recording that was deleted after its master was saved is copied as its master
                            let named = dir.join(&file);
                            let src = skyctl_stack::master::resolve(&named).unwrap_or(named);
                            let Some(name) = src.file_name().map(|n| n.to_string_lossy().to_string()) else { continue };
                            if !src.is_file() {
                                missing.push(file.clone());
                                continue;
                            }
                            let dst = target.join(&name);
                            if !dst.exists() {
                                bytes += std::fs::copy(&src, &dst).map_err(|e| format!("copying {name}: {e}"))?;
                                let _ = std::fs::copy(skyctl_stack::master::note_path(&src), skyctl_stack::master::note_path(&dst));
                                copied += 1;
                            }
                            let n = format!("calibration/{name}");
                            done.insert(file.clone(), n.clone());
                            n
                        }
                    };
                    entry["file"] = Value::String(new);
                }
            }
        }
        cat["exported"] = Value::Bool(true);
        let tmp = dir.join("catalog.json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&cat).unwrap_or_default()).and_then(|_| std::fs::rename(&tmp, &cat_path)).map_err(s)?;
        Ok(json!({ "copied": copied, "bytes": bytes, "missing": missing }))
    }
}
