//! The second camera: the guide camera (ADR 0083, slice G3 of docs/project/deep-sky/guiding-sources.md).
//!
//! A `CameraPort` of its own (its own camera thread, driven only by the engine), a loop of short exposures, the last picture for `/guide.jpg` and the
//! status block `status.guide_camera` (absent while no guide camera is open). Guide frames take ONE path: they are encoded for the guide picture and
//! dropped. They never reach the tracker, the Sun model, the recorder, the stacker, the live view or `last_frame` (`on_guide_frame` is the only
//! place that sees them, and it calls none of those). A guide camera that drops never stops a capture.
//!
//! Nothing here runs, writes a log line or changes the status while no guide camera is open and none is remembered.

use super::*;
use crate::simguidecam::SimGuideDriver;
use serde::{Deserialize, Serialize};
use skyctl_core::camera::CTRL_GAIN;

/// The identifiers of the guide port's camera threads start here, so that they never meet the main port's (a frame says which thread posted it).
const THREAD_ID_BASE: u64 = 1 << 32;
const EXPOSURE_RANGE_S: (f64, f64) = (0.1, 10.0);
const FOCAL_RANGE_MM: (f64, f64) = (10.0, 5000.0);
const PIXEL_RANGE_UM: (f64, f64) = (0.5, 30.0);

/// What is kept per guide camera (by driver and id): its settings and its guide optics.
#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct GuideCamSettings {
    pub exposure_s: Option<f64>,
    pub gain: Option<f64>,
    pub binning: Option<u32>,
    pub focal_mm: Option<f64>,
    pub pixel_um: Option<f64>,
}

/// What opening reads from the camera, on its thread.
struct GuideOpened {
    info: skyctl_core::CameraInfo,
    controls: Vec<skyctl_core::ControlDesc>,
    pixel_um: Option<f64>,
    size: Option<(u32, u32)>,
    pub(super) binning: u32,
    binning_modes: Vec<u32>,
}

pub(super) struct GuideOpen {
    driver: String,
    id: String,
    name: String,
    controls: Vec<skyctl_core::ControlDesc>,
    driver_pixel_um: Option<f64>,
    pub(super) binning: u32,
    binning_modes: Vec<u32>,
    size: Option<(u32, u32)>,
    settings: GuideCamSettings,
    frames: u64,
    last_frame_unix: Option<u64>,
    /// When the last frame came (or the camera was opened): no frame for twice the exposure and ten seconds is a camera that stopped answering.
    frame_wait: Instant,
}

pub(super) struct GuideCamUnit {
    pub(super) port: CameraPort,
    pub(super) sim: Arc<SimGuideDriver>,
    pub(super) open: Option<GuideOpen>,
    /// The camera this box has in the guide role (driver, id), kept in the settings file; `None` after a disconnection on purpose.
    remembered: Option<(String, String)>,
    /// Settings by `driver/id`.
    settings: serde_json::Map<String, Value>,
    /// A camera was lost and not found yet (the notice that it is back is told once).
    lost: bool,
    last_try: Instant,
    pub(super) started: Instant,
    jpeg_tx: watch::Sender<Option<Arc<Vec<u8>>>>,
    last_jpeg: Instant,
    /// The box read around the star (stage 7), when the person chose it.
    pub(super) sub: super::guide_subframe::SubframeUnit,
}

impl GuideCamUnit {
    pub(super) fn new(storage: &Storage, sim: SimSky, inbox: mpsc::Sender<Input>, handles: std::sync::Weak<()>, threaded: bool, jpeg_tx: watch::Sender<Option<Arc<Vec<u8>>>>) -> Self {
        let cfg = crate::config::read(storage.config_file());
        let g = cfg.get("guide_camera");
        let remembered = g.and_then(|g| g.get("startup")).and_then(|s| Some((s.get("driver")?.as_str()?.to_string(), s.get("id")?.as_str()?.to_string())));
        let settings = g.and_then(|g| g.get("settings")).and_then(|s| s.as_object().cloned()).unwrap_or_default();
        GuideCamUnit {
            port: if threaded { CameraPort::closed_threaded(inbox, handles).with_thread_id_base(THREAD_ID_BASE) } else { CameraPort::closed() },
            sim: Arc::new(SimGuideDriver::new(sim)),
            open: None, remembered, settings, lost: false,
            last_try: Instant::now() - Duration::from_secs(10), started: Instant::now(), jpeg_tx, last_jpeg: Instant::now() - Duration::from_secs(10), sub: Default::default(),
        }
    }
}

