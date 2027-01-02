//! The simulated guide camera as a `Camera` (ADR 0083, slice G3): `SimGuideCamera` of `skyctl-tracking` (no I/O) behind the camera traits.
//!
//! **How it sees the mount.** The simulated mount moves the simulated sky (`SimSky`: guide pulses, hand moves, the tracking drift); this camera reads how far the
//! sky has moved since its last exposure, turns that movement from the main image's axes into its own with `SimGuideCamera::nudge_px` (its angle, and
//! `GUIDE_PX_PER_MAIN_PX` for its scale) and renders the frame. So it sees the same pulses and the same drift as the main camera, in its own scale and
//! angle, and keeps its own seeing and periodic error. Its own linear drift is set to zero: the sky model's drift is the one there is.
//!
//! It is listed only in the guide camera's list (driver `simulator-guide`), never in the main camera's.

use skyctl_core::camera::*;
use skyctl_core::sim::{axis_dirs, SimSky};
use skyctl_core::{Error, Frame, PixelFormat, Result, SourceId, Vec2};
use skyctl_tracking::simguide::{SimGuideCamera, SimGuideConfig};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const DRIVER: &str = "simulator-guide";
pub const ID: &str = "simg0";
pub const NAME: &str = "Simulated guide camera";
/// How many guide camera pixels one main camera pixel of the simulated sky's movement is worth (a guide camera sees the sky at a coarser scale).
pub const GUIDE_PX_PER_MAIN_PX: f64 = 0.5;
const PIXEL_UM: f64 = 3.75;

pub struct SimGuideDriver {
    sky: SimSky,
    /// Test hook: while set, the open camera fails its next capture as an unplugged one does.
    drop_flag: Arc<AtomicBool>,
    /// Test hook: Dec backlash of the simulated mount as this camera sees it (guide pixels, as bits of an f64).
    lash: Arc<AtomicU64>,
    /// Test hook: the star nearest to this place is taken out of the sky at the next exposure.
    hide: Arc<std::sync::Mutex<Option<Vec2>>>,
    /// What the camera has handed over: frames and bytes (a region of interest makes both smaller), for the tests of the subframes.
    frames_read: Arc<AtomicU64>,
    bytes_read: Arc<AtomicU64>,
    /// Test hook: the sensor's size (0 is the default, 640 x 480).
    size: Arc<AtomicU64>,
    /// Test hook: the next this many frames show an empty sky (a cloud), as (width, height, empty) in the log of frames handed over.
    blank: Arc<AtomicU64>,
    log: Arc<std::sync::Mutex<Vec<(u32, u32, bool)>>>,
}

impl SimGuideDriver {
    pub fn new(sky: SimSky) -> Self { SimGuideDriver { sky, drop_flag: Arc::new(AtomicBool::new(false)), lash: Arc::new(AtomicU64::new(0)), hide: Default::default(), frames_read: Default::default(), bytes_read: Default::default(), size: Default::default(), blank: Default::default(), log: Default::default() } }
    /// Frames and bytes the open camera has returned so far.
    #[cfg(test)]
    pub fn read_so_far(&self) -> (u64, u64) { (self.frames_read.load(Ordering::SeqCst), self.bytes_read.load(Ordering::SeqCst)) }
    /// The next `n` frames show no star at all (a test hook).
    #[cfg(test)]
    pub fn blank_frames(&self, n: u64) { self.blank.store(n, Ordering::SeqCst); }
    /// The size of every frame handed over so far, and whether it was empty.
    #[cfg(test)]
    pub fn frame_log(&self) -> Vec<(u32, u32, bool)> { self.log.lock().unwrap().clone() }
    /// The sensor of the camera opened next (a test hook).
    #[cfg(test)]
    pub fn set_sensor(&self, w: usize, h: usize) { self.size.store(((w as u64) << 32) | h as u64, Ordering::SeqCst); }
    /// Gives the simulated mount Dec backlash: after a reversal this much of the Dec travel is lost (a test hook; 0 is none).
    #[cfg(test)]
    pub fn set_dec_backlash_px(&self, px: f64) { self.lash.store(px.max(0.0).to_bits(), Ordering::SeqCst); }
    #[cfg(test)]
    pub fn hide_star_near(&self, p: Vec2) { *self.hide.lock().unwrap() = Some(p); }
    /// Makes the open simulated guide camera drop (a test hook).
    pub fn drop_now(&self) { self.drop_flag.store(true, Ordering::SeqCst); }
}

