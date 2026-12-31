use super::*;

/// What was recording, to start it again after an automatic meridian flip paused it.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) enum ResumeSpec {
    Bursts { name: Option<String>, frames: Option<u32>, seconds: Option<f64>, interval_s: Option<f64>, bursts: Option<u32>, format: Option<String>, on_full: Option<String>, home_when_done: bool, #[serde(default)] filter: Option<String>, /** one file until Stop: not started again after a restart */ #[serde(default)] until_stopped: bool },
    Lanes { name: Option<String>, kind: Option<String>, cycle_interval_s: Option<f64>, lanes: Vec<LaneSpec>, cycles: Option<u32>, format: Option<String>, on_full: Option<String>, home_when_done: bool },
}

/// What a restart of the service would put back, as the config keeps it: the tracking mode and radius, whether guiding was on (and whether it held the
/// middle of the frame), the place held when the mode is an anchor, and when (Unix seconds).
pub(super) fn resume_to_json(mode: &str, radius: Option<f64>, guide: Option<bool>, anchor: Option<(f64, f64)>, at: u64) -> serde_json::Value {
    json!({ "mode": mode, "radius": radius, "guide": guide, "anchor": anchor.map(|(x, y)| json!({ "x": x, "y": y })), "at": at })
}

/// The record back, when it is fresh (at most 15 minutes old: a restart for an update or after a crash, not a session from yesterday) and names a mode
/// that can be started again by itself (an anchor only with the place it held, #771).
pub(super) fn resume_from_json(v: &serde_json::Value, now_unix: u64, instant_now: Instant) -> Option<ResumeAfterDrop> {
    let at = v.get("at")?.as_u64()?;
    if now_unix.saturating_sub(at) > 900 { return None; }
    let mode: &'static str = match v.get("mode")?.as_str()? { "sun_disc" => "sun_disc", "limb" => "limb", "planet" => "planet", "anchor" => "anchor", _ => return None };
    let anchor = v.get("anchor").and_then(|a| Some((a.get("x")?.as_f64()?, a.get("y")?.as_f64()?))).filter(|(x, y)| x.is_finite() && y.is_finite());
    if mode == "anchor" && anchor.is_none() { return None; }
    let guide = v.get("guide").and_then(|g| g.as_bool());
    Some(ResumeAfterDrop { since: instant_now, mode, radius: v.get("radius").and_then(|r| r.as_f64()), guide, anchor, last_try: instant_now })
}

/// Where a resumed recording carries on from (issue #299): read once by the capture handler.
pub(super) struct ResumeStart {
    /// The number of the last burst that was started: the next one is numbered after it.
    pub(super) burst_no: u32,
    pub(super) lanes_dir: Option<PathBuf>,
    /// `camera_drop`, `restart`, `pause` or `flip`, written into each burst's note with the gap.
    pub(super) after: &'static str,
    pub(super) gap_s: f64,
    pub(super) resumes: Vec<u64>,
    pub(super) started_unix: Option<u64>,
}

/// A sequence that is waiting to be started again by itself, and what it waits for.
pub(super) struct SeqPending {
    pub(super) plan: crate::seqplan::Plan,
    pub(super) after: &'static str,
    pub(super) due: Option<Instant>,
    pub(super) attempts: u32,
    pub(super) waiting: Option<String>,
}

/// The tracking and guiding a camera drop stopped, and when: they come back by themselves for ten minutes after it.
pub(super) struct ResumeAfterDrop {
    pub(super) since: Instant,
    pub(super) mode: &'static str,
    pub(super) radius: Option<f64>,
    /// `Some(centred)` when guiding was running: held at the middle of the frame, or where the target was.
    pub(super) guide: Option<bool>,
    /// The place an anchor held (a restart only: after a camera drop an anchor is not put back).
    pub(super) anchor: Option<(f64, f64)>,
    pub(super) last_try: Instant,
}

