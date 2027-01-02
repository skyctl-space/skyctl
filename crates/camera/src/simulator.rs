//! Simulated camera: a limb-darkened solar disc displaced by the shared
//! [`SimSky`] (driven by the simulated mount), a vignetted flat field, a Moon with a phase, or a small planet with seeing jitter.

use std::time::{Duration, Instant};
use skyctl_core::camera::*;
use skyctl_core::sim::SimSky;
use skyctl_core::{Error, Frame, PixelFormat, Result};

const W: u32 = 1280;
const H: u32 = 960;
const DISC_RADIUS: f64 = 300.0;
const CTRL_SCENE: &str = "sim_scene";
/// Scene 4: a star field (no Sun, no Moon). Every star is a Gaussian whose width follows the simulated focus: sigma = hypot(STAR_SIGMA, STAR_BLUR * blur)
/// where `blur` is the defocus in pixels (the simulated focuser adds 1/40 px per step away from [`skyctl_core::sim::SIM_BEST_FOCUS`]), so the half-flux
/// radius (1.2533 sigma) is a known V-shaped curve of the focuser's position: the sweep can be tested end to end.
const STAR_SIGMA: f64 = 1.8;
const STAR_BLUR: f64 = 0.45;
const STAR_COUNT: usize = 70;
const CTRL_ZOOM: &str = "sim_zoom";
const CTRL_DEFOCUS: &str = "sim_defocus";
const CTRL_PHASE: &str = "sim_phase";
const CTRL_SEEING: &str = "sim_seeing";
/// Scene 0 with the Moon crossing the Sun: 0 before the first contact, 0.5 in the middle (the disc covered), 1 after the last contact.
const CTRL_ECLIPSE: &str = "sim_eclipse";
const CTRL_ECLIPSE_MISS: &str = "sim_eclipse_miss";
const CTRL_MOON_RATIO: &str = "sim_moon_ratio";
/// Scene 2 (the Moon) in the Earth's shadow: 0 before the umbra touches it, 0.5 in the middle (total), 1 after. The shadow has no edge to speak of:
/// the picture darkens by a gradient, and in totality the Moon is a dim coppery disc.
const CTRL_LUNAR_ECLIPSE: &str = "sim_lunar_eclipse";
/// The Moon is bigger on the sky than the Sun (10 percent here, more than the real 1 to 7), so the disc is covered for a while in the middle (a
/// total eclipse) even when the whole eclipse is run in a minute or two.
const MOON_RADIUS: f64 = 330.0;
/// The Moon's radius over the Sun's in the simulated eclipse (what the ephemeris says on a real sky).
pub const MOON_TO_SUN_RADIUS: f64 = MOON_RADIUS / DISC_RADIUS;
/// Scene 3: the planet's radius at zoom 1, pixels.
const PLANET_RADIUS: f64 = 25.0;
const PIXEL_SIZE_UM: f64 = 3.75;

pub struct SimulatorDriver {
    sky: SimSky,
}

impl SimulatorDriver {
    pub fn new(sky: SimSky) -> Self { SimulatorDriver { sky } }
}

impl CameraDriver for SimulatorDriver {
    fn name(&self) -> &'static str { "simulator" }

    fn enumerate(&self) -> Result<Vec<CameraInfo>> {
        Ok(vec![
            CameraInfo { driver: "simulator".into(), id: "sim0".into(), name: "Simulated solar camera".into() },
            CameraInfo { driver: "simulator".into(), id: "sim_osc".into(), name: "Simulated colour camera (RGGB)".into() },
            CameraInfo { driver: "simulator".into(), id: "sim_cooled".into(), name: "Simulated cooled colour camera (RGGB)".into() },
        ])
    }

    fn open(&self, id: &str) -> Result<Box<dyn Camera>> {
        if !["sim0", "sim_osc", "sim_cooled"].contains(&id) {
            return Err(Error::NotFound(format!("simulator camera {id}")));
        }
        // the shared sky drifts while nothing tracks it: a camera opened after a long wait would find the Sun out of the frame, so it starts centred
        self.sky.recentre();
        Ok(Box::new(SimCamera { colour: id != "sim0", cooler: (id == "sim_cooled").then(SimCooler::new), sky: self.sky.clone(), exposure_us: 2000.0, gain: 100.0, offset: 10.0, high_bit: true, scene: 0, roi: None, bin: 1, zoom: 1.0, defocus: 0.0, phase: 0.5, seeing: 0.0, eclipse: 0.0, eclipse_miss: 0.0, moon_ratio: MOON_RADIUS_RATIO, lunar_eclipse: 0.0, read_mode: 0, read_mode_names: match id { "sim_cooled" => vec!["Standard", "Low noise"], "sim_osc" => vec!["Standard"], _ => vec![] }, rng: 0x9E3779B97F4A7C15, delivered: 0, exposing_since: None }))
    }
}

/// A thermoelectric cooler that moves the sensor temperature towards the target at 1 degree a second (fast, so tests do not wait).
struct SimCooler {
    on: bool,
    target: f64,
    fan: bool,
    heater: bool,
    temp: f64,
    last: Instant,
}

const SIM_AMBIENT_C: f64 = 22.0;
const SIM_COOLER_RANGE: (f64, f64) = (-40.0, 30.0);

impl SimCooler {
    fn new() -> Self { SimCooler { on: false, target: -10.0, fan: true, heater: false, temp: SIM_AMBIENT_C, last: Instant::now() } }

    fn step(&mut self) {
        let dt = self.last.elapsed().as_secs_f64();
        self.last = Instant::now();
        let goal = if self.on { self.target.max(SIM_AMBIENT_C - 35.0) } else { SIM_AMBIENT_C };
        let d = (goal - self.temp).clamp(-dt, dt);
        self.temp += d;
    }

    fn power(&self) -> f64 {
        if !self.on { return 0.0; }
        // a target above the sensor leaves the cooler idle: the sensor drifts up by itself (the power falls when a warm-up raises the target)
        if self.target > self.temp + 0.5 { return 0.0; }
        // the further the sensor is below ambient, the harder the cooler works to hold it
        (((SIM_AMBIENT_C - self.temp) / 35.0).clamp(0.0, 1.0) * 100.0).round()
    }
}

struct SimCamera {
    cooler: Option<SimCooler>,
    /// Simulated one-shot-colour sensor (RGGB mosaic of a warm-white Sun).
    colour: bool,
    sky: SimSky,
    exposure_us: f64,
    gain: f64,
    offset: f64,
    high_bit: bool,
    scene: u8,
    roi: Option<skyctl_core::Roi>,
    /// Binning (the frame is the region divided by this); 1, 2 or 4.
    bin: u32,
    /// Disc radius multiplier (1 = 300 px). Above ~1.6 the disc overflows the frame, like an H-alpha scope.
    zoom: f64,
    /// Simulated focus error: edge softness in pixels (0 = sharp). Detail contrast drops with it too.
    defocus: f64,
    /// Scene 2 (Moon): 0 new, 0.5 full, 1 new again (waxing before 0.5).
    phase: f64,
    /// Scene 3 (planet): random displacement of the whole picture each frame, pixels (the seeing).
    seeing: f64,
    eclipse: f64,
    /// How far the Moon's path passes from the Sun's centre, as a fraction of the sum of their radii (0 central, about 0.9 a shallow partial eclipse).
    eclipse_miss: f64,
    /// The Moon's radius over the Sun's in this camera's scene: 1.1 (a total eclipse), below 1 an annular one.
    moon_ratio: f64,
    lunar_eclipse: f64,
    /// The simulated read modes (the cooled camera has two, the colour one has one, the first has none): they only change the setting, which the tests read back.
    read_mode: usize,
    read_mode_names: Vec<&'static str>,
    rng: u64,
    /// Frames delivered so far (stamped on each as `Frame::seq`, with the exposure and gain it was taken at: the engine's test-only frame ledger).
    delivered: u64,
    /// Start of the exposure under way, when the last wait ended before it did.
    exposing_since: Option<Instant>,
}