impl skyctl_core::CameraDriver for SimGuideDriver {
    fn name(&self) -> &'static str { DRIVER }

    fn enumerate(&self) -> Result<Vec<CameraInfo>> { Ok(vec![CameraInfo { driver: DRIVER.into(), id: ID.into(), name: NAME.into() }]) }

    fn open(&self, id: &str) -> Result<Box<dyn skyctl_core::Camera>> {
        if id != ID { return Err(Error::NotFound(format!("simulated guide camera {id}"))); }
        self.drop_flag.store(false, Ordering::SeqCst);
        let mut cfg = SimGuideConfig { drift_ra_arcsec_s: 0.0, drift_dec_arcsec_s: 0.0, pixel_um: PIXEL_UM, ..SimGuideConfig::default() };
        let sz = self.size.load(Ordering::SeqCst);
        if sz != 0 { cfg.width = (sz >> 32) as usize; cfg.height = (sz & 0xffff_ffff) as usize; }
        let last_sky = self.sky.offset();
        let full = Roi { x: 0, y: 0, width: cfg.width as u32, height: cfg.height as u32 };
        Ok(Box::new(SimGuideCam { roi: full, blank: self.blank.clone(), log: self.log.clone(), frames_read: self.frames_read.clone(), bytes_read: self.bytes_read.clone(), sim: SimGuideCamera::new(cfg), sky: self.sky.clone(), last_sky, exposure_us: 2_000_000.0, gain: 100.0, exposing_since: None, drop_flag: self.drop_flag.clone(), frames: 0, lash: self.lash.clone(), hide: self.hide.clone(), lash_left: 0.0, lash_dir: 0.0 }))
    }
}

struct SimGuideCam {
    sim: SimGuideCamera,
    sky: SimSky,
    /// Where the simulated sky was at the last exposure.
    last_sky: Vec2,
    exposure_us: f64,
    gain: f64,
    exposing_since: Option<Instant>,
    drop_flag: Arc<AtomicBool>,
    frames: u64,
    lash: Arc<AtomicU64>,
    hide: Arc<std::sync::Mutex<Option<Vec2>>>,
    /// Dec travel still to be taken up, and the sign of the last Dec movement.
    lash_left: f64,
    lash_dir: f64,
    /// The region the camera reads out (the whole sensor until one is set).
    roi: Roi,
    frames_read: Arc<AtomicU64>,
    bytes_read: Arc<AtomicU64>,
    blank: Arc<AtomicU64>,
    log: Arc<std::sync::Mutex<Vec<(u32, u32, bool)>>>,
}

impl SimGuideCam {
    /// Takes up what the mount did to the sky since the last exposure.
    fn follow_sky(&mut self) {
        let now = self.sky.offset();
        let d = now - self.last_sky;
        self.last_sky = now;
        let (p, q) = axis_dirs();
        let (a, mut b) = (d.x * p.x + d.y * p.y, d.x * q.x + d.y * q.y);
        let lash = f64::from_bits(self.lash.load(Ordering::SeqCst));
        // (the sky's own slow drift in Dec is not the gears: only movements of a size a pulse makes count)
        if lash > 0.0 && b.abs() > 0.2 {
            if self.lash_dir != 0.0 && b.signum() != self.lash_dir { self.lash_left = lash / GUIDE_PX_PER_MAIN_PX; }
            self.lash_dir = b.signum();
            let taken = self.lash_left.min(b.abs());
            self.lash_left -= taken;
            b -= b.signum() * taken;
        }
        let cfg = self.sim.config();
        let ang = cfg.camera_angle_deg.to_radians();
        let s = if cfg.mirrored { -1.0 } else { 1.0 };
        let (ra, dec) = (Vec2::new(ang.cos(), ang.sin()), Vec2::new(-ang.sin() * s, ang.cos() * s));
        let k = GUIDE_PX_PER_MAIN_PX;
        self.sim.nudge_px(Vec2::new((ra.x * a + dec.x * b) * k, (ra.y * a + dec.y * b) * k));
    }
}

impl skyctl_core::Camera for SimGuideCam {
    fn info(&self) -> CameraInfo { CameraInfo { driver: DRIVER.into(), id: ID.into(), name: NAME.into() } }

