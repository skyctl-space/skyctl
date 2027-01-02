//! The engine owns every piece of hardware and all capture state on one thread.
//! HTTP handlers talk to it with [`Command`]s and read published [`Status`] (ADR 0004).

use crate::preview;
use crate::storage::Storage;
use crate::status::*;
use skyctl_camera as cams;
use skyctl_capture::{read_png, write_png, BurstSpec, FlatAccumulator, FlatDecision, FlatTarget, Format, FrameSink, SerWriter};
use skyctl_core::camera::CTRL_EXPOSURE_US;
use skyctl_core::sim::SimSky;
use crate::stackbridge::{Bridge, Event as BridgeEvent};
use crate::status::AfterBurstStatus;
use skyctl_capture::Resolution;
use skyctl_core::{Axis, Camera, CameraDriver, Error, Frame, Mount, MountState, ParkState, RadPerSec, SiteTime, SlewSpeed, TrackingRate, Vec2, SIDEREAL_RATE};
use skyctl_tracking::*;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{oneshot, watch};

pub type Reply = Result<Value, String>;

/// ", after N failed attempts in M s" for the reconnect line, or nothing.
fn after_failures_text(after: Option<(u32, u64)>) -> String {
    after.map(|(n, s)| format!(", after {n} failed attempts in {s} s")).unwrap_or_default()
}

/// The detail of `mount_reconnected`: the driver, and how many automatic attempts failed before and for how long.
fn reconnected_detail(driver: &str, after: Option<(u32, u64)>) -> Value {
    let (failed, waited) = after.unwrap_or((0, 0));
    json!({ "driver": driver, "failed_attempts": failed, "waited_s": waited })
}

mod solve;
mod wheel;
mod usb_firmware;
mod port_probe;
mod device_back;
mod rotator;
#[cfg(test)]
mod rotator_tests;
#[cfg(test)]
mod scenarios;
#[cfg(test)]
mod tests;
mod cover;
mod deep_sky_camera;
mod command;
mod types;
mod boot;
mod state;
use state::*;
use camera_port::CameraPort;
use inbox::Input;
mod cooler_restore;
mod cooler_warmup;
pub(crate) use cooler_restore::boot_id;
pub(crate) use camera_thread::{is_camera_busy, BUSY_MARK};
pub use cooler_restore::record_service_stop;
pub(crate) use cooler_warmup::WarmThen;
mod after_restart;
mod panic_guard;
mod afterburst;
mod events;
mod calframes;
mod capture;
mod power;
mod plan;
mod flip;
mod goto;
mod hand_search;
mod polar;
pub mod goto_point;
mod pointing;
mod intent;
mod motion;
mod mount_port;
use mount_port::Mounted;
mod mount;
mod reconnect_log;
mod sun;
mod eclipse;
mod guide;
mod frame;
mod camera;
mod camera_port;
mod camera_thread;
mod guide_camera;
mod guide_subframe;
mod star_guide;
mod star_calibrate;
mod guide_assist;
mod star_dither;
mod star_log;
mod inbox;
mod focus;
mod refocus;
mod collim;
pub use collim::CollimCmd;
mod publish;
mod cmd_devices;
mod cmd_mount;
mod park;
use park::ParkUnit;
mod cmd_capture;
mod cmd_eclipse;
mod cmd_debug;
pub use polar::RunReq;
pub use focus::*;
pub use camera::*;
pub use frame::*;
pub use guide::*;
pub use eclipse::*;
pub use sun::*;
pub use mount::*;
pub use pointing::*;
pub use goto::*;
pub use flip::*;
pub use plan::*;
pub use power::*;
pub use capture::*;
pub use calframes::*;
pub use afterburst::*;
pub use boot::*;
pub use types::*;
pub use command::*;




fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}



/// The hour angle (hours, -12 to 12) of a position with right ascension `ra_hours` when the local sidereal time is `lst_hours`.
pub(crate) fn hour_angle_wrapped(lst_hours: f64, ra_hours: f64) -> f64 {
    let h = (lst_hours - ra_hours).rem_euclid(24.0);
    if h > 12.0 { h - 24.0 } else { h }
}

/// The mount has tracked across the meridian between two hour angles (hours): the signs differ, unless both are within a minute or so of it.
pub(crate) fn crossed_meridian(then: f64, now: f64) -> bool {
    then * now < 0.0 && (then.abs() > 0.02 || now.abs() > 0.02)
}


pub struct Engine {
    cam: CameraUnit,
    focus: FocusUnit,
    /// The collimation aid's session, while one runs (`engine/collim.rs`).
    collim: Option<collim::Session>,
    /// What the Focus tab's row says when nothing runs, read from the config file once per optical setup and again after a session saved (not on every publish).
    collim_saved_cache: Option<(String, Option<crate::collim_status::CollimationSaved>)>,
    wheel: WheelUnit,
    rotator: RotatorUnit,
    cover: CoverUnit,
    eclipse: EclipseUnit,
    mnt: MountUnit,
    pointing: PointingState,
    power: PowerUnit,
    site_time: SiteTimeState,
    solve: SolveUnit,
    guide: GuideUnit,
    guide_cam: guide_camera::GuideCamUnit,
    star: star_guide::StarGuideUnit,
    assist: guide_assist::AssistUnit,
    star_log: Option<star_log::StarLog>,
    goto: GotoUnit,
    polar: polar::PolarUnit,
    /// The search for a target by hand, while one runs (issue #1333).
    hand_search: Option<hand_search::HandSearch>,
    park: ParkUnit,
    flip: FlipUnit,
    sun: SunUnit,
    cal: CalLibrary,
    pad: PadState,
    plan: PlanUnit,
    hk: Housekeeping,
    capture: CaptureUnit,
    after: AfterBurstUnit,
    storage: Arc<Storage>,
    out: StatusOut,
    /// What is being imaged (ADR 0021); the status carries its id (`profile.as_str()`), set in `publish`.
    profile: Profile,
}

fn s<E: std::fmt::Display>(e: E) -> String { e.to_string() }

fn sanitize(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).take(40).collect()
}


impl Engine {
    fn run(&mut self, rx: Receiver<Input>) {
        // saved settings (site, flat, guiding) are in the status from the first request, not only after the first event
        self.load_solver_settings();
        self.sweep_calibration_orphans();
        self.publish();
        loop {
            self.beat();
            self.poll_sink();
            self.poll_stack();
            self.retry_calibration();
            self.step_stopping();
            self.auto_connect_tick();
            self.step_mount_connect(); // a mount opened on its own thread is adopted here
            self.step_sync_readback(); // the read-back is the first thing the mount is asked after a sync, before any poll
            self.poll_mount();
            self.poll_focuser();
            self.poll_wheel();
            self.poll_usb_firmware(); // a QHY camera plugged in as a blank loader gets its firmware without a camera search
            self.follow_filter_flat(); // the live view's flat goes with the filter in the light path
            self.cam.camera.housekeeping(); // the driver's small regular chores (the QHY cooler's once-a-second call)
            self.step_warmup();
            self.poll_rotator();
            self.step_guide_camera();
            self.step_star_guide();
            self.step_guide_assistant();
            self.poll_cover();
            self.step_autofocus();
            self.step_rehearsal();
            self.step_power_off();
            self.step_after_restart();
            self.step_camera_away();
            self.step_goto();
            self.step_hand_search();
            self.step_polar();
            self.step_park();
            self.step_solve();
            self.step_solver_data();
            self.step_flip();
            self.step_flip_afterwards();
            self.step_flip_autofocus();
            self.step_refocus();
            self.step_auto_flip();
            self.step_resume();
            self.step_resume_after_drop();
            self.step_seq_resume();
            self.touch_plan(false);
            self.persist_resume();
            self.step_power(false);
            self.sync_mount_trace();
            self.flush_controls();
            if self.capture.draining.is_some() && self.hk.last_publish.elapsed() >= Duration::from_millis(200) {
                self.publish();
            }
            loop {
                match rx.try_recv() {
                    Ok(i) => match self.classify(i) {
                        Input::Request(r) => self.dispatch(r),
                        // a frame of the camera thread came while the commands were drained: the wait that follows hands it out first
                        Input::Frame(f) => { self.cam.camera.stash(f); break }
                        Input::Closed => return self.shutdown(),
                        Input::GuideFrame(r) => self.on_guide_frame(r),
                        Input::Tick | Input::CameraFrame { .. } => {}
                    },
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return self.shutdown(),
                }
            }
            self.step_pad_lease(); // after the queue is drained: a renewal that waited for a busy turn must count
            self.check_intent();
            let input = self.wait_input(&rx);
            if !self.turn(input) { return self.shutdown(); }
        }
    }

    /// The engine's clock for decisions about time passing (monotonic): the real one in production. Every deadline, interval and age in the
    /// engine reads it here, so that one clock can be put in its place (a test clock) without touching the steps.
    pub(super) fn now(&self) -> Instant { Instant::now() }

    /// Stamps the heartbeat. A gap of more than the stall threshold since the last stamp means a device call held the engine: the log and the events say how long.
    fn beat(&self) {
        #[cfg(test)]
        if panic_guard::take_test_panic() { panic!("a panic put on this engine thread by a test"); }
        let gap = self.hk.heartbeat.beat();
        if gap >= crate::heartbeat::STALL_AFTER {
            self.hk.heartbeat.recovered();
            log::warn!("the engine turned again after {:.1} s without a turn (a device call held it)", gap.as_secs_f64());
            self.event("engine_stalled", json!({ "seconds": (gap.as_secs_f64() * 10.0).round() / 10.0 }));
        }
    }

    fn shutdown(&mut self) {
        use crate::shutdown::step;
        // each step is logged with its duration (a stop that hangs says where); the clean-stop record first, before anything that can block
        step("the clean-stop record", || self.mark_service_stopped()); // the cooler comes back after a restart of the service, not after a power cycle (cooler_restore.rs)
        step("the mount's read-back after a sync", || self.settle_sync_readback());
        step("the plan's record", || self.touch_plan(true)); // the plan stays on file: the next start may carry on from it
        step("ending the running job", || self.abort_job("shutting down"));
        // a setting changed in the last 1.5 s has not been written yet (`flush_controls`): a restart right after a change must not lose it
        if self.cam.controls_dirty.take().is_some() {
            let _ = crate::config::set(self.storage.config_file(), "camera_controls", Value::Object(self.cam.controls.clone()));
        }
        step("stopping guiding", || self.stop_guiding_quietly());
        step(crate::shutdown::FLUSH_STEP, || self.capture.draining = None); // joins the writer: buffered frames are flushed before exit
        step("detaching the mount", || self.mnt.mount.detach()); // drivers stop motion on drop
        step("the mount's motion record", || {
            self.mnt.intent.end(); // nothing of ours moves the mount any more: the record goes, and the writer is given time to remove the file
            self.mnt.intent.flush();
        });
        crate::shutdown::step_name("closing the cameras and the other devices"); // the engine is dropped next: the log line "the engine thread ended" closes it
    }

