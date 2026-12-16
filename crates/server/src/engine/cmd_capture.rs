use super::*;

impl Engine {
    pub(super) fn cmd_capture_single(&mut self, name: Option<String>, format: Option<String>) -> Reply {
        self.require_capture_ready()?;
        let fits = match format.as_deref() {
            None | Some("png") => false,
            Some("fits") => true,
            Some(o) => return Err(crate::msg::keyed("error.unknown_format_use_png_or_fits", &[("o", o.to_string())])),
        };
        self.job = Job::Single { stem: self.new_stem("frame", name.as_deref()), fits };
        self.set_capture("single", "waiting for frame", None);
        Ok(json!({}))
    }
    pub(super) fn cmd_capture_prominence(&mut self, name: Option<String>, factor: f64) -> Reply {
        self.require_capture_ready()?;
        if !(2.0..=64.0).contains(&factor) {
            return Err(crate::msg::keyed("error.exposure_factor_must_be_2_to", &[]));
        }
        if self.status.sun.is_none() {
            return Err(crate::msg::keyed("error.no_sun_found_in_the_frame", &[]));
        }
        let exp = self.exposure();
        self.job = Job::Prominence(Box::new(Prominence { stem: self.new_stem("prom", name.as_deref()), factor, original_exposure: exp, long_exposure: exp, disc: None, skip: 0 }));
        self.set_capture("single", "disc exposure", None);
        Ok(json!({}))
    }
    pub(super) fn cmd_capture_darks(&mut self, name: Option<String>, frames: u32) -> Reply {
        self.require_capture_ready()?;
        if !(1..=500).contains(&frames) {
            return Err(crate::msg::keyed("error.dark_frame_count_must_be_1", &[]));
        }
        let cam = self.status.camera.as_ref().ok_or("no camera open")?;
        if cam.width == 0 {
            return Err(crate::msg::keyed("error.no_frame_received_yet", &[]));
        }
        let fmt = if cam.bits > 8 { skyctl_core::PixelFormat::Mono16 } else { skyctl_core::PixelFormat::Mono8 };
        let gain = cam.controls.iter().find(|c| c.id == "gain").map(|c| c.value).unwrap_or(0.0);
        let (w, h) = (cam.width, cam.height);
        let exposure_us = self.exposure();
        self.stop_guiding_quietly();
        self.job = Job::Darks(Box::new(Darks { stem: self.new_stem("dark", name.as_deref()), frames, acc: FlatAccumulator::new(w, h, fmt), exposure_us, gain, skip: 2, raw: None, flat_for: None, restore_exposure: None }));
        self.set_capture("flats", "dark frames: keep the cap on", Some(frames));
        Ok(json!({}))
    }
    pub(super) fn cmd_capture_flat_darks(&mut self, flat: Option<String>, frames: u32) -> Reply {
        self.require_capture_ready()?;
        if !(1..=500).contains(&frames) {
            return Err(crate::msg::keyed("error.flat_dark_frame_count_must_be", &[]));
        }
        let cam = self.status.camera.as_ref().ok_or("no camera open")?;
        if cam.width == 0 {
            return Err(crate::msg::keyed("error.no_frame_received_yet", &[]));
        }
        let fmt = if cam.bits > 8 { skyctl_core::PixelFormat::Mono16 } else { skyctl_core::PixelFormat::Mono8 };
        let (w, h) = (cam.width, cam.height);
        let now = self.cal_key().ok_or("no camera open")?;
        let want = flat.or_else(|| self.flat.lock().unwrap().name.clone()).ok_or("no flat to take flat darks for: take flats first, or name one")?;
        // a flat is named by its raw recording (.ser) or by its master picture
        let want_stem = crate::calmaster::lib_stem(&want).to_string();
        let lib = self.scan_library();
        let f = lib.iter().find(|f| f.kind == crate::calkey::Kind::Flat && crate::calmaster::lib_stem(&f.rel) == want_stem && f.key.camera == now.camera).ok_or_else(|| format!("{want} is not a flat of this camera's library"))?;
        let used = f.flat_exposure_us.ok_or("that flat's note does not say the exposure it was taken at (flats from before the notes carried it): take the flat again")?;
        let mut taken = f.key.clone();
        taken.exposure_us = Some(used);
        // the flat dark must share everything the flat's own dark current depends on except the exposure, which is set here
        let differs: Vec<&str> = crate::calkey::differences(&taken, &now, crate::calkey::Kind::Dark).into_iter().filter(|d| !matches!(*d, "exposure" | "temperature")).collect();
        if !differs.is_empty() {
            return Err(format!("the camera's {} differ from the flat's: set them back to what the flat was taken with (gain {:?}, offset {:?})", differs.join(", "), taken.gain.map(|g| g.round()), taken.offset.map(|o| o.round())));
        }
        let (gain, original) = (now.gain.unwrap_or(0.0), self.exposure());
        let flat_rel = f.rel.clone();
        self.stop_guiding_quietly();
        self.set_exposure(used);
        let exposure_us = self.exposure();
        self.job = Job::Darks(Box::new(Darks { stem: self.new_stem("dark", Some("flatdark")), frames, acc: FlatAccumulator::new(w, h, fmt), exposure_us, gain, skip: 2, raw: None, flat_for: Some(flat_rel), restore_exposure: Some(original) }));
        self.set_capture("flats", "flat dark frames: keep the cap on", Some(frames));
        Ok(json!({ "exposure_us": exposure_us }))
    }
    pub(super) fn cmd_capture_flats(&mut self, name: Option<String>, frames: u32, level: Option<f64>) -> Reply {
        self.require_capture_ready()?;
        if frames == 0 {
            return Err(crate::msg::keyed("error.frame_count_must_be_positive", &[]));
        }
        let ctrl = self.status.camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == CTRL_EXPOSURE_US)).ok_or("camera has no exposure control")?;
        // the API stays tolerant: a level outside the range is moved into it, and the answer says so (issue #435)
        let requested = level.unwrap_or(0.5);
        let effective = requested.clamp(FLAT_LEVEL_MIN, FLAT_LEVEL_MAX);
        let target = FlatTarget {
            level: effective,
            min_exposure_us: ctrl.min,
            max_exposure_us: ctrl.max,
            ..Default::default()
        };
        let exp = ctrl.value;
        // Flats are taken with a diffuser / defocused: sun tracking is meaningless.
        self.stop_guiding_quietly();
        self.tracker = None;
        self.status.tracking = None;
        let stem = self.new_stem("flat", name.as_deref());
        self.job = Job::Flats(Box::new(Flats { stem, target, frames, phase: FlatPhase::Adjust { iter: 0, skip: 1 }, original_exposure: exp, exposure_used: exp }));
        self.set_capture("flats", "finding exposure", Some(frames));
        let adjusted = (effective - requested).abs() > 1e-9;
        if adjusted {
            self.event("flat_level_adjusted", json!({ "requested": requested, "used": effective }));
        }
        Ok(json!({ "level": effective, "requested_level": requested, "level_adjusted": adjusted, "level_min": FLAT_LEVEL_MIN, "level_max": FLAT_LEVEL_MAX }))
    }
    pub(super) fn cmd_capture_bursts(&mut self, name: Option<String>, frames: Option<u32>, seconds: Option<f64>, interval_s: Option<f64>, bursts: Option<u32>, format: Option<String>, on_full: Option<String>, home_when_done: bool, filter: Option<String>) -> Reply {
        let start = self.resume_start.take();
        let filter = filter.map(|f| self.canonical_filter(&f)).filter(|f| !f.is_empty());
        let rs = ResumeSpec::Bursts { name: name.clone(), frames, seconds, interval_s, bursts, format: format.clone(), on_full: on_full.clone(), home_when_done, filter: filter.clone() };
        self.require_capture_ready()?;
        self.require_after_burst_ready()?;
        self.check_filters(&[filter.as_deref()], start.is_some())?;
        if frames.is_none() && seconds.is_none() {
            return Err(crate::msg::keyed("error.give_a_frame_count_and_or", &[]));
        }
        if frames == Some(0) || seconds.is_some_and(|s| s <= 0.0) {
            return Err(crate::msg::keyed("error.frame_count_and_duration_must_be", &[]));
        }
        let interval = match interval_s {
            Some(i) if i >= 0.5 => Some(Duration::from_secs_f64(i)),
            Some(_) => return Err(crate::msg::keyed("error.interval_must_be_at_least_0", &[])),
            None => None,
        };
        let total_bursts = if interval.is_some() { bursts } else { Some(1) };
        if total_bursts == Some(0) {
            return Err(crate::msg::keyed("error.number_of_bursts_must_be_positive", &[]));
        }
        let format = match format.as_deref() {
            None | Some("ser") => Format::Ser,
            Some("png") => Format::Png,
            Some("fits") => Format::Fits,
            Some(o) => return Err(crate::msg::keyed("error.unknown_format_use_ser_png_or", &[("o", o.to_string())])),
        };
        let drop_when_full = match on_full.as_deref() {
            None | Some("wait") => false,
            Some("drop") => true,
            Some(o) => return Err(crate::msg::keyed("error.unknown_buffer_policy_use_wait_or", &[("o", o.to_string())])),
        };
        let cam = self.status.camera.as_ref().ok_or("no camera open")?;
        if cam.width == 0 {
            return Err(crate::msg::keyed("error.no_frame_received_yet", &[]));
        }
        let frame_bytes = cam.width as u64 * cam.height as u64 * (cam.bits as u64 / 8).max(1);
        let burst_hint = frames.map(|f| f as f64).or(seconds.map(|sec| sec * cam.fps.max(1.0)));
        let cap = self.size_buffer(frame_bytes, burst_hint);
        let kind = if interval.is_some() { "burst" } else { "seq" };
        self.status.capture.stopped_early = None;
        self.status.capture.frames_lost = None;
        self.event("capture_start", json!({ "kind": "sequence" }));
        self.last_capture = Some(rs.clone());
        self.job = Job::Capture(Box::new(CaptureJob {
            lanes: None,
            name: name.filter(|n| !n.trim().is_empty()).or_else(|| self.default_file_name()).unwrap_or_default(),
            kind,
            format,
            burst_frames: frames,
            burst_seconds: seconds,
            interval,
            total_bursts,
            burst_no: start.as_ref().map_or(0, |r| r.burst_no),
            phase: CapPhase::Waiting { next_at: Instant::now() },
            max_file: self.storage.info().max_file_bytes,
            last_check: Instant::now(),
            sink: FrameSink::with_policy(cap, drop_when_full),
            drop_when_full,
            sink_no: self.next_sink_no(),
            cur: None,
            warned_no_stacker: false,
            disc_track: Vec::new(),
            home_when_done,
            bursts_done: 0,
            burst_time_sum: 0.0,
            resumed: start.as_ref().map(|r| (r.after, r.gap_s)),
            filter: filter.clone(),
            rotate180: false,
            flip_rotation: None,
            turn_began: None,
            turn_s: None,
            wheel_wait: None,
            turn_skip: 0,
        }));
        self.status.capture.dropped = 0;
        self.reset_pulse_counts();
        self.set_capture(if interval.is_some() { "bursts" } else { "sequence" }, "starting", frames);
        self.status.capture.bursts_total = total_bursts;
        self.begin_plan(rs, total_bursts, None, start);
        Ok(json!({ "buffer_frames": cap, "fits_in_buffer": frames.map_or(true, |f| f as usize <= cap) }))
    }
    pub(super) fn cmd_capture_lanes(&mut self, name: Option<String>, kind: Option<String>, cycle_interval_s: Option<f64>, lanes: Vec<LaneSpec>, cycles: Option<u32>, format: Option<String>, on_full: Option<String>, home_when_done: bool) -> Reply {
        let start = self.resume_start.take();
        let mut lanes = lanes;
        for l in lanes.iter_mut() {
            l.filter = l.filter.take().map(|f| self.canonical_filter(&f)).filter(|f| !f.is_empty());
        }
        let rs = ResumeSpec::Lanes { name: name.clone(), kind: kind.clone(), cycle_interval_s, lanes: lanes.clone(), cycles, format: format.clone(), on_full: on_full.clone(), home_when_done };
        if cycle_interval_s.is_some_and(|i| i < 1.0) {
            return Err(crate::msg::keyed("error.the_time_between_cycles_must_be", &[]));
        }
        let kind_label: &'static str = match kind.as_deref() {
            None | Some("hdr") => "hdr",
            Some("prominence") => "prominence",
            Some(o) => return Err(crate::msg::keyed("error.unknown_lane_kind_use_hdr_or", &[("o", o.to_string())])),
        };
        self.require_capture_ready()?;
        self.require_after_burst_ready()?;
        if !(2..=6).contains(&lanes.len()) {
            return Err(crate::msg::keyed("error.give_2_to_6_lanes", &[]));
        }
        let wanted: Vec<Option<&str>> = lanes.iter().map(|l| l.filter.as_deref()).collect();
        self.check_filters(&wanted, start.is_some())?;
        let mut seen = std::collections::HashSet::new();
        for l in &lanes {
            if sanitize(&l.name).is_empty() || !seen.insert(sanitize(&l.name)) {
                return Err(crate::msg::keyed("error.every_lane_needs_its_own_name", &[]));
            }
            if l.exposure_us <= 0.0 || (l.frames.is_none() && l.seconds.is_none()) || l.frames == Some(0) || l.seconds.is_some_and(|s| s <= 0.0) {
                return Err(crate::msg::keyed("error.lane_give_a_positive_exposure_and", &[("name", l.name.to_string())]));
            }
        }
        if cycles == Some(0) {
            return Err(crate::msg::keyed("error.number_of_cycles_must_be_positive", &[]));
        }
        let format = match format.as_deref() {
            None | Some("ser") => Format::Ser,
            Some("png") => Format::Png,
            Some("fits") => Format::Fits,
            Some(o) => return Err(crate::msg::keyed("error.unknown_format_use_ser_png_or", &[("o", o.to_string())])),
        };
        let drop_when_full = match on_full.as_deref() {
            None | Some("wait") => false,
            Some("drop") => true,
            Some(o) => return Err(crate::msg::keyed("error.unknown_buffer_policy_use_wait_or", &[("o", o.to_string())])),
        };
        let cam = self.status.camera.as_ref().ok_or("no camera open")?;
        if cam.width == 0 {
            return Err(crate::msg::keyed("error.no_frame_received_yet", &[]));
        }
        let frame_bytes = cam.width as u64 * cam.height as u64 * (cam.bits as u64 / 8).max(1);
        let fps = cam.fps.max(1.0);
        let gain = cam.controls.iter().find(|c| c.id == "gain").map(|c| c.value);
        let burst_hint = lanes.iter().map(|l| l.frames.map(|f| f as f64).or(l.seconds.map(|sec| sec * fps)).unwrap_or(0.0)).fold(0.0, f64::max);
        let cap = self.size_buffer(frame_bytes, Some(burst_hint).filter(|h| *h > 0.0));
        let original = (self.exposure(), gain);
        // a resumed run writes into the folder it was writing into (when that is still there), and keeps its manifest
        let dir = start.as_ref().and_then(|r| r.lanes_dir.clone()).filter(|d| d.is_dir()).unwrap_or_else(|| self.new_stem(kind_label, name.as_deref()));
        let _ = std::fs::create_dir_all(&dir);
        let manifest = self.sidecar("lane-session", json!({ "kind": kind_label, "cycles": cycles, "lanes": lanes.iter().map(|l| json!({ "name": l.name, "exposure_us": l.exposure_us, "gain": l.gain, "frames": l.frames, "seconds": l.seconds, "mask_disc": l.mask_disc, "filter": l.filter })).collect::<Vec<_>>() }));
        if !dir.join("session.json").exists() {
            let _ = std::fs::write(dir.join("session.json"), serde_json::to_vec_pretty(&manifest).unwrap_or_default());
        }
        let lanes_dir = dir.clone();
        let total = cycles.map(|c| c * lanes.len() as u32);
        let n_lanes = lanes.len();
        self.status.capture.stopped_early = None;
        self.status.capture.frames_lost = None;
        self.event("capture_start", json!({ "kind": "lanes" }));
        self.last_capture = Some(rs.clone());
        self.job = Job::Capture(Box::new(CaptureJob {
            lanes: Some(Lanes { specs: lanes, dir, original, cycle_interval: cycle_interval_s.map(Duration::from_secs_f64), cycle_started: Instant::now(), current: 0, skip: 0 }),
            name: name.filter(|n| !n.trim().is_empty()).or_else(|| self.default_file_name()).unwrap_or_default(),
            kind: kind_label,
            format,
            burst_frames: None,
            burst_seconds: None,
            interval: Some(Duration::ZERO),
            total_bursts: total,
            burst_no: start.as_ref().map_or(0, |r| r.burst_no),
            phase: CapPhase::Waiting { next_at: Instant::now() },
            max_file: self.storage.info().max_file_bytes,
            last_check: Instant::now(),
            sink: FrameSink::with_policy(cap, drop_when_full),
            drop_when_full,
            sink_no: self.next_sink_no(),
            cur: None,
            warned_no_stacker: false,
            disc_track: Vec::new(),
            home_when_done,
            bursts_done: 0,
            burst_time_sum: 0.0,
            resumed: start.as_ref().map(|r| (r.after, r.gap_s)),
            filter: None,
            rotate180: false,
            flip_rotation: None,
            turn_began: None,
            turn_s: None,
            wheel_wait: None,
            turn_skip: 0,
        }));
        self.status.capture.dropped = 0;
        self.reset_pulse_counts();
        self.set_capture("bursts", "starting", None);
        self.status.capture.bursts_total = total;
        self.begin_plan(rs, total, Some(lanes_dir), start);
        Ok(json!({ "lanes": n_lanes, "buffer_frames": cap }))
    }
    pub(super) fn cmd_capture_pause(&mut self) -> Reply {
        if !matches!(self.job, Job::Capture(_)) {
            return Err(crate::msg::keyed("error.only_a_running_sequence_or_lane", &[]));
        }
        // the burst that is cut off stays as it is; the numbering carries on after it and the name does not change (issue #299)
        let (spec, start) = self.continuation().ok_or("nothing to resume from this recording")?;
        self.paused = Some(spec);
        self.paused_start = Some(start);
        self.clear_plan();
        self.abort_job("paused by user");
        Ok(json!({}))
    }
    pub(super) fn cmd_capture_resume(&mut self) -> Reply {
        let spec = self.paused.take().ok_or("nothing is paused")?;
        let start = self.paused_start.take();
        let cmd = Self::spec_command(spec.clone(), "");
        self.resume_start = start.as_ref().map(|r| ResumeStart { burst_no: r.burst_no, lanes_dir: r.lanes_dir.clone(), after: r.after, gap_s: (unix_now() as f64 - r.gap_s).max(0.0), resumes: vec![], started_unix: None });
        match self.handle(cmd) {
            Ok(v) => { self.event("capture_resumed", json!({ "after": "pause" })); Ok(v) }
            Err(e) => { self.resume_start = None; self.paused = Some(spec); self.paused_start = start; Err(e) }
        }
    }
    pub(super) fn cmd_capture_stop(&mut self) -> Reply {
        self.paused = None;
        self.paused_start = None;
        // a stop by the user is final: nothing of the plan is kept or resumed, a pending resume included
        let was_pending = self.seq_pending.take().is_some();
        self.clear_plan();
        if was_pending && matches!(self.job, Job::Idle) && self.draining.is_none() && self.stack_jobs.is_empty() {
            self.event("sequence_resume_cancelled", json!({ "by": "stop" }));
            return Ok(json!({ "resume_cancelled": true }));
        }
        self.resume_after_flip = None;
        self.resume_at = None;
        if matches!(self.job, Job::Idle) {
            // nothing is capturing, but the buffer may still be written or stacks running: Stop then means "no new bursts" (cancelled
            // above) and the engine reports what it waits for; nothing is discarded
            if self.draining.is_none() && self.stack_jobs.is_empty() {
                return Err(crate::msg::keyed("error.nothing_is_being_captured", &[]));
            }
            let first = self.stopping_since.is_none();
            self.begin_stopping();
            return Ok(json!({ "already_stopped": !first, "waiting": true, "writing_frames": self.draining.as_ref().map(|d| d.queued()), "stacks_pending": self.stack_jobs.len() }));
        }
        self.last_capture = None;
        self.resume_after_flip = None;
        self.abort_job("stopped by user");
        self.begin_stopping();
        Ok(json!({}))
    }
    pub(super) fn cmd_set_sequence_resume(&mut self, enabled: Option<bool>, window_min: Option<u32>) -> Reply {
        if let Some(w) = window_min {
            if !crate::seqplan::WINDOW_RANGE_MIN.contains(&w) {
                return Err(format!("window_min must be between {} and {} minutes", crate::seqplan::WINDOW_RANGE_MIN.start(), crate::seqplan::WINDOW_RANGE_MIN.end()));
            }
            self.seq_window_min = w;
        }
        if let Some(e) = enabled { self.seq_on = e; }
        let mut v = crate::config::read(self.storage.config_file()).get("sequence_resume").cloned().unwrap_or_else(|| json!({}));
        v["enabled"] = json!(self.seq_on);
        v["window_min"] = json!(self.seq_window_min);
        crate::config::set(self.storage.config_file(), "sequence_resume", v)?;
        if !self.seq_on {
            self.seq_pending = None;
            if !matches!(self.job, Job::Capture(_)) { self.clear_plan(); }
        }
        Ok(json!({ "enabled": self.seq_on, "window_min": self.seq_window_min }))
    }
    pub(super) fn cmd_cancel_sequence_resume(&mut self) -> Reply {
        if self.seq_pending.take().is_none() {
            return Err(crate::msg::keyed("error.no_sequence_is_waiting_to_be", &[]));
        }
        self.clear_plan();
        self.event("sequence_resume_cancelled", json!({ "by": "user" }));
        self.notice_key("info", "notice.the_sequence_will_not_be_started", &[]);
        Ok(json!({}))
    }
}