impl Engine {
    pub(super) fn spec_command(spec: ResumeSpec, suffix: &str) -> Command {
        let more = |n: Option<String>| {
            if suffix.is_empty() { return n; } // carrying on keeps the name as it was (issue #299)
            let base = n.unwrap_or_else(|| "seq".into());
            let base = base.trim_end_matches("-after-flip").trim_end_matches("-resumed").to_string();
            Some(format!("{base}{suffix}"))
        };
        match spec {
            ResumeSpec::Bursts { name, frames, seconds, interval_s, bursts, format, on_full, home_when_done, filter, until_stopped } => Command::CaptureBursts { name: more(name), frames, seconds, interval_s, bursts, format, on_full, home_when_done, filter, until_stopped },
            ResumeSpec::Lanes { name, kind, cycle_interval_s, lanes, cycles, format, on_full, home_when_done } => Command::CaptureLanes { name: more(name), kind, cycle_interval_s, lanes, cycles, format, on_full, home_when_done },
        }
    }

    /// After a camera drop: once the camera is back and sending pictures, starts the tracker again, and guiding when it was running (with the
    /// calibration the mount still has), for up to ten minutes. Anything the user does meanwhile (starting tracking, stopping it) cancels this.
    pub(super) fn step_resume_after_drop(&mut self) {
        let Some(r) = self.plan.resume_after_drop.as_mut() else { return };
        if r.since.elapsed() > Duration::from_secs(600) {
            self.clear_resume();
            self.plan.drop_resume_failed = true;
            self.notice_key("warning", "notice.the_camera_is_back_too_late", &[]);
            return;
        }
        if !self.cam.camera.is_open() || self.cam.last_frame.is_none() || r.last_try.elapsed() < Duration::from_secs(2) { return; }
        r.last_try = Instant::now();
        let (mode, radius, guide, anchor) = (r.mode, r.radius, r.guide, r.anchor);
        if self.sun.tracker.is_none() {
            // a held place is only a place in the picture it was held in: when the frame is not that one any more (another binning or region), it is not put back
            if let (Some((ax, ay)), Some(f)) = (anchor, self.cam.last_frame.as_ref()) {
                if ax < 0.0 || ay < 0.0 || ax >= f.width as f64 || ay >= f.height as f64 {
                    self.clear_resume();
                    self.event("tracking_not_resumed", json!({ "mode": mode, "why": "the held place is outside the picture" }));
                    self.notice_key("warning", "notice.restart_held_place_outside_picture", &[]);
                    self.publish();
                    return;
                }
            }
            let (x, y) = (anchor.map(|a| a.0), anchor.map(|a| a.1));
            if self.handle(Command::StartTracking { mode: mode.to_string(), x, y, radius }).is_err() { return; }
            self.event("tracking_resumed", json!({ "mode": mode, "after": "camera drop" }));
        }
        if self.sun.lost { return; }
        if let Some(centre) = guide {
            if self.guide.calibration.is_none() || !self.mnt.tracking || self.handle(Command::StartGuiding { center: centre }).is_err() { return; }
            self.event("guiding_resumed", json!({ "after": "camera drop" }));
        }
        self.plan.resume_after_drop = None;
        if guide.is_some() {
            self.notice_key("info", "notice.camera_back_tracking_guiding_restarted", &[]);
        } else {
            self.notice_key("info", "notice.camera_back_tracking_restarted", &[]);
        }
        self.publish();
    }

    pub(super) fn plan_file(&self) -> PathBuf {
        crate::seqplan::path(self.storage.config_file())
    }

