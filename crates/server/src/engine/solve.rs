//! Plate solving in the engine: a Solve takes the picture on the screen, works out where it points, and says how far the mount is from that. The
//! user then decides: sync the mount to it, or sync and Go to something. Nothing moves by itself. The index files for the solver are downloaded in
//! the background (`solverdata.rs`), paused while a recording runs.

use super::*;
use crate::platesolve::{self, Solution};
use crate::solverdata::{self, SolverSettings};
use std::path::PathBuf;

pub(super) struct SolveJob {
    rx: Receiver<Result<Solution, String>>,
    /// The solver saw a colour mosaic added up in 2x2 blocks (pixels twice the size): its scale is divided by this to be the picture's.
    scale_divisor: f64,
    blind: bool,
    /// What the solver thread is doing now (which search), shown on the card.
    progress: Arc<std::sync::Mutex<String>>,
    /// When the picture being solved was taken: a saved exposure carries the solution only if it is this very picture.
    frame_at: std::time::SystemTime,
    started: Instant,
    /// Where the mount said it pointed when the picture was taken (equinox of date).
    mount_date: Option<(f64, f64)>,
    simulated: bool,
    /// What the solve was given (camera model, optical setup, scale range, kind of search): written into every `plate_solve` record of it.
    context: serde_json::Value,
    /// Set by Cancel: the solver thread kills the program and answers `platesolve::CANCELLED`.
    cancel: Arc<std::sync::atomic::AtomicBool>,
}

/// The last solution that can still be used to sync the mount.
pub(super) struct SolvedPosition {
    ra_date: f64,
    dec_date: f64,
    mount_date: Option<(f64, f64)>,
    at: Instant,
}

/// The plate solution of one picture, kept for as long as that picture can still be saved (a sync does not clear it): the saved FITS gets the
/// world coordinate system and a few lines saying what was measured and what the mount said.
pub(super) struct ExposureAstrometry {
    frame_at: std::time::SystemTime,
    wcs: Option<platesolve::Wcs>,
    mount_date: Option<(f64, f64)>,
    solved_date: (f64, f64),
    stars: Option<u32>,
    offset_arcmin: Option<f64>,
}

impl Engine {
    /// The WCS cards for `frame`, if it is the picture that was plate solved. The solver saw a colour mosaic added up in 2x2 blocks, so its pixels are
    /// twice the size of the saved file's: the reference pixel and the matrix are scaled to the file.
    pub(super) fn astrometry_wcs(&self, frame: &Frame) -> Option<skyctl_capture::FitsWcs> {
        let a = self.solve.exposure_astrometry.as_ref().filter(|a| a.frame_at == frame.captured_at)?;
        let w = a.wcs.as_ref()?;
        let f = if w.width > 0.0 { frame.width as f64 / w.width } else { 1.0 };
        Some(skyctl_capture::FitsWcs { crval: w.crval, crpix: ((w.crpix.0 - 0.5) * f + 0.5, (w.crpix.1 - 0.5) * f + 0.5), cd: [w.cd[0] / f, w.cd[1] / f, w.cd[2] / f, w.cd[3] / f] })
    }

    /// Lines for the FITS header saying what the sky says and what the mount said (the mount's reading is of date, the solution J2000).
    pub(super) fn astrometry_comments(&self, frame: &Frame) -> Vec<String> {
        let Some(a) = self.solve.exposure_astrometry.as_ref().filter(|a| a.frame_at == frame.captured_at) else { return vec![] };
        let hms = |h: f64| { let t = (h * 3600.0).round() as i64; format!("{}h{:02}m{:02}s", t / 3600, t % 3600 / 60, t % 60) };
        let dms = |d: f64| { let t = (d.abs() * 3600.0).round() as i64; format!("{}{}d{:02}m{:02}s", if d < 0.0 { "-" } else { "+" }, t / 3600, t % 3600 / 60, t % 60) };
        let mut v = vec![format!("plate solved by astrometry.net{}: centre {} {} (equinox of date)", a.stars.map(|n| format!(", {n} stars")).unwrap_or_default(), hms(a.solved_date.0), dms(a.solved_date.1))];
        if let Some((r, d)) = a.mount_date { v.push(format!("mount reported {} {} (of date)", hms(r), dms(d))); }
        if let Some(o) = a.offset_arcmin { v.push(format!("mount was {o:.1} arcmin from the solved position")); }
        if a.wcs.is_some() { v.push("WCS: tangent projection, J2000, from the plate solve of this picture".into()); }
        v
    }
}