fn key_of(driver: &str, id: &str) -> String { format!("{driver}/{id}") }

impl Engine {
    /// Is this camera open as the guide camera (the main camera refuses it: one camera, one role)?
    pub(super) fn guide_camera_holds(&self, driver: &str, id: &str) -> bool {
        self.guide_cam.open.as_ref().is_some_and(|o| o.driver == driver && o.id == id)
    }

    fn main_holds(&self, driver: &str, id: &str) -> bool {
        self.out.status.camera.as_ref().is_some_and(|c| c.driver == driver && c.id == id)
    }

    /// Test hook (`sim-reset`): the settings kept per guide camera are forgotten, in memory and in the settings file.
    pub(super) fn forget_guide_camera_settings(&mut self) {
        self.guide_cam.settings.clear();
        self.save_guide_camera();
    }

    fn save_guide_camera(&self) {
        let startup = self.guide_cam.remembered.as_ref().map(|(d, i)| json!({ "driver": d, "id": i }));
        let _ = crate::config::set(self.storage.config_file(), "guide_camera", json!({ "startup": startup, "settings": self.guide_cam.settings }));
    }

    pub(super) fn cmd_guide_camera_list(&mut self) -> Reply {
        let mut list = vec![];
        for d in &self.cam.drivers {
            if d.name() == "simulator" { continue } // the main camera's simulated cameras show the Sun: they are not guide cameras
            match d.enumerate() { Ok(c) => list.extend(c), Err(e) => log::warn!("driver {}: {e}", d.name()) }
        }
        if let Ok(c) = skyctl_core::CameraDriver::enumerate(self.guide_cam.sim.as_ref()) { list.extend(c); }
        let out: Vec<Value> = list.into_iter().map(|c| {
            let role = if self.main_holds(&c.driver, &c.id) { Some("main") } else if self.guide_camera_holds(&c.driver, &c.id) { Some("guide") } else { None };
            json!({ "driver": c.driver, "id": c.id, "name": c.name, "in_use_as": role })
        }).collect();
        Ok(json!(out))
    }

    pub(super) fn cmd_guide_camera_connect(&mut self, driver: String, id: String) -> Reply {
        if !self.guide_cam.port.threaded() { return Err(crate::msg::keyed("error.guide_camera.needs_the_camera_thread", &[])); }
        self.open_guide_camera(&driver, &id)?;
        self.guide_cam.lost = false;
        self.guide_cam.remembered = Some((driver, id));
        self.save_guide_camera();
        Ok(json!({}))
    }

    pub(super) fn cmd_guide_camera_disconnect(&mut self) -> Reply {
        if self.guide_cam.open.is_none() && self.guide_cam.remembered.is_none() { return Ok(json!({})); }
        if self.star.active() { return Err(crate::msg::keyed("error.guide.disconnect_while_guiding", &[])); }
        self.close_guide_camera();
        self.guide_cam.remembered = None; // closing on purpose: not reopened by itself
        self.guide_cam.lost = false;
        self.save_guide_camera();
        self.event("guide_camera_disconnected", json!({}));
        Ok(json!({}))
    }

    fn close_guide_camera(&mut self) {
        self.guide_cam.port.close();
        self.guide_cam.open = None;
        self.guide_cam.sub = Default::default(); // the camera is closed: it reads what it reads when it is opened again
        self.out.status.guide_camera = None;
        self.refresh_star_status();
        self.guide_cam.jpeg_tx.send_replace(None);
    }