    /// A recording was started (or carried on): keep its plan on the app's own disk, and say where the counter stands.
    pub(super) fn begin_plan(&mut self, spec: ResumeSpec, total: Option<u32>, lanes_dir: Option<PathBuf>, start: Option<ResumeStart>) {
        self.plan.seq_pending = None;
        let now = unix_now();
        let plan = crate::seqplan::Plan {
            version: crate::seqplan::new_version(),
            spec,
            lanes_dir: lanes_dir.map(|d| d.to_string_lossy().into_owned()),
            burst_no: start.as_ref().map_or(0, |r| r.burst_no),
            bursts_total: total,
            started_unix: start.as_ref().and_then(|r| r.started_unix).unwrap_or(now),
            last_burst_unix: now,
            alive_unix: now,
            resumes: start.map(|r| r.resumes).unwrap_or_default(),
        };
        if let Err(e) = crate::seqplan::save(&self.plan_file(), &plan) {
            log::warn!("{e}");
            self.notice_key("warning", "notice.this_sequence_cannot_be_resumed_by", &[("e", e.to_string())]);
        }
        self.plan.saved = self.now();
        self.plan.current = Some(plan);
    }

    /// A burst started: the counter on file moves on.
    pub(super) fn plan_burst_started(&mut self, burst_no: u32) {
        let file = self.plan_file();
        let Some(p) = self.plan.current.as_mut() else { return };
        let now = unix_now();
        p.burst_no = burst_no;
        p.last_burst_unix = now;
        p.alive_unix = now;
        let _ = crate::seqplan::save(&file, p);
        self.plan.saved = self.now();
    }

    /// While a plan is recording, says every 30 s that the app is alive (a restart much later does not resume it); `force` writes now.
    pub(super) fn touch_plan(&mut self, force: bool) {
        if !matches!(self.capture.job, Job::Capture(_)) || (!force && self.plan.saved.elapsed() < Duration::from_secs(30)) { return; }
        let file = self.plan_file();
        let Some(p) = self.plan.current.as_mut() else { return };
        p.alive_unix = unix_now();
        let _ = crate::seqplan::save(&file, p);
        self.plan.saved = self.now();
    }

    /// The plan ends: a stop by the user, the end of the sequence, a cancelled resume. The file goes.
    pub(super) fn clear_plan(&mut self) {
        self.plan.current = None;
        crate::seqplan::clear(&self.plan_file());
    }

    /// What the running recording is, and where its numbering carries on, for a pause: the burst that is cut off stays as it is and the next one
    /// is numbered after it. The name does not change. (`gap_s` holds the unix second of the pause until it is resumed.)
    pub(super) fn continuation(&self) -> Option<(ResumeSpec, ResumeStart)> {
        let Job::Capture(j) = &self.capture.job else { return None };
        let mut spec = self.plan.last_capture.clone()?;
        let single = matches!(&spec, ResumeSpec::Bursts { interval_s: None, .. });
        let burst_no = if single { 0 } else { j.burst_no };
        if !single && j.total_bursts.is_some_and(|t| j.burst_no >= t) {
            // the burst that was cut off was the last one: one more is added, so that something is left to take
            match &mut spec {
                ResumeSpec::Bursts { bursts, .. } => *bursts = Some(j.burst_no + 1),
                ResumeSpec::Lanes { lanes, cycles, .. } => *cycles = Some(j.burst_no / lanes.len().max(1) as u32 + 1),
            }
        }
        let start = ResumeStart { burst_no, lanes_dir: j.lanes.as_ref().map(|l| l.dir.clone()), after: "pause", gap_s: unix_now() as f64, resumes: vec![], started_unix: self.plan.current.as_ref().map(|p| p.started_unix) };
        Some((spec, start))
    }