impl SimCamera {
    fn noise(&mut self) -> f64 {
        // xorshift64*, mapped to roughly [-1, 1]
        self.rng ^= self.rng >> 12;
        self.rng ^= self.rng << 25;
        self.rng ^= self.rng >> 27;
        let r = self.rng.wrapping_mul(0x2545F4914F6CDD1D) >> 11;
        r as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }

    /// Linear signal scale: 1.0 means full-scale for the brightest pixel at this setting.
    fn level(&self) -> f64 {
        (self.exposure_us / 5000.0) * 10f64.powf(self.gain / 200.0) * 0.4
    }
}

impl Camera for SimCamera {
    fn info(&self) -> CameraInfo {
        CameraInfo { driver: "simulator".into(), id: if self.cooler.is_some() { "sim_cooled" } else if self.colour { "sim_osc" } else { "sim0" }.into(), name: if self.cooler.is_some() { "Simulated cooled colour camera (RGGB)" } else if self.colour { "Simulated colour camera (RGGB)" } else { "Simulated solar camera" }.into() }
    }

    fn bayer(&self) -> Option<skyctl_core::BayerPattern> { (self.colour && self.bin == 1).then_some(skyctl_core::BayerPattern::Rggb) }

    fn binning_modes(&self) -> Vec<u32> { vec![1, 2, 4] }

    fn read_modes(&self) -> Vec<ReadMode> { self.read_mode_names.iter().map(|n| ReadMode { name: (*n).into(), width: Some(W), height: Some(H) }).collect() }

    fn read_mode(&self) -> usize { self.read_mode }

    fn set_read_mode(&mut self, i: usize) -> Result<()> {
        if i >= self.read_mode_names.len() { return Err(Error::Invalid(format!("read mode {i} is not available"))); }
        self.read_mode = i;
        self.roi = None;
        self.bin = 1;
        Ok(())
    }

    fn binning(&self) -> u32 { self.bin }

    fn set_binning(&mut self, bin: u32) -> Result<()> {
        if ![1, 2, 4].contains(&bin) { return Err(skyctl_core::Error::Invalid(format!("binning {bin} is not available: use 1, 2 or 4"))); }
        self.bin = bin;
        self.roi = None;
        Ok(())
    }

    fn controls(&mut self) -> Result<Vec<ControlDesc>> {
        let c = |id: &str, label: &str, min, max, step, value, unit: Option<&str>, log| ControlDesc {
            id: id.into(), label: label.into(), min, max, step, value, unit: unit.map(String::from), log,
        };
        Ok(vec![
            c(CTRL_EXPOSURE_US, "Exposure", 50.0, 2_000_000.0, 50.0, self.exposure_us, Some("µs"), true),
            c(CTRL_GAIN, "Gain", 0.0, 400.0, 1.0, self.gain, None, false),
            c(CTRL_OFFSET, "Offset", 0.0, 100.0, 1.0, self.offset, None, false),
            c(CTRL_HIGH_BIT_DEPTH, "16-bit output", 0.0, 1.0, 1.0, self.high_bit as u8 as f64, None, false),
            c(CTRL_SCENE, "Sim scene (0 sun, 1 flat, 2 Moon, 3 planet, 4 stars, 5 defocused star for collimation)", 0.0, 5.0, 1.0, self.scene as f64, None, false),
            c(CTRL_ZOOM, "Sim disc size (×300 px)", 0.5, 4.0, 0.1, self.zoom, None, false),
            c(CTRL_DEFOCUS, "Sim defocus (px)", 0.0, 30.0, 0.5, self.defocus, None, false),
            c(CTRL_PHASE, "Sim Moon phase (0 new, 0.5 full)", 0.0, 1.0, 0.05, self.phase, None, false),
            c(CTRL_SEEING, "Sim seeing jitter (px)", 0.0, 10.0, 0.5, self.seeing, None, false),
            c(CTRL_ECLIPSE, "Sim eclipse (0 before, 0.5 total, 1 last contact, up to 1.2 the Moon moving on)", 0.0, 1.2, 0.001, self.eclipse, None, false),
            c(CTRL_ECLIPSE_MISS, "Sim eclipse: how far the Moon's path misses the Sun's centre (0 central, 0.9 shallow)", 0.0, 1.0, 0.01, self.eclipse_miss, None, false),
            c(CTRL_MOON_RATIO, "Sim eclipse: the Moon's radius over the Sun's (1.1 total, below 1 annular)", 0.5, 1.5, 0.01, self.moon_ratio, None, false),
            c(CTRL_LUNAR_ECLIPSE, "Sim lunar eclipse (0 before, 0.5 total, 1 after)", 0.0, 1.0, 0.001, self.lunar_eclipse, None, false),
        ])
    }

    fn halt_stream(&mut self) { self.exposing_since = None; }

    fn set_control(&mut self, id: &str, value: f64) -> Result<()> {
        if id == CTRL_EXPOSURE_US { self.exposing_since = None; }
        match id {
            CTRL_EXPOSURE_US => self.exposure_us = value.clamp(50.0, 2_000_000.0),
            CTRL_GAIN => self.gain = value.clamp(0.0, 400.0),
            CTRL_OFFSET => self.offset = value.clamp(0.0, 100.0),
            CTRL_HIGH_BIT_DEPTH => self.high_bit = value >= 0.5,
            CTRL_SCENE => {
                let scene = value.round().clamp(0.0, 5.0) as u8;
                if (scene == 2 || scene == 3) && scene != self.scene { self.sky.recentre(); } // the Moon and the planet start in the middle of the frame
                self.scene = scene;
            }
            CTRL_PHASE => self.phase = value.clamp(0.0, 1.0),
            CTRL_SEEING => self.seeing = value.clamp(0.0, 10.0),
            CTRL_ECLIPSE => self.eclipse = value.clamp(0.0, 1.2),
            CTRL_ECLIPSE_MISS => self.eclipse_miss = value.clamp(0.0, 1.0),
            CTRL_MOON_RATIO => self.moon_ratio = value.clamp(0.5, 1.5),
            CTRL_LUNAR_ECLIPSE => self.lunar_eclipse = value.clamp(0.0, 1.0),
            CTRL_ZOOM => self.zoom = value.clamp(0.5, 4.0),
            CTRL_DEFOCUS => self.defocus = value.clamp(0.0, 30.0),
            _ => return Err(Error::Invalid(format!("unknown control {id}"))),
        }
        Ok(())
    }