    fn dispatch(&mut self, r: Request) {
        self.mnt.request_count += 1;
        let seq = self.mnt.request_count;
        crate::journal::set_current_request(r.request_id.clone());
        self.mnt.dispatching = Some(seq);
        let res = self.handle(r.cmd);
        self.mnt.dispatching = None;
        self.check_link();
        if res.is_ok() {
            self.out.status.error = None;
        }
        self.publish();
        crate::journal::set_current_request(None);
        // a mount being opened on its own thread keeps the answer of the request that asked for it until it is adopted (`step_mount_connect`)
        if res.is_ok() {
            if let Some(c) = self.mnt.connecting.as_mut().filter(|c| c.origin == Some(seq) && c.reply.is_none()) {
                c.reply = Some(r.reply);
                return;
            }
        }
        // a sync keeps its answer until the mount's read-back is due (`step_sync_readback`), without holding the engine: only the request that made it
        if res.is_ok() {
            if let Some(p) = self.mnt.sync_readback.as_mut().filter(|p| p.origin == Some(seq) && p.reply.is_none()) {
                p.reply = Some(r.reply);
                // with something of ours about to move the mount, nothing runs in the window, as before the sleep went
                if self.mount_may_move_by_itself() { self.settle_sync_readback(); }
                return;
            }
        }
        let _ = r.reply.send(res);
    }

    /// What the profile says is being imaged: `Some(None)` the Sun, `Some(Some(body))` the Moon or a planet, `None` when nothing is
    /// known (the `other` profile, or the planet profile before any Go to a planet).
    fn target_body(&self) -> Option<Option<skyctl_tracking::bodies::Body>> {
        self.profile.target_body(self.goto.planet_target)
    }

    /// The name a recording gets when none was typed: the target's for the Moon and planets, nothing for the Sun (as it always was).
    fn default_file_name(&self) -> Option<String> {
        match self.profile {
            Profile::Moon => Some("Moon".into()),
            Profile::Planet => Some(self.goto.planet_target.map_or("Planet", |b| b.name()).into()),
            _ => None,
        }
    }

    /// The word the engine uses for the thing in the picture where it speaks (errors, notes, the flip's messages).
    fn noun_term(&self) -> String {
        crate::msg::term(self.profile.noun_key())
    }