    pub(super) fn open_guide_camera(&mut self, driver: &str, id: &str) -> Result<(), String> {
        if self.main_holds(driver, id) { return Err(crate::msg::keyed("error.guide_camera.is_open_as_the_main_camera", &[])); }
        self.close_guide_camera();
        let d: Arc<dyn CameraDriver> = if driver == crate::simguidecam::DRIVER { self.guide_cam.sim.clone() } else { self.cam.drivers.iter().find(|d| d.name() == driver).ok_or(format!("unknown driver {driver}"))?.clone() };
        let saved: GuideCamSettings = self.guide_cam.settings.get(&key_of(driver, id)).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
        let (idc, sv) = (id.to_string(), saved.clone());
        let opened = self.guide_cam.port.open_with(move || {
            let mut cam = d.open(&idc).map_err(s)?;
            // put it where it was left (a refusal is not a failure: the camera keeps what it has)
            if let Some(e) = sv.exposure_s { let _ = cam.set_control(CTRL_EXPOSURE_US, e * 1e6); }
            if let Some(g) = sv.gain { let _ = cam.set_control(CTRL_GAIN, g); }
            if let Some(b) = sv.binning { let _ = cam.set_binning(b); }
            let controls = cam.controls().map_err(s)?;
            let o = GuideOpened { info: cam.info(), controls, pixel_um: cam.pixel_size_um(), size: cam.sensor_size(), binning: cam.binning(), binning_modes: cam.binning_modes() };
            Ok((cam, o))
        })?;
        let GuideOpened { info, controls, pixel_um, size, binning, binning_modes } = opened;
        log::info!("guide camera opened: {} ({})", info.name, info.driver);
        self.guide_cam.open = Some(GuideOpen {
            driver: info.driver, id: info.id, name: info.name, controls, driver_pixel_um: pixel_um, binning, binning_modes, size, settings: saved,
            frames: 0, last_frame_unix: None, frame_wait: self.now(),
        });
        self.event("guide_camera_connected", json!({ "driver": driver }));
        self.refresh_guide_status();
        self.star_camera_back();
        self.guide_camera_go();
        self.publish();
        Ok(())
    }

    pub(super) fn cmd_guide_camera_settings(&mut self, exposure_s: Option<f64>, gain: Option<f64>, binning: Option<u32>, focal_mm: Option<f64>, pixel_um: Option<f64>) -> Reply {
        if self.guide_cam.open.is_none() { return Err(crate::msg::keyed("error.guide_camera.not_open", &[])); }
        if [exposure_s, gain, focal_mm, pixel_um].iter().all(|v| v.is_none()) && binning.is_none() { return Err(crate::msg::keyed("error.guide_camera.nothing_to_set", &[])); }
        if binning.is_some() && self.star.active() { return Err(crate::msg::keyed("error.guide.binning_while_guiding", &[])); }
        let within = |v: Option<f64>, r: (f64, f64)| v.map_or(true, |v| v.is_finite() && v >= r.0 && v <= r.1);
        if !within(exposure_s, EXPOSURE_RANGE_S) { return Err(crate::msg::keyed("error.guide_camera.exposure_range", &[])); }
        if !within(focal_mm, FOCAL_RANGE_MM) { return Err(crate::msg::keyed("error.guide_camera.focal_length_range", &[])); }
        if !within(pixel_um, PIXEL_RANGE_UM) { return Err(crate::msg::keyed("error.guide_camera.pixel_size_range", &[])); }
        if gain.is_some_and(|g| !g.is_finite()) { return Err(crate::msg::keyed("error.guide_camera.gain_range", &[])); }
        if let Some(b) = binning {
            if !self.guide_cam.open.as_ref().is_some_and(|o| o.binning_modes.contains(&b)) { return Err(crate::msg::keyed("error.guide_camera.binning_not_offered", &[])); }
        }
        if let Some(e) = exposure_s { self.guide_cam.port.set_control(CTRL_EXPOSURE_US, e * 1e6).map_err(s)?; }
        if let Some(g) = gain { self.guide_cam.port.set_control(CTRL_GAIN, g).map_err(s)?; }
        if let Some(b) = binning { self.guide_cam.port.set_binning(b).map_err(s)?; }
        let controls = self.guide_cam.port.controls().map_err(s)?;
        let binning_now = self.guide_cam.port.binning();
        let o = self.guide_cam.open.as_mut().ok_or("no guide camera")?;
        o.controls = controls;
        if let Some(b) = binning_now { o.binning = b; }
        if exposure_s.is_some() { o.settings.exposure_s = exposure_s; }
        if gain.is_some() { o.settings.gain = gain; }
        if binning.is_some() { o.settings.binning = binning; }
        if focal_mm.is_some() { o.settings.focal_mm = focal_mm; }
        if pixel_um.is_some() { o.settings.pixel_um = pixel_um; }
        let (key, value) = (key_of(&o.driver, &o.id), serde_json::to_value(&o.settings).unwrap_or_default());
        self.guide_cam.settings.insert(key, value);
        self.save_guide_camera();
        self.refresh_guide_status();
        Ok(json!({}))
    }