    fn capture(&mut self, timeout: Duration) -> Result<Frame> {
        // An exposure longer than the wait answers `Timeout`, as a real camera does, and keeps running for the next call.
        let pace = Duration::from_micros(self.exposure_us as u64).max(Duration::from_millis(33));
        let start = *self.exposing_since.get_or_insert_with(Instant::now);
        let rest = pace.saturating_sub(start.elapsed());
        if rest > timeout {
            std::thread::sleep(timeout);
            return Err(Error::Timeout);
        }
        self.exposing_since = None;
        let off = self.sky.offset();
        let (mut cx, mut cy) = (W as f64 / 2.0 + off.x, H as f64 / 2.0 + off.y);
        if self.scene == 3 && self.seeing > 0.0 {
            // the seeing moves the whole picture a little, differently every frame
            cx += self.noise() * self.seeing;
            cy += self.noise() * self.seeing;
        }
        // scene 5: a defocused star (a disc with the secondary's shadow in it) that does not follow the sky's drift; the seeing boils it by 1.5 px and more
        let ring = (self.scene == 5).then(|| {
            let c = self.sky.collim();
            let jitter = 1.5 + self.seeing;
            let (jx, jy) = (self.noise() * jitter, self.noise() * jitter);
            let r = 64.0 * self.zoom + 2.0 * (self.defocus + self.sky.focus_blur());
            let (sx, sy) = c.shadow_pct();
            (W as f64 / 2.0 + c.star.0 + jx, H as f64 / 2.0 + c.star.1 + jy, r, 0.3 * r, sx / 100.0 * r, sy / 100.0 * r)
        });
        let level = self.level();
        let radius = if self.scene == 3 { PLANET_RADIUS * self.zoom } else { DISC_RADIUS * self.zoom };
        let full = if self.high_bit { 65535.0 } else { 255.0 };
        let black = self.offset / 100.0 * 0.02;
        let bpp = if self.high_bit { 2 } else { 1 };
        let mut data = Vec::with_capacity(W as usize * H as usize * bpp);
        // the planet's moons: where the ephemeris puts Jupiter's four (the server sets the source, ui tests read their place), else two fixed dots
        let moon_dots: Vec<(f64, f64)> = if self.scene == 3 {
            let unix = skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
            skyctl_core::sim::planet_moons_at(unix).unwrap_or_else(|| vec![(3.6, -1.2), (-4.8, 1.8)])
        } else { Vec::new() };
        let eclipse_view = (self.scene == 0 && self.eclipse > 0.0).then(|| EclipseView::new(radius, self.eclipse, self.eclipse_miss, self.moon_ratio));

        // the simulated focuser (when one is open) blurs the picture away from its best position
        let defocus = (self.defocus + self.sky.focus_blur()).min(30.0);
        let stars = (self.scene == 4).then(|| if self.sky.take_starless_frame() { vec![0.02f32 * level.min(1.0) as f32; (W * H) as usize] } else { star_field(off.x, off.y, defocus, level) });
        for y in 0..H {
            for x in 0..W {
                let signal = if let Some(st) = &stars {
                    st[y as usize * W as usize + x as usize] as f64
                } else if let Some((rx, ry, r, rs, ox, oy)) = ring {
                    let (px, py) = (x as f64 - rx, y as f64 - ry);
                    let d = px.hypot(py);
                    if d > r + 8.0 {
                        0.002 * level
                    } else {
                        let edge = |dist: f64, rad: f64| 1.0 / (1.0 + ((dist - rad) / 0.6).exp());
                        let ds = (px - ox).hypot(py - oy);
                        let mut v = 0.9 * level * edge(d, r) * (1.0 - edge(ds, rs)) + 0.002 * level;
                        // the spider's four vanes cross the shadow
                        if ((px - ox).abs() < 1.2 || (py - oy).abs() < 1.2) && ds > rs && d < r { v *= 0.45; }
                        v
                    }
                } else if self.scene >= 2 {
                    let (dx, dy) = (x as f64 - cx, y as f64 - cy);
                    if self.scene == 2 {
                        let m = moon_signal(dx, dy, radius, self.phase, level);
                        if self.lunar_eclipse > 0.0 { m * umbra_factor(dx, dy, radius, self.lunar_eclipse) } else { m }
                    } else if defocus > 0.1 && dx * dx + dy * dy < (1.4 * radius + 2.0 * defocus).powi(2) {
                        // out of focus: the planet seen through a disc of confusion (9 samples), which softens the limb and the bands
                        let k = defocus * 0.7;
                        let mut sum = planet_signal(dx, dy, radius, level, &moon_dots);
                        for i in 0..8 {
                            let a = i as f64 * std::f64::consts::FRAC_PI_4;
                            sum += planet_signal(dx + k * a.cos(), dy + k * a.sin(), radius, level, &moon_dots);
                        }
                        sum / 9.0
                    } else {
                        planet_signal(dx, dy, radius, level, &moon_dots)
                    }
                } else if self.scene == 0 {
                    let (dx, dy) = (x as f64 - cx, y as f64 - cy);
                    let r2 = (dx * dx + dy * dy) / (radius * radius);
                    let blur = defocus;
                    if blur > 0.1 && r2 < (1.0 + 8.0 * blur / radius).powi(2) {
                        // out of focus: the limb is a soft ramp and the surface detail loses contrast
                        let rr = r2.sqrt() * radius;
                        let edge = 1.0 / (1.0 + ((rr - radius) / (blur * 0.5)).exp());
                        let mu = (1.0 - r2.min(0.999)).sqrt();
                        let t = ((dx / 23.0).sin() * (dy / 31.0).cos() + 1.0) / 2.0;
                        let plage = (-(((dx - 0.3 * radius) / 40.0).powi(2) + ((dy + 0.2 * radius) / 30.0).powi(2))).exp();
                        let detail = 1.0 / (1.0 + blur / 4.0);
                        let structure = 0.55 + (0.25 * t * t + 0.2 * plage) * detail;
                        ((1.0 - 0.4 * (1.0 - mu)) * structure * edge + 0.002) * level
                    } else if r2 < 1.0 {
                        // limb darkening, mu = sqrt(1 - r^2), times H-alpha-like structure: smooth, attached to
                        // the disc, with dark filaments and a bright plage patch
                        let mu = (1.0 - r2).sqrt();
                        let t = ((dx / 23.0).sin() * (dy / 31.0).cos() + 1.0) / 2.0;
                        let plage = (-(((dx - 0.3 * radius) / 40.0).powi(2) + ((dy + 0.2 * radius) / 30.0).powi(2))).exp();
                        let structure = 0.55 + 0.25 * t * t + 0.2 * plage;
                        (1.0 - 0.4 * (1.0 - mu)) * structure * level
                    } else {
                        0.002 * level
                    }
                } else {
                    // vignetted flat: 100% at centre, ~70% in corners
                    let (dx, dy) = ((x as f64 - W as f64 / 2.0) / (W as f64 / 2.0), (y as f64 - H as f64 / 2.0) / (H as f64 / 2.0));
                    (1.0 - 0.15 * (dx * dx + dy * dy)) * level
                };
                // an eclipse: the Moon covers part of the Sun; where it is, the picture is dark; just outside the Sun's limb there are prominences
                // (bright in H-alpha) that show wherever the Moon does not cover them, and a faint corona
                let signal = if let Some(view) = &eclipse_view {
                    view.signal(signal, x as f64 - cx, y as f64 - cy, level)
                } else { signal };
                // colour sensor: each photosite sees one channel of a warm Sun (R 1.0, G 0.8, B 0.55)
                let tint = match self.scene { 2 => [1.0, 0.95, 0.95, 0.9], 3 => [1.0, 0.7, 0.7, 0.4], _ => [1.0, 0.8, 0.8, 0.55] };
                let signal = if self.colour { signal * tint[((y & 1) * 2 + (x & 1)) as usize] } else { signal };
                let v = (signal + black + self.noise() * 0.004).clamp(0.0, 1.0);
                let q = (v * full).round() as u32;
                if self.high_bit { data.extend_from_slice(&(q as u16).to_le_bytes()); } else { data.push(q as u8); }
            }
        }

        // pace like a real sensor
        if let Some(rest) = pace.checked_sub(start.elapsed()) {
            std::thread::sleep(rest);
        }
        let full_frame = Frame::new(W, H, if self.high_bit { PixelFormat::Mono16 } else { PixelFormat::Mono8 }, data);
        let bin = self.bin.max(1);
        self.delivered += 1;
        let (seq, meta) = (self.delivered, skyctl_core::FrameMeta { exposure_us: self.exposure_us, gain: self.gain });
        let mut out = binned(match self.roi {
            None => full_frame,
            Some(r) => {
                let bpp = full_frame.format.bytes_per_pixel();
                let mut d = Vec::with_capacity(r.width as usize * r.height as usize * bpp);
                for y in r.y..r.y + r.height {
                    let a = (y as usize * W as usize + r.x as usize) * bpp;
                    d.extend_from_slice(&full_frame.data[a..a + r.width as usize * bpp]);
                }
                Frame::new(r.width, r.height, full_frame.format, d)
            }
        }, bin);
        out.seq = seq;
        out.meta = Some(meta);
        Ok(out)
    }

