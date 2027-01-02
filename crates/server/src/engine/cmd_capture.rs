use super::*;

/// The bytes of one raw frame.
fn raw_bytes(width: u32, height: u32, format: skyctl_core::PixelFormat) -> u64 {
    width as u64 * height as u64 * if format == skyctl_core::PixelFormat::Mono16 { 2 } else { 1 }
}

impl Engine {
    pub(super) fn cmd_capture_single(&mut self, name: Option<String>, format: Option<String>) -> Reply {
        self.require_capture_ready()?;
        let fits = match format.as_deref() {
            None | Some("png") => false,
            Some("fits") => true,
            Some(o) => return Err(crate::msg::keyed("error.unknown_format_use_png_or_fits", &[("o", o.to_string())])),
        };
        self.capture.job = Job::Single { stem: self.new_stem("frame", name.as_deref()), fits };
        self.set_capture("single", "waiting for frame", None);
        Ok(json!({}))
    }
    pub(super) fn cmd_capture_prominence(&mut self, name: Option<String>, factor: f64) -> Reply {
        self.require_capture_ready()?;
        if !(2.0..=64.0).contains(&factor) {
            return Err(crate::msg::keyed("error.exposure_factor_must_be_2_to", &[]));
        }
        if self.object_in_view().is_none() {
            return Err(crate::msg::keyed("error.no_sun_found_in_the_frame", &[]));
        }
        let exp = self.exposure();
        self.capture.job = Job::Prominence(Box::new(Prominence { stem: self.new_stem("prom", name.as_deref()), factor, original_exposure: exp, long_exposure: exp, disc: None, skip: 0 }));
        self.set_capture("single", "disc exposure", None);
        Ok(json!({}))
    }
    pub(super) fn cmd_capture_darks(&mut self, name: Option<String>, frames: Option<u32>) -> Reply {
        self.require_capture_ready()?;
        if frames.is_some_and(|n| !(1..=500).contains(&n)) {
            return Err(crate::msg::keyed("error.dark_frame_count_must_be_1", &[]));
        }
        let cam = self.out.status.camera.as_ref().ok_or("no camera open")?;
        if cam.width == 0 {
            return Err(crate::msg::keyed("error.no_frame_received_yet", &[]));
        }
        let fmt = if cam.bits > 8 { skyctl_core::PixelFormat::Mono16 } else { skyctl_core::PixelFormat::Mono8 };
        let gain = cam.controls.iter().find(|c| c.id == "gain").map(|c| c.value).unwrap_or(0.0);
        let (w, h) = (cam.width, cam.height);
        let exposure_us = self.exposure();
        let frames = frames.unwrap_or_else(|| skyctl_capture::default_dark_frames(exposure_us, raw_bytes(w, h, fmt)));
        self.stop_guiding_quietly();
        self.capture.job = Job::Darks(Box::new(Darks { stem: self.new_stem("dark", name.as_deref()), frames, acc: FlatAccumulator::new(w, h, fmt), exposure_us, gain, skip: 2, raw: None, flat_for: None, restore_exposure: None, series: None }));
        self.set_capture("flats", "dark frames: keep the cap on", Some(frames));
        Ok(json!({}))
    }
    pub(super) fn cmd_capture_dark_series(&mut self, name: Option<String>, frames: Option<u32>, series: Vec<DarkRequest>) -> Reply {
        self.require_capture_ready()?;
        let bad = |n: Option<u32>| n.is_some_and(|n| !(1..=500).contains(&n));
        if bad(frames) || series.iter().any(|d| bad(d.frames)) {
            return Err(crate::msg::keyed("error.dark_frame_count_must_be_1", &[]));
        }
        if series.is_empty() || series.len() > 16 || series.iter().any(|d| !(d.exposure_us.is_finite() && d.exposure_us > 0.0) || d.gain.is_some_and(|g| !g.is_finite())) {
            return Err(crate::msg::keyed("error.a_dark_series_needs_1_to", &[]));
        }
        let cam = self.out.status.camera.as_ref().ok_or("no camera open")?;
        if cam.width == 0 {
            return Err(crate::msg::keyed("error.no_frame_received_yet", &[]));
        }
        let fmt = if cam.bits > 8 { skyctl_core::PixelFormat::Mono16 } else { skyctl_core::PixelFormat::Mono8 };
        let bytes = raw_bytes(cam.width, cam.height, fmt);
        let clamp = |id: &str, v: f64| cam.controls.iter().find(|c| c.id == id).map_or(v, |c| v.clamp(c.min, c.max));
        let now_gain = self.gain();
        let items: Vec<DarkItem> = series
            .iter()
            .map(|d| {
                let exposure_us = clamp(CTRL_EXPOSURE_US, d.exposure_us);
                let gain = clamp("gain", d.gain.or(now_gain).unwrap_or(0.0));
                DarkItem { exposure_us, gain, frames: d.frames.or(frames).unwrap_or_else(|| skyctl_capture::default_dark_frames(exposure_us, bytes)) }
            })
            .collect();
        let original = self.exposure();
        let before = self.live_dark();
        self.stop_guiding_quietly();
        let n = items.len();
        let series = Box::new(DarkSeries { items, index: 0, name, restore_gain: now_gain, before });
        self.capture.job = self.dark_item(series, Some(original));
        Ok(json!({ "darks": n }))
    }