    fn noun(&self) -> &'static str {
        self.profile.noun()
    }

    /// Right ascension (hours) and declination (degrees) of a target now: the Sun, or a body for the saved site.
    fn target_equatorial(&self, t: Option<Option<skyctl_tracking::bodies::Body>>, unix: f64) -> Option<(f64, f64)> {
        match t? {
            None => Some(skyctl_tracking::solar::sun_equatorial(unix)),
            Some(b) => self.site_time.site.map(|st| skyctl_tracking::bodies::equatorial(b, unix, st.latitude, st.longitude)),
        }
    }

    fn refresh_optics(&mut self) {
        use chrono::Datelike;
        use skyctl_tracking::solar;
        let day = chrono::Utc::now().ordinal();
        let (pixel, source) = match (self.cam.optics.pixel_size_um, self.cam.pixel_um) {
            (Some(p), _) => (Some(p), Some("manual")),
            (None, Some(p)) => (Some(p), Some("camera")),
            _ => (None, None),
        };
        // a camera that bins itself says so; for one that cannot, the binning typed into the optical setup is all there is
        let bin = self.cam.camera.binning().filter(|_| self.cam.camera.binning_modes().len() > 1).unwrap_or(self.cam.optics.binning).max(1);
        let effective = self.cam.optics.focal_length_mm.map(|f| f * self.cam.optics.focal_multiplier);
        let scale = effective.zip(pixel).map(|(f, p)| solar::plate_scale_arcsec_per_px(f, p, bin));
        let now_unix = skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        // the radius of what the profile says is imaged, in arcseconds: the Sun's of the day, the Moon's from its distance, a planet's globe
        let target_arcsec = match self.target_body() {
            Some(None) => Some(solar::angular_radius_arcsec(day)),
            Some(Some(b)) => Some(skyctl_tracking::bodies::angular_radius_arcsec(b, now_unix)),
            None => None,
        };
        self.sun.expected_radius = effective.zip(pixel).zip(target_arcsec).map(|((f, p), r)| r / solar::plate_scale_arcsec_per_px(f, p, bin));
        // the effective focal length the picture implies: from the stars' scale when a plate solve measured it (no disc needed, and the better number),
        // else from the size of the disc the tracker measured. 206.265 * pixel (um) / scale (arcsec per sensor pixel) is millimetres.
        let stars = self.solve.measured_scale;
        let eff_suggestion = match (stars, pixel) {
            (Some(s), Some(p)) if s > 0.0 => Some(206.265 * p / s),
            _ => self.sun.measured_radius.zip(pixel).zip(target_arcsec).map(|((r, p), a)| 206.265 * p * bin as f64 * r / a),
        };
        self.out.status.optics = OpticsStatus {
            focal_length_mm: self.cam.optics.focal_length_mm,
            focal_multiplier: self.cam.optics.focal_multiplier,
            effective_focal_mm: effective,
            pixel_size_override_um: self.cam.optics.pixel_size_um,
            pixel_size_um: pixel,
            pixel_size_source: source,
            binning: bin,
            scale_arcsec_per_px: scale,
            solar_radius_arcsec: solar::angular_radius_arcsec(day),
            expected_radius_px: self.sun.expected_radius,
            measured_radius_px: self.sun.measured_radius,
            target_radius_arcsec: target_arcsec,
            suggested_effective_focal_mm: eff_suggestion,
            suggested_multiplier: eff_suggestion.zip(self.cam.optics.focal_length_mm).map(|(e, f)| e / f),
            measured_source: if eff_suggestion.is_none() { None } else if stars.is_some() { Some("stars") } else { Some("disc") },
            measured_scale_arcsec_px: stars.map(|s| s * bin as f64),
            setup: crate::status::SetupStatus { active: self.cam.setups.active.clone(), modified: self.cam.setups.modified(&self.current_use()) },
        };
    }

    /// Asks now whether the Pi's clock is synchronised to a time server (`timedatectl`; `None` where it cannot be read). Only for a command that must
    /// know before it acts (a Go to, a sync, a plate solve): it starts a process, so `publish` never calls it (`adopt_sampled_ntp`).
    fn check_ntp_now(&mut self) {
        self.site_time.ntp_sync = crate::power::read_ntp_synchronized();
    }

    /// Takes the answer the power sampler's thread found about the clock when it is a new one (it checks every minute while the clock is not known to be
    /// synced and every ten once it is: each call wakes systemd-timedated and fills the journal). Starts no process.
    fn adopt_sampled_ntp(&mut self) {
        let sampled = self.power.ntp.lock().map(|g| *g).unwrap_or(None);
        if sampled != self.site_time.ntp_seen {
            self.site_time.ntp_seen = sampled;
            self.site_time.ntp_sync = sampled;
        }
    }

    /// The object in the picture, for the commands that refuse when there is none (a flip, a sync, a prominence frame). ADR 0021: the API refuses
    /// nothing because of the profile, so the answer is the same whatever the profile: a profile that tracks has measured it already; a profile that
    /// does not (`other`, `deep_sky`) is asked once now, of the last picture, with the same detector as the Sun's. (#549)
    pub(super) fn object_in_view(&self) -> Option<skyctl_tracking::tracker::SunLocation> {
        if let Some(l) = self.out.status.sun { return Some(l) }
        if !matches!(self.profile, Profile::DeepSky | Profile::Other) { return None }
        let frame = self.cam.last_frame.as_ref()?;
        detect_target(Profile::SunWhite, frame, self.radius_hint(), self.sun.expected_radius, None)
    }

    /// Where the mount points and where the Sun is in the picture right now, for the flip to come back to.
    fn snapshot_pre(&mut self, now_unix: f64) -> Result<Value, String> {
        let cam = self.out.status.camera.as_ref().ok_or("no camera open")?;
        let (w, h) = (cam.width as f64, cam.height as f64);
        let sun = self.object_in_view().ok_or_else(|| format!("the {} must be in view to record its position", self.noun()))?;
        let sun = &sun;
        let (sx, sy, sr) = (sun.pos.x, sun.pos.y, sun.radius);
        let (ra, dec) = self.mnt.mount.equatorial().ok_or("no mount connected")?.map_err(s)?.ok_or("this mount does not report where it points, so the position cannot be recorded")?;
        let site = self.site_time.site.map(|st| skyctl_tracking::solar::local_sidereal_hours(now_unix, st.longitude));
        // the target's own place in the sky (the keys keep their old names; for the Sun they are the Sun's, as they always were)
        let target = self.target_body();
        let (tra, tdec) = self.target_equatorial(target, now_unix).unwrap_or_else(|| skyctl_tracking::solar::sun_equatorial(now_unix));
        let mut pre = json!({ "unix": now_unix, "ra_hours": ra, "dec_deg": dec, "sun_x": sx, "sun_y": sy, "sun_radius": sr, "frame_w": w, "frame_h": h, "lst_hours": site,
                "sun_ra_hours": tra, "sun_dec_deg": tdec });
        if let Some(Some(b)) = target { pre["target"] = json!(b.id()); }
        Ok(pre)
    }

    /// Keeps the mount command log pointed at today's storage folder (it can change at run time).
    /// Tells other programs on this machine (the stacker) whether the recorder is busy and where it writes: `capture.state` next to the
    /// settings file, `{"state":"idle","busy":false,"next_in_s":null,"dir":"...","updated":<unix seconds>}`. `busy` is true while
    /// frames are being recorded or written out; a recording that is waiting for its next burst is not busy and says how long the
    /// gap is. It is rewritten on a change and every 10 s: a file that has not been refreshed for a while means the recorder is not
    /// running (so nothing is recording).
    fn write_state_file(&mut self) {
        let c = &self.out.status.capture;
        let busy = c.state != "idle" && c.next_in_s.is_none();
        let key = format!("{}/{}", c.state, busy);
        if let Some((last, at)) = &self.capture.state_file {
            if *last == key && at.elapsed() < Duration::from_secs(10) {
                return;
            }
        }
        let path = self.storage.config_file().with_file_name("capture.state");
        let updated = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let body = json!({ "state": c.state, "busy": busy, "next_in_s": c.next_in_s, "dir": self.storage.dir().to_string_lossy(), "updated": updated }).to_string();
        self.hk.alog.replace(path, body);
        self.capture.state_file = Some((key, self.now()));
    }

    fn sync_mount_trace(&mut self) {
        self.write_state_file();
        let dir = self.storage.internal_log_dir();
        if self.eclipse.trace_dir.as_ref() != Some(&dir) {
            skyctl_mount::trace::set_dir(Some(dir.clone()));
            self.eclipse.trace_dir = Some(dir);
        }
        // keep the always-on logs inside their limit: at start and then once an hour
        if self.hk.last_prune.map_or(true, |t| t.elapsed() > Duration::from_secs(3600)) {
            self.hk.last_prune = Some(self.now());
            let today = crate::layout::local_stamp_now().0;
            let n = crate::logs::prune(&self.eclipse.trace_dir.clone().unwrap_or_default(), crate::logs::MAX_TOTAL_BYTES, crate::logs::MAX_DAYS, &today);
            if n > 0 { log::info!("logs: removed {n} old day folder(s)"); }
        }
    }

    // ------------------------------------------------------------ persistent sequences (issue #299, ADR 0032)

    /// The camera dropped while a plan was recording: it waits for the camera to come back and starts again by itself (called before the job is aborted).
    fn seq_after_drop(&mut self) {
        if !matches!(self.capture.job, Job::Capture(_)) { return; }
        let Some(mut plan) = self.plan.current.clone() else { return };
        if !self.plan.seq_on {
            self.event("sequence_resume_skipped", json!({ "why": "switched off" }));
            self.clear_plan();
            return;
        }
        plan.alive_unix = unix_now(); // the gap is counted from the drop
        let _ = crate::seqplan::save(&self.plan_file(), &plan);
        self.plan.drop_resume_failed = false;
        self.event("sequence_interrupted", json!({ "after": "camera_drop", "burst": plan.burst_no, "of": plan.bursts_total }));
        self.plan.seq_pending = Some(SeqPending { plan, after: "camera_drop", due: None, attempts: 0, waiting: Some("the camera".into()) });
    }

    /// A pending resume is dropped for a reason: the plan is cleared and the reason said.
    fn seq_give_up(&mut self, level: &'static str, why: String) {
        let Some(p) = self.plan.seq_pending.take() else { return };
        self.clear_plan();
        crate::seqplan::clear(&self.plan_file());
        self.event("sequence_resume_refused", json!({ "why": why, "after": p.after }));
        self.notice(level, format!("{} was not started again: {why}.", Self::plan_what(&p.plan)));
        self.publish();
    }

    /// The target is measured in the picture right now (not predicted from an old measurement, not lost, not a dark frame).
    fn target_in_view(&self) -> bool {
        self.out.status.sun.is_some() && !self.sun.held && !self.sun.lost && !self.sun.dark_now
    }

    // ---------------------------------------------------------------- commands

    fn handle(&mut self, cmd: Command) -> Reply {
        // a command that moves, stops, points, connects or asks the mount (from a request or from the engine itself) finds a parked sync finished first
        if Self::touches_mount(&cmd) { self.settle_sync_readback(); }
        if let Some(busy) = self.polar_busy(&cmd) { return Err(busy); } // a polar turn owns the mount
        if let Some(busy) = self.hand_search_busy(&cmd) { return Err(busy); } // so does a search by hand
        match cmd {
            Command::ListCameras => self.cmd_list_cameras(),
            Command::GuideCameraList => self.cmd_guide_camera_list(),
            Command::GuideCameraConnect { driver, id } => self.cmd_guide_camera_connect(driver, id),
            Command::GuideCameraDisconnect => self.cmd_guide_camera_disconnect(),
            Command::StarGuideStart { source } => self.cmd_star_guide_start(source),
            Command::StarGuideStop => self.cmd_star_guide_stop(),
            Command::StarGuideFlipped => self.cmd_star_guide_flipped(),
            Command::StarGuideSettings(patch) => self.cmd_star_guide_settings(patch),
            Command::StarGuideCalibrate => self.cmd_star_guide_calibrate(),
            Command::GuideAssistantStart { seconds, backlash } => self.cmd_guide_assistant_start(seconds, backlash),
            Command::GuideAssistantStop => self.cmd_guide_assistant_stop(),
            Command::GuideAssistant => self.cmd_guide_assistant(),
            Command::StarGuideDither { arcsec, seed, tolerance_px, settle_s, timeout_s, restart_walk, pattern, ra_only } => self.cmd_star_guide_dither(arcsec, seed, tolerance_px, settle_s, timeout_s, restart_walk, pattern, ra_only),
            #[cfg(test)]
            Command::TestStarCalibration(c) => self.cmd_test_star_calibration(c),
            #[cfg(test)]
            Command::TestStarCalibrationSide(c, side) => {
                let r = self.cmd_test_star_calibration(c);
                let side = if side == "west" { crate::calstore::Side::West } else { crate::calstore::Side::East };
                self.star.cal_info = Some(star_guide::CalInfo { at: chrono::Utc::now().timestamp(), side: Some(side), restored: false, turned_over: false, backlash_ms: None, meta: None });
                r
            }
            #[cfg(test)]
            Command::TestStarCalResult(r) => { self.star_cal_accept(r); self.publish(); Ok(json!({})) }
            #[cfg(test)]
            Command::TestSimGuideBacklash(px) => { self.guide_cam.sim.set_dec_backlash_px(px); Ok(json!({})) }
            #[cfg(test)]
            Command::TestSimGuideHidePrimary => {
                let p = self.star.run.as_ref().and_then(|r| r.last_primary).ok_or("no primary star")?;
                self.guide_cam.sim.hide_star_near(p);
                Ok(json!({}))
            }
            #[cfg(test)]
            Command::TestSimGuideBlank(n) => { self.guide_cam.sim.blank_frames(n); Ok(json!({})) }
            #[cfg(test)]
            Command::TestSimGuideSensor(w, h) => { self.guide_cam.sim.set_sensor(w, h); Ok(json!({})) }
            #[cfg(test)]
            Command::TestSimGuideFrames => Ok(json!(self.guide_cam.sim.frame_log())),
            Command::GuideCameraSettings { exposure_s, gain, binning, focal_mm, pixel_um } => self.cmd_guide_camera_settings(exposure_s, gain, binning, focal_mm, pixel_um),
            Command::SimGuideCameraDrop => self.cmd_sim_guide_camera_drop(),
            Command::ListFilterWheels => self.cmd_list_filter_wheels(),
            Command::OpenFilterWheel { driver, id } => self.cmd_open_filter_wheel(driver, id),
            Command::CloseFilterWheel => self.cmd_close_filter_wheel(),
            Command::FilterWheelSelect { slot, name } => self.cmd_filter_wheel_select(slot, name),
            Command::FilterWheelSettings { names, slots } => self.cmd_filter_wheel_settings(names, slots),
            Command::ListRotators => self.cmd_list_rotators(),
            Command::OpenRotator { driver, id } => self.cmd_open_rotator(driver, id),
            Command::CloseRotator => self.cmd_close_rotator(),
            Command::RotatorMove { to, by, sky } => self.cmd_rotator_move(to, by, sky),
            Command::RotatorHalt => self.cmd_rotator_halt(),
            Command::RotatorSettings { reverse, label } => self.cmd_rotator_settings(reverse, label),
            Command::RotatorSync { sky_deg } => self.cmd_rotator_sync(sky_deg),
            Command::ListFlatCovers => self.cmd_list_flat_covers(),
            Command::OpenFlatCover { driver, id } => self.cmd_open_flat_cover(driver, id),
            Command::CloseFlatCover => self.cmd_close_flat_cover(),
            Command::FlatCoverCap { open } => self.cmd_flat_cover_cap(open),
            Command::FlatCoverLight { on, brightness } => self.cmd_flat_cover_light(on, brightness),
            Command::ListFocusers => self.cmd_list_focusers(),
            Command::OpenFocuser { driver, id } => self.cmd_open_focuser(driver, id),
            Command::CloseFocuser => self.cmd_close_focuser(),
            Command::FocuserSavePosition => self.cmd_focuser_save_position(),
            Command::AutofocusStart { span, points, bursts, mode } => self.cmd_autofocus_start(span, points, bursts, mode),
            Command::AutofocusUndo => self.cmd_autofocus_undo(),
            Command::SetFocusRanges { find, refocus } => self.cmd_set_focus_ranges(find, refocus),
            Command::StarFocusSpan { span } => self.cmd_star_focus_span(span),
            Command::SetRefocusRecording { enabled, trigger, interval_min, softer_pct, try_now } => self.cmd_set_refocus_recording(enabled, trigger, interval_min, softer_pct, try_now),
            Command::SetEclipse { mode, trace } => self.cmd_set_eclipse(mode, trace),
            Command::EclipseRehearsal { action, mode, totality_s, depth_pct, speed } => self.cmd_eclipse_rehearsal(action, mode, totality_s, depth_pct, speed),
            Command::SetPowerOff { enabled } => self.cmd_set_power_off(enabled),
            Command::PowerOffAfterRun => self.cmd_power_off_after_run(),
            Command::SetCoolerOffWhenDone { enabled } => self.cmd_set_cooler_off_when_done(enabled),
            Command::EclipseNext { days } => self.cmd_eclipse_next(days),
            Command::AutofocusStop => self.cmd_autofocus_stop(),
            Command::FocuserMove { to, by } => self.cmd_focuser_move(to, by),
            Command::FocuserHalt => self.cmd_focuser_halt(),
            Command::FocuserSettings { max_step, backlash, reverse, beep, position } => self.cmd_focuser_settings(max_step, backlash, reverse, beep, position),
            Command::OpenCamera { driver, id } => self.cmd_open_camera(driver, id),
            Command::CloseCamera => self.cmd_close_camera(),
            Command::SetControl { id, value } => self.cmd_set_control(id, value),
            Command::SetCooler { req } => self.cmd_set_cooler(req),
            Command::WarmUp { minutes, then, by } => self.cmd_warm_up(minutes, then, by),
            Command::CancelWarmUp => self.cmd_cancel_warm_up(),
            Command::ConnectMount { driver, device } => self.cmd_connect_mount(driver, device),
            Command::DisconnectMount => self.cmd_disconnect_mount(),
            Command::SetStartup { enabled } => self.cmd_set_startup(enabled),
            Command::MountTracking { enabled: None, rate } => {
                // only the rate: a mount that is not tracking stays that way
                let Some(want) = rate else { return Err(crate::msg::keyed("error.say_whether_tracking_is_on_or", &[])) };
                if self.mnt.mount.tracking_rate_on_hand_control() { return Err(crate::msg::keyed("error.mount.rate_on_hand_control", &[])); }
                let was_on = self.mnt.tracking;
                let mut m = self.mnt.mount.port().ok_or("no mount connected")?;
                m.set_tracking_rate(want).map_err(s)?;
                self.mnt.rate = want;
                self.mnt.rate_source = RateSource::Set;
                self.mnt.rate_persisted = None; // the record gets the time of now, the same rate or not (#437)
                // some mounts start tracking when given a rate: put it back
                if !was_on && m.state().ok().and_then(|st| st.tracking) == Some(true) {
                    m.set_tracking(false).map_err(s)?;
                }
                Ok(json!({}))
            }
            Command::MountTracking { enabled: Some(enabled), rate } => {
                if enabled {
                    self.require_not_parked()?;
                }
                // switching tracking on keeps the rate the mount was last given (a Go to Saturn leaves it sidereal), unless one is asked for; a rate nobody knows is not guessed.
                // A deep-sky box that has set no rate yet sends the Star rate (`default_rate`).
                let default = self.default_rate();
                if enabled && rate.is_none() && default.is_none() && self.mnt.rate_source == RateSource::Unknown {
                    return Err(crate::msg::keyed("error.the_tracking_rate_of_this_mount_is_not_known", &[]));
                }
                let want = rate.or(default).unwrap_or(self.mnt.rate);
                let mut m = self.mnt.mount.port().ok_or("no mount connected")?;
                if enabled {
                    m.set_tracking_rate(want).map_err(s)?;
                    self.mnt.rate = want;
                    self.mnt.rate_source = RateSource::Set;
                }
                m.set_tracking(enabled).map_err(s)?;
                self.mnt.tracking = enabled;
                if enabled { self.mnt.rate_persisted = None; }
                if !enabled {
                    self.stop_guiding_quietly();
                }
                Ok(json!({}))
            }
            Command::MountSlew { axis, speed, lease_ms, renew } => self.cmd_mount_slew(axis, speed, lease_ms, renew),
            Command::MountStop => self.stop_now(),
            Command::MountHome { switched_on_at_home } => self.cmd_mount_home(switched_on_at_home),
            Command::MountSearchHome => self.cmd_mount_search_home(),
            Command::MountPark => self.cmd_mount_park(),
            Command::MountUnpark => self.cmd_mount_unpark(),
            Command::MountSetParkPosition => self.cmd_mount_set_park_position(),
            Command::SetFlatApplied { enabled } => self.cmd_set_flat_applied(enabled),
            Command::SetGuideParams { window_s, deadband_px, gain, speed, fast_speed, fast_above_px, pause_while_recording } => self.cmd_set_guide_params(window_s, deadband_px, gain, speed, fast_speed, fast_above_px, pause_while_recording),
            Command::SetGuideRealPulses { enabled } => self.cmd_set_guide_real_pulses(enabled),
            Command::RefreshCatalog { path } => self.cmd_refresh_catalog(path),
            Command::GetTags => self.cmd_get_tags(),
            Command::SetTag { scope, full, tag } => self.cmd_set_tag(scope, full, tag),
            Command::ExportCatalog { path } => self.cmd_export_catalog(path),
            Command::SetFocus { enabled, reset } => self.cmd_set_focus(enabled, reset),
            Command::Collimation(c) => self.cmd_collimation(c),
            Command::SetProfile { id } => self.cmd_set_profile(id),
            Command::SetColour { mode, r, b } => self.cmd_set_colour(mode, r, b),
            Command::SetCoronagraph { enabled, scale } => self.cmd_set_coronagraph(enabled, scale),
            Command::SetSessionLog { enabled, frame_every_s } => self.cmd_set_session_log(enabled, frame_every_s),
            Command::DebugState => Ok(self.debug_state()),
            #[cfg(test)]
            Command::TestFlipSearch { total_s, dark_s, settle_light_reference } => {
                if let Some(t) = total_s { self.flip.search_limits.0 = Duration::from_secs_f64(t); }
                if let Some(d) = dark_s { self.flip.search_limits.1 = Duration::from_secs_f64(d); }
                if settle_light_reference { self.sun.bright_ref = self.cam.last_mean / self.sensitivity(); self.sun.bright_cov = 0.0; }
                Ok(json!({ "bright_ref": self.sun.bright_ref, "dark": self.sun.dark_now }))
            }
            #[cfg(test)]
            Command::TestFlipLevel { level } => { self.flip.test_level = level; Ok(json!({})) }
            #[cfg(test)]
            Command::TestFlipFraming { limit_s, ask_s, tolerance_px, cloud_patience_s } => { self.flip.cloud_patience = Duration::from_secs_f64(cloud_patience_s); self.flip.framing_limits = (Duration::from_secs_f64(limit_s), Duration::from_secs_f64(ask_s), tolerance_px); Ok(json!({})) }
            #[cfg(test)]
            Command::TestPointingStore(store) => { self.pointing.store = store; Ok(json!({})) }
            #[cfg(test)]
            Command::TestHoldDrain(on) => { self.capture.test_hold_drain = on; Ok(json!({})) }
            #[cfg(test)]
            Command::TestCalibrateOverPulse => {
                if let Some(mut m) = self.mnt.mount.port() { let _ = m.guide(RadPerSec(0.8 * SIDEREAL_RATE.0), RadPerSec(0.0)); }
                self.guide.pulse.command(false, self.now());
                self.begin_calibration();
                Ok(json!({}))
            }
            #[cfg(test)]
            Command::TestFlipHoldUntilSighted => { self.flip.test_hold_until_sighted = true; Ok(json!({})) }
            #[cfg(test)]
            Command::TestSliver { r, n } => {
                let s = SunLocation { pos: skyctl_core::Vec2::new(0.0, 0.0), radius: r, partial: true, radius_from_optics: Some(false), fit_rms: None };
                for _ in 0..n { self.learn_radius(Some(&s)); }
                Ok(json!({}))
            }
            #[cfg(test)]
            Command::TestIntent => {
                self.mnt.intent.flush();
                Ok(json!({ "log": self.mnt.intent.log.lock().unwrap().clone(), "set": self.mnt.intent.set.as_ref().map(|r| r.kind.clone()), "unknown": self.mnt.intent.unknown() }))
            }
            #[cfg(test)]
            Command::TestMotion { age_moves } => {
                if age_moves {
                    if let Some(g) = self.goto.state.as_mut() { g.started -= Duration::from_secs(3600); }
                    if let Some(f) = self.flip.state.as_mut() { f.started -= Duration::from_secs(3600); }
                }
                let f = self.motion_facts(Instant::now());
                Ok(json!({ "pad_window": f.pad_window, "pad_held": f.pad_held, "goto": f.goto, "flip": f.flip, "calibrating": f.calibrating, "pulsing": f.pulsing,
                    "settling": f.settling, "own_stop_window": f.own_stop_window, "stop_armed": f.stop_armed, "slewing": f.slewing,
                    "resume_after_drop": self.plan.resume_after_drop.is_some() }))
            }
            Command::CalibrationLibrary => Ok(self.calibration_library()),
            Command::DebugSnapshot => self.cmd_debug_snapshot(),
            Command::LastFrame(tx) => self.cmd_last_frame(tx),
            Command::SetKeepCalibrationFrames { enabled } => self.cmd_set_keep_calibration_frames(enabled),
            Command::SetLostFrames { enabled } => self.cmd_set_lost_frames(enabled),
            Command::SetRoi { fraction, region } => self.cmd_set_roi(fraction, region),
            Command::SetManualExposure { enabled } => self.cmd_set_manual_exposure(enabled),
            Command::SaveLastExposure { format } => self.cmd_save_last_exposure(format),
            Command::Expose => self.cmd_expose(),
            Command::SetBinning { bin } => self.cmd_set_binning(bin),
            Command::SetReadMode { index } => self.cmd_set_read_mode(index),
            Command::StartFlip { record_only, restore } => self.cmd_start_flip(record_only, restore),
            Command::FlipAnswer { answer, recording } => self.cmd_flip_answer(answer, recording),
            Command::ClearFlipJump => self.cmd_clear_flip_jump(),
            Command::SetFlipRotation { rotate_recordings, rotate_live } => self.cmd_set_flip_rotation(rotate_recordings, rotate_live),
            Command::SetFlipAutofocus { enabled, span } => self.cmd_set_flip_autofocus(enabled, span),
            Command::SetAutoFlip { enabled, record_min, flip_min } => self.cmd_set_auto_flip(enabled, record_min, flip_min),
            Command::SetSite { latitude, longitude } => self.cmd_set_site(latitude, longitude),
            Command::SyncSiteTime => self.cmd_sync_site_time(),
            Command::SetAutoSiteSync { enabled } => self.cmd_set_auto_site_sync(enabled),
            Command::SetGotoSpeed { x } => self.cmd_set_goto_speed(x),
            Command::SimPower { battery_percent, charging, on_ac, undervoltage, input_v, can_sleep, has_lid, clear } => self.cmd_sim_power(battery_percent, charging, on_ac, undervoltage, input_v, can_sleep, has_lid, clear),
            Command::SetPowerSettings { patch } => self.cmd_set_power_settings(patch),
            Command::SetSequenceResume { enabled, window_min } => self.cmd_set_sequence_resume(enabled, window_min),
            Command::CancelSequenceResume => self.cmd_cancel_sequence_resume(),
            Command::SimCameraDrop => self.cmd_sim_camera_drop(),
            Command::SimCameraSilent { on } => self.cmd_sim_camera_silent(on),
            Command::SimMountClock { time_offset_s, latitude_deg, longitude_east_deg } => self.cmd_sim_mount_clock(time_offset_s, latitude_deg, longitude_east_deg),
            Command::MountGoto { target, allow_unsynced_clock, allow_below_horizon } => self.cmd_mount_goto(target, allow_unsynced_clock, allow_below_horizon),
            Command::MountGotoSky(req) => self.cmd_goto_sky(*req),
            Command::PolarTurn(req) => self.cmd_polar_turn(*req),
            Command::PolarStart(req) => self.cmd_polar_start(*req),
            Command::PolarContinue => self.cmd_polar_continue(),
            Command::PolarReturn { confirm } => self.cmd_polar_return(confirm),
            Command::PolarMeasureAgain { confirm } => self.cmd_polar_measure_again(confirm),
            Command::PolarUpdates { on } => self.cmd_polar_updates(on),
            Command::PolarFinish => self.cmd_polar_finish(),
            Command::PolarStop => self.cmd_polar_stop(),
            Command::PointingOffset { learn, clear } => self.cmd_pointing_offset(learn, clear),
            Command::MountSync { target, allow_unsynced_clock, centred } => self.cmd_mount_sync(target, allow_unsynced_clock, centred),
            Command::PlateSolve { blind } => self.cmd_plate_solve(blind),
            Command::SolveCancel => self.cmd_solve_cancel(),
            Command::SimSolveDelay { seconds } => self.cmd_sim_solve_delay(seconds),
            Command::SimSolveScale { scale } => self.cmd_sim_solve_scale(scale),
            Command::SimReset => self.cmd_sim_reset(),
            Command::SolveSync { goto, allow_unsynced_clock } => self.cmd_solve_sync(goto, allow_unsynced_clock),
            Command::SolverSettings { settings } => self.cmd_solver_settings(settings),
            Command::SolverDownload { action } => self.cmd_solver_download(&action),
            Command::StartTracking { mode, x, y, radius } => self.cmd_start_tracking(mode, x, y, radius),
            Command::StopTracking => self.cmd_stop_tracking(),
            Command::Calibrate => self.cmd_calibrate(),
            Command::StartGuiding { center } => self.cmd_start_guiding(center),
            Command::StopGuiding => self.cmd_stop_guiding(),
            Command::CaptureDarks { name, frames } => self.cmd_capture_darks(name, frames),
            Command::CaptureFlatDarks { flat, frames } => self.cmd_capture_flat_darks(flat, frames),
            Command::CaptureDarkSeries { name, frames, series } => self.cmd_capture_dark_series(name, frames, series),
            Command::CalibrationCheck { lanes } => self.calibration_check(lanes),
            Command::SetDarkApplied { enabled } => self.cmd_set_dark_applied(enabled),
            Command::CaptureProminence { name, factor } => self.cmd_capture_prominence(name, factor),
            Command::CaptureSingle { name, format } => self.cmd_capture_single(name, format),
            Command::CaptureBursts { name, frames, seconds, interval_s, bursts, format, on_full, home_when_done, until_stopped, filter } => self.cmd_capture_bursts(name, frames, seconds, interval_s, bursts, format, on_full, home_when_done, until_stopped, filter),
            Command::CaptureLanes { name, kind, cycle_interval_s, lanes, cycles, format, on_full, home_when_done } => self.cmd_capture_lanes(name, kind, cycle_interval_s, lanes, cycles, format, on_full, home_when_done),
            Command::MountQuery { what } => self.cmd_mount_query(what),
            Command::MountSpeedTest { axis, multiple, duration_s, unloaded } => self.cmd_mount_speed_test(axis, multiple, duration_s, unloaded),
            Command::SetDirectIo { enabled } => self.cmd_set_direct_io(enabled),
            Command::SetAfterBurst { patch } => self.cmd_set_after_burst(patch),
            Command::AckNotices { id } => self.cmd_ack_notices(id),
            Command::PostNotice { level, key, params } => { let p: Vec<(&str, String)> = params.into_iter().collect(); self.notice_key(level, key, &p); Ok(json!({})) }
            Command::SetBuffer { mb } => self.cmd_set_buffer(mb),
            Command::CaptureFlats { name, frames, level } => self.cmd_capture_flats(name, frames, level),
            Command::SetOptics { focal_length_mm, focal_multiplier, pixel_size_um, binning } => self.cmd_set_optics(focal_length_mm, focal_multiplier, pixel_size_um, binning),
            Command::ListSetups => Ok(self.cam.setups.to_json(&self.current_use())),
            Command::OpticsSampling { seeing } => self.cmd_optics_sampling(seeing),
            Command::SaveSetup { name, body } => self.cmd_save_setup(name, body),
            Command::DeleteSetup { name } => self.cmd_delete_setup(name),
            Command::SaveDrawing { name, text } => self.cmd_save_drawing(name, text),
            Command::ResetDrawing { name } => self.cmd_reset_drawing(name),
            Command::HandSearchStart { max_looks, radius_deg, allow_unsynced_clock } => self.cmd_hand_search_start(max_looks, radius_deg, allow_unsynced_clock),
            Command::HandSearchStop => self.cmd_hand_search_stop(),
            Command::SetGuideOffset { name, body } => self.cmd_set_guide_offset(name, body),
            Command::ClearGuideOffset { name } => self.cmd_clear_guide_offset(name),
            Command::CorrectGuideSolve { name, ra_hours, dec_deg, side } => self.cmd_correct_guide_solve(name, ra_hours, dec_deg, side),
            Command::ApplySetup { name } => self.apply_setup(&name),
            Command::CapturePause => self.cmd_capture_pause(),
            Command::CaptureResume => self.cmd_capture_resume(),
            Command::CaptureStop => self.cmd_capture_stop(),
        }
    }

    /// Stop was pressed (or a recording was stopped) with frames still queued for the disk or stacks still running: start reporting `capture.stopping`.
    fn begin_stopping(&mut self) {
        let queued = self.capture.draining.as_ref().map(|d| d.queued());
        if queued.unwrap_or(0) == 0 && self.after.jobs.is_empty() {
            return;
        }
        if self.capture.stopping_since.is_none() {
            self.capture.stopping_since = Some(self.now());
            self.event("capture_stop_waiting", json!({ "writing_frames": queued, "stacks_pending": self.after.jobs.len() }));
        }
        self.step_stopping();
    }

    /// Keeps `capture.stopping` up to date and ends it when the buffer is written and the stacks are done (or when something new has started).
    fn step_stopping(&mut self) {
        let Some(since) = self.capture.stopping_since else { return };
        let queued = self.capture.draining.as_ref().map(|d| d.queued());
        let stacks = self.after.jobs.len();
        let done = self.capture.draining.is_none() && stacks == 0;
        if done || !matches!(self.capture.job, Job::Idle) {
            self.capture.stopping_since = None;
            self.out.status.capture.stopping = None;
            if done {
                self.event("capture_stopped_after_drain", json!({ "waited_s": since.elapsed().as_secs_f64() }));
            }
            self.publish();
            return;
        }
        self.out.status.capture.stopping = Some(crate::status::StoppingStatus { writing_frames: queued, stacks_pending: stacks, since_s: since.elapsed().as_secs_f64() });
        if self.hk.last_publish.elapsed() >= Duration::from_millis(200) {
            self.publish();
        }
    }

    /// A capture folder that was deleted or moved was made again (`Storage::tend`): say it.
    fn tend_capture_folder(&mut self) {
        if let Some(path) = self.storage.tend() {
            self.notice_key("warning", "notice.the_capture_folder_was_made_again", &[("path", path.display().to_string())]);
        }
    }

    fn require_idle(&self) -> Result<(), String> {
        if !matches!(self.capture.job, Job::Idle) {
            Err(crate::msg::keyed("error.a_capture_is_running", &[]))
        } else if let Some(d) = &self.capture.draining {
            Err(crate::msg::keyed("error.still_writing_buffered_frames_to_disk", &[("queued", d.queued().to_string())]))
        } else {
            Ok(())
        }
    }

    /// Reads the machine's, the recorder's and the stacker's memory into the status (the ring of the recording that runs, too).
    fn refresh_memory(&mut self) {
        let mut m = crate::memory::sample(self.capture.bridge.pid());
        let ring = match &self.capture.job {
            Job::Capture(j) => j.sink.ring(),
            _ => self.capture.draining.as_ref().and_then(|d| d.ring()),
        };
        if let Some(r) = ring {
            m.ring_frames = Some(r.n_slots());
            m.ring_mb = Some((r.n_slots() as u64 * r.slot_stride() as u64) / 1048576);
        }
        self.out.status.memory = m;
        self.hk.mem_at = Some(self.now());
    }

    /// Every 5 s: the memory sample for the status and the session log, a line in the events once a minute while something records, and a
    /// notice (at most every 30 minutes) when the machine is running out: the recorder, the stacker and the free memory in one sentence.
    fn watch_memory(&mut self) {
        if self.hk.mem_at.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) {
            return;
        }
        self.refresh_memory();
        let busy = !matches!(self.capture.job, Job::Idle) || self.capture.draining.is_some();
        let m = self.out.status.memory.clone();
        if busy && self.hk.mem_event_at.map_or(true, |t| t.elapsed() >= Duration::from_secs(60)) {
            self.hk.mem_event_at = Some(self.now());
            self.event("memory", json!(m));
        }
        let low = match (m.available_mb, m.total_mb) {
            (Some(a), Some(t)) => a < 300 || a * 20 < t,
            _ => false,
        };
        if busy && low && self.hk.low_mem_noticed.map_or(true, |t| t.elapsed() >= Duration::from_secs(1800)) {
            self.hk.low_mem_noticed = Some(self.now());
            let f = |v: Option<u64>| v.map_or("unknown".to_string(), |v| format!("{v} MB"));
            // "the kernel" is Linux's word for who closes programs when memory runs out
            let key = if cfg!(windows) { "notice.memory_is_running_low_windows" } else if cfg!(target_os = "macos") { "notice.memory_is_running_low_macos" } else { "notice.memory_is_running_low" };
            self.notice_key("warning", key, &[("available", f(m.available_mb)), ("recorder", f(m.app_rss_mb)), ("stacker", f(m.stacker_rss_mb)), ("ring", f(m.ring_mb))]);
        }
    }

    /// A dark, flat or flat dark run is taking frames: what the master depends on (exposure, gain, offset, bit depth) is held until it ends.
    /// The region, binning and read mode are held by `require_idle` already.
    fn require_not_calibrating(&self) -> Result<(), String> {
        if matches!(self.capture.job, Job::Flats(_) | Job::Darks(_)) { Err(crate::msg::keyed("error.not_while_a_dark_or_flat_is_being_taken", &[])) } else { Ok(()) }
    }
    fn require_not_flats(&self) -> Result<(), String> {
        if matches!(self.capture.job, Job::Flats(_)) { Err(crate::msg::keyed("error.not_while_capturing_flats", &[])) } else { Ok(()) }
    }
    fn data_dir(&self) -> PathBuf {
        self.storage.dir()
    }
    fn require_capture_ready(&mut self) -> Result<(), String> {
        if !self.cam.camera.is_open() {
            return Err(crate::msg::keyed("error.no_camera_open", &[]));
        }
        if self.cam.warmup.is_some() { return Err(crate::msg::keyed("error.cooler_warming_up", &[])); } // ADR 0099: Cancel the warm-up first
        self.require_idle()?;
        if self.collim.is_some() { return Err(crate::msg::keyed("error.collimation_running", &[])) }
        // the Guiding Assistant leaves the guider uncorrected and may move the mount: no frames are started under it
        if self.assist.run.is_some() { return Err(crate::msg::keyed("error.guide.assistant_running", &[])); }
        let dir = self.storage.ensure_ready()?;
        // direct writes, if wanted and if this drive allows them; if not, the normal way, said out loud
        let problem = if self.capture.direct_io { skyctl_capture::direct_io_supported(&dir).err() } else { None };
        skyctl_capture::set_direct_io(self.capture.direct_io && problem.is_none());
        if let Some(p) = &problem {
            self.event("direct_io_unavailable", json!({ "why": p }));
            self.notice_key("warning", "notice.direct_writes_are_switched_on_but", &[("p", p.to_string())]);
        }
        self.out.status.capture.direct_io = self.direct_io_state(problem);
        Ok(())
    }
    fn direct_io_state(&self, problem: Option<String>) -> DirectIoStatus {
        DirectIoStatus { wanted: self.capture.direct_io, active: self.capture.direct_io && problem.is_none(), problem }
    }

    fn open_camera(&mut self, driver: &str, id: &str) -> Result<(), String> {
        if self.guide_camera_holds(driver, id) { return Err(crate::msg::keyed("error.guide_camera.is_open_as_the_guide_camera", &[])); }
        self.close_camera();
        self.out.status.camera_closed_cooler_on = None; // a camera is open again: the warning about the one left cold is over
        let d = self.cam.drivers.iter().find(|d| d.name() == driver).ok_or(format!("unknown driver {driver}"))?.clone();
        // What opening needs, owned: it runs on the camera thread when there is one (a vendor library then sees one thread for the whole life of a handle).
        let (id, saved, dir, sky) = (id.to_string(), self.cam.controls.clone(), self.storage.dir(), self.cam.sky.clone());
        let opened = self.cam.camera.open_with(move || {
            #[cfg(not(test))]
            let _ = (&dir, &sky);
            #[cfg(not(test))]
            let mut cam = d.open(&id).map_err(s)?;
            #[cfg(test)]
            let mut cam = match scenarios::camera_hook(&dir, &sky, &id) { Some(c) => c, None => d.open(&id).map_err(s)? }; // the scenario harness: a ledger of what the camera was told
            let init = init_camera(&mut cam, &saved)?;
            Ok((cam, init))
        })?;
        let Opened { info, controls, pixel_um, bayer, binning, binning_modes, choices } = opened;
        log::info!("camera opened: {} ({}), {}", info.name, info.driver, boot::camera_path(self.cam.camera.threaded()));
        self.cam.pixel_um = pixel_um;
        self.cam.frame_wait = self.now();
        self.out.status.camera = Some(CameraStatus { driver: info.driver, id: info.id, name: info.name, controls, choices, bayer, binning, binning_modes, ..Default::default() });
        self.load_calibration_for_camera();
        let usb = crate::storage::camera_usb_speed(&self.out.status.camera.as_ref().map(|c| c.name.clone()).unwrap_or_default());
        if let Some(c) = self.out.status.camera.as_mut() {
            c.usb = usb.map(|speed_mbps| crate::status::UsbLinkStatus { speed_mbps, slow: crate::storage::usb_link_is_slow(&c.name, speed_mbps) });
        }
        self.cam.frame_since_open = false;
        self.cam.manual_exposure = false;
        self.cam.expose_pending = false;
        self.solve.measured_scale = None; // another camera, another pixel: what a plate solve measured is not carried over
        self.refresh_roi();
        self.refresh_cooler();
        self.restore_cooler_after_restart();
        self.apply_deep_sky_camera();
        self.restore_camera_after_restart();
        Ok(())
    }

    // ---- the mount's pointing offset per pier side (ADR 0047, issue #280) ----

    /// Where the camera's frame sits on the sensor (the whole sensor, or the region of interest, binned or not).
    fn region_geometry(&self) -> Option<skyctl_tracking::flip::RegionGeometry> {
        let cam = self.out.status.camera.as_ref()?;
        Some(match &self.out.status.roi {
            Some(r) => skyctl_tracking::flip::RegionGeometry { sensor_w: r.sensor_width as f64, sensor_h: r.sensor_height as f64, origin_x: r.x as f64, origin_y: r.y as f64, scale: r.width as f64 / (cam.width.max(1) as f64) },
            None => skyctl_tracking::flip::RegionGeometry::whole_frame(cam.width as f64, cam.height as f64),
        })
    }

    fn save_startup(&self) {
        let _ = crate::config::set(self.storage.config_file(), "startup", serde_json::to_value(&self.cam.startup).unwrap_or_default());
    }

    /// Reconnects the remembered camera / mount (they may take a while to appear after boot or a USB hiccup).
    /// Never switches on mount tracking.
    fn auto_connect_tick(&mut self) {
        // a Bluetooth attempt that finished is taken at once, every turn (it waited up to 20 s behind the retry gate below, and on 2026-12-25 a connected
        // AM3 was thrown away in that wait when the owner pressed Connect), and also once the retries are over: a mount left in the channel holds its one link
        let mut changed = self.take_auto_mount_result();
        let Some(until) = self.cam.auto_until else {
            if changed { self.publish(); }
            return;
        };
        if !self.cam.startup.enabled {
            self.cam.auto_until = None;
            if changed { self.publish(); }
            return;
        }
        // Looking for the remembered camera and mount goes on after the first minutes, only more slowly: a device that lost its power or was plugged in
        // later (the camera ran out of battery on 2026-11-29) is picked up when it is back, without anyone opening the app and pressing Connect.
        let patient = self.now() > until;
        if self.cam.last_auto_try.elapsed() < Duration::from_secs(if patient { 20 } else { 5 }) {
            if changed { self.publish(); }
            return;
        }
        self.cam.last_auto_try = self.now();
        if !self.cam.camera.is_open() && !self.cam.camera_gave_up {
            if let Some((driver, id)) = self.cam.startup.camera.clone() {
                match self.open_camera(&driver, &id) {
                    Ok(()) => {
                        log::info!("reconnected camera {driver}/{id}");
                        let name = self.out.status.camera.as_ref().map(|c| c.name.clone()).unwrap_or_else(|| id.clone());
                        self.say_device_back("camera", name);
                        changed = true;
                    }
                    Err(e) => log::debug!("auto camera {driver}/{id}: {e}"),
                }
            }
        }
        if !self.mnt.mount.connected() && self.mnt.pending.is_none() && self.mnt.connecting.is_none() {
            if let Some((driver, device)) = self.cam.startup.mount.clone() {
                if device.as_deref().is_some_and(|d| d.starts_with(skyctl_mount::BLE_PREFIX)) {
                    // Bluetooth may take many seconds (the mount might not be advertising): never on the engine thread.
                    let (tx, rx) = std::sync::mpsc::channel();
                    let (sky, dev) = (self.cam.sky.clone(), device.clone());
                    let opts = skyctl_mount::ConnectOptions { ble_token: crate::config::read(self.storage.config_file()).get("zwo_ble_token").and_then(|v| v.as_str()).map(String::from) };
                    let spawned = std::thread::Builder::new().name("ble-connect".into()).spawn(move || {
                        let res = skyctl_mount::connect_with(&driver, dev.as_deref(), &sky, &opts).map_err(|e| e.to_string());
                        if let Err(std::sync::mpsc::SendError(res)) = tx.send(res) {
                            // nobody waits any more (a Connect of the person's own replaced this attempt): say what is thrown away, the mount is closed here
                            match res {
                                Ok(_) => log::info!("an automatic Bluetooth connection to the mount finished after it was given up: closed again"),
                                Err(e) => log::info!("an automatic Bluetooth connection to the mount failed after it was given up: {}", reconnect_log::without_addresses(&e)),
                            }
                        }
                    });
                    if spawned.is_ok() { self.mnt.pending = Some(rx); }
                } else {
                let before = self.mnt.reconnect_log.so_far(self.now()); // connecting starts the count over
                match self.connect_mount(&driver, device.as_deref()) {
                    Ok(()) => {
                        let after = before;
                        log::info!("reconnected mount {driver} {device:?} ({}){}", self.connected_summary(), after_failures_text(after));
                        self.event("mount_reconnected", reconnected_detail(&driver, after));
                        self.say_tracking_is_off_after_reconnect();
                        self.clear_lost_mount_message();
                        changed = true;
                    }
                    Err(e) => self.auto_mount_failed(&driver, &e),
                }
                }
            }
        }
        let done = (self.cam.camera.is_open() || self.cam.startup.camera.is_none() || self.cam.camera_gave_up) && (self.mnt.mount.connected() || self.cam.startup.mount.is_none()) && self.mnt.pending.is_none();
        if done {
            self.cam.auto_until = None;
        }
        if changed {
            self.publish();
        }
    }

    /// Takes the answer of an automatic Bluetooth attempt, if one came: adopts the mount when it is still wanted, says why when it is not. True when a mount was adopted.
    fn take_auto_mount_result(&mut self) -> bool {
        let Some(rx) = &self.mnt.pending else { return false };
        match rx.try_recv() {
            Ok(Ok(m)) => {
                self.mnt.pending = None;
                let why_not = if self.mnt.mount.connected() {
                    Some("a mount is already connected")
                } else if self.mnt.connecting.is_some() {
                    Some("a connection the person asked for is being opened")
                } else if self.cam.startup.mount.is_none() || !self.cam.startup.enabled {
                    Some("reconnecting at startup is off or no mount is remembered")
                } else {
                    None
                };
                if let Some(why) = why_not {
                    log::info!("an automatic Bluetooth connection to the mount finished but is not used ({why}): closed again");
                    self.event("mount_reconnect_discarded", json!({ "driver": "bluetooth", "why": why }));
                    drop(m);
                    return false;
                }
                let after = self.mnt.reconnect_log.succeeded(self.now());
                self.adopt_mount(m);
                log::info!("reconnected mount over Bluetooth ({}){}", self.connected_summary(), after_failures_text(after));
                self.event("mount_reconnected", reconnected_detail("bluetooth", after));
                self.say_tracking_is_off_after_reconnect();
                self.clear_lost_mount_message();
                true
            }
            Ok(Err(e)) => {
                self.mnt.pending = None;
                self.auto_mount_failed("bluetooth", &e);
                false
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                self.mnt.pending = None;
                false
            }
        }
    }

    /// One automatic mount attempt failed: a debug line always, a warning and the event `mount_reconnect_failed` at the first failure and then at most every 5 minutes.
    fn auto_mount_failed(&mut self, driver: &str, e: &str) {
        log::debug!("auto mount {driver}: {}", reconnect_log::without_addresses(e));
        let Some(r) = self.mnt.reconnect_log.failed(self.now(), e) else { return };
        if r.failures == 1 {
            log::warn!("automatic mount reconnect ({driver}) failed, still trying: {}", r.reasons_text());
        } else {
            log::warn!("automatic mount reconnect ({driver}): {} more attempts failed, {} in {} s since the first, still trying: {}", r.new_failures, r.failures, r.since_s, r.reasons_text());
        }
        let reasons: Vec<Value> = r.reasons.iter().map(|(why, n)| json!({ "error": why, "count": n })).collect();
        self.event("mount_reconnect_failed", json!({ "driver": driver, "failures": r.failures, "new_failures": r.new_failures, "since_s": r.since_s, "reasons": reasons, "other": r.other }));
    }

    /// The focuser must not turn while frames are being taken (the focus would change under them).
    fn require_no_recording(&self, what: &str) -> Result<(), String> {
        match &self.capture.job {
            Job::Capture(_) | Job::Darks(_) | Job::Flats(_) | Job::Prominence(_) => Err(crate::msg::keyed("error.while_a_recording_runs_it_would", &[("what", what.to_string())])),
            _ => Ok(()),
        }
    }

    // ----------------------------------------------------------------- frames

    /// Keeps the frame the tracker could not use, with what the software knew at that moment, in
    /// `<storage>/logs/<date>/lost/`. At most one per 10 s and 100 per run, so a flapping tracker cannot fill the drive.
    fn save_lost_frame(&mut self, frame: &Frame, why: &str) {
        if !self.sun.save_lost || self.sun.lost_saved >= 100 || self.sun.last_lost_saved.is_some_and(|t| t.elapsed() < Duration::from_secs(10)) {
            return;
        }
        self.sun.last_lost_saved = Some(self.now());
        if self.save_frame_note(frame, "lost", why).is_some() {
            self.sun.lost_saved += 1;
        }
    }

    /// Writes the frame as PNG plus a JSON note of what the software knew into `logs/<date>/<kind>/`; returns the path (relative to storage).
    fn save_frame_note(&mut self, frame: &Frame, kind: &str, why: &str) -> Option<String> {
        let now = chrono::Utc::now();
        let (day, time) = crate::layout::local_stamp_ms_now();
        let dir = self.storage.dir().join("logs").join(&day).join(kind);
        std::fs::create_dir_all(&dir).ok()?;
        let name = format!("{kind}_{time}"); // no dot: with_extension would cut it
        let stem = dir.join(&name);
        let ctl = |id: &str| self.out.status.camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == id)).map(|c| c.value);
        let lane = match &self.capture.job {
            Job::Capture(j) => j.lanes.as_ref().map(|l| json!({ "name": l.specs[l.current].name, "mask_disc": l.specs[l.current].mask_disc, "skip_frames_left": l.skip, "burst": j.burst_no })),
            _ => None,
        };
        let note = json!({
            "time_utc": now.to_rfc3339(), "why": why,
            "frame": { "w": frame.width, "h": frame.height, "mean": frame.mean_fraction(), "saturated": frame.saturated_fraction() },
            "exposure_us": ctl(CTRL_EXPOSURE_US), "gain": ctl("gain"),
            "seconds_since_exposure_change": self.sun.last_exposure_change.elapsed().as_secs_f64(),
            "tracking": self.out.status.tracking.as_ref().map(|t| json!({ "mode": t.mode, "x": t.x, "y": t.y, "radius": t.radius })),
            "sun": self.out.status.sun.as_ref().map(|s| json!({ "x": s.pos.x, "y": s.pos.y, "r": s.radius, "partial": s.partial })),
            "eclipse": self.out.status.eclipse, "occluder": self.out.status.occluder,
            "coronagraph": { "enabled": self.out.status.coronagraph.enabled, "scale": self.out.status.coronagraph.scale },
            "capture": self.out.status.capture.state, "lane": lane,
            "guiding": match &self.guide.state { GuideState::Off => "off", GuideState::Calibrating(_) => "calibrating", GuideState::Guiding(_) => "guiding" },
            "engine": self.debug_state(),
        });
        if skyctl_capture::write_png(&stem.with_extension("png"), frame).is_ok() {
            let _ = std::fs::write(stem.with_extension("json"), serde_json::to_vec_pretty(&note).unwrap_or_default());
            log::info!("{kind}: frame saved to {}", stem.with_extension("png").display());
            return Some(format!("logs/{day}/{kind}/{name}"));
        }
        None
    }

    /// Engine internals that are not in the status, for debugging (`GET /api/debug/state`).
    fn debug_state(&self) -> Value {
        let lanes = match &self.capture.job {
            Job::Capture(j) => j.lanes.as_ref().map(|l| json!({ "current": l.current, "reference": reference_lane(&l.specs), "skip_frames_left": l.skip, "burst": j.burst_no, "names": l.specs.iter().map(|x| x.name.clone()).collect::<Vec<_>>() })),
            _ => None,
        };
        json!({
            "job": match &self.capture.job { Job::Idle => "idle", Job::Capture(_) => "capture", _ => "other" },
            "lanes": lanes, "lost": self.sun.lost, "guide_hold": self.guide.hold.map(|(t, _)| [t.x, t.y]),
            "seconds_since_exposure_change": self.sun.last_exposure_change.elapsed().as_secs_f64(),
            "tracker_position": self.sun.tracker.as_ref().map(|t| { let p = t.position(); json!({ "x": p.pos.x, "y": p.pos.y, "radius": p.radius }) }),
            "dead_reckoning": self.guide.dead.is_some(), "unguided_drift_px_s": self.guide.drift_model.drift().map(|d| [d.x, d.y]), "sun_held": self.sun.held, "learned_drift_px_s": self.sun.model.learned_drift().map(|d| [d.x, d.y]), "sun_for_mask": self.out.corona.lock().ok().and_then(|c| c.sun),
            "mount_tracking": self.mnt.tracking, "fps": self.cam.fps_ema, "save_lost_frames": self.sun.save_lost, "lost_saved": self.sun.lost_saved,
            "auto_flip": { "enabled": self.flip.auto.enabled, "recorded": self.flip.auto_pre.is_some(), "done": self.flip.auto_done, "late": self.flip.auto_late },
            "flip_rotation": { "rotate_recordings": self.flip.rotate_recordings, "rotate_live": self.flip.rotate_live, "active": self.flip.rotation.map(|r| r.sidecar()) },
            "flip_phase": self.flip.state.as_ref().map(|f| f.phase), "mount_flags": self.mnt.mount.raw_flags(), "auto_flip_attempts": self.flip.auto_attempts, "calibration_generation": self.guide.cal_generation,
        })
    }

    /// One line per second into the session log (when it is on). Only technical state: no site, no device names.
    fn log_session(&mut self, frame: &Frame, now: Instant) {
        if !self.hk.slog.due(now) {
            return;
        }
        let ctl = |id: &str| self.out.status.camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == id)).map(|c| c.value);
        let rec = json!({
            "cam": { "fps": self.cam.fps_ema, "mean": frame.mean_fraction(), "sat": frame.saturated_fraction(), "w": frame.width, "h": frame.height, "exposure_us": ctl(CTRL_EXPOSURE_US), "gain": ctl("gain") },
            // which path read the frame (true: the camera thread; false: the engine thread), so a bug report shows it
            "camera_thread": self.cam.camera.threaded(),
            "sun": self.out.status.sun.as_ref().map(|s| json!({ "x": s.pos.x, "y": s.pos.y, "r": s.radius, "partial": s.partial, "fit_rms": s.fit_rms })),
            "track": self.out.status.tracking.as_ref().map(|t| json!({ "mode": t.mode, "x": t.x, "y": t.y, "lost": t.lost })),
            // the tracker's own position and radius (what the guider is fed), and where the guider wants it: kept while a recording runs
            "tracker": self.sun.tracker.as_ref().map(|t| { let p = t.position(); json!({ "x": p.pos.x, "y": p.pos.y, "r": p.radius }) }),
            "guide": { "state": match &self.guide.state { GuideState::Off => "off", GuideState::Calibrating(_) => "calibrating", GuideState::Guiding(_) => "guiding" }, "error_px": self.out.status.guiding.error_px, "target": self.out.status.guiding.target },
            "mount": self.out.status.mount.as_ref().map(|m| json!({ "tracking": m.tracking, "slewing": m.slewing })),
            "capture": self.out.status.capture.state,
            "mem": self.out.status.memory,
            // for the post-mortem of an eclipse: what we believed, the Moon model, the darkness rule and the mode
            "eclipse": self.out.status.eclipse, "occluder": self.out.status.occluder, "dark": self.sun.dark_now, "eclipse_mode": self.eclipse.mode,
        });
        self.hk.slog.write(now, rec, frame);
        // a full frame at the key moments of an eclipse and every 90 s (at most 24), with a note of what the software knew
        if self.out.status.eclipse.is_some() && self.eclipse.trace && self.hk.slog.enabled() {
            let why = self.eclipse.keyframe_due.take().or_else(|| if self.eclipse.last_keyframe.map_or(true, |t| t.elapsed() >= Duration::from_secs(90)) { Some("every 90 s") } else { None });
            if let Some(why) = why {
                if self.eclipse.keyframes < 24 {
                    self.eclipse.last_keyframe = Some(now);
                    if self.save_frame_note(frame, "eclipse", why).is_some() {
                        self.eclipse.keyframes += 1;
                        self.refresh_eclipse_settings();
                    }
                }
            }
        }
        if let Some(e) = self.hk.slog.error.take() {
            self.event("session_log_stopped", json!({ "why": e }));
            self.remember_session_log(None);
            self.out.status.error = Some(crate::msg::keyed("error.the_session_log_stopped_was_the", &[("e", e.to_string())]));
        }
        if self.hk.slog.capped {
            self.hk.slog.capped = false;
            self.remember_session_log(None);
            self.out.status.error = Some(crate::msg::keyed("error.session_log_stopped_it_reached_its", &[]));
        }
    }

    // ------------------------------------------------------------------- jobs

    /// The short tag of a camera or an optical setup (`scope` "camera" or "setup"), stable once given: kept in the settings file (key `tags`),
    /// with `-2`, `-3` when another name has the same one. Edit the file to rename a tag.
    fn tag(&self, scope: &str, full: &str, base: &str) -> String {
        let base = if base.is_empty() { scope } else { base };
        let file = self.storage.config_file();
        let mut tags = crate::config::read(file).get("tags").and_then(|v| v.as_object().cloned()).unwrap_or_default();
        let mut book = tags.get(scope).and_then(|v| v.as_object().cloned()).unwrap_or_default();
        let (tag, changed) = crate::layout::assign(&mut book, full, base);
        if changed {
            tags.insert(scope.into(), Value::Object(book));
            let _ = crate::config::set(file, "tags", Value::Object(tags));
        }
        tag
    }

    /// What the profile images, as a folder word: `sun_ha`, `sun_white`, `moon`, the planet last gone to (`saturn`) or `planet`, `other`.
    fn target_slug(&self) -> String {
        match self.profile {
            Profile::Planet => self.goto.planet_target.map_or("planet".to_string(), |b| crate::layout::slug(b.name(), 20).to_lowercase()),
            // profile `other` is the deep-sky one: the folder is named for the target the last Go to named (ADR 0031: a name, never a time)
            Profile::DeepSky | Profile::Other => self.goto_name().map(|n| crate::layout::slug(&n, 24)).filter(|n| !n.is_empty()).unwrap_or_else(|| "other".to_string()),
            p => p.as_str().to_string(),
        }
    }

    /// Where a new recording or calibration frame goes (ADR 0024): a recording in `<date>/<target>_<camera>_<setup>/`, a dark or flat in the
    /// camera's library `calibration/<camera>/darks|flats/` with the settings in its name. The path is without extension.
    fn new_stem(&self, kind: &str, name: Option<&str>) -> PathBuf {
        self.new_stem_f(kind, name, None)
    }

    /// `new_stem` for a recording through a chosen filter: the filter is in the file name after the time (ADR 0042).
    fn new_stem_f(&self, kind: &str, name: Option<&str>, filter: Option<&str>) -> PathBuf {
        let (date, time) = crate::layout::local_stamp_now(); // local time, no Z (ADR 0031)
        let suffix = name.map(sanitize).filter(|n| !n.is_empty()).map(|n| format!("_{n}")).unwrap_or_default();
        let cam_tag = self.out.status.camera.as_ref().map(|c| self.tag("camera", &c.name, &crate::layout::camera_tag_base(&c.name)));
        let setup_tag = self.out.status.optics.setup.active.as_ref().map(|s| self.tag("setup", s, &crate::layout::slug(s, 24)));
        if let (Some(ct), Some(key)) = (&cam_tag, self.cal_key()) {
            let sensor = self.out.status.roi.as_ref().map(|r| (r.sensor_width, r.sensor_height));
            let lib = |sub: &str, file: &dyn Fn(&str) -> String| {
                let dir = self.data_dir().join("calibration").join(ct).join(sub);
                let t = crate::layout::free_time(&dir, &time, |t| format!("{}{suffix}", file(t)));
                dir.join(format!("{}{suffix}", file(&t)))
            };
            match kind {
                "dark" => return lib("darks", &|t| crate::layout::dark_name(&key, sensor, &date, t)),
                "flat" => return lib("flats", &|t| crate::layout::flat_name(&key, setup_tag.as_deref(), sensor, &date, t)),
                _ => {}
            }
        }
        let folder = crate::layout::session_folder(&self.target_slug(), cam_tag.as_deref().unwrap_or("camera"), setup_tag.as_deref());
        let dir = self.data_dir().join(date).join(folder);
        let time = crate::layout::free_time(&dir, &time, |t| crate::layout::recording_stem(kind, t, filter, &suffix));
        dir.join(crate::layout::recording_stem(kind, &time, filter, &suffix))
    }

    fn sidecar(&self, kind: &str, extra: Value) -> Value {
        self.sidecar_for(kind, extra, None)
    }

    /// The filter wheel as a note: name, slot and slots (`None` without a wheel).
    pub(super) fn wheel_note(&self) -> Option<Value> {
        self.wheel.wheel.as_ref().map(|w| json!({ "name": w.dev.name(), "slot": w.position, "slots": w.dev.slots() }))
    }

    /// The note beside a recording. A burst gives the filter and wheel it began with (`at_start`): written at the end, they would be lost when the wheel
    /// dropped before it (an interrupted recording said `filter: null` although the wheel was on L, issue #1300).
    fn sidecar_for(&self, kind: &str, extra: Value, at_start: Option<&WheelAtStart>) -> Value {
        let cam = self.out.status.camera.as_ref();
        let (sensor_temp_c, set_temp_c) = self.sensor_temps();
        let filter = at_start.and_then(|a| a.filter.clone()).or_else(|| self.current_filter());
        let wheel = at_start.and_then(|a| a.wheel.clone()).or_else(|| self.wheel_note());
        json!({
            "sensor_temp_c": sensor_temp_c,
            "cooler_target_c": set_temp_c,
            "kind": kind,
            "written_utc": chrono::Utc::now().to_rfc3339(),
            "calibration_key": self.cal_key(),
            "filter": filter,
            "filter_wheel": wheel,
            "rotator": self.rotator_note(),
            "camera": cam.map(|c| &c.name),
            "controls": cam.map(|c| c.controls.iter().map(|c| (c.id.clone(), c.value)).collect::<std::collections::BTreeMap<_, _>>()),
            "mount": self.mnt.mount.info(),
            "mount_tracking": self.mnt.tracking,
            "focuser": self.focus.focuser.as_ref().map(|f| json!({ "name": f.dev.name(), "position": f.state.position, "temperature_c": f.state.temperature_c })),
            "tracking": self.out.status.tracking,
            // the supply when this was written: a recording damaged by a weak supply can be explained by it (the event log has the times)
            "power": json!({
                "undervoltage_now": self.out.status.power.pi.as_ref().map(|p| p.undervoltage_now),
                "undervoltage_episodes_since_start": self.out.status.power.undervoltage_events,
                "lowest_input_v_since_start": self.out.status.power.lowest_input_v,
                "battery_percent": self.out.status.power.battery.as_ref().map(|b| b.percent),
                "on_battery": self.out.status.power.battery.as_ref().map(|b| !b.on_ac && !b.charging),
            }),
            "details": extra,
        })
    }

    fn write_sidecar(&self, stem: &std::path::Path, v: &Value) {
        if let Some(dir) = stem.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(stem.with_extension("json"), serde_json::to_vec_pretty(v).unwrap_or_default());
    }

    /// What is in use now, as a setup would save it.
    fn current_use(&self) -> crate::setups::Current {
        let f = self.cal.flat.lock().unwrap();
        crate::setups::Current { optics: self.cam.optics.clone(), profile: self.profile.as_str().to_string(), flat: f.name.clone(), dark: f.dark_name.clone(), dark_exposure_us: f.dark_exposure_us, dark_gain: f.dark_gain }
    }

    /// Validates and installs the optics (the expected radius and the tracker follow), and saves them. `PUT /api/optics` and applying a setup both come here.
    fn set_optics(&mut self, o: OpticsSettings) -> Result<(), String> {
        crate::setups::check_optics(o.focal_length_mm, o.focal_multiplier, o.pixel_size_um, o.binning)?;
        self.cam.optics = o;
        self.sun.radius_samples.clear();
        self.sun.measured_radius = None;
        self.sun.disc_radius = None;
        crate::config::set(self.storage.config_file(), "optics", serde_json::to_value(&self.cam.optics).unwrap_or_default())?;
        Ok(())
    }

    /// Applies a named optical setup: the optics, the profile it comes with, and its flat and dark when they are named and still there.
    /// What could not be restored is reported, never fatal. Nothing moves and nothing starts.
    fn apply_setup(&mut self, name: &str) -> Reply {
        // the optics and the profile end up in the headers of the frames being written: not while capturing
        if !matches!(self.capture.job, Job::Idle) {
            return Err(crate::msg::keyed("error.stop_the_recording_first_applying_a", &[]));
        }
        let setup = self.cam.setups.get(name)?.clone();
        let summary = |s: &Status| json!({ "profile": s.profile, "focal_length_mm": s.optics.focal_length_mm, "focal_multiplier": s.optics.focal_multiplier, "effective_focal_mm": s.optics.effective_focal_mm, "binning": s.optics.binning, "scale_arcsec_per_px": s.optics.scale_arcsec_per_px, "expected_radius_px": s.optics.expected_radius_px });
        self.refresh_optics();
        let before = summary(&self.out.status);
        self.set_optics(setup.optics())?;
        if let Some(p) = &setup.profile {
            if p != self.profile.as_str() {
                self.handle(Command::SetProfile { id: p.clone() })?;
            }
        }
        let mut not_restored = vec![];
        if let Some(rel) = &setup.flat {
            let fd = self.flat_dark_png_for(rel);
            let blocked = if matches!(self.capture.job, Job::Flats(_)) { Err(crate::msg::keyed("error.flats_are_being_captured", &[])) } else { load_flat(&self.storage, &self.cal.flat, rel, true, fd.as_deref()) };
            if let Err(e) = blocked {
                not_restored.push(json!({ "what": "flat", "name": rel, "reason": e }));
            }
        }
        if let Some(rel) = &setup.dark {
            let keep = { let f = self.cal.flat.lock().unwrap(); (f.dark_name.as_deref() == Some(rel.as_str())).then_some((f.dark_exposure_us, f.dark_gain)) };
            // the exposure and gain saved with the setup, else those of the dark already loaded
            let (exp, gain) = match (setup.dark_exposure_us, setup.dark_gain) { (None, None) => keep.unwrap_or((None, None)), saved => saved };
            let blocked = if matches!(self.capture.job, Job::Darks(_)) { Err(crate::msg::keyed("error.darks_are_being_captured", &[])) } else { load_dark(&self.storage, &self.cal.flat, rel, true, exp, gain) };
            if let Err(e) = blocked {
                not_restored.push(json!({ "what": "dark", "name": rel, "reason": e }));
            }
        }
        if setup.flat.is_some() || setup.dark.is_some() {
            self.save_flat_choice();
        }
        self.cam.setups.active = Some(setup.name.clone());
        if let Err(e) = self.cam.setups.persist(self.storage.config_file()) {
            not_restored.push(json!({ "what": "active setup", "name": setup.name, "reason": e }));
        }
        self.refresh_optics();
        self.refresh_guide_status();
        self.event("optics_setup_applied", json!({ "name": setup.name, "profile": self.profile.as_str(), "not_restored": not_restored }));
        Ok(json!({ "applied": setup.name, "before": before, "after": summary(&self.out.status), "not_restored": not_restored }))
    }

}