    fn sensor_size(&self) -> Option<(u32, u32)> { Some((W, H)) }

    fn roi_limits(&self) -> skyctl_core::RoiLimits { let b = self.bin.max(1); skyctl_core::RoiLimits { step_x: 2 * b, step_y: 2 * b, step_w: 4 * b, step_h: 2 * b, min_w: 64 * b, min_h: 64 * b } }

    fn roi(&self) -> Option<skyctl_core::Roi> { Some(self.roi.unwrap_or(skyctl_core::Roi { x: 0, y: 0, width: W, height: H })) }

    fn set_roi(&mut self, roi: skyctl_core::Roi) -> Result<()> {
        if roi.width == 0 || roi.height == 0 || roi.x + roi.width > W || roi.y + roi.height > H {
            return Err(skyctl_core::Error::Invalid("region outside the sensor".into()));
        }
        self.roi = if roi.width == W && roi.height == H { None } else { Some(roi) };
        Ok(())
    }

    fn temperature_c(&mut self) -> Option<f64> {
        match self.cooler.as_mut() {
            Some(c) => { c.step(); Some((c.temp * 10.0).round() / 10.0) }
            None => Some(24.5),
        }
    }

    fn cooler(&mut self) -> Option<CoolerStatus> {
        let c = self.cooler.as_mut()?;
        c.step();
        Some(CoolerStatus {
            on: c.on, target_c: Some(c.target), target_min_c: Some(SIM_COOLER_RANGE.0), target_max_c: Some(SIM_COOLER_RANGE.1),
            power_pct: Some(c.power()), fan: Some(c.fan), heater: Some(c.heater),
        })
    }

    fn set_cooler(&mut self, req: &CoolerRequest) -> Result<()> {
        let c = self.cooler.as_mut().ok_or_else(|| Error::Unsupported("cooler on this camera".into()))?;
        c.step();
        if let Some(t) = req.target_c { c.target = t.round().clamp(SIM_COOLER_RANGE.0, SIM_COOLER_RANGE.1); }
        if let Some(on) = req.on { c.on = on; }
        if let Some(f) = req.fan { c.fan = f; }
        if let Some(h) = req.heater { c.heater = h; }
        Ok(())
    }

    fn pixel_size_um(&self) -> Option<f64> { Some(PIXEL_SIZE_UM) }
}

/// Scene 2: the Moon. A grey sphere lit from a direction set by the phase (0 new, 0.5 full): the terminator is a soft, curved edge, the
/// maria are dark blobs and a few craters are small bright rings, all fixed on the disc. Earthshine lights the dark part faintly.
/// Where the Moon's centre is relative to the Sun's, in pixels, at `progress` (0 to 1): it crosses from the right to the left along a line a few
/// pixels above the Sun's centre, so the disc is covered in the middle for a while.
pub fn moon_offset(progress: f64, sun_radius: f64) -> (f64, f64) {
    moon_offset_miss(progress, sun_radius, 0.0)
}

/// The same with the Moon's path passing `miss` (a fraction of the sum of the radii) from the Sun's centre: a shallow partial eclipse.
pub fn moon_offset_miss(progress: f64, sun_radius: f64, miss: f64) -> (f64, f64) {
    moon_offset_ratio(progress, sun_radius, miss, MOON_RADIUS_RATIO)
}

/// The same for a Moon of `ratio` times the Sun's radius (below 1: an annular eclipse).
pub fn moon_offset_ratio(progress: f64, sun_radius: f64, miss: f64, ratio: f64) -> (f64, f64) {
    let reach = sun_radius + ratio * sun_radius;
    ((1.0 - 2.0 * progress) * reach, -3.0 + miss * reach)
}

/// The Moon's radius over the Sun's in the simulator.
pub const MOON_RADIUS_RATIO: f64 = MOON_RADIUS / 300.0;

/// The roughness of the Moon's edge, as the Sun's radius times this: the root mean square of the simulated limb profile. The real limb (as the lunar
/// laser altimeter of the Kaguya probe and Watts' tables show it) has a relief of the order of an arcsecond rms and a few arcseconds from a valley to a
/// mountain; 0.8 arcsecond rms, an estimate and not a figure read from those data, is 0.0008 of the Sun's radius; here it is 2.75 times that, 0.66 px of a 300 px Sun, so that the relief is a pixel or two as on a real Sun of 800 to 1600 px (the
/// owner's are 1000 to 3500 px) instead of a hundredth of a pixel on this small one.
pub const LIMB_RELIEF_RMS: f64 = 0.0022;
const RELIEF_TABLE_LEN: usize = 4096;

/// The simulated lunar limb: the height of the Moon's edge above its mean circle as a fraction of the Sun's radius, at the angle `theta` (radians)
/// round the Moon's centre. A fixed random profile with a red spectrum (many long, gentle swells and a few short peaks, as the real limb has), scaled to
/// [`LIMB_RELIEF_RMS`] and kept within four times that (the real valleys and mountains are about that deep). It is a statistical stand-in for the Kaguya
/// profile, not a copy of it: what the simulation needs is where the Sun shows through first and last, and how many beads there are.
pub fn limb_relief(theta: f64) -> f64 {
    static TABLE: std::sync::OnceLock<Vec<f64>> = std::sync::OnceLock::new();
    let t = TABLE.get_or_init(|| {
        let mut state = 0x2545F4914F6CDD1Du64;
        let mut next = || { state ^= state >> 12; state ^= state << 25; state ^= state >> 27; (state.wrapping_mul(0x2545F4914F6CDD1D) >> 11) as f64 / (1u64 << 53) as f64 };
        let harmonics: Vec<(f64, f64, f64)> = (2..=180).map(|k| { let k = k as f64; (k, (if k <= 20.0 { 1.0 / k } else { 20f64.powf(0.3) / k.powf(1.3) }), next() * std::f64::consts::TAU) }).collect();
        let raw: Vec<f64> = (0..RELIEF_TABLE_LEN).map(|i| { let th = i as f64 / RELIEF_TABLE_LEN as f64 * std::f64::consts::TAU; harmonics.iter().map(|&(k, a, ph)| a * (k * th + ph).cos()).sum() }).collect();
        let rms = (raw.iter().map(|v| v * v).sum::<f64>() / raw.len() as f64).sqrt();
        raw.iter().map(|v| (v / rms * LIMB_RELIEF_RMS).clamp(-4.0 * LIMB_RELIEF_RMS, 4.0 * LIMB_RELIEF_RMS)).collect()
    });
    let x = theta.rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU * RELIEF_TABLE_LEN as f64;
    let (i, f) = (x.floor() as usize % RELIEF_TABLE_LEN, x.fract());
    t[i] * (1.0 - f) + t[(i + 1) % RELIEF_TABLE_LEN] * f
}

