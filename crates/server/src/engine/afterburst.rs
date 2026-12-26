use super::*;

/// What the recorder does with a burst once it is captured.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum AfterMode {
    /// 1: write the video; stacking, if wanted, happens later from the file.
    Video,
    /// 2: write the video and stack the burst from memory.
    VideoStack,
    /// 3: stack from memory and write no video.
    StackOnly,
    /// 4: stack from memory and write only the best frames.
    BestFrames,
}

impl AfterMode {
    pub(super) fn id(self) -> &'static str {
        match self {
            AfterMode::Video => "video",
            AfterMode::VideoStack => "video_stack",
            AfterMode::StackOnly => "stack_only",
            AfterMode::BestFrames => "best_frames",
        }
    }
    pub(super) fn from_id(s: &str) -> Option<AfterMode> {
        Some(match s {
            "video" => AfterMode::Video,
            "video_stack" => AfterMode::VideoStack,
            "stack_only" => AfterMode::StackOnly,
            "best_frames" => AfterMode::BestFrames,
            _ => return None,
        })
    }
    /// The burst's frames wait in the ring until the stack says what to write.
    pub(super) fn defers(self) -> bool { matches!(self, AfterMode::StackOnly | AfterMode::BestFrames) }
}

#[derive(Clone, Debug)]
pub(super) struct AfterBurst {
    pub(super) mode: AfterMode,
    /// Percentage of the frames of a burst that go into its stack.
    pub(super) stack_keep_percent: f64,
    /// Percentage of the frames written to disk in mode 4.
    pub(super) raw_keep_percent: f64,
    /// A stack is planned to take this many times its measured time: the safety margin against the camera overwriting the burst.
    pub(super) margin: f64,
}

impl AfterBurst {
    pub(super) fn load(v: &Value) -> AfterBurst {
        let num = |k: &str, d: f64, lo: f64, hi: f64| v[k].as_f64().unwrap_or(d).clamp(lo, hi);
        AfterBurst {
            mode: v["mode"].as_str().and_then(AfterMode::from_id).unwrap_or(AfterMode::Video),
            stack_keep_percent: num("stack_keep_percent", 25.0, 1.0, 100.0),
            raw_keep_percent: num("raw_keep_percent", 25.0, 1.0, 100.0),
            margin: num("margin", 2.0, 1.0, 5.0),
        }
    }
    pub(super) fn to_json(&self) -> Value {
        json!({ "mode": self.mode.id(), "stack_keep_percent": self.stack_keep_percent, "raw_keep_percent": self.raw_keep_percent, "margin": self.margin })
    }
}

/// The burst being captured has been planned for the stacker.
#[derive(Copy, Clone, Debug)]
pub(super) struct CurStack {
    pub(super) deferred: bool,
    pub(super) mode: AfterMode,
}

pub(super) struct StackJob {
    /// Why this burst is stacked without a dark and/or flat although the library has masters for the camera (None: calibrated, or nothing to use).
    pub(super) uncalibrated: Option<String>,
    /// What this burst's stack gets from the library, for `status.calibration`.
    pub(super) lane_cal: Option<crate::status::LaneCalibration>,
    pub(super) sink_no: u64,
    pub(super) burst_id: u64,
    pub(super) first: u64,
    pub(super) count: usize,
    pub(super) stem: PathBuf,
    pub(super) rel: String,
    pub(super) mode: AfterMode,
    pub(super) deferred: bool,
    pub(super) sent: Instant,
    pub(super) est_s: f64,
}

/// A burst that waits for its stack is written as video once the camera has this few frames of the RAM buffer left before it
/// reaches it. The estimate of the stack's time (`wrap_unsafe`) is only the early warning; this is what never loses raw frames.
pub(super) const KEEP_CLEAR_FRAMES: u64 = 8;

/// Seconds left for stacks handed to the stacker as `(when sent, estimated seconds)`: the estimates add up (the stacker takes one burst after
/// the other) less the time since the oldest was sent. None when there are none; 0 when it has run longer than expected.
pub(super) fn stack_left(jobs: impl Iterator<Item = (Instant, f64)>) -> Option<f64> {
    let (mut oldest, mut total, mut n) = (None::<Instant>, 0.0, 0);
    for (sent, est) in jobs {
        oldest = Some(oldest.map_or(sent, |o| o.min(sent)));
        total += est;
        n += 1;
    }
    (n > 0).then(|| (total - oldest.unwrap().elapsed().as_secs_f64()).max(0.0))
}