    /// Starts one master of a series: the camera at its exposure and gain, a fresh accumulator.
    pub(super) fn dark_item(&mut self, series: Box<DarkSeries>, restore_exposure: Option<f64>) -> Job {
        let item = series.items[series.index].clone();
        self.set_exposure(item.exposure_us);
        self.set_gain(item.gain);
        let (w, h, fmt) = {
            let cam = self.out.status.camera.as_ref();
            let (w, h, bits) = cam.map_or((0, 0, 8), |c| (c.width, c.height, c.bits));
            (w, h, if bits > 8 { skyctl_core::PixelFormat::Mono16 } else { skyctl_core::PixelFormat::Mono8 })
        };
        self.set_capture("flats", "dark frames: keep the cap on", Some(item.frames));
        let stem = self.new_stem("dark", series.name.as_deref());
        // three frames are thrown away: the ones already in flight carry the previous exposure
        Job::Darks(Box::new(Darks { stem, frames: item.frames, acc: FlatAccumulator::new(w, h, fmt), exposure_us: self.exposure(), gain: item.gain, skip: 3, raw: None, flat_for: None, restore_exposure, series: Some(series) }))
    }

    pub(super) fn cmd_capture_flat_darks(&mut self, flat: Option<String>, frames: Option<u32>) -> Reply {
        self.require_capture_ready()?;
        if frames.is_some_and(|n| !(1..=500).contains(&n)) {
            return Err(crate::msg::keyed("error.flat_dark_frame_count_must_be", &[]));
        }
        let cam = self.out.status.camera.as_ref().ok_or("no camera open")?;
        if cam.width == 0 {
            return Err(crate::msg::keyed("error.no_frame_received_yet", &[]));
        }
        let fmt = if cam.bits > 8 { skyctl_core::PixelFormat::Mono16 } else { skyctl_core::PixelFormat::Mono8 };
        let (w, h) = (cam.width, cam.height);
        let now = self.cal_key().ok_or("no camera open")?;
        let want = flat.or_else(|| self.cal.flat.lock().unwrap().name.clone()).ok_or("no flat to take flat darks for: take flats first, or name one")?;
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
        let frames = frames.unwrap_or_else(|| skyctl_capture::default_dark_frames(exposure_us, raw_bytes(w, h, fmt)));
        self.capture.job = Job::Darks(Box::new(Darks { stem: self.new_stem("dark", Some("flatdark")), frames, acc: FlatAccumulator::new(w, h, fmt), exposure_us, gain, skip: 2, raw: None, flat_for: Some(flat_rel), restore_exposure: Some(original), series: None }));
        self.set_capture("flats", "flat dark frames: keep the cap on", Some(frames));
        Ok(json!({ "exposure_us": exposure_us }))
    }
    pub(super) fn cmd_capture_flats(&mut self, name: Option<String>, frames: u32, level: Option<f64>) -> Reply {
        self.require_capture_ready()?;
        if frames == 0 {
            return Err(crate::msg::keyed("error.frame_count_must_be_positive", &[]));
        }
        let ctrl = self.out.status.camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == CTRL_EXPOSURE_US)).ok_or("camera has no exposure control")?;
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
        self.sun.tracker = None;
        self.out.status.tracking = None;
        let stem = self.new_stem("flat", name.as_deref());
        self.capture.job = Job::Flats(Box::new(Flats { stem, target, frames, phase: FlatPhase::Adjust { iter: 0, skip: 1 }, original_exposure: exp, exposure_used: exp }));
        self.set_capture("flats", "finding exposure", Some(frames));
        let adjusted = (effective - requested).abs() > 1e-9;
        if adjusted {
            self.event("flat_level_adjusted", json!({ "requested": requested, "used": effective }));
        }
        Ok(json!({ "level": effective, "requested_level": requested, "level_adjusted": adjusted, "level_min": FLAT_LEVEL_MIN, "level_max": FLAT_LEVEL_MAX }))
    }
    pub(super) fn cmd_capture_bursts(&mut self, name: Option<String>, frames: Option<u32>, seconds: Option<f64>, interval_s: Option<f64>, bursts: Option<u32>, format: Option<String>, on_full: Option<String>, home_when_done: bool, until_stopped: bool, filter: Option<String>) -> Reply {
        let start = self.plan.resume_start.take();
        let filter = filter.map(|f| self.canonical_filter(&f)).filter(|f| !f.is_empty());
        // a recording until Stop never finishes by itself (only a full drive ends it), so nothing is done "when it finishes"
        let home_when_done = home_when_done && !until_stopped;
        let rs = ResumeSpec::Bursts { name: name.clone(), frames, seconds, interval_s, bursts, format: format.clone(), on_full: on_full.clone(), home_when_done, filter: filter.clone(), until_stopped };
        if until_stopped && (frames.is_some() || seconds.is_some() || interval_s.is_some() || bursts.is_some()) {
            return Err(crate::msg::keyed("error.until_stopped_takes_no_limit", &[]));
        }
        if until_stopped && !matches!(format.as_deref(), None | Some("ser")) {
            return Err(crate::msg::keyed("error.until_stopped_is_ser_only", &[]));
        }
        self.require_capture_ready()?;
        self.require_after_burst_ready()?;
        self.check_filters(&[filter.as_deref()], start.is_some())?;
        if frames.is_none() && seconds.is_none() && !until_stopped {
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
        let cam = self.out.status.camera.as_ref().ok_or("no camera open")?;
        if cam.width == 0 {
            return Err(crate::msg::keyed("error.no_frame_received_yet", &[]));
        }
        let frame_bytes = cam.width as u64 * cam.height as u64 * (cam.bits as u64 / 8).max(1);
        let burst_hint = frames.map(|f| f as f64).or(seconds.map(|sec| sec * cam.fps.max(1.0)));
        let cap = self.size_buffer(frame_bytes, burst_hint);
        let kind = if interval.is_some() { "burst" } else { "seq" };
        self.out.status.capture.stopped_early = None;
        self.out.status.capture.full_stop = None;
        self.out.status.capture.frames_lost = None;
        self.event("capture_start", json!({ "kind": "sequence" }));
        self.plan.last_capture = Some(rs.clone());
        // a new recording starts with no verdict; a resumed one keeps what its lanes got
        if start.is_none() {
            self.out.status.calibration.lanes.clear();
        }
        self.capture.job = Job::Capture(Box::new(CaptureJob {
            lanes: None,
            name: name.filter(|n| !n.trim().is_empty()).or_else(|| self.default_file_name()).unwrap_or_default(),
            kind,
            format,
            burst_frames: frames,
            burst_seconds: seconds,
            interval,
            total_bursts,
            burst_no: start.as_ref().map_or(0, |r| r.burst_no),
            phase: CapPhase::Waiting { next_at: self.now() },
            at_start: None,
            max_file: self.storage.info().max_file_bytes,
            last_check: self.now(),
            sink: FrameSink::with_policy(cap, drop_when_full),
            drop_when_full,
            sink_no: self.next_sink_no(),
            cur: None,
            warned_no_stacker: false,
            disc_track: Vec::new(),
            home_when_done,
            until_stopped,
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
            last_start: None,
        }));
        self.out.status.capture.dropped = 0;
        self.reset_pulse_counts();
        self.set_capture(if interval.is_some() { "bursts" } else { "sequence" }, "starting", frames);
        self.out.status.capture.until_stopped = until_stopped;
        self.out.status.capture.bursts_total = total_bursts;
        self.out.status.capture.interval_s = interval.map(|i| i.as_secs_f64());
        self.begin_plan(rs, total_bursts, None, start);
        Ok(json!({ "buffer_frames": cap, "fits_in_buffer": frames.map_or(true, |f| f as usize <= cap) }))
    }
    pub(super) fn cmd_capture_lanes(&mut self, name: Option<String>, kind: Option<String>, cycle_interval_s: Option<f64>, lanes: Vec<LaneSpec>, cycles: Option<u32>, format: Option<String>, on_full: Option<String>, home_when_done: bool) -> Reply {
        let start = self.plan.resume_start.take();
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
        let cam = self.out.status.camera.as_ref().ok_or("no camera open")?;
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
        self.out.status.capture.stopped_early = None;
        self.out.status.capture.full_stop = None;
        self.out.status.capture.frames_lost = None;
        self.event("capture_start", json!({ "kind": "lanes" }));
        self.plan.last_capture = Some(rs.clone());
        // a new recording starts with no verdict; a resumed one keeps what its lanes got
        if start.is_none() {
            self.out.status.calibration.lanes.clear();
        }
        self.capture.job = Job::Capture(Box::new(CaptureJob {
            lanes: Some(Lanes { specs: lanes, dir, original, cycle_interval: cycle_interval_s.map(Duration::from_secs_f64), cycle_started: self.now(), current: 0, skip: 0 }),
            name: name.filter(|n| !n.trim().is_empty()).or_else(|| self.default_file_name()).unwrap_or_default(),
            kind: kind_label,
            format,
            burst_frames: None,
            burst_seconds: None,
            interval: Some(Duration::ZERO),
            total_bursts: total,
            burst_no: start.as_ref().map_or(0, |r| r.burst_no),
            phase: CapPhase::Waiting { next_at: self.now() },
            at_start: None,
            max_file: self.storage.info().max_file_bytes,
            last_check: self.now(),
            sink: FrameSink::with_policy(cap, drop_when_full),
            drop_when_full,
            sink_no: self.next_sink_no(),
            cur: None,
            warned_no_stacker: false,
            disc_track: Vec::new(),
            home_when_done,
            until_stopped: false,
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
            last_start: None,
        }));
        self.out.status.capture.dropped = 0;
        self.reset_pulse_counts();
        self.set_capture("bursts", "starting", None);
        self.out.status.capture.bursts_total = total;
        self.begin_plan(rs, total, Some(lanes_dir), start);
        Ok(json!({ "lanes": n_lanes, "buffer_frames": cap }))
    }
    pub(super) fn cmd_capture_pause(&mut self) -> Reply {
        if !matches!(self.capture.job, Job::Capture(_)) {
            return Err(crate::msg::keyed("error.only_a_running_sequence_or_lane", &[]));
        }
        // the burst that is cut off stays as it is; the numbering carries on after it and the name does not change (issue #299)
        let (spec, start) = self.continuation().ok_or("nothing to resume from this recording")?;
        self.plan.paused = Some(spec);
        self.plan.paused_start = Some(start);
        self.clear_plan();
        self.abort_job("paused by user");
        Ok(json!({}))
    }
    pub(super) fn cmd_capture_resume(&mut self) -> Reply {
        let spec = self.plan.paused.take().ok_or("nothing is paused")?;
        self.flip.paused_for_flip = false;
        let start = self.plan.paused_start.take();
        let cmd = Self::spec_command(spec.clone(), "");
        self.plan.resume_start = start.as_ref().map(|r| ResumeStart { burst_no: r.burst_no, lanes_dir: r.lanes_dir.clone(), after: r.after, gap_s: (unix_now() as f64 - r.gap_s).max(0.0), resumes: vec![], started_unix: None });
        match self.handle(cmd) {
            Ok(v) => { self.event("capture_resumed", json!({ "after": "pause" })); Ok(v) }
            Err(e) => { self.plan.resume_start = None; self.plan.paused = Some(spec); self.plan.paused_start = start; Err(e) }
        }
    }
    pub(super) fn cmd_capture_stop(&mut self) -> Reply {
        // a run paused for the automatic flip has no job to abort: its arms are dropped here
        if self.flip.resume_after_flip.is_some() { self.flip_pause_given_up(); }
        self.plan.paused = None;
        self.plan.paused_start = None;
        self.flip.paused_for_flip = false;
        self.flip.afterwards = None;
        // a stop by the user is final: nothing of the plan is kept or resumed, a pending resume included
        let was_pending = self.plan.seq_pending.take().is_some();
        self.clear_plan();
        if was_pending && matches!(self.capture.job, Job::Idle) && self.capture.draining.is_none() && self.after.jobs.is_empty() {
            self.event("sequence_resume_cancelled", json!({ "by": "stop" }));
            return Ok(json!({ "resume_cancelled": true }));
        }
        self.flip.resume_after_flip = None;
        self.plan.resume_at = None;
        if matches!(self.capture.job, Job::Idle) {
            // nothing is capturing, but the buffer may still be written or stacks running: Stop then means "no new bursts" (cancelled
            // above) and the engine reports what it waits for; nothing is discarded
            if self.capture.draining.is_none() && self.after.jobs.is_empty() {
                return Err(crate::msg::keyed("error.nothing_is_being_captured", &[]));
            }
            let first = self.capture.stopping_since.is_none();
            self.begin_stopping();
            return Ok(json!({ "already_stopped": !first, "waiting": true, "writing_frames": self.capture.draining.as_ref().map(|d| d.queued()), "stacks_pending": self.after.jobs.len() }));
        }
        self.plan.last_capture = None;
        self.flip.resume_after_flip = None;
        self.abort_job("stopped by user");
        self.begin_stopping();
        Ok(json!({}))
    }
    pub(super) fn cmd_set_sequence_resume(&mut self, enabled: Option<bool>, window_min: Option<u32>) -> Reply {
        if let Some(w) = window_min {
            if !crate::seqplan::WINDOW_RANGE_MIN.contains(&w) {
                return Err(format!("window_min must be between {} and {} minutes", crate::seqplan::WINDOW_RANGE_MIN.start(), crate::seqplan::WINDOW_RANGE_MIN.end()));
            }
            self.plan.seq_window_min = w;
        }
        if let Some(e) = enabled { self.plan.seq_on = e; }
        let mut v = crate::config::read(self.storage.config_file()).get("sequence_resume").cloned().unwrap_or_else(|| json!({}));
        v["enabled"] = json!(self.plan.seq_on);
        v["window_min"] = json!(self.plan.seq_window_min);
        crate::config::set(self.storage.config_file(), "sequence_resume", v)?;
        if !self.plan.seq_on {
            self.plan.seq_pending = None;
            if !matches!(self.capture.job, Job::Capture(_)) { self.clear_plan(); }
        }
        Ok(json!({ "enabled": self.plan.seq_on, "window_min": self.plan.seq_window_min }))
    }
    pub(super) fn cmd_cancel_sequence_resume(&mut self) -> Reply {
        if self.plan.seq_pending.take().is_none() {
            return Err(crate::msg::keyed("error.no_sequence_is_waiting_to_be", &[]));
        }
        self.clear_plan();
        self.event("sequence_resume_cancelled", json!({ "by": "user" }));
        self.notice_key("info", "notice.the_sequence_will_not_be_started", &[]);
        Ok(json!({}))
    }
    pub(super) fn cmd_set_dark_applied(&mut self, enabled: bool) -> Reply {
        {
            let mut s = self.cal.flat.lock().unwrap();
            if enabled && s.dark.is_none() {
                return Err(crate::msg::keyed("error.no_master_dark_yet_capture_darks", &[]));
            }
            s.dark_enabled = enabled;
        }
        self.save_flat_choice();
        Ok(json!({}))
    }
    pub(super) fn cmd_set_flat_applied(&mut self, enabled: bool) -> Reply {
        {
            let mut s = self.cal.flat.lock().unwrap();
            if enabled && s.field.is_none() {
                return Err(crate::msg::keyed("error.no_master_flat_yet_capture_flats", &[]));
            }
            s.enabled = enabled;
        }
        self.cal.flat_auto_off = false; // the person decided
        self.save_flat_choice();
        Ok(json!({}))
    }
    pub(super) fn cmd_set_keep_calibration_frames(&mut self, enabled: bool) -> Reply {
        crate::config::set(self.storage.config_file(), "calibration_frames", json!({ "keep": enabled }))?;
        self.cal.keep_frames = enabled;
        Ok(json!({ "keep_frames": enabled }))
    }
    pub(super) fn cmd_set_lost_frames(&mut self, enabled: bool) -> Reply {
        self.sun.save_lost = enabled;
        crate::config::set(self.storage.config_file(), "debug", json!({ "lost_frames": enabled }))?;
        Ok(json!({}))
    }
    pub(super) fn cmd_set_direct_io(&mut self, enabled: bool) -> Reply {
        if enabled {
            let dir = self.storage.dir();
            skyctl_capture::direct_io_supported(&dir).map_err(|e| format!("this drive does not allow direct writes: {e}"))?;
        }
        self.capture.direct_io = enabled;
        crate::config::set(self.storage.config_file(), "direct_io", json!(enabled))?;
        self.out.status.capture.direct_io = self.direct_io_state(None);
        Ok(json!({ "direct_io": self.out.status.capture.direct_io }))
    }
    pub(super) fn cmd_set_after_burst(&mut self, patch: Value) -> Reply {
        let mut a = self.after.state.clone();
        if let Some(m) = patch["mode"].as_str() {
            a.mode = AfterMode::from_id(m).ok_or("mode must be video, video_stack, stack_only or best_frames")?;
        }
        for (key, field, lo, hi) in [("stack_keep_percent", &mut a.stack_keep_percent, 1.0, 100.0), ("raw_keep_percent", &mut a.raw_keep_percent, 1.0, 100.0), ("margin", &mut a.margin, 1.0, 5.0)] {
            if let Some(x) = patch[key].as_f64() {
                if !(lo..=hi).contains(&x) {
                    return Err(crate::msg::keyed("error.must_be_between_and", &[("key", key.to_string()), ("lo", lo.to_string()), ("hi", hi.to_string())]));
                }
                *field = x;
            }
        }
        if matches!(a.mode, AfterMode::StackOnly | AfterMode::BestFrames) && !self.capture.bridge.connected() {
            return Err(crate::msg::keyed(if cfg!(windows) { "error.no_stacker_windows" } else if cfg!(target_os = "macos") { "error.no_stacker_macos" } else { "error.no_stacker" }, &[]));
        }
        crate::config::set(self.storage.config_file(), "after_burst", a.to_json())?;
        self.after.state = a;
        self.event("after_burst_set", self.after.state.to_json());
        Ok(self.after.state.to_json())
    }
    pub(super) fn cmd_set_buffer(&mut self, mb: u64) -> Reply {
        if !(64..=8192).contains(&mb) {
            return Err(crate::msg::keyed("error.buffer_must_be_between_64_and", &[]));
        }
        self.capture.buffer_mb = mb;
        crate::config::set(self.storage.config_file(), "capture", json!({ "buffer_mb": mb }))?;
        Ok(json!({}))
    }
    pub(super) fn cmd_set_coronagraph(&mut self, enabled: bool, scale: f64) -> Reply {
        if !(0.8..=1.2).contains(&scale) {
            return Err(crate::msg::keyed("error.mask_scale_must_be_0_8", &[]));
        }
        {
            let mut c = self.out.corona.lock().unwrap();
            c.enabled = enabled;
            c.scale = scale;
        }
        crate::config::set(self.storage.config_file(), "coronagraph", json!({ "enabled": enabled, "scale": scale }))?;
        Ok(json!({}))
    }
    pub(super) fn cmd_set_focus(&mut self, enabled: bool, reset: bool) -> Reply {
        if enabled {
            if !self.cam.camera.is_open() {
                return Err(crate::msg::keyed("error.no_camera_open", &[]));
            }
            if reset || self.focus.state.is_none() {
                let now = self.now();
                self.focus.state = Some(FocusState { started: now, last_scored: now - Duration::from_secs(1), burst_started: now, burst: vec![], live: None, history: vec![], window: None });
            }
            self.out.status.focus = FocusStatus { enabled: true, ..Default::default() };
            self.publish();
        } else {
            self.focus.state = None;
            self.out.status.focus = FocusStatus::default();
            self.publish();
        }
        Ok(json!({}))
    }
    pub(super) fn cmd_set_manual_exposure(&mut self, enabled: bool) -> Reply {
        let cam_open = self.cam.camera.is_open();
        // a change of mode while a recording or burst runs is refused, not applied: the screen greys the control with the reason
        if enabled != self.cam.manual_exposure && !matches!(self.capture.job, Job::Idle) { return Err(crate::msg::keyed("error.a_recording_is_running", &[])); }
        if enabled && cam_open && (self.sun.tracker.is_some() || !matches!(self.guide.state, GuideState::Off)) {
            return Err(crate::msg::keyed("error.tracking_and_guiding_need_the_live", &[]));
        }
        // Whatever the camera was doing (the video stream, or the exposure in flight) is abandoned first and the new mode starts from an idle camera.
        // The abort is silent: the user asked for this switch, so it is not a notice.
        self.cam.manual_exposure = enabled && cam_open;
        self.cam.expose_pending = false;
        self.cam.last_frame = None; // the picture of the last exposure is what a plate solve and Save use: not one from the live view before
        self.cam.camera.halt_stream();
        self.cam.frame_wait = self.now();
        self.remember_camera_state();
        Ok(json!({ "manual_exposure": self.cam.manual_exposure }))
    }
    pub(super) fn cmd_save_last_exposure(&mut self, format: Option<String>) -> Reply {
        if !self.cam.manual_exposure { return Err(crate::msg::keyed("error.this_saves_the_picture_of_the", &[])); }
        let fits = match format.as_deref() {
            None | Some("fits") => true,
            Some("png") => false,
            Some(o) => return Err(crate::msg::keyed("error.unknown_format_use_fits_or_png", &[("o", o.to_string())])),
        };
        let frame = self.cam.last_frame.clone().ok_or("no picture yet: press Expose first")?;
        // the same exposure in the same format is written once (#675): a second press answers with the file that is already there
        if let Some((t, f, rel_path)) = &self.cam.saved_exposure {
            if *t == frame.t_mono && *f == fits && self.data_dir().join(rel_path).exists() {
                let name = std::path::Path::new(rel_path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                return Ok(json!({ "already_saved": true, "name": name, "file": rel_path }));
            }
        }
        self.require_capture_ready()?;
        self.capture.job = Job::Single { stem: self.new_stem("exposure", None), fits };
        self.set_capture("single", "saving the last exposure", None);
        let mean = frame.mean_fraction();
        let t_mono = frame.t_mono;
        self.step_job(frame, mean);
        if self.out.status.capture.phase == "saved" {
            if let Some(rel_path) = self.out.status.capture.last_file.clone() {
                let name = std::path::Path::new(&rel_path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.cam.saved_exposure = Some((t_mono, fits, rel_path.clone()));
                return Ok(json!({ "saved": true, "name": name, "file": rel_path }));
            }
        }
        Ok(json!({}))
    }
    pub(super) fn cmd_expose(&mut self) -> Reply {
        if !self.cam.camera.is_open() { return Err(crate::msg::keyed("error.no_camera_open", &[])); }
        if !self.cam.manual_exposure { return Err(crate::msg::keyed("error.long_exposure_mode_is_off_the", &[])); }
        if !matches!(self.capture.job, Job::Idle) { return Err(crate::msg::keyed("error.a_recording_is_running", &[])); }
        if self.cam.expose_pending { return Ok(json!({ "exposing": true })); }
        self.cam.camera.halt_stream(); // a fresh exposure, started now
        self.cam.expose_pending = true;
        self.cam.frame_wait = self.now();
        Ok(json!({ "exposing": true }))
    }
    pub(super) fn cmd_set_session_log(&mut self, enabled: bool, frame_every_s: Option<f64>) -> Reply {
        if enabled {
            let dir = self.storage.dir().join("logs");
            self.hk.slog.start(&dir, frame_every_s)?;
        } else {
            self.hk.slog.stop();
        }
        self.eclipse.trace_by_us = false; // the owner's choice from here on
        self.remember_session_log(enabled.then_some(frame_every_s));
        Ok(json!({}))
    }
    pub(super) fn cmd_set_startup(&mut self, enabled: bool) -> Reply {
        self.cam.startup.enabled = enabled;
        self.cam.auto_until = None;
        self.save_startup();
        Ok(json!({}))
    }
    pub(super) fn cmd_power_off_after_run(&mut self) -> Reply {
        if !power_off_available() {
            return Err(crate::msg::keyed(if cfg!(windows) { "error.windows.power_off" } else if cfg!(target_os = "macos") { "error.macos.power_off" } else { "error.powering_the_pi_off_needs_the" }, &[]));
        }
        if self.out.status.camera.as_ref().is_some_and(|c| c.cooler.available && c.cooler.on) {
            return Err(crate::msg::keyed("error.power_off_cooler_on", &[]));
        }
        let now = self.now();
        // the mount is where the run left it: only the stacking and the files are waited for, then the countdown (cancel: the power button)
        self.power.off = Some(PowerOff { armed_at: now, armed_unix: unix_now(), phase: PowerOffPhase::WaitingStacker, since: now, countdown_until: None });
        self.event("power_off_armed", json!({ "by": "plan" }));
        self.step_power_off();
        self.publish();
        Ok(json!({}))
    }
    pub(super) fn cmd_set_power_off(&mut self, enabled: bool) -> Reply {
        if enabled {
            if !power_off_available() {
                return Err(crate::msg::keyed(if cfg!(windows) { "error.windows.power_off" } else if cfg!(target_os = "macos") { "error.macos.power_off" } else { "error.powering_the_pi_off_needs_the" }, &[]));
            }
            let now = self.now();
            self.power.off = Some(PowerOff { armed_at: now, armed_unix: unix_now(), phase: PowerOffPhase::Armed, since: now, countdown_until: None });
            self.event("power_off_armed", json!({}));
            self.step_power_off();
            self.publish();
        } else {
            self.power_off_disarm(None);
        }
        Ok(json!({ "armed": self.power.off.is_some() }))
    }
    pub(super) fn cmd_set_cooler_off_when_done(&mut self, enabled: bool) -> Reply {
        if enabled {
            if !self.out.status.camera.as_ref().is_some_and(|c| c.cooler.available) {
                return Err(crate::msg::keyed("error.the_open_camera_has_no_cooler", &[]));
            }
            self.power.cooler_off_armed = Some(self.now());
            self.event("cooler_off_armed", json!({}));
        } else if self.power.cooler_off_armed.take().is_some() {
            self.event("cooler_off_cancelled", json!({}));
        }
        self.step_power_off();
        self.publish();
        Ok(json!({ "armed": self.power.cooler_off_armed.is_some() }))
    }
    pub(super) fn cmd_set_power_settings(&mut self, patch: serde_json::Value) -> Reply {
        // the fields sent are merged into the settings in force; anything else is refused
        let mut cur = serde_json::to_value(&self.power.settings).unwrap_or_default();
        let Some(p) = patch.as_object() else { return Err(crate::msg::keyed("error.send_a_json_object", &[])) };
        for (k, v) in p {
            if cur.get(k).is_none() { return Err(crate::msg::keyed("error.is_not_a_power_setting_keep", &[("k", k.to_string())])); }
            cur[k] = v.clone();
        }
        let settings: crate::power::PowerSettings = serde_json::from_value(cur).map_err(|e| format!("a power setting has the wrong type: {e}"))?;
        settings.validate()?;
        self.power.settings = settings.clone();
        let _ = crate::config::set(self.storage.config_file(), "power", serde_json::to_value(&settings).unwrap_or_default());
        self.step_power(true);
        self.publish();
        Ok(json!({}))
    }
}