    fn controls(&mut self) -> Result<Vec<ControlDesc>> {
        let c = |id: &str, label: &str, min, max, step, value, unit: Option<&str>, log| ControlDesc { id: id.into(), label: label.into(), min, max, step, value, unit: unit.map(String::from), log };
        Ok(vec![
            c(CTRL_EXPOSURE_US, "Exposure", 50_000.0, 10_000_000.0, 50_000.0, self.exposure_us, Some("µs"), true),
            c(CTRL_GAIN, "Gain", 0.0, 400.0, 1.0, self.gain, None, false),
        ])
    }

    fn set_control(&mut self, id: &str, value: f64) -> Result<()> {
        match id {
            CTRL_EXPOSURE_US => { self.exposure_us = value.clamp(50_000.0, 10_000_000.0); self.exposing_since = None; }
            CTRL_GAIN => self.gain = value.clamp(0.0, 400.0),
            _ => return Err(Error::Invalid(format!("the simulated guide camera has no control {id}"))),
        }
        Ok(())
    }

    fn capture(&mut self, timeout: Duration) -> Result<Frame> {
        if self.drop_flag.load(Ordering::SeqCst) { return Err(Error::Camera("simulated guide camera unplugged".into())); }
        // an exposure longer than the wait answers `Timeout` and keeps running for the next call, as a real camera does
        let pace = Duration::from_micros(self.exposure_us as u64).max(Duration::from_millis(33));
        let start = *self.exposing_since.get_or_insert_with(Instant::now);
        let rest = pace.saturating_sub(start.elapsed());
        if rest > timeout {
            std::thread::sleep(timeout);
            return Err(Error::Timeout);
        }
        std::thread::sleep(rest);
        self.exposing_since = None;
        self.follow_sky();
        if let Some(p) = self.hide.lock().unwrap().take() { self.sim.hide_star_near(p); }
        let px = self.sim.expose(self.exposure_us / 1e6);
        let mut data = Vec::with_capacity(px.len() * 2);
        for v in px { data.extend_from_slice(&v.to_le_bytes()); }
        let blank = self.blank.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1)).is_ok();
        if blank { for (i, c) in data.chunks_exact_mut(2).enumerate() { c.copy_from_slice(&(800u16 + (i % 3) as u16).to_le_bytes()); } }
        let (sw, r) = (self.sim.width(), self.roi);
        let (fw, fh) = (r.width, r.height);
        if (fw as usize, fh as usize) != (sw, self.sim.height()) {
            // only the region is read out, as a camera's region of interest is
            let mut cut = Vec::with_capacity(fw as usize * fh as usize * 2);
            for y in r.y..r.y + fh { cut.extend_from_slice(&data[(y as usize * sw + r.x as usize) * 2..(y as usize * sw + (r.x + fw) as usize) * 2]); }
            data = cut;
        }
        self.log.lock().unwrap().push((fw, fh, blank));
        self.frames_read.fetch_add(1, Ordering::SeqCst);
        self.bytes_read.fetch_add(data.len() as u64, Ordering::SeqCst);
        let mut f = Frame::new(fw, fh, PixelFormat::Mono16, data);
        self.frames += 1;
        f.seq = self.frames;
        f.source = SourceId::Guide;
        Ok(f)
    }

    fn pixel_size_um(&self) -> Option<f64> { Some(PIXEL_UM) }
    fn sensor_size(&self) -> Option<(u32, u32)> { Some((self.sim.width() as u32, self.sim.height() as u32)) }
    fn halt_stream(&mut self) { self.exposing_since = None; }
    fn roi(&self) -> Option<Roi> { Some(self.roi) }
    fn roi_limits(&self) -> RoiLimits { RoiLimits { step_x: 2, step_y: 2, step_w: 4, step_h: 2, min_w: 64, min_h: 64 } }
    fn set_roi(&mut self, roi: Roi) -> Result<()> {
        let (w, h) = (self.sim.width() as u32, self.sim.height() as u32);
        if roi.width == 0 || roi.height == 0 || roi.x + roi.width > w || roi.y + roi.height > h { return Err(Error::Invalid("region outside the sensor".into())); }
        self.roi = roi;
        self.exposing_since = None; // a region change starts the exposure again, as the SDKs do
        Ok(())
    }
}