/// Free memory in MB (Linux, Windows), for sizing the capture buffer.
#[cfg(any(windows, target_os = "macos"))]
fn mem_available_mb() -> Option<u64> { crate::platform::memory::available_mb() }
#[cfg(not(any(windows, target_os = "macos")))]
fn mem_available_mb() -> Option<u64> {
    let t = std::fs::read_to_string("/proc/meminfo").ok()?;
    let kb: u64 = t.lines().find(|l| l.starts_with("MemAvailable:"))?.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb / 1024)
}


fn memory_state() -> serde_json::Value {
    let kb = |t: &str, key: &str| t.lines().find(|l| l.starts_with(key)).and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok());
    let info = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let psi = std::fs::read_to_string("/proc/pressure/memory").unwrap_or_default();
    let avg10 = |kind: &str| psi.lines().find(|l| l.starts_with(kind)).and_then(|l| l.split_whitespace().find_map(|w| w.strip_prefix("avg10=")?.parse::<f64>().ok()));
    let vm = std::fs::read_to_string("/proc/vmstat").unwrap_or_default();
    let allocstall: u64 = vm.lines().filter(|l| l.starts_with("allocstall")).filter_map(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok()).sum();
    json!({ "dirty_mb": kb(&info, "Dirty:").map(|k| k / 1024), "writeback_mb": kb(&info, "Writeback:").map(|k| k / 1024),
            "psi_some_avg10": avg10("some"), "psi_full_avg10": avg10("full"), "allocstall": if vm.is_empty() { None } else { Some(allocstall) } })
}