    /// At the first tick after a start: a plan on file was running when the app ended.
    pub(super) fn load_plan_at_start(&mut self) {
        // a night plan was running: its step is never taken again from frame 1 (the cut-off burst stays as the partial it is), the night starts again
        let mark = crate::seqplan::night_mark(self.storage.config_file());
        if mark.exists() {
            let _ = std::fs::remove_file(&mark);
            crate::seqplan::clear(&self.plan_file());
            self.event("night_plan_interrupted", json!({ "after": "restart" }));
            self.notice_key("warning", "notice.night_plan_interrupted_by_restart", &[]);
            return;
        }
        match crate::seqplan::load(&self.plan_file()) {
            crate::seqplan::Loaded::None => {}
            crate::seqplan::Loaded::Ignored(why) => self.notice_key("warning", "notice.it_was_ignored_no_sequence_was", &[("why", why.to_string())]),
            crate::seqplan::Loaded::Plan(plan) => {
                let what = Self::plan_what(&plan);
                if matches!(plan.spec, ResumeSpec::Bursts { until_stopped: true, .. }) {
                    // a recording "until Stop" is one file: after a restart or a power cut it is over, and what it wrote stays
                    crate::seqplan::clear(&self.plan_file());
                    self.event("until_stop_not_resumed", json!({ "after": "restart" }));
                    self.notice_key("warning", "notice.until_stop_recording_not_resumed", &[]);
                } else if !self.plan.seq_on {
                    crate::seqplan::clear(&self.plan_file());
                    self.notice_key("info", "notice.was_running_when_the_app_ended", &[("what", what.to_string())]);
                } else if let Some(why) = plan.refusal(unix_now(), self.plan.seq_window_min as u64 * 60) {
                    crate::seqplan::clear(&self.plan_file());
                    self.notice_key("warning", "notice.was_running_when_the_app_ended_2", &[("what", what.to_string()), ("why", why.to_string())]);
                } else {
                    self.event("sequence_interrupted", json!({ "after": "restart", "burst": plan.burst_no, "of": plan.bursts_total }));
                    self.plan.drop_resume_failed = false;
                    self.plan.seq_pending = Some(SeqPending { plan: *plan, after: "restart", due: None, attempts: 0, waiting: Some("the camera".into()) });
                }
            }
        }
    }

    pub(super) fn plan_what(plan: &crate::seqplan::Plan) -> String {
        let name = match &plan.spec { ResumeSpec::Bursts { name, .. } | ResumeSpec::Lanes { name, .. } => name.clone() };
        match name.filter(|n| !n.is_empty()) {
            Some(n) => format!("The sequence \"{n}\" (burst {})", plan.burst_no),
            None => format!("A sequence (burst {})", plan.burst_no),
        }
    }