/// Whether the camera will overwrite a burst before its stack is done. `budget` frames can still be captured before the burst's first
/// frame goes; the next burst will capture `next_frames`; the stack needs `remaining_s` more seconds, planned `margin` times over.
/// Safe if the next burst leaves the frames alone, or the stack is done before the camera gets there, with the margin.
pub(super) fn wrap_unsafe(budget: f64, next_frames: f64, remaining_s: f64, margin: f64, fps: f64) -> bool {
    if next_frames <= budget {
        return false;
    }
    remaining_s * margin > budget / fps.max(1.0)
}

impl Engine {
    pub(super) fn next_sink_no(&mut self) -> u64 {
        self.capture.sink_counter += 1;
        self.capture.sink_counter
    }

    pub(super) fn require_after_burst_ready(&self) -> Result<(), String> {
        if self.after.state.mode.defers() && !self.capture.bridge.connected() {
            return Err(crate::msg::keyed(if cfg!(windows) { "error.no_stacker_windows" } else if cfg!(target_os = "macos") { "error.no_stacker_macos" } else { "error.no_stacker" }, &[]));
        }
        Ok(())
    }

    pub(super) fn sink_by_no(&self, no: u64) -> Option<&FrameSink> {
        match &self.capture.job {
            Job::Capture(j) if j.sink_no == no => Some(&j.sink),
            _ => self.capture.draining.as_ref().filter(|_| self.capture.draining_no == no),
        }
    }

    /// Decides what happens to the burst that is about to start: handed to the stacker (and whether its video waits for the result) or
    /// plain video. Whenever it is not what was asked for, says so. Returns whether the burst's frames are deferred.
    pub(super) fn plan_burst(&mut self, job: &mut CaptureJob) -> bool {
        job.cur = None;
        let mode = self.after.state.mode;
        if mode == AfterMode::Video {
            return false;
        }
        let fps = self.out.status.camera.as_ref().map_or(30.0, |c| c.fps.max(1.0));
        let expected = job.burst_frames.map(|f| f as f64).or(job.burst_seconds.map(|s| s * fps)).unwrap_or(0.0);
        let mut why: Option<String> = None;
        if !self.capture.bridge.connected() {
            why = Some("the stacker is not connected".into());
        } else if expected + 8.0 > self.capture.buffer_cap as f64 {
            why = Some(format!("a burst of about {expected:.0} frames does not fit in the RAM buffer ({} frames): raise the buffer in Settings, Advanced > RAM buffer", self.capture.buffer_cap));
        }
        if why.is_none() {
            self.guard_outstanding(&job.sink, job.sink_no, expected, fps);
        }
        match why {
            None => {
                job.cur = Some(CurStack { deferred: mode.defers(), mode });
                mode.defers()
            }
            Some(w) => {
                if !job.warned_no_stacker {
                    job.warned_no_stacker = true;
                    self.notice_key("warning", "notice.bursts_are_being_recorded_as_video", &[("w", w.to_string())]);
                }
                false
            }
        }
    }

    /// Before a burst starts: any earlier burst still waiting for its stack that this one would overwrite before the stack is done is
    /// written as video instead (the stacker keeps going; the stack is still made if the frames survive).
    pub(super) fn guard_outstanding(&mut self, sink: &FrameSink, sink_no: u64, next_frames: f64, fps: f64) {
        let Some(ring) = sink.ring() else { return };
        let margin = self.after.state.margin;
        let mut late: Vec<u64> = vec![];
        for (no, j) in self.after.jobs.iter().filter(|(_, j)| j.sink_no == sink_no && j.deferred) {
            let remaining = (j.est_s - j.sent.elapsed().as_secs_f64()).max(0.25 * j.est_s);
            if wrap_unsafe(ring.frames_until_overwritten(j.first) as f64, next_frames, remaining, margin, fps) {
                late.push(*no);
            }
        }
        for no in late {
            self.give_up_waiting(no, "it would not be finished before the next burst overwrote it", sink);
        }
    }

    /// Writes as video a burst the stacker still has in its queue: it stays counted in the backlog until the stacker answers.
    fn give_up_waiting(&mut self, no: u64, why: &str, sink: &FrameSink) {
        if let Some(j) = self.after.jobs.get(&no) {
            self.after.behind.insert(no, (j.count, j.sent, j.est_s));
        }
        self.fallback(no, why, Some(sink));
    }