fn rel(base: &std::path::Path, p: &std::path::Path) -> String {
    // the paths of the API are written with `/` on every system (`status.capture.last_file` is compared with what `/api/files` lists)
    p.strip_prefix(base).unwrap_or(p).to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/")
}

#[cfg(test)]
mod windows_address_rel {
    #[test]
    fn a_path_in_the_status_has_forward_slashes_on_every_system() {
        let base = std::path::Path::new("data");
        assert_eq!(super::rel(base, &base.join("2026-01-01").join("x.ser")), "2026-01-01/x.ser");
    }
}


// ---------------------------------------------------------------- after each burst: stacking from memory (ADR 0019)



impl Engine {

}


/// Whether the automatic send after connecting sends the Pi's site and time, and why: a mount that reported its own (`compared`) gets them only
/// when they differ; one that takes them but cannot report them (`None`: a Sky-Watcher board, which has no clock) always gets them.
fn auto_send_why(compared: Option<crate::sitetime::SiteTimeStatus>) -> Option<String> {
    match compared {
        Some(c) if c.ok => None,
        Some(c) => Some(c.why),
        None => Some("this mount cannot report its own, so they are sent without comparing".into()),
    }
}


fn unix_now_f64() -> f64 {
    skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// The Pi's local time minus UTC in minutes: what the mount is told as its time zone.
fn local_offset_minutes() -> i32 {
    chrono::Local::now().offset().local_minus_utc() / 60
}

/// The tracking rate that follows a target: solar for the Sun, lunar for the Moon, sidereal for a planet.
fn rate_of_body(b: Option<skyctl_tracking::bodies::Body>) -> TrackingRate {
    match b { None => TrackingRate::Solar, Some(skyctl_tracking::bodies::Body::Moon) => TrackingRate::Lunar, Some(_) => TrackingRate::Sidereal }
}

fn rate_word(r: TrackingRate) -> &'static str {
    match r { TrackingRate::Solar => "solar", TrackingRate::Lunar => "lunar", TrackingRate::Sidereal => "sidereal" }
}