/// What one frame of the simulated eclipse needs that does not change from pixel to pixel: where the Moon is, how deep its limb's relief goes, and how
/// much chromosphere and glare show.
struct EclipseView {
    sun_radius: f64,
    moon: (f64, f64),
    moon_radius: f64,
    /// How far the Moon's limb can be from its mean circle, pixels.
    relief_px: f64,
    /// 0 until the crescent is a thread, 1 at totality: the chromosphere and the inner corona show (the photosphere's glare no longer hides them).
    thin: f64,
    /// The photosphere still showing is a few beads: where (a point on the Sun's limb) and how bright a glare (the diamond ring), pixels and a fraction.
    glare: Option<((f64, f64), f64)>,
    corona: f64,
}

impl EclipseView {
    fn new(radius: f64, progress: f64, miss: f64, ratio: f64) -> EclipseView {
        let moon = moon_offset_ratio(progress, radius, miss, ratio);
        let moon_radius = ratio * radius;
        let cover = ((moon_radius + radius - moon.0.hypot(moon.1)) / (2.0 * radius)).clamp(0.0, 1.0);
        let mut v = EclipseView { sun_radius: radius, moon, moon_radius, relief_px: 4.0 * LIMB_RELIEF_RMS * radius, thin: ((cover - 0.985) / 0.012).clamp(0.0, 1.0), glare: None, corona: 0.05 * cover.powi(6) };
        if v.thin > 0.0 {
            // the photosphere that shows: sampled in a thin ring under the Sun's limb (3 px wide); its share of the ring's circumference says how much light
            // there is to scatter, and the middle of it where the glare sits
            let n = 720;
            let (mut lit, mut sx, mut sy) = (0, 0.0, 0.0);
            for i in 0..n {
                let a = i as f64 / n as f64 * std::f64::consts::TAU;
                for r in [radius - 0.5, radius - 1.5, radius - 2.5] {
                    let p = (r * a.cos(), r * a.sin());
                    if !v.under_moon(p.0, p.1) { lit += 1; sx += a.cos(); sy += a.sin(); }
                }
            }
            if lit > 0 {
                let share = lit as f64 / (3 * n) as f64;
                let norm = sx.hypot(sy).max(1e-9);
                v.glare = Some((((sx / norm) * radius, (sy / norm) * radius), 0.3 * (share / 0.1).min(1.0).sqrt()));
            }
        }
        v
    }

    /// Is the point (relative to the Sun's centre) behind the Moon, with the relief of its limb?
    fn under_moon(&self, dx: f64, dy: f64) -> bool {
        let (rx, ry) = (dx - self.moon.0, dy - self.moon.1);
        let d = rx.hypot(ry);
        if (d - self.moon_radius).abs() > self.relief_px + 1.0 { return d < self.moon_radius; }
        d < self.moon_radius + self.sun_radius * limb_relief(ry.atan2(rx))
    }

    /// The Sun's signal `sun` with the Moon over it, and the chromosphere, the prominences, the glare and the corona around it.
    fn signal(&self, sun: f64, dx: f64, dy: f64, level: f64) -> f64 {
        let radius = self.sun_radius;
        let r = dx.hypot(dy);
        if self.under_moon(dx, dy) { return 0.002 * level; }
        if r < radius { return sun; }
        // prominences: three small bright blobs standing on the limb
        let mut prom = 0.0;
        for deg in [35.0f64, 150.0, 250.0] {
            let a = deg.to_radians();
            let (px, py) = ((radius * 1.012) * a.cos(), -(radius * 1.012) * a.sin());
            prom += 0.45 * (-(((dx - px) / (0.045 * radius)).powi(2) + ((dy - py) / (0.045 * radius)).powi(2))).exp();
        }
        // the corona shows only when most of the disc is covered
        let corona = self.corona * (radius / r).powf(2.5);
        // the chromosphere: a thin bright ring (2.4 px of a 300 px Sun, a few arcseconds) that the photosphere hides until it is a thread
        let chromo = if r < radius * 1.008 { 0.12 * self.thin } else { 0.0 };
        // the diamond ring's glare: scattered light round the last of the photosphere, in proportion to how much of it there is
        let glare = self.glare.map_or(0.0, |((gx, gy), strength)| strength / (1.0 + ((dx - gx).hypot(dy - gy) / (0.05 * radius)).powi(2)));
        (sun.max(0.002 * level) + (prom + corona + chromo + glare) * level).min(1.0)
    }
}

/// The Earth's shadow's centre relative to the Moon's, at `progress`: it comes from the left along the Moon's equator and passes the middle.
pub fn umbra_offset(progress: f64, moon_radius: f64) -> (f64, f64) {
    let reach = UMBRA_RADIUS * moon_radius + moon_radius;
    (-(1.0 - 2.0 * progress) * reach, 0.0)
}
/// The umbra is 2.6 Moon radii across at the Moon's distance (a radius of 1.3 in Moon radii); its edge is a gradient over about half a radius.
const UMBRA_RADIUS: f64 = 1.3;

/// How much light the Moon keeps at a point `(dx, dy)` from its centre, in the shadow: 1 outside it, a gradient across its edge, about 3 percent
/// inside (the red light bent round the Earth), and a few percent less in the penumbra just outside.
fn umbra_factor(dx: f64, dy: f64, radius: f64, progress: f64) -> f64 {
    let (ux, uy) = umbra_offset(progress, radius);
    let q = ((dx - ux).powi(2) + (dy - uy).powi(2)).sqrt() / radius; // in Moon radii from the shadow's centre
    let edge = ((q - UMBRA_RADIUS) / 0.5).clamp(-1.0, 1.0); // -1 inside, +1 outside
    let t = 0.5 + 0.5 * edge; // 0 inside, 1 outside
    let smooth = t * t * (3.0 - 2.0 * t);
    let penumbra = 1.0 - 0.15 * (1.0 - ((q - UMBRA_RADIUS - 0.5) / 1.0).clamp(0.0, 1.0));
    (0.03 + 0.97 * smooth) * penumbra
}