    /// After every frame: the camera must never reach the frames of a burst whose video waits for its stack. The oldest such burst
    /// is written now (the camera then waits for the drive, it does not overwrite), and so is the burst being captured if it
    /// outgrew the buffer by itself. Returns true when it was the burst being captured.
    pub(super) fn protect_waiting(&mut self, sink: &FrameSink, sink_no: u64, current_deferred: bool) -> bool {
        let Some(ring) = sink.ring() else { return false };
        let oldest = self.after.jobs.iter().filter(|(_, j)| j.sink_no == sink_no && j.deferred).min_by_key(|(_, j)| j.first).map(|(no, j)| (*no, j.first));
        if let Some((no, first)) = oldest {
            if ring.frames_until_overwritten(first) <= KEEP_CLEAR_FRAMES {
                // already asked for: the job is gone from the list, so this happens once per burst
                self.give_up_waiting(no, "the RAM buffer is nearly full", sink);
            }
            return false;
        }
        match sink.open_burst() {
            Some((id, first)) if current_deferred && ring.frames_until_overwritten(first) <= KEEP_CLEAR_FRAMES => {
                sink.resolve(id, Resolution::WriteAll);
                true
            }
            _ => false,
        }
    }

    /// A burst that was waiting for its stack is written as video instead.
    pub(super) fn fallback(&mut self, no: u64, why: &str, sink: Option<&FrameSink>) {
        let Some(j) = self.after.jobs.remove(&no) else { return };
        if j.deferred {
            match sink.or_else(|| self.sink_by_no(j.sink_no)) {
                Some(s) => s.resolve(j.burst_id, Resolution::WriteAll),
                None => {}
            }
        }
        let what = if j.deferred { "Its video is being written instead." } else { "Its video is safe." };
        self.notice_key("warning", "notice.the_stack_of_was_not_made", &[("rel", j.rel.to_string()), ("why", why.to_string()), ("what", what.to_string())]);
    }

