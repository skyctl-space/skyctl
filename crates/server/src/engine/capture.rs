use super::*;

pub(super) enum CapPhase {
    Waiting { next_at: Instant },
    Capturing { stem: PathBuf, started: Instant, taken: u32 },
}

/// The filter and the wheel as they were when a burst began, for its note (the wheel may have dropped by the time the note is written).
#[derive(Clone, Debug, Default)]
pub(super) struct WheelAtStart {
    pub(super) filter: Option<String>,
    pub(super) wheel: Option<Value>,
    /// The exposure (s) of the frame that opened the burst: it was exposed before the burst was timed, so the burst's `duration_s` adds it (a one-frame
    /// 10 s recording said 0.048 s).
    pub(super) lead_s: f64,
}

/// A sequence (one burst) or a schedule of bursts. Frames go through `sink`: a RAM buffer drained to disk
/// by a writer thread, so slow storage never throttles the camera (ADR 0012).
/// One HDR bracket lane: an exposure setting captured into its own directory.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct LaneSpec {
    pub name: String,
    pub exposure_us: f64,
    pub gain: Option<f64>,
    pub frames: Option<u32>,
    pub seconds: Option<f64>,
    /// Coronagraph: black out the Sun's disc in the recorded frames of this lane (otherwise frames are raw).
    #[serde(default)]
    pub mask_disc: bool,
    /// The filter of this lane (its name on the filter wheel): the wheel turns to it before the lane's first frame, and only when it is not there
    /// already. `None`: the wheel is left where it is (ADR 0042).
    #[serde(default)]
    pub filter: Option<String>,
}

/// Lane cycling state of a capture job: lanes are visited in order, each burst goes to the next lane.
pub(super) struct Lanes {
    pub(super) specs: Vec<LaneSpec>,
    pub(super) dir: PathBuf,
    pub(super) original: (f64, Option<f64>),
    /// Start-to-start time of one pass through all lanes (time-lapse cadence); None = back to back.
    pub(super) cycle_interval: Option<Duration>,
    pub(super) cycle_started: Instant,
    /// Index of the lane being recorded.
    pub(super) current: usize,
    /// Frames to discard after a setting change so the first kept frame has the new exposure.
    pub(super) skip: u32,
}

pub(super) struct CaptureJob {
    pub(super) lanes: Option<Lanes>,
    pub(super) name: String,
    pub(super) kind: &'static str,
    pub(super) format: Format,
    pub(super) burst_frames: Option<u32>,
    pub(super) burst_seconds: Option<f64>,
    /// Start-to-start spacing of bursts; `None` = a single burst.
    pub(super) interval: Option<Duration>,
    pub(super) total_bursts: Option<u32>,
    pub(super) burst_no: u32,
    pub(super) phase: CapPhase,
    /// Largest file the target filesystem can hold (FAT32: 4 GiB); SER files roll over before reaching it.
    pub(super) max_file: Option<u64>,
    pub(super) last_check: Instant,
    pub(super) sink: FrameSink,
    /// RAM buffer full: drop the new frame (keeps the camera at full speed) instead of waiting for the disk.
    pub(super) drop_when_full: bool,
    /// Which sink this is, so a stack job can find the ring it belongs to.
    pub(super) sink_no: u64,
    /// The burst being captured is handed to the stacker (set at its start, taken at its end).
    pub(super) cur: Option<CurStack>,
    /// The "stacker is not available" warning has been shown for this recording.
    pub(super) warned_no_stacker: bool,
    /// Prominence lane with the coronagraph: where the Sun's model put the disc in each saved frame of the burst (x, y, radius; radius 0 = Sun not in view).
    /// The frames themselves stay raw; the stacker draws the black disc after stacking (docs/guide/stacking.md).
    pub(super) disc_track: Vec<[f32; 3]>,
    /// Send the mount home when this recording finishes by itself (not when stopped, paused or failed).
    pub(super) home_when_done: bool,
    /// One file until Stop: no frame or time goal, no stack of it; a full drive ends it cleanly (`full_stop`).
    pub(super) until_stopped: bool,
    /// Bursts finished so far and their total time, to estimate when the recording will end.
    pub(super) bursts_done: u32,
    pub(super) burst_time_sum: f64,
    /// This run carries on an earlier one (`camera_drop`, `restart`, `pause`) and the gap before it: written into each burst's note.
    pub(super) resumed: Option<(&'static str, f64)>,
    /// The filter and wheel when the burst being captured began.
    pub(super) at_start: Option<WheelAtStart>,
    /// The filter of a burst or sequence recording (a lane has its own in its spec); the wheel is turned to it before every burst.
    pub(super) filter: Option<String>,
    /// This burst's frames are turned 180 degrees before they reach the disk (issue #81): decided when the burst
    /// begins, so switching the option mid-burst cannot turn half a burst. `flip_rotation` is its sidecar fragment.
    pub(super) rotate180: bool,
    pub(super) flip_rotation: Option<Value>,
    /// Since when the next burst has been waiting for the filter wheel to arrive (`None`: it is not turning for this recording), and the
    /// seconds the last turn took (written into the burst's note; the burst's own timing starts after it).
    pub(super) turn_began: Option<Instant>,
    pub(super) turn_s: Option<f64>,
    /// Since when the next burst has been waiting for a wheel that is not connected.
    pub(super) wheel_wait: Option<Instant>,
    /// Frames to throw away after a turn (the ones that were exposed while the wheel moved), like a lane's `skip` after an exposure change.
    pub(super) turn_skip: u32,
    /// When the last burst began, for the achieved spacing of bursts.
    pub(super) last_start: Option<Instant>,
}

/// The range of a flat's target level (a fraction of full scale); a request outside it is moved into it (issue #435).
pub(super) const FLAT_LEVEL_MIN: f64 = 0.1;

pub(super) const FLAT_LEVEL_MAX: f64 = 0.9;

pub(super) enum FlatPhase {
    Adjust { iter: u32, skip: u32 },
    Collect { writer: SerWriter, acc: FlatAccumulator },
}

pub(super) struct Flats {
    pub(super) stem: PathBuf,
    pub(super) target: FlatTarget,
    pub(super) frames: u32,
    pub(super) phase: FlatPhase,
    pub(super) original_exposure: f64,
    pub(super) exposure_used: f64,
}

pub(super) enum Job {
    Idle,
    Single { stem: PathBuf, fits: bool },
    Capture(Box<CaptureJob>),
    Flats(Box<Flats>),
    Prominence(Box<Prominence>),
    Darks(Box<Darks>),
}

/// Dark-frame capture: N frames at the current exposure and gain (cap on), averaged into a master dark.
pub(super) struct Darks {
    pub(super) stem: PathBuf,
    pub(super) frames: u32,
    pub(super) acc: FlatAccumulator,
    pub(super) exposure_us: f64,
    pub(super) gain: f64,
    pub(super) skip: u32,
    /// The raw dark frames, kept next to the master so any stacker can build its own (raw data is the product).
    pub(super) raw: Option<SerWriter>,
    /// A flat dark: the flat (its `.ser`, relative to the storage folder) it was taken for.
    pub(super) flat_for: Option<String>,
    /// The exposure to put back when this ends (a flat dark is taken at the flat's exposure, not the imaging one).
    pub(super) restore_exposure: Option<f64>,
    /// One of a series: the items, which one this is, and what to put back at the end.
    pub(super) series: Option<Box<DarkSeries>>,
}

#[derive(Clone)]
pub(super) struct DarkItem {
    pub(super) exposure_us: f64,
    pub(super) gain: f64,
    pub(super) frames: u32,
}

/// The live view's dark as it was before a series (which makes each master the live one as it saves it).
pub(super) struct LiveDark {
    dark: Option<std::sync::Arc<skyctl_capture::DarkFrame>>,
    enabled: bool,
    name: Option<String>,
    exposure_us: Option<f64>,
    gain: Option<f64>,
}

pub(super) struct DarkSeries {
    pub(super) items: Vec<DarkItem>,
    pub(super) index: usize,
    pub(super) name: Option<String>,
    pub(super) restore_gain: Option<f64>,
    pub(super) before: LiveDark,
}

/// Two-exposure prominence capture: the disc at the current exposure, then a much longer one.
pub(super) struct Prominence {
    pub(super) stem: PathBuf,
    pub(super) factor: f64,
    pub(super) original_exposure: f64,
    pub(super) long_exposure: f64,
    /// Disc frame and the Sun's position when it was taken.
    pub(super) disc: Option<(Frame, (f64, f64, f64))>,
    /// Frames still to discard after the exposure change so the long frame really has the new exposure.
    pub(super) skip: u32,
}

/// The lane whose frames show the disc properly: the shortest exposure among the lanes that are not coronagraph-masked.
pub(super) fn reference_lane(specs: &[LaneSpec]) -> usize {
    specs.iter().enumerate().filter(|(_, l)| !l.mask_disc).min_by(|a, b| a.1.exposure_us.total_cmp(&b.1.exposure_us)).map_or(0, |(i, _)| i)
}

/// How far (degrees) the mount may be from the last named Go to for a picture still to carry its name: framing nudges stay inside, another target does not.
const GOTO_NAME_RADIUS_DEG: f64 = 1.0;

impl Engine {
    /// How long the frame wait may last: a second, shorter (never under 250 ms, see the comment where it is used) while a pad lease runs, so that
    /// a lease that runs out is noticed within a quarter of a second even while a long exposure is waited for.
    pub(super) fn capture_wait(&self) -> Duration {
        let now = self.now();
        let w = match self.pad.lease.iter().flatten().map(|(t, _)| t.saturating_duration_since(now)).min() {
            Some(left) => left.clamp(Duration::from_millis(250), Duration::from_millis(1000)),
            None => Duration::from_millis(1000),
        };
        // a star guide pulse must be ended on time, whatever frames come
        self.star.wake_in(now).map_or(w, |d| w.min(d.max(Duration::from_millis(2))))
    }