fn moon_signal(dx: f64, dy: f64, radius: f64, phase: f64, level: f64) -> f64 {
    let (u, v) = (dx / radius, dy / radius);
    let r2 = u * u + v * v;
    if r2 >= 1.0 {
        return 0.002 * level;
    }
    let w = (1.0 - r2).sqrt();
    let ph = phase * std::f64::consts::TAU;
    // light direction: facing us at the full Moon (phase 0.5), from the side at the quarters
    let lit = (u * ph.sin() + w * -ph.cos()).clamp(-1.0, 1.0);
    let sunlit = ((lit + 0.02) / 0.06).clamp(0.0, 1.0); // soft terminator, a few pixels wide
    let blob = |cx: f64, cy: f64, s: f64| (-(((u - cx) / s).powi(2) + ((v - cy) / s).powi(2))).exp();
    let maria = 0.35 * blob(-0.35, -0.25, 0.28) + 0.3 * blob(0.15, -0.35, 0.22) + 0.25 * blob(-0.1, 0.3, 0.3) + 0.2 * blob(0.45, 0.1, 0.15);
    let crater = |cx: f64, cy: f64, rr: f64| { let d = ((u - cx).powi(2) + (v - cy).powi(2)).sqrt(); 0.25 * (-((d - rr) / 0.012).powi(2)).exp() };
    let craters = crater(0.3, 0.45, 0.05) + crater(-0.55, 0.2, 0.035) + crater(0.1, -0.7, 0.06) + crater(-0.2, 0.6, 0.025);
    let texture = 0.04 * ((dx / 7.0).sin() * (dy / 5.0).cos());
    let albedo = (0.75 - maria + craters + texture).clamp(0.05, 1.0);
    (albedo * sunlit * (0.85 + 0.15 * w) + 0.01 * albedo) * level + 0.002 * level
}