    /// The burst has ended: hand it to the stacker.
    pub(super) fn submit_stack(&mut self, job: &CaptureJob, id: u64, first: u64, last: u64, stem: &std::path::Path, cur: CurStack) {
        let count = (last + 1).saturating_sub(first) as usize;
        let rel_name = format!("{}.ser", rel(&self.data_dir(), stem));
        let ctl = |c: &str| self.out.status.camera.as_ref().and_then(|cam| cam.controls.iter().find(|x| x.id == c)).map(|x| x.value);
        let (exposure, gain) = (ctl(CTRL_EXPOSURE_US), ctl("gain"));
        // the library dark and flat that fit this burst, as the catalog of a recording on disk would name them: the stacker has no catalog entry
        // for a burst it stacks from memory and, with nothing configured in stack.json, used to stack it with no dark and no flat at all
        let mut uncalibrated: Option<String> = None;
        let mut lane_cal = None;
        let calibration = self.cal_key().map(|k| {
            let lib = self.scan_library();
            let mut why: Vec<String> = vec![];
            // the person's plan decides (auto: the best fit, skip: none, a chosen file: that one while it fits); the dark taken at the flat's own
            // exposure for the flat (exact flats only) is subtracted from the flat
            let (dark, flat, fd) = crate::catalog::choose_all(&lib, &k, &self.calibration_plans(), self.profile.as_str());
            let pick = |c: &crate::catalog::Choice, kind: crate::calkey::Kind| crate::status::LanePick {
                quality: c.quality,
                differs: c.differs.clone(),
                exposure_us: c.taken_exposure_us,
                problem: match c.quality {
                    "nearest" => Some("differs"),
                    "none" if lib.iter().any(|f| f.kind == kind && f.key.camera == k.camera) => Some("missing"),
                    "pin_not_fitting" => Some("pin_not_fitting"),
                    "pin_missing" => Some("pin_missing"),
                    _ => None,
                },
            };
            lane_cal = Some(crate::status::LaneCalibration {
                lane: job.lanes.as_ref().map(|l| l.specs[l.current].name.clone()),
                exposure_us: k.exposure_us,
                gain: k.gain,
                dark: pick(&dark, crate::calkey::Kind::Dark),
                flat: pick(&flat, crate::calkey::Kind::Flat),
            });
            let mut one = |c: &crate::catalog::Choice, kind: crate::calkey::Kind, label: &str| {
                match c.quality {
                    "nearest" => why.push(format!("the {label} differs ({})", c.differs.join(", "))),
                    "none" if lib.iter().any(|f| f.kind == kind && f.key.camera == k.camera) => why.push(format!("no {label} in the library fits these settings")),
                    "pin_not_fitting" => why.push(format!("the {label} you chose differs ({})", c.differs.join(", "))),
                    "pin_missing" => why.push(format!("the {label} you chose is not in the library")),
                    _ => {}
                }
                let mut out = match &c.file { Some(f) => json!({ "file": f, "match": c.quality, "differs": c.differs, "size": c.size }), None => json!({ "file": null, "match": c.quality, "differs": c.differs, "chosen": c.chosen }) };
                crate::catalog::note_values(c, &k, kind, &mut out);
                out
            };
            let mut v = json!({ "dark": one(&dark, crate::calkey::Kind::Dark, "dark"), "flat": one(&flat, crate::calkey::Kind::Flat, "flat") });
            v["flat_dark"] = match &fd.file { Some(f) => json!({ "file": f, "match": fd.quality, "differs": fd.differs, "size": fd.size }), None => json!({ "file": null, "match": fd.quality, "differs": fd.differs, "chosen": fd.chosen }) };
            // only when the library holds masters for this camera at all: with none, nothing was expected
            if !why.is_empty() {
                uncalibrated = Some(why.join("; "));
            } else if !self.cal.no_library_noted && !lib.iter().any(|f| f.key.camera == k.camera) {
                self.cal.no_library_noted = true;
                self.notice_key("info", "notice.stacks_are_made_without_a_dark", &[]);
            }
            v
        });
        self.capture.job_no += 1;
        let no = self.capture.job_no;
        let est_s = count as f64 * self.after.s_per_frame;
        self.after.jobs.insert(no, StackJob { uncalibrated, lane_cal, sink_no: job.sink_no, burst_id: id, first, count, stem: stem.to_path_buf(), rel: rel_name.clone(), mode: cur.mode, deferred: cur.deferred, sent: self.now(), est_s });
        let sent = count >= 4
            && self.capture.bridge.connected()
            && (self.capture.ring_sent == Some(job.sink_no) || job.sink.ring_fd().is_some_and(|fd| {
                let ok = self.capture.bridge.send_ring(job.sink_no, &fd);
                if ok {
                    self.capture.ring_sent = Some(job.sink_no);
                }
                ok
            }))
            && self.capture.bridge.send_burst(&json!({ "t": "burst", "ring": job.sink_no, "id": no, "first": first, "count": count, "stem": rel_name,
                "keep_percent": self.after.state.stack_keep_percent, "exposure_us": exposure, "gain": gain, "calibration": calibration,
                // issue #81 (ADR 0048): a turned burst, so the stacker turns its dark and flat with the frames
                "flip_rotation": job.flip_rotation,
                "disc": if job.disc_track.is_empty() { Value::Null } else { json!(job.disc_track) } }));
        if !sent {
            self.fallback(no, if count < 4 { "the burst has too few frames" } else { "the stacker could not be reached" }, Some(&job.sink));
        }
    }

    /// Answers from the stacker, a lost connection, and closing a recording that was waiting for its stacks.
    pub(super) fn poll_stack(&mut self) {
        for ev in self.capture.bridge.drain() {
            match ev {
                BridgeEvent::Connected => {
                    self.capture.ring_sent = None;
                    self.event("stacker_connected", json!({}));
                }
                BridgeEvent::Disconnected => {
                    self.capture.ring_sent = None;
                    self.event("stacker_disconnected", json!({ "waiting": self.after.jobs.len() }));
                    self.after.behind.clear();
                    let nos: Vec<u64> = self.after.jobs.keys().copied().collect();
                    for no in nos {
                        self.fallback(no, "the stacker stopped or lost its connection", None);
                    }
                    if self.after.state.mode != AfterMode::Video && !matches!(self.capture.job, Job::Idle) {
                        self.notice_key("warning", "notice.the_stacker_stopped_during_a_recording", &[]);
                    }
                }
                BridgeEvent::Done(v) => self.stack_done(v),
            }
        }
        if self.capture.close_when_stacked && self.after.jobs.values().all(|j| j.sink_no != self.capture.draining_no) {
            self.capture.close_when_stacked = false;
            if let Some(d) = &self.capture.draining {
                d.close();
            }
        }
    }

