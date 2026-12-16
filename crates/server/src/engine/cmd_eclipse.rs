use super::*;

impl Engine {
    pub(super) fn cmd_set_eclipse(&mut self, mode: Option<String>, trace: Option<bool>) -> Reply {
        if let Some(m) = mode {
            self.eclipse.mode = match m.as_str() { "auto" => "auto", "off" => "off", "force" => "force", _ => return Err(crate::msg::keyed("error.the_eclipse_mode_is_auto_off", &[])) };
            self.eclipse.occluder.reset();
            self.eclipse.occluder.set_force(self.eclipse.mode == "force");
            self.out.status.occluder = None;
            self.out.status.eclipse = None;
        }
        if let Some(t) = trace { self.eclipse.trace = t; }
        crate::config::set(self.storage.config_file(), "eclipse", json!({ "mode": self.eclipse.mode, "trace": self.eclipse.trace }))?;
        self.event("eclipse_settings", json!({ "mode": self.eclipse.mode, "trace": self.eclipse.trace }));
        self.refresh_eclipse_settings();
        self.publish();
        Ok(json!({ "mode": self.eclipse.mode, "trace": self.eclipse.trace }))
    }
    pub(super) fn cmd_eclipse_rehearsal(&mut self, action: String, mode: Option<String>, totality_s: Option<f64>, depth_pct: Option<f64>, speed: Option<f64>) -> Reply {
        match action.as_str() {
            "stop" => {
                if self.eclipse.rehearsal.is_none() { return Err(crate::msg::keyed("error.no_rehearsal_is_running", &[])); }
                self.end_rehearsal("stopped");
                Ok(json!({}))
            }
            "start" => {
                if self.eclipse.rehearsal.is_some() { return Err(crate::msg::keyed("error.a_rehearsal_is_already_running_stop", &[])); }
                if !self.out.status.camera.as_ref().is_some_and(|c| c.driver == "simulator") {
                    return Err(crate::msg::keyed("error.a_rehearsal_drives_the_simulated_camera", &[]));
                }
                let mode: &'static str = match mode.as_deref() { None | Some("total") => "total", Some("partial") => "partial", Some("annular") => "annular", _ => return Err(crate::msg::keyed("error.the_mode_is_total_annular_or", &[])) };
                let speed = speed.unwrap_or(10.0).clamp(1.0, 60.0);
                // the Moon is the larger of the two in a total eclipse, the smaller in an annular one (a ring is left)
                let ratio = if mode == "annular" { REH_ANNULAR_RATIO } else { skyctl_camera::simulator::MOON_RADIUS_RATIO };
                // the share of the first to last contact the Moon spends covering the whole Sun (or, annular, wholly inside it), in the simulator's geometry
                let span = (ratio - 1.0).abs() / (ratio + 1.0);
                let (scenario_s, miss, totality_s, depth_pct) = if mode != "partial" {
                    let t = totality_s.unwrap_or(240.0).clamp(30.0, 420.0);
                    (t / span, 0.0, Some(t), None)
                } else {
                    let d = depth_pct.unwrap_or(40.0).clamp(5.0, 95.0);
                    // the path's distance from the centre that gives that cover (bisection: the cover falls as the miss grows)
                    let (mut lo, mut hi) = (span, 1.0);
                    for _ in 0..50 {
                        let m = 0.5 * (lo + hi);
                        if skyctl_tracking::eclipse::overlap_fraction(m * (1.0 + ratio), 1.0, ratio) * 100.0 > d { lo = m } else { hi = m }
                    }
                    (REH_PARTIAL_S, 0.5 * (lo + hi), None, Some(d))
                };
                self.cam.camera.ensure_open()?;
                self.cam.camera.set_control("sim_eclipse_miss", miss).map_err(s)?;
                self.cam.camera.set_control("sim_moon_ratio", ratio).map_err(s)?;
                self.cam.camera.set_control("sim_eclipse", 0.0).map_err(s)?;
                self.remember_sim_control("sim_moon_ratio", ratio);
                self.event("rehearsal_start", json!({ "mode": mode, "speed": speed, "totality_s": totality_s, "depth_pct": depth_pct, "scenario_s": scenario_s }));
                self.eclipse.rehearsal = Some(Rehearsal { started: Instant::now(), mode, speed, totality_s, depth_pct, scenario_s, last_progress: 0.0, last_status: Instant::now() - Duration::from_secs(5) });
                self.step_rehearsal();
                Ok(json!({ "wall_total_s": REH_LEAD_S + scenario_s / speed + REH_TAIL_S }))
            }
            _ => Err(crate::msg::keyed("error.the_action_is_start_or_stop", &[])),
        }
    }
    pub(super) fn cmd_eclipse_next(&mut self, days: f64) -> Reply {
        let st = self.site_time.site.ok_or("the site is not set (Settings, Site and clock): the eclipse times need to know where you are")?;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        let days = days.clamp(1.0, 3700.0);
        Ok(match skyctl_tracking::eclipse::next_eclipse(now, days, st.latitude, st.longitude) {
            Some(c) => json!({ "found": true, "kind": c.kind, "c1": c.c1, "c2": c.c2, "max": c.max, "c3": c.c3, "c4": c.c4, "totality_s": c.totality_s(), "magnitude": c.max_magnitude, "obscuration": c.max_obscuration, "sun_altitude_deg": c.sun_altitude_deg, "accuracy_s": skyctl_tracking::eclipse::CONTACT_ACCURACY_S, "now": now }),
            None => json!({ "found": false, "searched_days": days, "now": now }),
        })
    }
}