/// Scene 3: a planet a few tens of pixels across: a slightly oblate disc, limb darkened, with two dark bands, a dark spot, and two
/// small moons (3 px) nearby.
fn planet_signal(dx: f64, dy: f64, radius: f64, level: f64, moon_dots: &[(f64, f64)]) -> f64 {
    let moon = |mx: f64, my: f64| { let d2 = (dx - mx * radius).powi(2) + (dy - my * radius).powi(2); if d2 > (0.7 * radius).powi(2) { 0.0 } else { 0.25 * (-d2 / (0.12 * radius).powi(2)).exp() } };
    let moons: f64 = moon_dots.iter().map(|&(mx, my)| moon(mx, my)).sum();
    let (u, v) = (dx / radius, dy / (0.94 * radius)); // oblate
    let r2 = u * u + v * v;
    if r2 >= 1.0 {
        // a soft edge one pixel wide, so the disc is not aliased
        let d = (r2.sqrt() - 1.0) * radius;
        return (0.002 + moons + 0.4 * (1.0 - d).max(0.0)) * level;
    }
    let mu = (1.0 - r2).sqrt();
    let bands = 0.75 + 0.25 * (v * 5.0).sin() - 0.2 * (-((v + 0.35) / 0.12).powi(2)).exp();
    let spot = 0.3 * (-(((u - 0.35) / 0.18).powi(2) + ((v - 0.3) / 0.1).powi(2))).exp();
    ((1.0 - 0.45 * (1.0 - mu)) * (bands - spot) * 0.9 + 0.002 + moons) * level
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binning_makes_smaller_frames_from_the_same_region_and_a_colour_frame_loses_its_pattern() {
        let mut cam = SimulatorDriver::new(SimSky::new()).open("sim_osc").unwrap();
        assert_eq!(cam.binning_modes(), vec![1, 2, 4]);
        assert!(cam.bayer().is_some());
        cam.set_binning(2).unwrap();
        assert!(cam.bayer().is_none(), "a binned colour picture has no pattern left");
        let f = cam.capture(Duration::from_millis(500)).unwrap();
        assert_eq!((f.width, f.height), (640, 480));
        // regions stay in sensor pixels: the whole sensor, and a quarter of it is a quarter of the binned frame
        assert_eq!(cam.roi(), Some(skyctl_core::Roi { x: 0, y: 0, width: 1280, height: 960 }));
        cam.set_roi(skyctl_core::Roi { x: 0, y: 0, width: 640, height: 480 }).unwrap();
        let f = cam.capture(Duration::from_millis(500)).unwrap();
        assert_eq!((f.width, f.height), (320, 240));
        assert!(cam.set_binning(3).is_err());
        cam.set_binning(1).unwrap();
        assert_eq!(cam.capture(Duration::from_millis(500)).unwrap().width, 1280);
    }

    #[test]
    fn the_simulated_cooler_cools_and_only_the_cooled_camera_has_one() {
        let d = SimulatorDriver::new(SimSky::new());
        assert!(d.open("sim0").unwrap().cooler().is_none());
        let mut cam = d.open("sim_cooled").unwrap();
        let st = cam.cooler().unwrap();
        assert!(!st.on && st.power_pct == Some(0.0));
        cam.set_cooler(&CoolerRequest { on: Some(true), target_c: Some(-500.0), ..Default::default() }).unwrap();
        assert_eq!(cam.cooler().unwrap().target_c, Some(-40.0));
        std::thread::sleep(Duration::from_millis(1200));
        assert!(cam.temperature_c().unwrap() < 22.0);
        assert!(cam.cooler().unwrap().power_pct.unwrap() > 0.0);
    }

    #[test]
    fn exposure_changes_brightness() {
        let d = SimulatorDriver::new(SimSky::new());
        let mut cam = d.open("sim0").unwrap();
        cam.set_control(CTRL_SCENE, 1.0).unwrap();
        cam.set_control(CTRL_EXPOSURE_US, 1000.0).unwrap();
        let dark = cam.capture(Duration::from_secs(1)).unwrap().mean_fraction();
        cam.set_control(CTRL_EXPOSURE_US, 4000.0).unwrap();
        let bright = cam.capture(Duration::from_secs(1)).unwrap().mean_fraction();
        assert!(bright > dark * 2.0, "{dark} vs {bright}");
    }

    fn scene(id: u8, controls: &[(&str, f64)]) -> Frame {
        let sky = SimSky::new();
        sky.set_tracking(true); // the free-running sky drifts 15 px/s: the tests look at where things are
        let d = SimulatorDriver::new(sky);
        let mut cam = d.open("sim0").unwrap();
        cam.set_control(CTRL_SCENE, id as f64).unwrap();
        cam.set_control(CTRL_EXPOSURE_US, 2000.0).unwrap();
        for (k, v) in controls { cam.set_control(k, *v).unwrap(); }
        cam.capture(Duration::from_secs(1)).unwrap()
    }

    /// Fraction of the frame above half of the brightest pixel, and the centroid of those pixels.
    fn bright_part(f: &Frame) -> (f64, (f64, f64)) {
        let peak = (0..f.height).flat_map(|y| (0..f.width).map(move |x| (x, y))).map(|(x, y)| f.pixel(x, y)).max().unwrap() as f64;
        let (mut n, mut sx, mut sy) = (0.0, 0.0, 0.0);
        for y in 0..f.height { for x in 0..f.width { if f.pixel(x, y) as f64 > peak * 0.5 { n += 1.0; sx += x as f64; sy += y as f64; } } }
        (n / (f.width as f64 * f.height as f64), (sx / n, sy / n))
    }

    #[test]
    fn the_moon_scene_has_a_phase() {
        let full = bright_part(&scene(2, &[(CTRL_PHASE, 0.5)]));
        let quarter = bright_part(&scene(2, &[(CTRL_PHASE, 0.25)]));
        let new = scene(2, &[(CTRL_PHASE, 0.0)]);
        // a full Moon is a disc of radius 300 (23 % of the frame); at the quarter about half of it is lit, on one side of the centre
        assert!((0.15..0.28).contains(&full.0), "full {:?}", full);
        assert!(quarter.0 < full.0 * 0.7 && quarter.0 > full.0 * 0.25, "quarter {:?} vs full {:?}", quarter, full);
        assert!((full.1.0 - 640.0).abs() < 8.0, "the full Moon is centred: {:?}", full);
        assert!((quarter.1.0 - 640.0).abs() > 40.0, "the lit half is off the centre: {:?}", quarter);
        // the new Moon is nearly dark (earthshine only)
        let peak = (0..new.height).flat_map(|y| (0..new.width).map(move |x| (x, y))).map(|(x, y)| new.pixel(x, y)).max().unwrap() as f64 / 65535.0;
        assert!(peak < 0.12, "new Moon peak {peak}");
    }

    #[test]
    fn the_planet_scene_is_a_small_disc_with_seeing() {
        let f = scene(3, &[]);
        let (frac, (cx, cy)) = bright_part(&f);
        assert!(frac < 0.005 && frac > 0.0005, "a ~25 px planet is a small part of the frame: {frac}");
        assert!((cx - 640.0).abs() < 5.0 && (cy - 480.0).abs() < 5.0, "{cx},{cy}");
        // with seeing the picture moves from frame to frame
        let sky = SimSky::new();
        sky.set_tracking(true);
        let d = SimulatorDriver::new(sky);
        let mut cam = d.open("sim0").unwrap();
        cam.set_control(CTRL_SCENE, 3.0).unwrap();
        cam.set_control(CTRL_SEEING, 3.0).unwrap();
        let mut xs = vec![];
        for _ in 0..6 { xs.push(bright_part(&cam.capture(Duration::from_secs(1)).unwrap()).1.0); }
        let spread = xs.iter().cloned().fold(f64::MIN, f64::max) - xs.iter().cloned().fold(f64::MAX, f64::min);
        assert!(spread > 1.0 && spread < 12.0, "seeing spread {spread} {xs:?}");
    }
    /// One frame of the simulated eclipse at `progress`, with the Sun's centre as the camera drew it.
    fn eclipse_frame(progress: f64) -> (Frame, (f64, f64)) {
        let sky = SimSky::new();
        sky.set_tracking(true);
        let d = SimulatorDriver::new(sky.clone());
        let mut cam = d.open("sim0").unwrap();
        cam.set_control(CTRL_EXPOSURE_US, 2000.0).unwrap();
        cam.set_control(CTRL_ECLIPSE, progress).unwrap();
        let f = cam.capture(Duration::from_secs(1)).unwrap();
        let off = sky.offset();
        (f, (W as f64 / 2.0 + off.x, H as f64 / 2.0 + off.y))
    }

    /// The lit photosphere of a frame at `progress` (inside the Sun's limb, within 4 px of it, brighter than 12 percent of the signal level), grouped into
    /// beads (8-connected): the size in pixels and the mean value of each.
    fn beads(progress: f64) -> Vec<(usize, f64)> {
        let (f, (cx, cy)) = eclipse_frame(progress);
        let level = 2000.0 / 5000.0 * 10f64.powf(0.5) * 0.4;
        let thr = (0.12 * level * 65535.0) as u16;
        let in_band = |x: u32, y: u32| { let r = (x as f64 - cx).hypot(y as f64 - cy); (296.0..300.0).contains(&r) && f.pixel(x, y) >= thr };
        let (x0, x1, y0, y1) = ((cx - 305.0) as u32, (cx + 305.0) as u32, (cy - 305.0) as u32, (cy + 305.0) as u32);
        let mut seen = std::collections::HashSet::new();
        let mut out = vec![];
        for y in y0..y1 {
            for x in x0..x1 {
                if !in_band(x, y) || seen.contains(&(x, y)) { continue; }
                let (mut stack, mut n, mut sum) = (vec![(x, y)], 0usize, 0.0);
                seen.insert((x, y));
                while let Some((px, py)) = stack.pop() {
                    n += 1;
                    sum += f.pixel(px, py) as f64;
                    for (ox, oy) in [(-1i32, -1i32), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                        let (qx, qy) = ((px as i32 + ox) as u32, (py as i32 + oy) as u32);
                        if in_band(qx, qy) && seen.insert((qx, qy)) { stack.push((qx, qy)); }
                    }
                }
                out.push((n, sum / n as f64));
            }
        }
        out
    }

    #[test]
    fn the_limb_profile_has_the_stated_roughness_and_is_smooth_from_pixel_to_pixel() {
        let n = 3600;
        let v: Vec<f64> = (0..n).map(|i| limb_relief(i as f64 / n as f64 * std::f64::consts::TAU)).collect();
        let rms = (v.iter().map(|x| x * x).sum::<f64>() / n as f64).sqrt();
        assert!((rms / LIMB_RELIEF_RMS - 1.0).abs() < 0.12, "rms {rms} against {LIMB_RELIEF_RMS}");
        assert!(v.iter().all(|x| x.abs() <= 4.0 * LIMB_RELIEF_RMS + 1e-12));
        // the Moon's edge is 330 px out and a pixel along it is 0.17 degree: over 0.1 degree the edge moves by a fraction of a pixel
        let step = (0..n).map(|i| (v[(i + 1) % n] - v[i]).abs() * 300.0).fold(0.0, f64::max);
        assert!(step < 0.5, "the edge jumps {step} px in 0.1 degree");
        // a limb with peaks and valleys on both sides of the mean circle
        assert!(v.iter().any(|x| *x > 2.0 * LIMB_RELIEF_RMS) && v.iter().any(|x| *x < -2.0 * LIMB_RELIEF_RMS));
    }

    /// Baily's beads: a few px before totality the crescent is one thin arc; as it thins the Moon's valleys let the Sun through in separate points; then
    /// nothing is left.
    #[test]
    fn the_thinning_crescent_breaks_into_beads_before_totality_and_none_is_left_in_it() {
        // the Moon's centre is |1 - 2p| * 630 px from the Sun's: second contact (a crescent of no width) is at 30 px, p = 0.5 - 30 / 1260
        let p_at = |d: f64| 0.5 - d / 1260.0;
        let early = beads(p_at(40.0)); // a crescent 10 px wide at its thickest
        let early: Vec<(usize, f64)> = early.into_iter().filter(|b| b.0 >= 20).collect(); // (the thread ends may leave a speck)
        assert_eq!(early.len(), 1, "one arc: {early:?}");
        assert!(early[0].0 > 800, "a long arc: {early:?}");
        let mut most = 0;
        for d in [30.4, 31.0, 31.6, 32.2, 32.8, 33.4] {
            let b = beads(p_at(d));
            let b: Vec<(usize, f64)> = b.into_iter().filter(|x| x.0 >= 3).collect(); // a bead is a few pixels
            eprintln!("moon centre {d} px from the Sun's: {} beads {:?}", b.len(), b.iter().map(|x| x.0).collect::<Vec<_>>());
            most = most.max(b.len());
        }
        assert!(most >= 3, "the crescent broke into at most {most} beads");
        assert!(beads(p_at(26.0)).is_empty(), "totality leaves no photosphere");
        assert!(beads(0.5).is_empty());
    }

    /// The diamond ring: just before totality the last bead has a glare round it; in totality the ring of chromosphere is what is left, and the light is a
    /// small part of what it was.
    #[test]
    fn the_last_bead_has_a_glare_and_totality_is_a_brightness_step_with_the_chromosphere_left() {
        let p_at = |d: f64| 0.5 - d / 1260.0;
        let mean = |f: &Frame| f.mean_fraction();
        let (full, _) = eclipse_frame(0.001);
        let (partial, _) = eclipse_frame(0.40);
        let (thread, (cx, cy)) = eclipse_frame(p_at(30.8));
        let (total, _) = eclipse_frame(0.5);
        eprintln!("means: full {:.4} partial {:.4} thread {:.4} total {:.4}", mean(&full), mean(&partial), mean(&thread), mean(&total));
        // the whole Sun to totality: only the prominences (bright in H-alpha, as bright as the disc), the chromosphere and the corona are left
        assert!(mean(&full) > 4.0 * mean(&total), "the light falls by a factor of {} from the whole Sun to totality", mean(&full) / mean(&total));
        assert!(mean(&partial) > mean(&total) && mean(&thread) >= mean(&total));
        // the mean of the pixels between two radii on the side of the Sun away from the Moon (angles 180 +- 50 degrees from the +x axis, y up), without the
        // prominences (at 35, 150 and 250 degrees)
        let ring = |f: &Frame, lo: f64, hi: f64| -> f64 {
            let (mut sum, mut n) = (0.0, 0.0);
            for y in 0..f.height {
                for x in 0..f.width {
                    let (dx, dy) = (x as f64 - cx, y as f64 - cy);
                    let r = dx.hypot(dy);
                    let ang = (-dy).atan2(dx).to_degrees().rem_euclid(360.0);
                    if r >= lo && r < hi && (ang - 180.0).abs() < 50.0 && [150.0, 250.0].iter().all(|a: &f64| (ang - a).abs() > 12.0) { sum += f.pixel(x, y) as f64; n += 1.0; }
                }
            }
            sum / n / 65535.0
        };
        // the glare round the bead: just outside the limb it is brighter than in totality (nothing is lit) or than in the partial phase far from contact
        let (g_thread, g_total, g_partial) = (ring(&thread, 304.0, 325.0), ring(&total, 304.0, 325.0), ring(&partial, 304.0, 325.0));
        eprintln!("glare ring: thread {g_thread:.4} total {g_total:.4} partial {g_partial:.4}");
        assert!(g_thread > 1.5 * g_total && g_thread > 1.5 * g_partial, "the glare round the bead: {g_thread} against {g_total} in totality and {g_partial} in a partial phase");
        // the chromosphere: a bright ring on the limb where the Moon has just left it, hidden behind the Moon in totality and not there in a partial phase
        let (c_thread, c_total, c_partial) = (ring(&thread, 300.5, 302.0), ring(&total, 300.5, 302.0), ring(&partial, 300.5, 302.0));
        eprintln!("chromosphere ring: thread {c_thread:.4} total {c_total:.4} partial {c_partial:.4}");
        assert!(c_thread > 3.0 * c_total && c_thread > 3.0 * c_partial, "chromosphere {c_thread} against {c_total} in totality and {c_partial} in a partial phase");
    }

}