    /// Seconds left for the bursts the stacker has been handed: the stacker takes them one after the other, so the estimates add up and the
    /// time since the oldest was sent has already been spent. None when nothing is being stacked.
    pub(super) fn stack_left_s(&self) -> Option<f64> {
        stack_left(self.after.jobs.values().map(|j| (j.sent, j.est_s)).chain(self.after.behind.values().map(|b| (b.1, b.2))))
    }

    pub(super) fn stack_done(&mut self, v: Value) {
        // a burst that was written as video meanwhile: the stacker is done with it
        if v["id"].as_u64().and_then(|no| self.after.behind.remove(&no)).is_some() {
            return;
        }
        let Some(j) = v["id"].as_u64().and_then(|no| self.after.jobs.remove(&no)) else { return };
        let ok = v["ok"].as_bool() == Some(true);
        let resolution = if !j.deferred {
            None
        } else if !ok {
            Some(Resolution::WriteAll)
        } else if j.mode == AfterMode::StackOnly {
            Some(Resolution::SkipRaw)
        } else {
            let scores: Vec<f64> = v["scores"].as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).collect()).unwrap_or_default();
            if scores.len() != j.count {
                Some(Resolution::WriteAll)
            } else {
                let keep = ((self.after.state.raw_keep_percent / 100.0 * j.count as f64).ceil() as usize).clamp(1, j.count);
                let mut order: Vec<usize> = (0..j.count).collect();
                order.sort_by(|&a, &b| scores[b].partial_cmp(&scores[a]).unwrap_or(std::cmp::Ordering::Equal));
                let mut best: Vec<u32> = order.into_iter().take(keep).map(|i| i as u32).collect();
                best.sort_unstable();
                Some(Resolution::WriteSelected(best))
            }
        };
        if let Some(r) = resolution {
            if let Some(s) = self.sink_by_no(j.sink_no) {
                s.resolve(j.burst_id, r);
            }
        }
        if ok {
            let secs = v["seconds"].as_f64().unwrap_or(0.0);
            if j.count > 0 && secs > 0.0 {
                self.after.s_per_frame = (0.5 * self.after.s_per_frame + 0.5 * secs / j.count as f64).clamp(0.005, 2.0);
            }
            self.after.stacked += 1;
            let output = v["output"].as_str().unwrap_or("").to_string();
            self.after.last_note = Some(format!("{output} ({} of {} frames, {secs:.1} s)", v["kept"], v["frames"]));
            self.event("stack_done", json!({ "burst": j.rel, "output": output, "seconds": secs, "frames": j.count, "mode": j.mode.id(), "calibration": j.uncalibrated.as_deref().map_or("applied".to_string(), |w| format!("not applied: {w}")) }));
            // no notice per stack: the page makes one message out of what each lane's last stack got
            if let Some(l) = j.lane_cal.clone() {
                note_lane(&mut self.out.status.calibration.lanes, l);
            }
            let side = j.stem.with_extension("json");
            if let Some(mut sc) = std::fs::read_to_string(&side).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
                sc["details"]["stack"] = json!({ "output": output, "kept": v["kept"], "seconds": secs, "video": match j.mode { AfterMode::StackOnly => "not written", AfterMode::BestFrames => "best frames only", _ => "written" } });
                self.hk.alog.replace(side, serde_json::to_string_pretty(&sc).unwrap_or_default());
            }
        } else {
            let err = v["error"].as_str().unwrap_or("unknown error").to_string();
            let what = if j.deferred { "Its video is being written instead." } else { "Its video is safe." };
            self.notice_key("warning", "notice.the_stack_of_was_not_made_2", &[("rel", j.rel.to_string()), ("err", err.to_string()), ("what", what.to_string())]);
        }
    }
}

/// Keeps the latest entry of each lane, in the order the lanes were first stacked.
pub(super) fn note_lane(lanes: &mut Vec<crate::status::LaneCalibration>, new: crate::status::LaneCalibration) {
    match lanes.iter_mut().find(|l| l.lane == new.lane) {
        Some(l) => *l = new,
        None => lanes.push(new),
    }
}