    /// The pending resume: waits for the camera (and tracking, by the path it already has), the drive, then a short countdown with a Cancel,
    /// then starts the next burst of the same plan. Nothing here moves the mount.
    pub(super) fn step_seq_resume(&mut self) {
        if !self.plan.checked {
            self.plan.checked = true;
            self.load_plan_at_start();
        }
        let Some(pending) = self.plan.seq_pending.as_ref() else { return };
        let now_unix = unix_now();
        if !self.plan.seq_on {
            self.plan.seq_pending = None;
            self.clear_plan();
            return;
        }
        if !matches!(self.capture.job, Job::Idle) {
            self.plan.seq_pending = None; // something else was started (a new recording replaces the plan)
            return;
        }
        if let Some(why) = pending.plan.refusal(now_unix, self.plan.seq_window_min as u64 * 60) {
            let level = if pending.plan.resumes_in_hour(now_unix) >= crate::seqplan::MAX_RESUMES_PER_HOUR { "error" } else { "warning" };
            return self.seq_give_up(level, why);
        }
        if self.plan.drop_resume_failed {
            return self.seq_give_up("warning", "tracking did not come back by itself, so the recording was not started on an unheld Sun; start tracking, then the recording".into());
        }
        let waiting: Option<String> = if self.flip.state.is_some() { Some("the meridian flip".into()) }
            else if !self.cam.camera.is_open() || self.cam.last_frame.is_none() || self.out.status.camera.as_ref().map_or(true, |c| c.width == 0) { Some("the camera".into()) }
            else if self.plan.resume_after_drop.is_some() { Some("tracking".into()) }
            else if self.require_idle().is_err() { Some("the buffer to be written".into()) }
            else { self.storage.ensure_ready().err().map(|e| format!("the drive ({e})")) };
        let pending = self.plan.seq_pending.as_mut().unwrap();
        pending.waiting = waiting.clone();
        if waiting.is_some() {
            pending.due = None;
            if self.hk.last_publish.elapsed() >= Duration::from_millis(500) { self.publish(); }
            return;
        }
        // back-off after a failed try: 0, 5, 20, 65 s on top of the wait
        let extra = Duration::from_secs(if pending.attempts == 0 { 0 } else { 5 * (3u64.pow(pending.attempts) - 1) / 2 });
        let due = *pending.due.get_or_insert_with(|| Instant::now() + self.plan.seq_delay + extra);
        if Instant::now() < due {
            if self.hk.last_publish.elapsed() >= Duration::from_millis(500) { self.publish(); }
            return;
        }
        let (plan, after, attempts) = (pending.plan.clone(), pending.after, pending.attempts);
        let first = plan.next_burst().unwrap_or(1);
        let gap = now_unix.saturating_sub(plan.alive_unix) as f64;
        let mut resumes: Vec<u64> = plan.resumes.iter().copied().filter(|t| now_unix.saturating_sub(*t) < 3600).collect();
        resumes.push(now_unix);
        self.plan.resume_start = Some(ResumeStart {
            burst_no: if plan.is_single() { 0 } else { plan.burst_no },
            lanes_dir: plan.lanes_dir.as_ref().map(PathBuf::from),
            after, gap_s: gap, resumes: resumes.clone(), started_unix: Some(plan.started_unix),
        });
        match self.handle(Command::from_spec(plan.spec.clone())) {
            Ok(_) => {
                self.plan.seq_pending = None;
                self.plan.last_resume = Some(LastResumeStatus { at: now_unix, after, gap_s: gap, burst: first });
                self.event("sequence_resumed", json!({ "after": after, "gap_s": gap, "burst": first, "of": plan.bursts_total, "resumes_in_hour": resumes.len() }));
                let why_again = if after == "camera_drop" { "the camera dropped" } else { "the app restarted" };
                if plan.is_single() {
                    // one take has no next burst: it is recorded again from its first frame, as a new file
                    self.notice("info", format!("{} was started again after {why_again}, from its first frame (a single take is recorded again in full, as a new file).", Self::plan_what(&plan)));
                } else {
                    self.notice("info", format!("{} was started again after {why_again}: burst {first}{}.", Self::plan_what(&plan), plan.bursts_total.map(|t| format!(" of {t}")).unwrap_or_default()));
                }
            }
            Err(e) => {
                self.plan.resume_start = None;
                self.event("sequence_resume_failed", json!({ "why": e, "attempt": attempts + 1 }));
                if attempts + 1 >= 4 {
                    self.seq_give_up("error", format!("it could not be started after {} tries ({e})", attempts + 1));
                } else if let Some(p) = self.plan.seq_pending.as_mut() {
                    p.attempts += 1;
                    p.due = None;
                }
            }
        }
        self.publish();
    }