    /// Test hook: the simulated guide camera drops as if unplugged.
    pub(super) fn cmd_sim_guide_camera_drop(&mut self) -> Reply {
        self.guide_cam.sim.drop_now();
        Ok(json!({}))
    }

    pub(super) fn guide_exposure_s(&self) -> f64 {
        self.guide_cam.open.as_ref().and_then(|o| o.controls.iter().find(|c| c.id == CTRL_EXPOSURE_US)).map_or(2.0, |c| c.value / 1e6)
    }

    /// With an off-axis guider the guide camera looks through the telescope: the active setup's focal length (with its reducer) is the guide
    /// focal length, whatever was entered for the camera. `Some(None)` is such a setup with no focal length yet.
    fn oag_focal(&self) -> Option<Option<f64>> {
        (self.cam.setups.active_setup()?.guiding.as_deref() == Some("oag")).then(|| self.cam.optics.focal_length_mm.map(|f| f * self.cam.optics.focal_multiplier))
    }

    pub(super) fn refresh_guide_status(&mut self) {
        let Some(o) = self.guide_cam.open.as_ref() else { self.out.status.guide_camera = None; self.refresh_star_status(); return };
        let value = |id: &str| o.controls.iter().find(|c| c.id == id).map(|c| c.value);
        let pixel_um = o.settings.pixel_um.or(o.driver_pixel_um);
        let oag = self.oag_focal();
        let focal_mm = oag.unwrap_or(o.settings.focal_mm);
        let scale = match (focal_mm, pixel_um) {
            (Some(f), Some(p)) if f > 0.0 => Some((skyctl_tracking::simguide::arcsec_per_px(f, p) * o.binning.max(1) as f64 * 100.0).round() / 100.0),
            _ => None,
        };
        self.out.status.guide_camera = Some(GuideCameraStatus {
            connected: true, driver: o.driver.clone(), id: o.id.clone(), name: o.name.clone(),
            exposure_s: value(CTRL_EXPOSURE_US).map_or(2.0, |v| v / 1e6), gain: value(CTRL_GAIN), binning: o.binning, binning_modes: o.binning_modes.clone(),
            focal_mm, focal_from_setup: oag.is_some(), pixel_um, scale_arcsec_px: scale, width: o.size.map(|s| s.0), height: o.size.map(|s| s.1),
            loop_running: true, frames: o.frames, last_frame_unix: o.last_frame_unix, stars: None, stalled_s: self.guide_cam.port.stalled_s(), roi_supported: self.guide_camera_reads_regions(), subframe: self.guide_subframe_status(), whole_frame_because: self.guide_subframe_whole_because(),
        });
        self.refresh_star_status();
    }

    /// Lets the camera thread take the next guide frame (nothing when one is already out).
    fn guide_camera_go(&mut self) {
        if self.guide_cam.open.is_some() { self.guide_cam.port.go(Duration::from_millis(1000)); }
    }