    /// The FITS `OBJECT`: the name of the last Go to to a named point while the mount still points there, else what the profile says is imaged.
    fn fits_object(&self) -> Option<String> {
        self.goto_name().or_else(|| crate::status::profile_object(self.profile.as_str()))
    }

    /// The name of the last Go to to a named point, while the mount still points there (a read less than a minute old, within a degree).
    pub(super) fn goto_name(&self) -> Option<String> {
        if let (Some((name, ra, dec)), Some(((mra, mdec), at))) = (&self.goto.last_point, self.mnt.pointing) {
            if at.elapsed() < Duration::from_secs(60) && skyctl_tracking::solar::angular_separation_deg(*ra, *dec, mra, mdec) < GOTO_NAME_RADIUS_DEG {
                return Some(name.clone());
            }
        }
        None
    }

    /// The FITS cards that describe the camera and the optics of a picture taken now (no site, no serial number).
    fn fits_setup(&self) -> skyctl_capture::FitsMeta {
        let optics = &self.out.status.optics;
        skyctl_capture::FitsMeta {
            image_type: Some("Light Frame".into()),
            cards: if self.goto_name().is_some() { self.goto.last_cards.clone() } else { vec![] },
            offset: self.out.status.camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == skyctl_core::camera::CTRL_OFFSET)).map(|c| c.value),
            binning: Some(optics.binning.max(1)),
            pixel_size_um: optics.pixel_size_um,
            focal_length_mm: optics.effective_focal_mm,
            pointing: self.mnt.pointing.filter(|(_, at)| at.elapsed() < Duration::from_secs(60)).map(|(p, _)| p),
            focus_pos: self.focus.focuser.as_ref().map(|f| f.state.position as f64),
            focus_temp_c: self.focus.focuser.as_ref().and_then(|f| f.state.temperature_c),
            tag_source: Some(self.hk.frame_tags.clone()),
            ..Default::default()
        }
    }

    /// Seconds until the running recording ends, as far as can be told: `None` when it runs until stopped.
    pub(super) fn capture_eta(&self) -> Option<f64> {
        let Job::Capture(job) = &self.capture.job else { return None };
        let total = job.total_bursts?;
        if job.until_stopped {
            return None;
        }
        let now = self.now();
        let fps = self.out.status.camera.as_ref().map_or(30.0, |c| c.fps.max(1.0));
        let spec_burst = || match (job.burst_seconds, job.burst_frames) {
            (Some(sec), Some(n)) => sec.min(n as f64 / fps),
            (Some(sec), None) => sec,
            (None, Some(n)) => n as f64 / fps,
            _ => 0.0,
        };
        let avg_burst = if job.bursts_done > 0 { job.burst_time_sum / job.bursts_done as f64 } else { spec_burst() };
        let (rem_current, started_at, next_wait) = match &job.phase {
            CapPhase::Capturing { started, taken, .. } => {
                let el = started.elapsed().as_secs_f64();
                let by_secs = job.burst_seconds.map(|sec| sec - el);
                let rate = if el > 0.5 && *taken > 0 { *taken as f64 / el } else { fps };
                let by_frames = job.burst_frames.map(|n| n.saturating_sub(*taken) as f64 / rate);
                let rem = match (by_secs, by_frames) { (Some(a), Some(b)) => a.min(b), (Some(a), None) => a, (None, Some(b)) => b, _ => 0.0 };
                (rem.max(0.0), Some(*started), None)
            }
            CapPhase::Waiting { next_at } => (0.0, None, Some(next_at.saturating_duration_since(now).as_secs_f64())),
        };
        let left = total.saturating_sub(job.burst_no) as f64; // bursts not yet started
        if let Some(l) = &job.lanes {
            let n = l.specs.len().max(1) as u32;
            let cycles_total = (total / n).max(1);
            let pos = (job.burst_no.saturating_sub(1)) % n; // index of the current (or just finished) burst in its cycle
            let in_cycle_after = (n - 1 - pos) as f64;
            let cycle_idx = (job.burst_no.saturating_sub(1)) / n;
            let full_after = cycles_total.saturating_sub(cycle_idx + 1) as f64;
            let one_cycle = avg_burst * n as f64;
            return Some(match (l.cycle_interval, next_wait) {
                (Some(c), _) if full_after > 0.0 => {
                    let to_next_cycle = (c.as_secs_f64() - l.cycle_started.elapsed().as_secs_f64()).max(0.0);
                    to_next_cycle + (full_after - 1.0) * c.as_secs_f64() + one_cycle
                }
                (None, Some(w)) => w + left * avg_burst,
                _ => rem_current + in_cycle_after * avg_burst + full_after * one_cycle,
            });
        }
        match (job.interval, started_at, next_wait) {
            (Some(i), Some(st), _) if left > 0.0 => Some((st + i).saturating_duration_since(now).as_secs_f64() + (left - 1.0) * i.as_secs_f64() + avg_burst),
            (Some(i), None, Some(w)) if left > 0.0 => Some(w + (left - 1.0) * i.as_secs_f64() + avg_burst),
            _ => Some(rem_current + left * avg_burst),
        }
    }

    /// Frames are being captured to a recording right now: a burst is in progress, or a continuous sequence runs. Between bursts, while
    /// the buffered frames are written out, and with no recording it is false.
    pub(super) fn capturing_now(&self) -> bool {
        matches!(&self.capture.job, Job::Capture(j) if matches!(j.phase, CapPhase::Capturing { .. }))
    }

    /// A turned burst that dropped frames (issue #81, ADR 0048): say so. Turning every frame costs processing time
    /// on top of saving it, so on a big sensor it can lower the frame rate; whether it caused these drops cannot be
    /// told from the drop count alone, and the notice does not claim it did — it says the drops happened while the
    /// turning was on, which is what the user needs to decide whether to switch it off.
    pub(super) fn note_turned_drops(&mut self, rotate180: bool, dropped: u64, burst_no: u32) {
        if rotate180 && dropped > 0 {
            self.event("flip_rotation_dropped_frames", json!({ "burst": burst_no, "dropped_frames": dropped }));
            self.notice_key("warning", "notice.burst_was_turned_over_after_the", &[("burst_no", burst_no.to_string()), ("dropped", dropped.to_string())]);
        }
    }

    /// The RAM buffer for the sequence that starts now, in frames: measured ONCE here and kept until the sequence ends (nothing shrinks it
    /// while it runs). `burst_hint` is the frames of the longest burst when known. If it cannot hold two bursts, says so now, with the numbers
    /// and what to change (ADR 0034).
    pub(super) fn size_buffer(&mut self, frame_bytes: u64, burst_hint: Option<f64>) -> usize {
        self.refresh_memory();
        let m = self.out.status.memory.clone();
        let hint = if self.after.state.mode == AfterMode::Video { None } else { burst_hint };
        let plan = crate::memory::plan_buffer(frame_bytes, self.capture.buffer_mb, m.available_mb, crate::memory::stacker_headroom_mb(&m), hint);
        self.capture.buffer_cap = plan.frames;
        self.event("buffer_sized", json!({ "frames": plan.frames, "frame_mb": frame_bytes as f64 / 1048576.0, "configured_mb": self.capture.buffer_mb, "available_mb": m.available_mb,
            "stacker_headroom_mb": crate::memory::stacker_headroom_mb(&m), "stacker_private_peak_mb": m.stacker_private_peak_mb, "stacker_peak_mb": m.stacker_peak_mb, "burst_frames": hint, "two_bursts_frames": plan.two_bursts, "holds_two_bursts": plan.holds_two, "limit": plan.limit }));
        if !plan.holds_two {
            let text = crate::memory::too_small_text(&plan, frame_bytes, hint.unwrap_or(0.0), m.available_mb);
            self.notice("warning", text);
        }
        plan.frames
    }

    pub(super) fn set_capture(&mut self, state: &'static str, phase: &str, total: Option<u32>) {
        self.out.status.capture.state = state;
        self.out.status.capture.phase = phase.into();
        self.out.status.capture.done = 0;
        self.out.status.capture.total = total;
        self.out.status.capture.file = None;
        self.out.status.capture.until_stopped = false;
        self.out.status.capture.running_s = None;
        self.out.status.capture.space_left_s = None;
        self.out.status.capture.burst = None;
        self.out.status.capture.bursts_total = None;
        self.out.status.capture.next_in_s = None;
        self.out.status.capture.interval_s = None;
        self.out.status.capture.achieved_interval_s = None;
    }

    pub(super) fn finish_capture(&mut self, file: Option<String>, note: &str) {
        self.event("capture_end", json!({ "note": note, "file": file }));
        let c = &mut self.out.status.capture;
        c.state = "idle";
        c.phase = note.into();
        c.file = None;
        c.until_stopped = false;
        c.running_s = None;
        c.space_left_s = None;
        c.next_in_s = None; // a stop during the wait between bursts left the countdown running in the state file: the stacker read "next burst in 1 s" for ever
        if file.is_some() {
            c.last_file = file;
        }
        self.capture.job = Job::Idle;
        self.sweep_calibration_orphans();
        if let Some(dir) = self.out.status.capture.last_file.as_ref().and_then(|f| self.data_dir().join(f).parent().map(|p| p.to_path_buf())) {
            self.refresh_catalog(&dir, true);
        }
    }

    /// A run that ends before it finished by itself: "power off when done" and "cooler off when done" are dropped, with their notices (the existing
    /// path). `keep_power_arm`: a restart ends the run too and keeps the arm for the run that starts again by itself (`after_restart.rs`): its record stays on file.
    pub(super) fn run_ended_unfinished(&mut self, keep_power_arm: bool) {
        let cooler = self.power.cooler_off_armed.take().is_some();
        if self.power.off.is_some() {
            if !keep_power_arm { self.power_off_disarm(Some(if cooler { "The recording was stopped or failed before it finished by itself: the Pi will not be powered off, and the cooler is left as it is." } else { "The recording was stopped or failed before it finished by itself: the Pi will not be powered off." })); }
        } else if cooler {
            self.notice_key("warning", "notice.the_recording_was_stopped_or_failed", &[]);
            self.event("cooler_off_cancelled", json!({ "why": "the recording did not finish by itself" }));
        }
    }

    /// The paused recording of an automatic flip is given up (the flip did not finish, was aborted or the person stopped): the arms it kept are dropped.
    pub(super) fn flip_pause_given_up(&mut self) {
        self.run_ended_unfinished(false);
    }

    pub(super) fn abort_job(&mut self, why: &str) {
        // the automatic flip's pause is not a stop and not a failure: the run starts again after the flip, so it keeps its arms; they are dropped
        // where the run is given up (`flip_pause_given_up`). Only when the flip really holds a run to resume.
        let flip_pause = why == "paused for the automatic meridian flip" && self.flip.resume_after_flip.is_some();
        // a camera drop in a sequence that goes on by itself is a pause too: the arms wait for that run (`step_power_off_drop_watch`)
        let drop_pause = why == "camera error" && self.plan.seq_pending.as_ref().is_some_and(|p| p.after == "camera_drop");
        if matches!(self.capture.job, Job::Capture(_)) && !flip_pause {
            if drop_pause {
                if self.power.off.is_some() || self.power.cooler_off_armed.is_some() { self.hk.after_restart.power_waiting_resume = false; /* the restart's own wait is over: the run did start */ self.power.waiting_drop_resume = true; self.event("power_off_kept_for_resume", json!({ "after": "camera_drop" })); }
            } else {
                self.run_ended_unfinished(why == "shutting down");
            }
        }
        if !matches!(why, "camera error" | "shutting down" | "paused for the automatic meridian flip") {
            self.clear_plan(); // stopped by the user or for the supply: the plan does not outlive it
        }
        self.event("capture_abort", json!({ "why": why, "job": match &self.capture.job { Job::Idle => "idle", Job::Capture(_) => "capture", Job::Single { .. } => "single", Job::Prominence(_) => "prominence", Job::Darks(_) => "darks", Job::Flats(_) => "flats" } }));
        let job = std::mem::replace(&mut self.capture.job, Job::Idle);
        match job {
            Job::Idle | Job::Single { .. } => {}
            Job::Prominence(p) => self.set_exposure(p.original_exposure), // never leave the long exposure on the camera
            Job::Darks(d) => {
                let d = *d;
                let written = d.raw.map(|w| w.finalize().unwrap_or(0));
                let flat_stem = d.flat_for.as_deref().map(|f| crate::calmaster::lib_stem(f).rsplit('/').next().unwrap_or(f).to_string());
                let what = if d.flat_for.is_some() { "flat dark" } else { "dark" };
                let extra = json!({ "gain": d.gain, "flat_for": d.flat_for });
                self.settle_interrupted(&d.stem, written, &d.acc, crate::calkey::Kind::Dark, d.exposure_us, flat_stem.as_deref(), what, extra);
                // only now: the stopped master's note carries the camera's settings, so they must still be the ones it was taken at
                if let Some(e) = d.restore_exposure {
                    self.set_exposure(e);
                }
                if let Some(s) = d.series {
                    self.end_dark_series(*s);
                }
            }
            Job::Capture(job) => {
                self.restore_lanes(&job);
                let CaptureJob { sink, sink_no, phase, kind, name, burst_no, resumed, flip_rotation, at_start, .. } = *job;
                if let CapPhase::Capturing { stem, taken, started } = phase {
                    sink.end();
                    let sc = self.sidecar_for(if kind == "burst" { "burst" } else { "sequence" }, json!({ "name": name, "burst": burst_no, "frames": taken, "duration_s": started.elapsed().as_secs_f64() + at_start.as_ref().map_or(0.0, |a| a.lead_s), "stopped_early": why, "resumed_after": resumed.map(|r| r.0), "gap_s": resumed.map(|r| r.1), "flip_rotation": flip_rotation.clone() }), at_start.as_ref());
                    self.write_sidecar(&stem, &sc);
                    self.note_turned_drops(flip_rotation.is_some(), sink.dropped(), burst_no);
                }
                sink.close();
                self.capture.draining_no = sink_no;
                self.capture.draining = Some(sink);
            }
            Job::Flats(f) => {
                let Flats { stem, exposure_used, original_exposure, target, phase, .. } = *f;
                if let FlatPhase::Collect { writer, acc } = phase {
                    let written = writer.finalize().unwrap_or(0);
                    self.set_exposure(original_exposure);
                    let extra = json!({ "target_level": target.level, "restored_exposure_us": original_exposure });
                    self.settle_interrupted(&stem, Some(written), &acc, crate::calkey::Kind::Flat, exposure_used, None, "flat", extra);
                } else {
                    self.set_exposure(original_exposure);
                }
            }
        }
        self.finish_capture(None, why);
    }

    pub(super) fn step_job(&mut self, frame: Frame, mean: f64) {
        #[cfg(test)] scenarios::arrive(self, &frame); // the frame ledger (test-only)
        let job = std::mem::replace(&mut self.capture.job, Job::Idle);
        self.capture.job = match job {
            Job::Idle => Job::Idle,
            Job::Single { stem, fits } => {
                let path = stem.with_extension(if fits { "fits" } else { "png" });
                let ctl = |id: &str| self.out.status.camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == id)).map(|c| c.value);
                let meta = skyctl_capture::FitsMeta { instrument: self.out.status.camera.as_ref().map(|c| c.name.clone()), exposure_us: ctl(CTRL_EXPOSURE_US), gain: ctl("gain"), object: self.fits_object(), filter: self.current_filter(), rotator_angle_deg: self.rotator_angles().map(|a| a.0), rotator_pa_deg: self.rotator_angles().map(|a| a.1), sensor_temp_c: self.sensor_temps().0, set_temp_c: self.sensor_temps().1, comments: self.astrometry_comments(&frame), wcs: self.astrometry_wcs(&frame), ..self.fits_setup() };
                let gains = { let c = self.out.colour.lock().unwrap(); match c.mode { "off" => [1.0; 3], "manual" => [c.r, 1.0, c.b], _ => frame.bayer.map(|p| skyctl_capture::debayer::auto_white_balance(&frame, p)).unwrap_or([1.0; 3]) } };
                let r = std::fs::create_dir_all(path.parent().unwrap()).map_err(s).and_then(|_| {
                    if fits {
                        skyctl_capture::write_fits(&path, &frame, &meta).map_err(s)
                    } else if let Some(p) = frame.bayer {
                        // a colour camera: the raw mosaic as <name>_raw.png and the debayered, white-balanced picture as <name>.png
                        write_png(&stem.with_file_name(format!("{}_raw", stem.file_name().unwrap().to_string_lossy())).with_extension("png"), &frame).map_err(s)?;
                        skyctl_capture::write_png_rgb(&path, &skyctl_capture::debayer::bilinear(&frame, p, gains)).map_err(s)
                    } else {
                        write_png(&path, &frame).map_err(s)
                    }
                });
                match r {
                    Ok(()) => {
                        let sc = self.sidecar("single", json!({ "width": frame.width, "height": frame.height }));
                        self.write_sidecar(&stem, &sc);
                        self.finish_capture(Some(rel(&self.data_dir(), &path)), "saved");
                    }
                    Err(e) => {
                        self.out.status.error = Some(crate::msg::keyed("error.saving_frame_failed", &[("e", e.to_string())]));
                        self.finish_capture(None, "failed");
                    }
                }
                Job::Idle
            }
            Job::Capture(job) => self.step_capture(job, frame),
            Job::Prominence(p) => self.step_prominence(p, frame),
            Job::Darks(d) => self.step_darks(d, frame),
            Job::Flats(f) => {
                let m = frame.mean_fraction(); // flats need a fresh level for every frame
                let _ = mean;
                self.step_flats(f, &frame, m)
            }
        };
    }

    pub(super) fn step_capture(&mut self, mut job: Box<CaptureJob>, mut frame: Frame) -> Job {
        let now = self.now();
        let total_txt = job.total_bursts.map(|t| format!("/{t}")).unwrap_or_default();
        if let CapPhase::Waiting { next_at } = job.phase {
            if now < next_at {
                self.out.status.capture.next_in_s = Some((next_at - now).as_secs_f64());
                self.out.status.capture.phase = format!("waiting {:.0} s for burst {}{total_txt}", (next_at - now).as_secs_f64().ceil(), job.burst_no + 1);
                #[cfg(test)] scenarios::fate_capture("not recording: waiting", &job.lanes, job.burst_no + 1, 0);
                return Job::Capture(job);
            }
            // the filter first: the wheel turns while the burst waits (no frame is kept, nothing of the burst's timing runs), and is read back
            let want = match job.lanes.as_ref() {
                Some(l) => l.specs[(job.burst_no % l.specs.len() as u32) as usize].filter.clone(),
                None => job.filter.clone(),
            };
            if let Some(f) = want {
                match self.wheel_for_recording(&f, &mut job.wheel_wait) {
                    Ok(false) => {
                        let began = *job.turn_began.get_or_insert(now);
                        self.out.status.capture.next_in_s = None;
                        self.out.status.capture.phase = format!("turning the filter wheel to {f} ({:.0} s)", began.elapsed().as_secs_f64());
                        #[cfg(test)] scenarios::fate_capture("skipped: wheel turning", &job.lanes, job.burst_no + 1, 0);
                        return Job::Capture(job);
                    }
                    Ok(true) => {
                        job.turn_s = job.turn_began.take().map(|t| t.elapsed().as_secs_f64());
                        if job.turn_s.is_some() { job.turn_skip = 2; }
                    }
                    Err(why) => {
                        self.event("filter_wheel_recording_failed", json!({ "filter": f, "why": why }));
                        self.notice_key("error", "notice.the_recording_stopped_before_its_next", &[("why", why.to_string())]);
                        return self.fail_capture(job, why);
                    }
                }
            } else {
                // no filter of its own, but the wheel was just turned (autofocus, a filter's focus offset, by hand): wait for it
                if self.wheel_turning() {
                    let began = *job.turn_began.get_or_insert(now);
                    self.out.status.capture.next_in_s = None;
                    self.out.status.capture.phase = format!("waiting for the filter wheel ({:.0} s)", began.elapsed().as_secs_f64());
                    #[cfg(test)] scenarios::fate_capture("skipped: wheel turning", &job.lanes, job.burst_no + 1, 0);
                    return Job::Capture(job);
                }
                job.turn_began = None;
                job.turn_s = None;
            }
            job.burst_no += 1;
            let mut lane_label = None;
            let mut stem = if let Some(l) = job.lanes.as_mut() {
                let n = l.specs.len() as u32;
                let spec = l.specs[((job.burst_no - 1) % n) as usize].clone();
                let cycle = (job.burst_no - 1) / n + 1;
                if (job.burst_no - 1) % n == 0 {
                    l.cycle_started = self.now();
                }
                job.burst_frames = spec.frames;
                job.burst_seconds = spec.seconds;
                l.skip = 2;
                self.sun.last_exposure_change = self.now();
                l.current = ((job.burst_no - 1) % n) as usize;
                self.set_exposure(spec.exposure_us);
                if let Some(g) = spec.gain {
                    self.set_gain(g);
                }
                self.lane_dark(); // the live view takes off the dark of this lane (display only)
                self.event("lane", json!({ "name": spec.name, "exposure_us": spec.exposure_us, "gain": spec.gain, "cycle": cycle, "mask_disc": spec.mask_disc }));
                lane_label = Some(spec.name.clone());
                let l = job.lanes.as_ref().unwrap();
                let ftag = spec.filter.as_deref().and_then(crate::layout::filter_tag).map(|f| format!("_{f}")).unwrap_or_default();
                l.dir.join(format!("lane-{}", sanitize(&spec.name))).join(format!("{}{ftag}_c{cycle:03}", sanitize(&spec.name)))
            } else {
                self.new_stem_f(job.kind, Some(&job.name), job.filter.as_deref())
            };
            if job.kind == "burst" {
                stem = stem.with_file_name(format!("{}_b{:03}", stem.file_name().unwrap().to_string_lossy(), job.burst_no));
            }
            let instrument = self.out.status.camera.as_ref().map(|c| c.name.clone()).unwrap_or_default();
            let ctl = |id: &str| self.out.status.camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == id)).map(|c| c.value);
            // Issue #81: decided once, at the burst's start, whether its frames are turned back after the flip.
            let rotation = self.recording_flip_rotation();
            let mut fits_comments = vec![format!("flat applied to preview only: {}", if self.out.status.flats.applied { "yes" } else { "no" }), "frames are raw".into()];
            if let Some(r) = rotation {
                let when = chrono::DateTime::from_timestamp(r.flip_unix, 0).map(|t| t.format("%Y-%m-%dT%H:%M:%SZ").to_string()).unwrap_or_default();
                fits_comments.push(format!("rotated 180 degrees after a meridian flip at {when}"));
            }
            let fits_meta = skyctl_capture::FitsMeta {
                instrument: Some(instrument.clone()),
                exposure_us: ctl(CTRL_EXPOSURE_US),
                gain: ctl("gain"),
                object: self.fits_object(),
                filter: self.current_filter(),
                rotator_angle_deg: self.rotator_angles().map(|a| a.0),
                rotator_pa_deg: self.rotator_angles().map(|a| a.1),
                sensor_temp_c: self.sensor_temps().0,
                set_temp_c: self.sensor_temps().1,
                comments: fits_comments,
                wcs: None,
                ..self.fits_setup()
            };
            let spec = BurstSpec { stem: stem.clone(), format: job.format, instrument, max_file_bytes: job.max_file, fits_meta, no_stack: job.until_stopped };
            // a recording until Stop is video only: nothing is stacked from it, and no `.ready` stack marker asks the stacker to
            if !job.until_stopped && self.plan_burst(&mut job) {
                job.sink.begin_deferred(spec);
            } else if job.cur.is_some() {
                job.sink.begin_kept(spec); // written as usual, but kept in the ring for the stacker
            } else {
                job.sink.begin(spec);
            }
            self.out.status.capture.burst = Some(job.burst_no);
            if job.kind == "burst" && job.lanes.is_none() {
                self.out.status.capture.achieved_interval_s = job.last_start.map(|t| now.saturating_duration_since(t).as_secs_f64());
                job.last_start = Some(now);
            }
            if let Some(n) = lane_label {
                self.out.status.capture.phase = format!("lane {n}");
            }
            self.out.status.capture.next_in_s = None;
            self.out.status.capture.done = 0;
            self.out.status.capture.file = Some(rel(&self.data_dir(), &stem));
            job.disc_track.clear();
            job.at_start = Some(WheelAtStart { filter: self.current_filter(), wheel: self.wheel_note(), lead_s: (self.exposure() / 1e6).max(0.0) });
            job.phase = CapPhase::Capturing { stem, started: now, taken: 0 };
            job.rotate180 = rotation.is_some();
            job.flip_rotation = rotation.map(|r| r.sidecar());
            if job.rotate180 {
                self.event("flip_rotation_applied", json!({ "burst": job.burst_no, "flip_rotation": job.flip_rotation }));
            }
            self.plan_burst_started(job.burst_no);
        }
        if let Some(l) = job.lanes.as_mut() {
            if l.skip > 0 {
                l.skip -= 1; // frames already in flight carry the previous lane's exposure
                #[cfg(test)] scenarios::fate_capture("skipped: lane change", &job.lanes, job.burst_no, 0);
                return Job::Capture(job);
            }
        }
        if job.turn_skip > 0 {
            job.turn_skip -= 1; // exposed while the wheel was still settling
            #[cfg(test)] scenarios::fate_capture("skipped: wheel settling", &job.lanes, job.burst_no, 0);
            return Job::Capture(job);
        }
        if self.wheel.spoiled {
            #[cfg(test)] scenarios::fate_capture("skipped: wheel settling", &job.lanes, job.burst_no, 0);
            return Job::Capture(job);
        }
        // coronagraph lane: the frame is saved raw; remember where the model puts the disc in it (blacked out after stacking)
        let frame_bytes = frame.data.len() as u64;
        // Issue #81: a turned frame's disc positions turn with it, so the stacker blacks out the right place.
        let (fw, fh) = (frame.width as f64, frame.height as f64);
        let disc_pos = job.lanes.as_ref().filter(|l| l.specs[l.current].mask_disc).map(|_| match self.out.status.sun.as_ref() {
            Some(s) => {
                let (x, y) = if job.rotate180 { (fw - 1.0 - s.pos.x, fh - 1.0 - s.pos.y) } else { (s.pos.x, s.pos.y) };
                [(x * 10.0).round() as f32 / 10.0, (y * 10.0).round() as f32 / 10.0, (s.radius * 10.0).round() as f32 / 10.0]
            }
            None => [0.0, 0.0, 0.0],
        });
        // Issue #81: turn the frame before it reaches the ring, so the file, the SER/FITS Bayer header and a stack
        // made from memory all see the same (turned) picture. Analysis and guiding above keep sensor coordinates.
        if job.rotate180 { frame.rotate180(); }
        let CapPhase::Capturing { stem, started, taken } = &mut job.phase else { unreachable!() };
        if job.drop_when_full {
            match job.sink.try_push(frame) {
                None => return self.fail_capture(job, "the disk writer stopped unexpectedly".into()),
                Some(false) => {
                    self.out.status.capture.dropped = job.sink.dropped();
                    #[cfg(test)] scenarios::fate_capture("dropped: buffer full", &job.lanes, job.burst_no, *taken);
                    return Job::Capture(job); // not counted: only frames that reach the disk count toward the goal
                }
                Some(true) => {}
            }
        } else if !job.sink.push(frame) {
            return self.fail_capture(job, "the disk writer stopped unexpectedly".into());
        }
        *taken += 1;
        #[cfg(test)] scenarios::fate_capture("pushed", &job.lanes, job.burst_no, *taken);
        if let Some(p) = disc_pos {
            job.disc_track.push(p);
        }
        self.out.status.capture.done = *taken;
        self.out.status.capture.phase = format!("burst {}{total_txt}: capturing", job.burst_no);
        if self.protect_waiting(&job.sink, job.sink_no, job.cur.is_some_and(|c| c.deferred)) {
            job.cur = None; // outgrew the buffer: it is written as video and not stacked from memory
        }

        let mut stop: Option<String> = job.sink.error().map(|e| format!("writing failed: {e}"));
        let mut full = false;
        if job.until_stopped {
            let running = started.elapsed().as_secs_f64();
            self.out.status.capture.running_s = Some(running);
            // asked on the first frame too: a drive that is nearly full could fill before the first interval is over
            if stop.is_none() && (self.out.status.capture.space_left_s.is_none() || job.last_check.elapsed() >= Duration::from_secs(2)) {
                job.last_check = now;
                let fps = if running >= 3.0 { *taken as f64 / running } else { self.out.status.camera.as_ref().map_or(30.0, |c| c.fps.max(1.0)) };
                // a frame on the drive: its bytes and the 8 of its time stamp at the end of the file
                let rate = (fps * (frame_bytes + 8) as f64).max(1.0);
                let pending = job.sink.queued() as u64 * frame_bytes + *taken as u64 * 8;
                match self.storage.room_to_record(pending, rate as u64) {
                    Ok(room) => {
                        full = room == 0;
                        self.out.status.capture.space_left_s = Some(room as f64 / rate);
                    }
                    Err(why) => stop = Some(why),
                }
            }
        } else if stop.is_none() && job.last_check.elapsed() >= Duration::from_secs(2) {
            job.last_check = now;
            stop = self.storage.running_problem(job.sink.queued() as u64 * frame_bytes);
        }
        let burst_done = stop.is_some()
            || full
            || job.burst_frames.is_some_and(|n| *taken >= n)
            || job.burst_seconds.is_some_and(|sec| started.elapsed().as_secs_f64() >= sec);
        if !burst_done {
            return Job::Capture(job);
        }

        let (stem, taken, started) = (stem.clone(), *taken, *started);
        let unseen = job.disc_track.iter().filter(|p| p[2] <= 0.0).count();
        if unseen > 0 {
            self.event("disc_position_missing", json!({ "frames": unseen, "of": job.disc_track.len() }));
            log::warn!("coronagraph lane: the Sun was not in view in {unseen} of {} frames: those have no disc position", job.disc_track.len());
        }
        let in_ram = job.sink.queued(); // frames still waiting for the disk: gone if the drive is
        let (end_id, end_first, end_last) = job.sink.end();
        if let Some(cur) = job.cur.take() {
            if stop.is_some() || taken == 0 {
                // a burst that ended badly: its video is written, never held back for a stack
                if cur.deferred {
                    job.sink.resolve(end_id, Resolution::WriteAll);
                }
            } else {
                self.submit_stack(&job, end_id, end_first, end_last, &stem, cur);
            }
        }
        let dropped = job.sink.dropped();
        self.note_turned_drops(job.rotate180, dropped, job.burst_no);
        let sc = self.sidecar_for(
            if job.kind == "burst" { "burst" } else { "sequence" },
            json!({ "name": job.name, "burst": job.burst_no, "of": job.total_bursts, "frames": taken,
                    "format": match job.format { Format::Png => "png", Format::Fits => "fits", Format::Ser => "ser" },
                    "dropped_frames": dropped,
                    "duration_s": started.elapsed().as_secs_f64() + job.at_start.as_ref().map_or(0.0, |a| a.lead_s), "stopped_early": stop.clone().or_else(|| full.then(|| "drive full".into())),
                    "resumed_after": job.resumed.map(|r| r.0), "gap_s": job.resumed.map(|r| r.1),
                    "flip_rotation": job.flip_rotation,
                    "filter": job.at_start.as_ref().and_then(|a| a.filter.clone()).or_else(|| self.current_filter()), "filter_turn_s": job.turn_s,
                    "lane": job.lanes.as_ref().map(|l| l.specs[l.current].name.clone()),
                    "disc_track": if job.disc_track.is_empty() { Value::Null } else { json!(job.disc_track) } }),
            job.at_start.as_ref(),
        );
        self.write_sidecar(&stem, &sc);
        if let Some(why) = stop {
            let note = format!("The recording stopped on its own: {why}. {taken} frames were captured, and about {in_ram} that were still in memory may not have reached the drive.");
            self.event("capture_stopped_early", json!({ "why": why, "frames": taken, "frames_in_ram": in_ram }));
            if why.starts_with("storage not available") || why.starts_with("writing failed") { self.note_usb_trouble("drive", &why); }
            self.notice("error", note.clone());
            self.out.status.capture.stopped_early = Some(note);
            self.out.status.error = Some(crate::msg::keyed("error.recording_stopped_frames_in_this_burst", &[("why", why.to_string()), ("taken", taken.to_string())]));
            return self.fail_capture_keep(job);
        }
        if full {
            // the expected end of a recording until Stop: the file is finished like any other, and the screen says why it ended
            let file = format!("{}.ser", rel(&self.data_dir(), &stem));
            let seconds = started.elapsed().as_secs_f64();
            let bytes = taken as u64 * (frame_bytes + 8);
            self.event("capture_stopped_full", json!({ "frames": taken, "seconds": seconds, "file": file }));
            self.out.status.capture.full_stop = Some(crate::status::FullStopStatus { seconds, frames: taken, bytes, file });
        }
        job.bursts_done += 1;
        job.burst_time_sum += started.elapsed().as_secs_f64();
        let last = full || (job.interval.is_none() && job.lanes.is_none()) || job.total_bursts.is_some_and(|t| job.burst_no >= t);
        if last {
            self.clear_plan(); // finished by itself: nothing is left to resume
            self.restore_lanes(&job);
            let home = job.home_when_done;
            let CaptureJob { sink, sink_no, .. } = *job;
            self.capture.draining_no = sink_no;
            if self.after.jobs.values().any(|j| j.sink_no == sink_no) {
                self.capture.close_when_stacked = true; // bursts are still being stacked from memory: the sink stays open for them
            } else {
                sink.close();
            }
            self.capture.draining = Some(sink);
            self.finish_capture(None, "captured; writing buffered frames to disk");
            if home {
                self.home_after_capture();
            }
            if !full {
                self.power_off_after_capture(home); // a full drive is not the end the person asked for: an armed power-off stays armed
            }
            return Job::Idle;
        }
        let next_at = if let Some(l) = &job.lanes {
            // time-lapse cadence: after the last lane of a cycle, wait for the next cycle slot
            match l.cycle_interval {
                Some(i) if job.burst_no % l.specs.len() as u32 == 0 => (l.cycle_started + i).max(self.now()),
                _ => self.now(),
            }
        } else { (started + job.interval.unwrap()).max(self.now()) };
        job.phase = CapPhase::Waiting { next_at };
        Job::Capture(job)
    }

    /// The live view takes off the library dark that fits the lane now being recorded, or none (display only: the recorded frames are raw).
    pub(super) fn lane_dark(&mut self) {
        let fit = self.cal_key().and_then(|k| {
            let lib = self.scan_library();
            let c = crate::catalog::choose_all(&lib, &k, &self.calibration_plans(), self.profile.as_str()).0;
            matches!(c.quality, "exact" | "temperature" | "short").then_some(c.file).flatten()
        });
        let dark = fit.and_then(|rel| {
            if let Some(d) = self.cal.lane_darks.get(&rel) {
                return Some(d.clone());
            }
            let png = format!("{}_master.png", crate::calmaster::lib_stem(&rel));
            let shared = skyctl_capture::SharedFlat::default();
            load_dark(&self.storage, &shared, &png, true, None, None).ok()?;
            let d = shared.lock().unwrap().dark.clone()?;
            self.cal.lane_darks.insert(rel, d.clone());
            Some(d)
        });
        self.cal.flat.lock().unwrap().lane_dark = Some(dark);
    }

    /// Puts the exposure and gain back to what they were before the lanes started.
    pub(super) fn restore_lanes(&mut self, job: &CaptureJob) {
        if let Some(l) = &job.lanes {
            self.set_exposure(l.original.0);
            if let Some(g) = l.original.1 {
                self.set_gain(g);
            }
            self.cal.flat.lock().unwrap().lane_dark = None;
        }
    }

    /// Ends a capture job after an error, keeping whatever was already written.
    pub(super) fn fail_capture(&mut self, job: Box<CaptureJob>, why: String) -> Job {
        self.out.status.error = Some(why);
        self.fail_capture_keep(job)
    }

    pub(super) fn fail_capture_keep(&mut self, job: Box<CaptureJob>) -> Job {
        self.clear_plan(); // it stopped on its own with an error (the drive): someone has to look, nothing starts it again
        self.restore_lanes(&job);
        let CaptureJob { sink, sink_no, .. } = *job;
        sink.close();
        self.capture.draining_no = sink_no;
        self.capture.draining = Some(sink);
        self.finish_capture(None, "stopped");
        Job::Idle
    }

    /// Collects finished files from the writer(s) and retires a drained sink.
    pub(super) fn poll_sink(&mut self) {
        let mut finished = vec![];
        let mut err = None;
        if let Job::Capture(j) = &self.capture.job {
            finished.extend(j.sink.take_finished());
        }
        let mut done = false;
        if let Some(d) = &self.capture.draining {
            finished.extend(d.take_finished());
            err = d.error();
            done = d.queued() == 0 && d.is_finished();
            #[cfg(test)]
            { done = done && !self.capture.test_hold_drain; }
            if done && d.rate_bytes_per_s() > 0.0 {
                self.capture.last_disk_mb_s = d.rate_bytes_per_s() / 1e6;
            }
        }
        if done {
            self.capture.draining = None;
            // the stacker maps the ring too: let go of it now, so that its shared memory is freed when the recording ends
            let no = self.capture.draining_no;
            if self.capture.ring_sent == Some(no) {
                self.capture.bridge.release_ring(no);
                self.capture.ring_sent = None;
            }
            self.refresh_memory();
            if matches!(self.capture.job, Job::Idle) {
                self.out.status.capture.state = "idle";
                self.out.status.capture.phase = "saved".into();
                self.out.status.capture.next_in_s = None;
            }
        }
        for f in finished {
            if f.dropped > 0 {
                // never quiet: an event, a persistent note, an error line now, and the burst's sidecar says so
                let file = rel(&self.data_dir(), &f.path);
                let note = if f.frames == 0 {
                    format!("All {} frames of {file} were lost and no file was written: the drive could not keep up with the camera and the RAM buffer was full, so the oldest waiting frames were overwritten (\"drop frames\" mode).", f.dropped)
                } else {
                    format!("{} of the frames of {file} were lost: the drive could not keep up with the camera and the RAM buffer was full, so the oldest waiting frames were overwritten (\"drop frames\" mode). The file holds {} frames.", f.dropped, f.frames)
                };
                self.event("frames_dropped", json!({ "file": file, "dropped": f.dropped, "written": f.frames }));
                self.out.status.error = Some(note.clone());
                self.notice("error", note.clone());
                self.out.status.capture.frames_lost = Some(note);
                let side = f.path.with_extension("json");
                if let Some(mut v) = std::fs::read_to_string(&side).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
                    v["details"]["dropped_frames"] = json!(f.dropped);
                    v["details"]["frames_written"] = json!(f.frames);
                    self.hk.alog.replace(side, serde_json::to_string_pretty(&v).unwrap_or_default());
                }
            }
            if f.frames > 0 {
                self.out.status.capture.last_file = Some(rel(&self.data_dir(), &f.path));
                if let Some(dir) = f.path.parent() {
                    self.refresh_catalog(dir, false);
                }
            }
            if f.parts > 1 {
                log::info!("{} was split into {} files (filesystem size limit)", f.path.display(), f.parts);
            }
        }
        // folders whose catalog waited: written once the drive has caught up, or when 30 s have passed since the last write
        let due: Vec<PathBuf> = self.hk.catalog_pending.iter().filter(|d| done || self.hk.catalog_written.get(*d).map_or(true, |t| t.elapsed() >= Duration::from_secs(30))).cloned().collect();
        for d in due {
            if !self.refresh_catalog(&d, true) {
                self.hk.catalog_pending.remove(&d);
            }
        }
        if let Some(e) = err {
            if self.out.status.error.is_none() {
                self.out.status.error = Some(crate::msg::keyed("error.writing_to_disk_failed", &[("e", e.to_string())]));
            }
        }
    }

    pub(super) fn step_flats(&mut self, mut f: Box<Flats>, frame: &Frame, mean: f64) -> Job {
        match &mut f.phase {
            FlatPhase::Adjust { iter, skip } => {
                if *skip > 0 {
                    *skip -= 1; // frames already in flight were exposed with the old setting
                    #[cfg(test)] scenarios::fate("skipped: exposure change", "flats", 0, None);
                    return Job::Flats(f);
                }
                let sat = frame.saturated_fraction();
                let exp = self.exposure();
                match f.target.decide(*iter, exp, mean, sat) {
                    FlatDecision::Accept => {
                        f.exposure_used = exp;
                        let path = f.stem.with_extension("ser");
                        let cam = self.out.status.camera.as_ref().map(|c| c.name.clone()).unwrap_or_default();
                        let r = std::fs::create_dir_all(path.parent().unwrap()).map_err(s).and_then(|_| SerWriter::create_color(&path, frame.width, frame.height, frame.format, frame.bayer, &cam, "SkyCtl flats").map_err(s));
                        match r {
                            Ok(writer) => {
                                f.phase = FlatPhase::Collect { writer, acc: FlatAccumulator::new(frame.width, frame.height, frame.format) };
                                self.out.status.capture.phase = format!("collecting at {exp:.0} µs ({:.0}%)", mean * 100.0);
                                self.out.status.capture.file = Some(rel(&self.data_dir(), &path));
                                // this frame is already at the right level: use it
                                return self.step_flats(f, frame, mean);
                            }
                            Err(e) => return self.fail_flats(f, format!("cannot start flats: {e}")),
                        }
                    }
                    FlatDecision::SetExposure(e) => {
                        *iter += 1;
                        *skip = 2;
                        self.out.status.capture.phase = format!("finding exposure ({iter}): {:.0}% → {:.0} µs", mean * 100.0, e);
                        self.set_exposure(e);
                        #[cfg(test)] scenarios::fate("measured: exposure set", "flats", 0, None);
                        Job::Flats(f)
                    }
                    FlatDecision::GiveUp(msg) => self.fail_flats(f, format!("flats: {msg}")),
                }
            }
            FlatPhase::Collect { writer, acc } => {
                let r = writer.write_frame(frame).and(acc.add(frame));
                if let Err(e) = r {
                    return self.fail_flats(f, format!("flats failed: {e}"));
                }
                self.out.status.capture.done = acc.count();
                #[cfg(test)] scenarios::fate("written", "flats", acc.count(), Some((f.exposure_used, None)));
                if acc.count() < f.frames {
                    return Job::Flats(f);
                }
                let Flats { stem, frames, exposure_used, original_exposure, target, phase } = *f;
                let FlatPhase::Collect { writer, acc } = phase else { unreachable!() };
                let n = writer.finalize().unwrap_or(frames);
                let master = stem.with_file_name(format!("{}_master", stem.file_name().unwrap().to_string_lossy())).with_extension("png");
                let master_frame = acc.master().map_err(s);
                // the picture is a preview (and what the live view falls back on); the float master is the product (ADR 0033)
                let master_res = master_frame.as_ref().map_err(|e| e.clone()).and_then(|m| write_png(&master, m).map_err(s));
                self.set_exposure(original_exposure);
                let fits_res = self.save_master_fits(&stem, crate::calkey::Kind::Flat, &acc, exposure_used, None);
                if let (Ok(m), true) = (&master_frame, master_res.is_ok() || fits_res.is_ok()) {
                    let rel_png = rel(&self.data_dir(), &master);
                    self.install_flat(m, rel_png);
                }
                if let (Err(e), Err(_)) = (&master_res, &fits_res) {
                    self.out.status.error = Some(crate::msg::keyed("error.master_flat_failed", &[("e", e.to_string())]));
                }
                let sc = self.sidecar("flats", json!({ "frames": n, "exposure_us": exposure_used, "target_level": target.level, "final_mean": mean, "master": master.file_name().map(|n| n.to_string_lossy().to_string()), "restored_exposure_us": original_exposure, "calibration_key": self.cal_key() }));
                self.write_sidecar(&stem, &sc);
                let ser = stem.with_extension("ser");
                let gone = self.finish_calibration_frames(&stem, &ser, &fits_res, "flat", n, false);
                let file = if gone { rel(&self.data_dir(), fits_res.as_ref().unwrap()) } else { rel(&self.data_dir(), &ser) };
                self.finish_capture(Some(file), "saved");
                Job::Idle
            }
        }
    }

    pub(super) fn step_darks(&mut self, d: Box<Darks>, frame: Frame) -> Job {
        let restore = d.restore_exposure;
        let job = self.step_darks_inner(d, frame);
        match job {
            Job::Idle => {
                if let Some(e) = restore {
                    self.set_exposure(e); // a flat dark was taken at the flat's exposure
                }
                if let Some(s) = self.capture.series_done.take() {
                    self.end_dark_series(*s);
                }
                Job::Idle
            }
            job => job,
        }
    }

    /// The live view's dark now, to put back after a series.
    pub(super) fn live_dark(&self) -> LiveDark {
        let s = self.cal.flat.lock().unwrap();
        LiveDark { dark: s.dark.clone(), enabled: s.dark_enabled, name: s.dark_name.clone(), exposure_us: s.dark_exposure_us, gain: s.dark_gain }
    }

    /// Exposure and gain are back; the live view takes the dark that fits them, or what it had.
    pub(super) fn end_dark_series(&mut self, s: DarkSeries) {
        if let Some(g) = s.restore_gain {
            self.set_gain(g);
        }
        let fit = self.cal_key().and_then(|k| {
            let lib = self.scan_library();
            let c = crate::catalog::choose_all(&lib, &k, &self.calibration_plans(), self.profile.as_str()).0;
            matches!(c.quality, "exact" | "temperature" | "short").then(|| c.file.map(|f| (f, c.taken_exposure_us, c.taken_gain))).flatten()
        });
        let loaded = fit.is_some_and(|(rel, exposure, gain)| {
            let png = format!("{}_master.png", crate::calmaster::lib_stem(&rel));
            load_dark(&self.storage, &self.cal.flat, &png, true, exposure, gain).is_ok()
        });
        if !loaded {
            let b = s.before;
            let mut st = self.cal.flat.lock().unwrap();
            st.dark = b.dark;
            st.dark_enabled = b.enabled;
            st.dark_name = b.name;
            st.dark_exposure_us = b.exposure_us;
            st.dark_gain = b.gain;
        }
        self.save_flat_choice();
    }

    pub(super) fn step_darks_inner(&mut self, mut d: Box<Darks>, frame: Frame) -> Job {
        if d.skip > 0 {
            d.skip -= 1;
            #[cfg(test)] scenarios::fate("skipped: start of run", "darks", 0, None);
            return Job::Darks(d);
        }
        if d.raw.is_none() {
            let path = d.stem.with_extension("ser");
            let cam = self.out.status.camera.as_ref().map(|c| c.name.clone()).unwrap_or_default();
            match std::fs::create_dir_all(path.parent().unwrap()).map_err(s).and_then(|_| SerWriter::create_color(&path, frame.width, frame.height, frame.format, frame.bayer, &cam, "SkyCtl darks").map_err(s)) {
                Ok(w) => d.raw = Some(w),
                Err(e) => log::warn!("the raw dark frames are not kept: {e}"), // the master is still made
            }
        }
        if let Some(w) = d.raw.as_mut() {
            if let Err(e) = w.write_frame(&frame) {
                log::warn!("writing a raw dark frame failed: {e}");
                d.raw = None;
            }
        }
        if let Err(e) = d.acc.add(&frame) {
            self.out.status.error = Some(crate::msg::keyed("error.darks", &[("e", e.to_string())]));
            self.capture.series_done = d.series.take();
            self.finish_capture(None, "failed");
            return Job::Idle;
        }
        self.out.status.capture.done = d.acc.count();
        #[cfg(test)] scenarios::fate("written", "darks", d.acc.count(), Some((d.exposure_us, Some(d.gain))));
        self.out.status.capture.phase = "dark frames: keep the cap on".into();
        if d.acc.count() < d.frames {
            return Job::Darks(d);
        }
        if let Some(w) = d.raw.take() {
            let _ = w.finalize();
        }
        let master = d.stem.with_file_name(format!("{}_master", d.stem.file_name().unwrap().to_string_lossy())).with_extension("png");
        let frame_res = std::fs::create_dir_all(master.parent().unwrap()).map_err(s).and_then(|_| d.acc.master().map_err(s));
        // the picture is a preview; the float master is the product (ADR 0033)
        let png_res = frame_res.as_ref().map_err(|e| e.clone()).and_then(|m| write_png(&master, m).map_err(s));
        let flat_stem = d.flat_for.as_deref().map(|f| crate::calmaster::lib_stem(f).rsplit('/').next().unwrap_or(f).to_string());
        let fits_res = self.save_master_fits(&d.stem, crate::calkey::Kind::Dark, &d.acc, d.exposure_us, flat_stem.as_deref());
        let res = match (frame_res, png_res) {
            (Ok(m), Ok(())) => Ok(m),
            (Ok(m), Err(_)) if fits_res.is_ok() => Ok(m),
            (Ok(_), Err(e)) | (Err(e), _) => Err(e),
        };
        match res {
            Ok(m) => {
                let rel_png = rel(&self.data_dir(), &master);
                match skyctl_capture::DarkFrame::from_master(&m) {
                    Ok(df) => {
                        // a flat dark is at the flat's exposure: it would be wrong for the imaging frames, so it does not become the live dark
                        if d.flat_for.is_none() {
                            {
                                let mut st = self.cal.flat.lock().unwrap();
                                st.dark = Some(std::sync::Arc::new(df));
                                st.dark_enabled = true;
                                st.dark_name = Some(rel_png.clone());
                                st.dark_exposure_us = Some(d.exposure_us);
                                st.dark_gain = Some(d.gain);
                            }
                            self.save_flat_choice();
                            self.notice_key("info", "notice.the_dark_is_applied_to_the_live_view", &[]);
                        }
                        let sc = self.sidecar("darks", json!({ "frames": d.frames, "exposure_us": d.exposure_us, "gain": d.gain, "master": rel_png, "calibration_key": self.cal_key(), "flat_for": d.flat_for }));
                        self.write_sidecar(&d.stem, &sc);
                        let ser = d.stem.with_extension("ser");
                        self.finish_calibration_frames(&d.stem, &ser, &fits_res, if d.flat_for.is_some() { "flat dark" } else { "dark" }, d.acc.count(), false);
                        self.refresh_flat_dark(); // the live flat uses it from now on
                        match d.series.take() {
                            Some(mut s) if s.index + 1 < s.items.len() => {
                                s.index += 1;
                                return self.dark_item(s, d.restore_exposure);
                            }
                            series => {
                                self.capture.series_done = series;
                                self.finish_capture(Some(rel_png), "saved");
                            }
                        }
                    }
                    Err(e) => {
                        self.out.status.error = Some(crate::msg::keyed("error.master_dark_unusable", &[("e", e.to_string())]));
                        self.capture.series_done = d.series.take();
                        self.finish_capture(None, "failed");
                    }
                }
            }
            Err(e) => {
                self.out.status.error = Some(crate::msg::keyed("error.saving_the_master_dark_failed", &[("e", e.to_string())]));
                self.capture.series_done = d.series.take();
                self.finish_capture(None, "failed");
            }
        }
        Job::Idle
    }

    pub(super) fn step_prominence(&mut self, mut p: Box<Prominence>, frame: Frame) -> Job {
        let dir_ok = std::fs::create_dir_all(p.stem.parent().unwrap());
        if let Err(e) = dir_ok {
            self.out.status.error = Some(crate::msg::keyed("error.prominence", &[("e", e.to_string())]));
            self.finish_capture(None, "failed");
            return Job::Idle;
        }
        match p.disc.take() {
            None => {
                let Some(sun) = self.object_in_view().map(|s| (s.pos.x, s.pos.y, s.radius)) else {
                    self.out.status.error = Some(crate::msg::keyed("error.prominence_the_sun_was_lost_from", &[]));
                    self.finish_capture(None, "failed");
                    return Job::Idle;
                };
                let max = self.out.status.camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == CTRL_EXPOSURE_US)).map(|c| c.max).unwrap_or(2_000_000.0);
                p.long_exposure = (p.original_exposure * p.factor).min(max);
                p.disc = Some((frame, sun));
                #[cfg(test)] scenarios::fate("kept: disc frame", format!("prominence pair, factor {}", p.factor), 1, Some((p.original_exposure, None)));
                p.skip = 4;
                self.set_exposure(p.long_exposure);
                self.set_capture("single", "long exposure", None);
                Job::Prominence(p)
            }
            Some(d) => {
                if p.skip > 0 {
                    p.skip -= 1;
                    p.disc = Some(d);
                    #[cfg(test)] scenarios::fate("skipped: exposure change", format!("prominence pair, factor {}", p.factor), 0, None);
                    return Job::Prominence(p);
                }
                #[cfg(test)] scenarios::fate("kept: long frame", format!("prominence pair, factor {}", p.factor), 2, Some((p.long_exposure, None)));
                self.set_exposure(p.original_exposure);
                let (short, (cx, cy, r)) = d;
                let factor = p.long_exposure / p.original_exposure.max(1.0);
                let stem = p.stem.clone();
                let res = (|| -> Result<(), String> {
                    write_png(&stem.with_file_name(format!("{}_disc", stem.file_name().unwrap().to_string_lossy())).with_extension("png"), &short).map_err(s)?;
                    write_png(&stem.with_file_name(format!("{}_long", stem.file_name().unwrap().to_string_lossy())).with_extension("png"), &frame).map_err(s)?;
                    let comp = skyctl_capture::prominence::composite(&short, &frame, cx, cy, r, factor).map_err(s)?;
                    write_png(&stem.with_file_name(format!("{}_composite", stem.file_name().unwrap().to_string_lossy())).with_extension("png"), &comp).map_err(s)
                })();
                match res {
                    Ok(()) => {
                        let sc = self.sidecar("prominence", json!({ "disc_exposure_us": p.original_exposure, "long_exposure_us": p.long_exposure, "factor": factor, "sun": { "x": cx, "y": cy, "radius": r } }));
                        self.write_sidecar(&stem, &sc);
                        let name = format!("{}_composite.png", stem.file_name().unwrap().to_string_lossy());
                        let rel_path = rel(&self.data_dir(), &stem.with_file_name(name));
                        self.finish_capture(Some(rel_path), "saved");
                    }
                    Err(e) => {
                        self.out.status.error = Some(crate::msg::keyed("error.prominence_capture_failed", &[("e", e.to_string())]));
                        self.finish_capture(None, "failed");
                    }
                }
                Job::Idle
            }
        }
    }
}