    pub(super) fn publish_plan_status(&mut self) {
        let now = unix_now();
        let now_i = self.now();
        let plan = self.plan.current.as_ref().or(self.plan.seq_pending.as_ref().map(|p| &p.plan));
        let status_plan = plan.map(|p| PlanStatus {
            kind: match &p.spec { ResumeSpec::Bursts { .. } => "bursts", ResumeSpec::Lanes { .. } => "lanes" },
            name: match &p.spec { ResumeSpec::Bursts { name, .. } | ResumeSpec::Lanes { name, .. } => name.clone() },
            burst: p.burst_no,
            bursts_total: p.bursts_total,
        });
        let resumes = plan.map_or(0, |p| p.resumes_in_hour(now)) as u32;
        let pending = self.plan.seq_pending.as_ref().map(|p| ResumePendingStatus {
            after: p.after,
            in_s: p.due.filter(|_| p.waiting.is_none()).map(|d| d.saturating_duration_since(now_i).as_secs_f64()),
            waiting_for: p.waiting.clone(),
            burst: p.plan.next_burst().unwrap_or(1),
            bursts_total: p.plan.bursts_total,
            attempts: p.attempts,
        });
        // a dark or flat run's own progress, structured (the `phase` string stays English text for the log)
        let calibration = match &self.capture.job {
            Job::Flats(f) => Some(CalibrationProgress { kind: "flat", done: self.out.status.capture.done, total: f.frames, state: if matches!(f.phase, FlatPhase::Adjust { .. }) { "finding_exposure" } else { "taking" }, series: None }),
            Job::Darks(d) => Some(CalibrationProgress { kind: if d.flat_for.is_some() { "flat_dark" } else { "dark" }, done: d.acc.count(), total: d.frames, state: "taking",
                series: d.series.as_ref().map(|s| DarkSeriesStatus {
                    index: s.index as u32,
                    done_frames: s.items[..s.index].iter().map(|i| i.frames).sum::<u32>() + d.acc.count(),
                    total_frames: s.items.iter().map(|i| i.frames).sum(),
                    items: s.items.iter().map(|i| DarkSeriesItem { exposure_us: i.exposure_us, gain: i.gain, frames: i.frames }).collect(),
                }) }),
            _ => None,
        };
        let c = &mut self.out.status.capture;
        c.calibration = calibration;
        c.plan = status_plan;
        c.resumes = resumes;
        c.resume_pending = pending;
        c.last_resume = self.plan.last_resume.clone();
        c.auto_resume = AutoResumeStatus { enabled: self.plan.seq_on, window_min: self.plan.seq_window_min };
    }

    /// Starts the paused recording again once the automatic flip is done.
    pub(super) fn step_resume(&mut self) {
        let Some(at) = self.plan.resume_at else { return };
        // never while the focus after the flip runs: the focuser must not move under a recording
        if self.now() < at || self.flip.state.is_some() || self.flip.af_after.is_some() || self.focus.autofocus.is_some() || self.require_idle().is_err() {
            return;
        }
        self.plan.resume_at = None;
        let Some((spec, start)) = self.flip.resume_after_flip.take() else { return };
        self.plan.resume_start = Some(ResumeStart { burst_no: start.burst_no, lanes_dir: start.lanes_dir.clone(), after: "flip", gap_s: (unix_now() as f64 - start.gap_s).max(0.0), resumes: vec![], started_unix: None });
        let cmd = Self::spec_command(spec, "");
        match self.handle(cmd) {
            Ok(_) => self.event("capture_resumed", json!({ "after": "meridian flip" })),
            Err(e) => {
                self.plan.resume_start = None;
                self.flip_pause_given_up(); // not resumed: not a run that finishes by itself
                self.out.status.error = Some(crate::msg::keyed("error.could_not_resume_the_recording_after", &[("e", e.to_string())]));
            }
        }
        self.publish();
    }

    pub(super) fn persist_resume(&mut self) {
        if self.plan.last_resume_save.elapsed() < Duration::from_secs(20) { return; }
        self.plan.last_resume_save = self.now();
        // a simulated camera is not resumed in a real run (a developer's session is not put back); the tests ask for it
        if !cfg!(test) && self.out.status.camera.as_ref().map_or(true, |c| c.driver == "simulator") { return; }
        if self.out.status.camera.is_none() { return; }
        let Some(t) = self.out.status.tracking.as_ref() else { return };
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let anchor = (t.mode == "anchor").then_some((t.x, t.y));
        let _ = crate::config::set(self.storage.config_file(), "resume", resume_to_json(t.mode, t.radius, self.guide_was_centred(), anchor, at));
    }

    pub(super) fn clear_resume(&mut self) {
        self.plan.resume_after_drop = None;
        self.plan.last_resume_save = self.now() - Duration::from_secs(3600);
        let _ = crate::config::set(self.storage.config_file(), "resume", serde_json::Value::Null);
    }
}