    fn guide_limit(&self) -> Duration { Duration::from_secs_f64(self.guide_exposure_s() * 2.0 + 10.0) }

    /// A frame (or the end of a wait, or an error) from the guide camera's thread. The ONLY place a guide frame is seen.
    pub(super) fn on_guide_frame(&mut self, r: Result<Frame, Error>) {
        if self.guide_cam.open.is_none() { return }
        match r {
            Ok(mut frame) => {
                frame.source = skyctl_core::SourceId::Guide;
                let now = self.now();
                let geom = self.guide_frame_geometry(&frame);
                if let Some(o) = self.guide_cam.open.as_mut() {
                    o.frames += 1;
                    o.frame_wait = now;
                    o.last_frame_unix = Some(unix_now());
                    if o.size.is_none() && geom == super::guide_subframe::Geometry::Whole { o.size = Some((frame.width, frame.height)); }
                }
                // the guide picture is the last whole frame: a box never replaces it
                if geom == super::guide_subframe::Geometry::Whole && self.guide_cam.last_jpeg.elapsed() >= Duration::from_millis(400) {
                    self.guide_cam.last_jpeg = now;
                    if let Some(j) = preview::encode(&frame, true, false) { self.guide_cam.jpeg_tx.send_replace(Some(Arc::new(j))); }
                }
                self.refresh_guide_status();
                self.star_on_frame(&frame, geom);
                self.guide_subframe_update();
                self.refresh_guide_status();
                self.publish();
                self.guide_camera_go();
            }
            Err(Error::Timeout) => {
                if self.guide_cam.open.as_ref().is_some_and(|o| o.frame_wait.elapsed() >= self.guide_limit()) { return self.guide_camera_lost(Error::Timeout); }
                self.guide_camera_go();
            }
            Err(e) => self.guide_camera_lost(e),
        }
    }

    /// The guide camera stopped answering. It is closed and looked for again by itself; nothing else is touched: a capture, the tracker and a
    /// sequence go on (the main camera's drop is a different matter, `camera_failed`).
    fn guide_camera_lost(&mut self, e: Error) {
        log::warn!("the guide camera stopped answering: {e}");
        self.close_guide_camera();
        self.guide_cam.lost = true;
        self.star_camera_lost();
        self.guide_cam.last_try = self.now();
        self.event("guide_camera_lost", json!({ "why": e.to_string() }));
        self.note_usb_trouble("camera", &format!("guide camera: {e}"));
        self.notice_key("warning", "notice.guide_camera_lost", &[("e", e.to_string())]);
        self.publish();
    }

    /// Every turn of the engine's loop: the loop goes on, a camera that went quiet is given up, a remembered camera is looked for.
    pub(super) fn step_guide_camera(&mut self) {
        if self.guide_cam.open.is_some() {
            let silent = self.guide_cam.open.as_ref().is_some_and(|o| o.frame_wait.elapsed() >= self.guide_limit());
            if silent && self.guide_cam.port.stalled_s().is_some() { return self.guide_camera_lost(Error::Timeout); }
            self.guide_camera_go();
            return;
        }
        let Some((driver, id)) = self.guide_cam.remembered.clone() else { return };
        if !self.cam.startup.enabled || !self.guide_cam.port.threaded() { return }
        let patient = self.guide_cam.started.elapsed() > Duration::from_secs(120);
        if self.guide_cam.last_try.elapsed() < Duration::from_secs(if patient { 20 } else { 5 }) { return }
        self.guide_cam.last_try = self.now();
        if self.main_holds(&driver, &id) { return }
        match self.open_guide_camera(&driver, &id) {
            Ok(()) => {
                if std::mem::take(&mut self.guide_cam.lost) {
                    self.event("guide_camera_back", json!({}));
                    self.notice_key("info", "notice.guide_camera_back", &[]);
                }
            }
            Err(e) => log::debug!("auto guide camera {driver}/{id}: {e}"),
        }
    }
}