/// Timing rules for the engine's tests (docs/project/development.md, "Flaky tests: the rules"). A test waits for a CONDITION with a deadline that is only
/// there to end a hung test; the deadline is multiplied by `test_slack()` so that a loaded CI runner or a laptop with two builds running does not fail it
/// (`SKYCTL_TEST_SLACK`, default 4). The wait returns the moment the condition holds, so a generous deadline costs nothing when it passes.
#[cfg(test)]
pub(crate) fn test_slack() -> f64 {
    std::env::var("SKYCTL_TEST_SLACK").ok().and_then(|v| v.parse::<f64>().ok()).filter(|v| *v >= 1.0).unwrap_or(4.0)
}

/// The tests that play on the wall clock (a calibration, a flip, a recording, a rehearsal) take their turn: at most two at a time, whatever the
/// number of test threads, so that on a small runner each one gets the CPU its simulated camera needs (about 25 frames a second). Hold the permit
/// for the whole test: `let _turn = crate::engine::real_time_turn().await;`.
/// The instant a scenario that depends on the Sun's place plays at: 2026-12-19 05:00 UTC, whatever the date and the time of day it is run (the Sun's
/// declination changes with the date and the sidereal time at the longitude with the hour, and a scenario that sets its site from the real clock met a
/// different sky each time it ran). `SKYCTL_TEST_SKY_SHIFT_H` moves it by that many hours (to prove the scenario does not depend on it).
#[cfg(test)]
pub(crate) const FIXED_SKY_UNIX: f64 = 1_797_656_400.0;

/// Gives the sky of a test (`SimSky`), its engine thread and the calling thread the clock of `FIXED_SKY_UNIX` (time then runs on from it). Call it before
/// the engine starts, on the thread of the test.
#[cfg(test)]
pub(crate) fn fix_the_sky_clock(sky: &SimSky) {
    let shift_h = std::env::var("SKYCTL_TEST_SKY_SHIFT_H").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    let real = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    let offset = FIXED_SKY_UNIX + shift_h * 3600.0 - real;
    sky.set_clock_offset_s(offset);
    skyctl_core::clock::set_thread_offset_s(offset);
}

#[cfg(test)]
pub(crate) async fn real_time_turn() -> tokio::sync::SemaphorePermit<'static> {
    static TURNS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
    TURNS.acquire().await.expect("the semaphore is never closed")
}