#[cfg(test)]
mod sun_on_open_tests {
    use super::*;
    use skyctl_core::Vec2;

    /// Mean of the first frame of a camera opened now (no sleeps: a frame is paced by its exposure only).
    fn first_frame_mean(sky: &SimSky) -> f64 {
        let mut cam = SimulatorDriver::new(sky.clone()).open("sim0").unwrap();
        cam.capture(Duration::from_millis(500)).unwrap().mean_fraction()
    }

    #[test]
    fn a_camera_opened_after_the_shared_sky_drifted_away_shows_the_sun() {
        let sky = SimSky::new();
        sky.nudge(Vec2::new(-2000.0, 0.0)); // the sky drifted off the frame while nothing tracked it
        let mean = first_frame_mean(&sky);
        assert!(mean > 0.03, "the Sun is out of the frame: mean {mean}");
    }

    #[test]
    fn a_camera_opened_long_after_the_server_started_still_shows_the_sun() {
        // a server up for hours: the free drift of 15 px a second has carried the Sun far off (emulated by a large offset)
        let sky = SimSky::new();
        sky.nudge(Vec2::new(-5000.0, 900.0));
        let mean = first_frame_mean(&sky);
        assert!(mean > 0.03, "the Sun is out of the frame after a long uptime: mean {mean}");
    }
}

/// Averages `bin` x `bin` blocks (the simulated sensor's binning). The size must divide by `bin`; a one-shot-colour mosaic comes out as a mono picture.
/// The star field of scene 4 as brightness (0 to 1) per pixel: [`STAR_COUNT`] fixed stars (the same every time, so a picture can be compared with the
/// last), moved by the mount's offset, Gaussian, none brighter than 0.7 so none clips; the sky between them is faint.
fn star_field(ox: f64, oy: f64, defocus: f64, level: f64) -> Vec<f32> {
    let mut out = vec![0.02f32 * level.min(1.0) as f32; W as usize * H as usize];
    let sigma = (STAR_SIGMA * STAR_SIGMA + (STAR_BLUR * defocus).powi(2)).sqrt();
    let reach = (4.5 * sigma).ceil() as i64;
    let mut seed = 0x2545F4914F6CDD1Du64;
    let mut next = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 11) as f64 / (1u64 << 53) as f64 };
    let scale = level.min(1.0);
    for _ in 0..STAR_COUNT {
        let (sx, sy, a) = (60.0 + next() * (W as f64 - 120.0) + ox, 60.0 + next() * (H as f64 - 120.0) + oy, 0.15 + 0.55 * next());
        // a defocused star spreads its light: the peak falls with the area, so the total stays the same
        let peak = (a * (STAR_SIGMA * STAR_SIGMA / (sigma * sigma)) * scale) as f32;
        for y in (sy as i64 - reach).max(0)..(sy as i64 + reach + 1).min(H as i64) {
            for x in (sx as i64 - reach).max(0)..(sx as i64 + reach + 1).min(W as i64) {
                let d2 = (x as f64 - sx).powi(2) + (y as f64 - sy).powi(2);
                out[y as usize * W as usize + x as usize] += peak * (-d2 / (2.0 * sigma * sigma)).exp() as f32;
            }
        }
    }
    out
}

/// A frame of scene 4 at a known defocus in pixels, independent of any simulated focuser (for tests of what measures stars).
pub fn star_field_frame(defocus_px: f64) -> Frame {
    let f = star_field(0.0, 0.0, defocus_px, 1.0);
    let mut seed = 0x9E3779B97F4A7C15u64;
    let data: Vec<u8> = f.iter().flat_map(|v| {
        seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17;
        let n = ((seed >> 11) as f64 / (1u64 << 53) as f64 - 0.5) * 0.014;
        (((*v as f64 + 0.01 + n).clamp(0.0, 1.0)) * 65535.0).round() as u16
    }.to_le_bytes()).collect();
    Frame::new(W, H, PixelFormat::Mono16, data)
}

fn binned(f: Frame, bin: u32) -> Frame {
    if bin <= 1 { return f; }
    let (w, h, bpp) = ((f.width / bin) as usize, (f.height / bin) as usize, f.format.bytes_per_pixel());
    let fw = f.width as usize;
    let px = |x: usize, y: usize| -> u32 { let i = (y * fw + x) * bpp; if bpp == 2 { u16::from_le_bytes([f.data[i], f.data[i + 1]]) as u32 } else { f.data[i] as u32 } };
    let mut out = Vec::with_capacity(w * h * bpp);
    let b = bin as usize;
    for y in 0..h {
        for x in 0..w {
            let mut sum = 0u32;
            for dy in 0..b { for dx in 0..b { sum += px(x * b + dx, y * b + dy); } }
            let v = sum / (bin * bin);
            if bpp == 2 { out.extend_from_slice(&(v as u16).to_le_bytes()); } else { out.push(v as u8); }
        }
    }
    Frame::new(w as u32, h as u32, f.format, out)
}