/// A solution is good for this long: the mount must not have moved since, and the picture should be fresh.
/// What the solver is given before it gives up.
const SOLVE_LIMIT: Duration = Duration::from_secs(120);
const SOLUTION_VALID: Duration = Duration::from_secs(900);
/// The mount may differ this much (arcminutes) from where it was when the picture was taken (tracking at the wrong rate drifts a little).
const MOUNT_MOVED_ARCMIN: f64 = 3.0;

fn unix_now() -> f64 {
    skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

fn sep_arcmin(a: (f64, f64), b: (f64, f64)) -> f64 {
    skyctl_tracking::solar::angular_separation_deg(a.0, a.1, b.0, b.1) * 60.0
}

impl Engine {
    /// Where the index files go: next to the settings file, on the computer's own disk.
    fn solver_dir(&self) -> PathBuf {
        // next to the settings file; a bare file name has no folder, which means the working directory (made absolute so a log line or a status says where)
        let base = self.storage.config_file().parent().filter(|p| !p.as_os_str().is_empty()).map(|p| p.to_path_buf()).unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
        base.join("astrometry")
    }

    fn solver_dirs(&self) -> Vec<PathBuf> {
        let mut d = vec![self.solver_dir()];
        d.extend(solverdata::system_dirs());
        d
    }

    pub(super) fn simulated_camera(&self) -> bool {
        self.out.status.camera.as_ref().map(|c| c.driver.as_str()) == Some("simulator")
    }

    /// The height of the sensor in mm: the open camera's own, else the setting.
    fn sensor_height_mm(&self) -> f64 {
        let cam_h = self.out.status.roi.as_ref().map(|r| r.sensor_height as f64).or_else(|| self.out.status.camera.as_ref().map(|c| c.height as f64));
        match (cam_h, self.out.status.optics.pixel_size_um) {
            (Some(h), Some(px)) if h > 0.0 && px > 0.0 => h * px / 1000.0,
            _ => self.solve.settings.sensor_height_mm,
        }
    }

    fn solver_plan(&self) -> solverdata::Plan {
        let s = &self.solve.settings;
        solverdata::plan(solverdata::field_arcmin(s.max_focal_length_mm, self.sensor_height_mm()), (s.max_storage_gb * 1e9) as u64)
    }

    /// The height of the picture on the screen in arcminutes, when the optical setup gives a scale.
    fn picture_field_arcmin(&self) -> Option<f64> {
        let (scale, h) = (self.out.status.optics.scale_arcsec_per_px?, self.cam.last_frame.as_ref()?.height as f64);
        Some(scale * h / 60.0)
    }

    /// Reads the settings saved in the settings file and, if a download was wanted when the program stopped, goes on with it.
    pub(super) fn load_solver_settings(&mut self) {
        let cfg = crate::config::read(self.storage.config_file());
        self.solve.settings = cfg.get("solver").and_then(|v| serde_json::from_value::<SolverSettings>(v.clone()).ok()).unwrap_or_default().clamped();
        self.solve.program = platesolve::find_solver(cfg.get("solver_path").and_then(|v| v.as_str()));
        if cfg.get("solver_download").and_then(|v| v.as_bool()).unwrap_or(false) && self.solve.program.is_some() {
            let _ = self.cmd_solver_download("start");
        }
    }

    /// What `status.solver` says. The files on disk are counted at most every few seconds (they change under a download); the rest is cheap and
    /// recomputed every time, since the camera, the optical setup and the profile change what "ready" means.
    pub(super) fn refresh_solver_status(&mut self, force: bool) {
        if force || self.solve.refresh.map_or(true, |t| t.elapsed() >= Duration::from_secs(3)) {
            self.solve.refresh = Some(self.now());
            self.solve.installed = solverdata::installed(&self.solver_dirs());
            if self.solve.program.is_none() {
                self.solve.program = platesolve::find_solver(crate::config::read(self.storage.config_file()).get("solver_path").and_then(|v| v.as_str()));
            }
        }
        let installed = self.solve.installed.clone();
        let field = self.picture_field_arcmin();
        let simulated = self.simulated_camera();
        let reason = if simulated { None } else if self.solve.program.is_none() {
            Some(if cfg!(windows) { crate::msg::render("error.the_solver_is_not_on_windows", &[]) } else if cfg!(target_os = "macos") { crate::msg::render("error.the_solver_is_not_on_macos", &[]) } else { "Plate solving needs the astrometry.net program: sudo apt install astrometry.net".to_string() })
        } else if installed.is_empty() {
            Some("No index files are installed: choose your longest focal length and storage in More, Plate solving, and download them".to_string())
        } else if field.is_some_and(|f| !solverdata::covers(&installed, f)) {
            Some(format!("No index files for a picture {:.0}′ high are installed: More, Plate solving", field.unwrap_or(0.0)))
        } else { None };
        let plan = self.solver_plan();
        self.out.status.solver = SolverStatus {
            program: self.solve.program.is_some(),
            settings: self.solve.settings.clone(),
            plan,
            installed,
            field_arcmin: field,
            ready: reason.is_none(),
            reason,
            download: self.solve.dl.state(),
            dir: self.solver_dir().display().to_string(),
        };
    }

    /// Pauses the download while a recording runs (the disk and the network belong to the recording).
    /// Cancel: the solver thread stops the program, removes its files and answers "cancelled"; `step_solve` then shows that on the card.
    pub(super) fn cmd_solve_cancel(&mut self) -> Reply {
        let job = self.solve.job.as_ref().ok_or("no solve is running")?;
        job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        Ok(json!({}))
    }

    /// No solve is running and none has been made: the answer of a solve still running is dropped with its job.
    pub(super) fn forget_solve(&mut self) {
        if let Some(job) = self.solve.job.take() { job.cancel.store(true, std::sync::atomic::Ordering::Relaxed); }
        self.solve.last = None;
        self.solve.exposure_astrometry = None;
        self.out.status.solve = None;
    }

    pub(super) fn step_solver_data(&mut self) {
        let recording = matches!(self.capture.job, Job::Capture(_) | Job::Darks(_) | Job::Flats(_) | Job::Prominence(_));
        self.solve.dl.set_paused(recording);
        let was = self.out.status.solver.download.clone();
        let now = self.solve.dl.state();
        if was != now && (was.running != now.running || was.paused != now.paused || was.files_done != now.files_done || was.error != now.error) {
            if was.running && !now.running {
                if now.finished { let _ = crate::config::set(self.storage.config_file(), "solver_download", json!(false)); self.event("solver_data", json!({ "finished": true, "files": now.files_done })); }
                else if let Some(e) = &now.error { self.event("solver_data", json!({ "error": e })); }
            }
            self.refresh_solver_status(true);
            self.publish();
        }
    }

    pub(super) fn cmd_solver_settings(&mut self, s: SolverSettings) -> Reply {
        let s = s.clamped();
        crate::config::set(self.storage.config_file(), "solver", serde_json::to_value(&s).unwrap_or_default())?;
        self.solve.settings = s;
        self.refresh_solver_status(true);
        self.publish();
        Ok(json!({ "plan": self.out.status.solver.plan }))
    }

    pub(super) fn cmd_solver_download(&mut self, action: &str) -> Reply {
        match action {
            "start" => {
                let plan = self.solver_plan();
                let dir = self.solver_dir();
                platesolve_config(&dir, &solverdata::system_dirs())?;
                if self.solve.program.is_none() { return Err(crate::msg::keyed(if cfg!(windows) { "error.the_solver_is_not_on_windows" } else if cfg!(target_os = "macos") { "error.the_solver_is_not_on_macos" } else { "error.the_solver_is_not_installed_sudo" }, &[])); }
                self.solve.dl.start(&dir, &plan.series, solverdata::BASE_URL, &solverdata::system_dirs());
                let _ = crate::config::set(self.storage.config_file(), "solver_download", json!(true));
                self.event("solver_data", json!({ "started": true, "series": plan.series, "bytes": plan.bytes }));
            }
            "stop" => {
                self.solve.dl.stop();
                let _ = crate::config::set(self.storage.config_file(), "solver_download", json!(false));
                self.event("solver_data", json!({ "stopped": true }));
            }
            other => return Err(crate::msg::keyed("error.unknown_action_use_start_or_stop", &[("other", other.to_string())])),
        }
        self.refresh_solver_status(true);
        self.publish();
        Ok(json!({ "download": self.solve.dl.state() }))
    }

    /// The scale range handed to the solver, in the pixels of the picture it is given (a colour mosaic is halved, so its pixels are twice the size):
    /// from the optical setup (focal length, pixel size, binning) and from the scale a plate solve measured, when the two differ both are covered.
    /// None when the optics are not known: no scale range.
    fn solve_scale_range(&self, halved: bool) -> Option<(f64, f64)> {
        let o = &self.out.status.optics;
        let k = if halved { 2.0 } else { 1.0 };
        let scales: Vec<f64> = [o.scale_arcsec_per_px, o.measured_scale_arcsec_px].into_iter().flatten().map(|s| s * k).collect();
        platesolve::scale_range(&scales)
    }

    /// What a solve was given, for the `plate_solve` records: the camera's model (never its serial number), the optical setup's name, the scale range
    /// handed to the solver (arcseconds per pixel of the picture it saw) and the kind of search. No place, no serial number.
    fn solve_context(&self, has_position: bool, scale: Option<(f64, f64)>, blind_asked: bool) -> serde_json::Value {
        let camera = self.out.status.camera.as_ref().map(|c| model_only(&c.name));
        let search = if !has_position { "whole_sky" } else if scale.is_some() { "near_mount_then_whole_sky" } else { "near_mount_wider_then_whole_sky" };
        json!({ "camera": camera, "setup": self.out.status.optics.setup.active, "scale_low_arcsec_px": scale.map(|s| s.0), "scale_high_arcsec_px": scale.map(|s| s.1),
            "search": search, "blind_asked": blind_asked, "first_pass_seconds": (has_position && scale.is_some()).then(|| platesolve::NEAR_FIRST_PASS.as_secs()) })
    }

    /// Solves the picture on the screen in a thread of its own. The answer arrives in `step_solve`.
    pub(super) fn cmd_plate_solve(&mut self, blind: bool) -> Reply {
        if self.solve.job.is_some() { return Err(crate::msg::keyed("error.a_solve_is_already_running", &[])); }
        let frame = self.cam.last_frame.clone().ok_or("no picture yet: open the camera")?;
        let frame_at = frame.captured_at;
        let bayer = frame.bayer.is_some();
        let simulated = self.simulated_camera();
        let now = unix_now();
        let mount_date = self.mnt.mount.equatorial_ok();
        let hint = mount_date.map(|(r, d)| platesolve::date_to_j2000(r, d, now));
        let (tx, rx) = std::sync::mpsc::channel();
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let progress = Arc::new(std::sync::Mutex::new(String::new()));
        let mut scale_given = None;
        if simulated {
            // no solver and no stars: the answer is where the simulated sky says (a test hook) or where the mount says
            let truth = platesolve::sim_sky_at(self.polar_sim_picture_time(frame_at)).or(mount_date).ok_or("the simulated solve needs a mount: connect one")?;
            let (ra, dec) = platesolve::date_to_j2000(truth.0, truth.1, now);
            let sol = Solution { ra_j2000_hours: ra, dec_j2000_deg: dec, scale_arcsec_px: platesolve::sim_scale().or(self.out.status.optics.scale_arcsec_per_px), rotation_deg: Some(0.0), stars: Some(25), index: None, wcs: crate::polar::simulated_wcs((ra, dec), (frame.width as f64, frame.height as f64), platesolve::sim_scale().or(self.out.status.optics.scale_arcsec_per_px)) };
            let delay = platesolve::sim_delay();
            if crate::polar::take_sim_solve_failure() { let _ = tx.send(Err("no stars matched the index (a simulated failure)".to_string())); }
            else if delay.is_zero() { let _ = tx.send(Ok(sol)); } else {
                let cancel = cancel.clone();
                std::thread::spawn(move || { let _ = tx.send(if platesolve::sim_wait(delay, &cancel) { Err(platesolve::CANCELLED.into()) } else { Ok(sol) }); });
            }
        } else {
            let solver = self.solve.program.clone().ok_or_else(|| if cfg!(windows) { crate::msg::keyed("error.the_solver_is_not_on_windows", &[]) } else if cfg!(target_os = "macos") { crate::msg::keyed("error.the_solver_is_not_on_macos", &[]) } else { "Plate solving needs the astrometry.net program: sudo apt install astrometry.net".to_string() })?;
            let installed = solverdata::installed(&self.solver_dirs());
            if installed.is_empty() { return Err(crate::msg::keyed("error.no_index_files_are_installed_choose", &[])); }
            let field = if blind { None } else { self.picture_field_arcmin() };
            if let Some(f) = field { if !solverdata::covers(&installed, f) { return Err(crate::msg::keyed("error.no_index_files_for_a_picture", &[("f", format!("{:.0}", f))])); } }
            // blind: no scale hint, the solver finds it (it takes longer, and only the picture sizes the installed index files cover will solve)
            let scale = if blind { None } else { self.solve_scale_range(bayer) };
            scale_given = scale;
            let dir = self.solver_dir();
            let config = platesolve_config(&dir, &solverdata::system_dirs())?;
            let req = platesolve::Request { hint, scale_range: scale, radius_deg: 5.0, timeout: SOLVE_LIMIT, config: Some(config), progress: Some(progress.clone()), position_synced: self.position_synced_is_near(mount_date) };
            let work = dir.join("work");
            std::thread::Builder::new().name("plate-solve".into()).spawn({ let cancel = cancel.clone(); move || { let _ = tx.send(platesolve::solve(&solver, &frame, &req, &work, &cancel)); } }).map_err(|e| format!("cannot start the solver: {e}"))?;
        }
        let context = self.solve_context(hint.is_some(), scale_given, blind);
        self.solve.job = Some(SolveJob { rx, scale_divisor: if !simulated && bayer { 2.0 } else { 1.0 }, blind, progress, frame_at, started: self.now(), mount_date, simulated, context: context.clone(), cancel });
        self.out.status.solve = Some(SolveStatus { message_key: None, message_params: None, phase: "solving", message: crate::msg::keyed("solve.solving", &[]), at_unix: now, seconds: Some(0.0), limit_seconds: Some(SOLVE_LIMIT.as_secs() as u32), stars: None, ra_hours: None, dec_deg: None, ra_j2000_hours: None, dec_j2000_deg: None, offset_arcmin: None, rotation_deg: None, scale_arcsec_px: None, synced: false, simulated });
        self.solve.last = None;
        self.solve.exposure_astrometry = None;
        self.event("plate_solve", with_context(json!({ "started": true, "simulated": simulated, "mount_date": mount_date }), &context, None));
        self.publish();
        // allowed in Video mode (the API refuses nothing for the screen's sake), but the answer says what to expect
        // a field under about 10 arcminutes rarely solves (the multiplier is the usual cause): said before the answer comes
        let small = self.picture_field_arcmin().and_then(platesolve::small_field_warning);
        let mut reply = json!({});
        if !self.cam.manual_exposure { reply["warning"] = json!("Video mode: the picture is a short exposure that rarely shows enough stars to solve. Use Still and Expose first."); }
        if let Some(w) = small { reply["field_warning"] = json!(w); }
        Ok(reply)
    }

    pub(super) fn step_solve(&mut self) {
        let Some(job) = self.solve.job.as_ref() else { return };
        let res = match job.rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => {
                // the seconds on the card: counted here, so every viewer sees the server's clock
                let secs = job.started.elapsed().as_secs_f64().floor();
                let doing = job.progress.lock().unwrap_or_else(|e| e.into_inner()).clone();
                if let Some(st) = self.out.status.solve.as_mut().filter(|st| st.phase == "solving" && (st.seconds != Some(secs) || (!doing.is_empty() && st.message != doing))) {
                    st.seconds = Some(secs);
                    if !doing.is_empty() { st.message = doing; }
                    self.publish();
                }
                return;
            }
            Err(TryRecvError::Disconnected) => Err(crate::msg::keyed("error.the_solver_stopped_without_an_answer", &[])),
        };
        let job = self.solve.job.take().unwrap();
        let (now, seconds) = (unix_now(), job.started.elapsed().as_secs_f64());
        match res {
            Ok(sol) => {
                // the scale of the picture itself (a colour mosaic was solved in 2x2 blocks: its pixels were twice as big)
                let true_scale = sol.scale_arcsec_px.map(|s| s / job.scale_divisor);
                if let Some(s) = true_scale.filter(|s| (0.02..120.0).contains(s)) {
                    // kept per sensor pixel, so it stays true when the binning changes: it is what the optical setup is compared with
                    self.solve.measured_scale = Some(s / self.out.status.optics.binning.max(1) as f64);
                    self.refresh_optics();
                }
                let (ra, dec) = platesolve::j2000_to_date(sol.ra_j2000_hours, sol.dec_j2000_deg, now);
                let offset = job.mount_date.map(|m| platesolve::offset_arcmin(m, (sol.ra_j2000_hours, sol.dec_j2000_deg), now));
                // the same comparison if the mount reads J2000: written down so the mount's epoch can be told from a few solves
                let offset_if_j2000 = job.mount_date.map(|m| sep_arcmin(m, (sol.ra_j2000_hours, sol.dec_j2000_deg)));
                let last_search = crate::msg::lookup(&job.progress.lock().unwrap_or_else(|e| e.into_inner())).map(|(k, _)| k).unwrap_or_default();
                self.event("plate_solve", with_context(json!({ "solved": true, "seconds": (seconds * 10.0).round() / 10.0, "stars": sol.stars, "index": sol.index, "ra_hours": ra, "dec_deg": dec,
                    "ra_j2000_hours": sol.ra_j2000_hours, "dec_j2000_deg": sol.dec_j2000_deg, "mount_date": job.mount_date,
                    "offset_arcmin": offset, "offset_arcmin_if_mount_is_j2000": offset_if_j2000, "rotation_deg": sol.rotation_deg, "scale_arcsec_px": true_scale, "blind": job.blind, "simulated": job.simulated }), &job.context, Some(&last_search)));
                self.solve.last = Some(SolvedPosition { ra_date: ra, dec_date: dec, mount_date: job.mount_date, at: self.now() });
                self.solve.exposure_astrometry = Some(ExposureAstrometry { frame_at: job.frame_at, wcs: sol.wcs.clone(), mount_date: job.mount_date, solved_date: (ra, dec), stars: sol.stars, offset_arcmin: offset });
                let message = platesolve::solved_message(seconds, offset);
                self.out.status.solve = Some(SolveStatus { message_key: None, message_params: None, phase: "solved", message, at_unix: now, seconds: Some(seconds), limit_seconds: None, stars: sol.stars, ra_hours: Some(ra), dec_deg: Some(dec), ra_j2000_hours: Some(sol.ra_j2000_hours), dec_j2000_deg: Some(sol.dec_j2000_deg),
                    offset_arcmin: offset, rotation_deg: sol.rotation_deg, scale_arcsec_px: true_scale, synced: false, simulated: job.simulated });
            }
            Err(e) if e == platesolve::CANCELLED => {
                self.event("plate_solve", json!({ "cancelled": true, "seconds": (seconds * 10.0).round() / 10.0, "simulated": job.simulated }));
                self.out.status.solve = Some(SolveStatus { message_key: None, message_params: None, phase: "cancelled", message: crate::msg::keyed("solve.cancelled", &[]), at_unix: now, seconds: Some(seconds), limit_seconds: None, stars: None, ra_hours: None, dec_deg: None, ra_j2000_hours: None, dec_j2000_deg: None, offset_arcmin: None, rotation_deg: None, scale_arcsec_px: None, synced: false, simulated: job.simulated });
            }
            Err(e) => {
                let last_search = crate::msg::lookup(&job.progress.lock().unwrap_or_else(|e| e.into_inner())).map(|(k, _)| k).unwrap_or_default();
                self.event("plate_solve", with_context(json!({ "solved": false, "seconds": (seconds * 10.0).round() / 10.0, "error": e }), &job.context, Some(&last_search)));
                self.out.status.solve = Some(SolveStatus { message_key: None, message_params: None, phase: "failed", message: e, at_unix: now, seconds: Some(seconds), limit_seconds: None, stars: None, ra_hours: None, dec_deg: None, ra_j2000_hours: None, dec_j2000_deg: None, offset_arcmin: None, rotation_deg: None, scale_arcsec_px: None, synced: false, simulated: job.simulated });
            }
        }
        self.polar_on_solved(job.frame_at); // the polar alignment run takes its answer
        self.publish();
    }

    /// Whether the mount was synced in this connection and is still within 10 degrees of where it was synced: its position is then probably right.
    pub(super) fn position_synced_is_near(&self, now_pos: Option<(f64, f64)>) -> bool {
        match (self.mnt.position_synced_at, now_pos) {
            (Some(a), Some(b)) => sep_arcmin(a, b) < 600.0,
            _ => false,
        }
    }

    /// Tells the mount where it really points (the solved centre of the picture), and with `goto` then sends it to that target. The user chose both.
    pub(super) fn cmd_solve_sync(&mut self, goto: Option<String>, allow_unsynced_clock: bool) -> Reply {
        self.require_not_parked()?;
        let can = self.mnt.mount.can_sync().ok_or("no mount connected")?;
        if !can { return Err(crate::msg::keyed("error.this_mount_s_driver_cannot_sync", &[])); }
        if self.goto.state.is_some() || self.flip.state.is_some() || self.mnt.state.slewing == Some(true) || self.now() < self.pad.manual_slew_until {
            return Err(crate::msg::keyed("error.the_mount_is_moving_sync_when", &[]));
        }
        let sol = self.solve.last.as_ref().ok_or("solve the picture first")?;
        if sol.at.elapsed() > SOLUTION_VALID { return Err(crate::msg::keyed("error.the_solution_is_too_old_solve", &[])); }
        let (ra, dec, then) = (sol.ra_date, sol.dec_date, sol.mount_date);
        let site = self.site_time.site.ok_or("set your site first: Settings > Site and clock (latitude and longitude)")?;
        self.check_ntp_now();
        if self.site_time.ntp_sync == Some(false) && !allow_unsynced_clock {
            return Err(crate::msg::keyed("error.the_pi_s_clock_is_not", &[]));
        }
        let now = unix_now();
        // the mount has not been moved since the picture was taken
        let mut m = self.mnt.mount.port().ok_or("no mount connected")?;
        let before = m.equatorial().ok().flatten();
        if let (Some(b), Some(t)) = (before, then) {
            if sep_arcmin(b, t) > MOUNT_MOVED_ARCMIN { return Err(crate::msg::keyed("error.the_mount_has_moved_since_the", &[])); }
        }
        let lst = skyctl_tracking::solar::local_sidereal_hours(now, site.longitude);
        let ha_now = hour_angle_wrapped(lst, ra);
        if let Some(r) = self.mnt.sync_ha_ref {
            if crossed_meridian(r, ha_now) {
                return Err(format!("the mount has tracked across the meridian since it was positioned (hour angle {r:+.2} h then, {ha_now:+.2} h now): its pier side may not fit this part of the sky. Do a Go to first (it chooses the side), solve again, then sync"));
            }
        }
        let st = SiteTime { latitude_deg: site.latitude, longitude_east_deg: site.longitude, unix_secs: now as i64, utc_offset_minutes: chrono::Local::now().offset().local_minus_utc() / 60 };
        let mut m = self.mnt.mount.port().ok_or("no mount connected")?;
        m.set_site_time(&st).map_err(s)?;
        self.site_time.sent = Some(st.unix_secs);
        let mut m = self.mnt.mount.port().ok_or("no mount connected")?;
        let before_arcmin = before.map(|b| sep_arcmin(b, (ra, dec)));
        m.sync_equatorial(ra, dec).map_err(s)?;
        self.synced_after_doubt();
        self.mnt.sync_ha_ref = Some(ha_now);
        self.mnt.position_synced_at = Some((ra, dec));
        // a sync changes the mount's own model: what was learned about its offsets no longer holds (the same rule as a Sync to a target)
        self.forget_pointing_offsets("plate_solve_sync");
        std::thread::sleep(Duration::from_millis(400));
        let after = self.mnt.mount.equatorial_ok().map(|a| sep_arcmin(a, (ra, dec)));
        self.event("mount_sync", json!({ "source": "plate_solve", "before_arcmin": before_arcmin, "after_arcmin": after, "ra_hours": ra, "dec_deg": dec }));
        self.notice("info", format!("The mount is synced to the solved position{}.", before_arcmin.map_or(String::new(), |b| if b >= 120.0 { format!(" (it was {:.1} degrees off)", b / 60.0) } else { format!(" (it was {b:.1}′ off)") })));
        if let Some(st) = self.out.status.solve.as_mut() {
            st.synced = true;
            st.message = crate::msg::keyed("solve.synced", &[("seconds", format!("{:.0}", st.seconds.unwrap_or(0.0)))]);
        }
        self.solve.last = None; // the mount's position changed: another solve before another sync
        self.publish();
        let mut out = json!({ "before_arcmin": before_arcmin, "after_arcmin": after });
        if let Some(target) = goto {
            match self.handle(Command::MountGoto { target: target.clone(), allow_unsynced_clock, allow_below_horizon: false }) {
                Ok(g) => out["goto"] = g,
                Err(e) => return Err(crate::msg::keyed("error.the_mount_is_synced_but_the", &[("target", target.to_string()), ("e", e.to_string())])),
            }
        }
        Ok(out)
    }
}

/// The camera's model: a name that tells two cameras of one model apart ends in " (...1234)", the last characters of a serial number, and that stays out.
fn model_only(name: &str) -> String {
    name.split(" (...").next().unwrap_or(name).trim().to_string()
}

/// A `plate_solve` record with what the solve was given (and, when it ended, which search it was in) added.
fn with_context(mut record: serde_json::Value, context: &serde_json::Value, last_search: Option<&str>) -> serde_json::Value {
    if let (Some(r), Some(c)) = (record.as_object_mut(), context.as_object()) {
        for (k, v) in c { r.insert(k.clone(), v.clone()); }
        if let Some(l) = last_search.filter(|l| !l.is_empty()) { r.insert("last_search".into(), json!(l)); }
    }
    record
}

fn platesolve_config(dir: &std::path::Path, extra: &[PathBuf]) -> Result<PathBuf, String> {
    solverdata::write_config(dir, extra).map_err(|e| format!("cannot write the solver's settings in {}: {e}", dir.display()))
}
