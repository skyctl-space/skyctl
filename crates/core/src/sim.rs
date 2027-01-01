//! Shared state linking the simulated mount and simulated camera, so that
//! guiding / calibration can be exercised end-to-end without hardware.

use crate::Vec2;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Image-space pixels per second moved at 1x sidereal rate.
pub const PX_PER_SIDEREAL: f64 = 15.0;
/// Residual sky drift (px/s) while tracking; simulates imperfect polar alignment.
pub const TRACKING_DRIFT: Vec2 = Vec2::new(0.4, -0.25);
/// Un-tracked drift (px/s).
pub const FREE_DRIFT: Vec2 = Vec2::new(-15.0, 0.0);

/// Direction in image space of positive motion on each mount axis (deliberately
/// rotated so that calibration has something to discover).
pub fn axis_dirs() -> (Vec2, Vec2) {
    let a = 30f64.to_radians();
    (Vec2::new(a.cos(), a.sin()), Vec2::new(-a.sin(), a.cos()))
}

/// The position at which the simulated telescope is in focus.
pub const SIM_BEST_FOCUS: i64 = 4300;
/// Blur in pixels per step away from the best focus.
const SIM_BLUR_PER_STEP: f64 = 1.0 / 40.0;


/// How the simulated mount's axes answer in alt-az mode (`SimSky::set_alt_az`): the azimuth axis moves the picture by cos(altitude) of its turn,
/// the altitude axis' tracking motor runs at `secondary_track` (multiples of sidereal, signed: it turns round at the meridian) and its gears
/// have `backlash_px` of play. The field does not rotate (the guider holds a centre, which a turn about it does not move).
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SimAltAz {
    pub primary_gain: f64,
    pub secondary_track: f64,
    pub backlash_px: f64,
}

#[derive(Debug)]
struct State {
    offset: Vec2,
    last: Instant,
    tracking: bool,
    /// Commanded motion on [primary, secondary] in multiples of sidereal (signed).
    axis_rate: [f64; 2],
    /// How far the sky's clock is from the system clock (tests only, see `crate::clock`); the simulated mount reads it too.
    clock_offset_s: f64,
    /// Tests only: the sign each guide axis moves the picture with against `axis_dirs` (a meridian flip turns the picture: see `set_guide_turn`).
    turn: [f64; 2],
    /// Where the simulated focuser of this sky is (steps), when one is open: the simulated camera blurs its picture by the distance from
    /// [`SIM_BEST_FOCUS`]. Kept per sky (the engine that owns the focuser writes it), so tests that run side by side do not blur each other's picture.
    focus: Option<u32>,
    /// Tests only: how many of the next star-field pictures (scene 4) show no stars (a cloud, a dropped frame), see `set_starless_frames`.
    starless: u32,
    /// Tests only: no drift while tracking (a perfectly polar aligned mount), see `set_no_drift`.
    no_drift: bool,
    /// Tests only: no drift at all, also while not tracking (during a slew), see `set_still`.
    still: bool,
    alt_az: Option<SimAltAz>,
    /// Where the altitude gears sit in their play, 0 to `backlash_px`.
    play: f64,
    /// The simulated defocused star of scene 5 (collimation): see [`CollimSim`].
    collim: CollimSim,
}

/// What the simulated collimation scene needs from outside the camera: where the secondary's shadow sits in the pupil (per cent of the disc's radius)
/// is a start value plus, for each of three screws, the move a quarter turn makes times the quarter turns made so far (a test or a hand turns them
/// through a route that exists only with `SKYCTL_TEST_ROUTES`). The vectors are made up: the app has to learn them.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct CollimSim {
    pub base: (f64, f64),
    pub vectors: [(f64, f64); 3],
    pub turns: [f64; 3],
    /// Where the star is, in pixels from the middle of the frame.
    pub star: (f64, f64),
    /// A Newtonian's secondary is offset on purpose: a collimated one reads `side * intent` (per cent of the radius), the sign following the side of focus (+1 inside, -1 outside).
    pub intent: (f64, f64),
    pub side: f64,
}

impl Default for CollimSim {
    fn default() -> Self {
        // A + B + C is about nothing, as on a real cell
        CollimSim { base: (7.0, -4.0), vectors: [(2.8, 0.9), (-2.6, 1.5), (-0.2, -2.4)], turns: [0.0; 3], star: (0.0, 0.0), intent: (3.0, 0.0), side: 1.0 }
    }
}

impl CollimSim {
    /// The shadow's centre against the disc's centre, per cent of the radius, as the screws stand.
    pub fn shadow_pct(&self) -> (f64, f64) {
        let (mut x, mut y) = (self.base.0 + self.side * self.intent.0, self.base.1 + self.side * self.intent.1);
        for i in 0..3 { x += self.turns[i] * self.vectors[i].0; y += self.turns[i] * self.vectors[i].1; }
        (x, y)
    }
}

impl State {
    /// The picture's motion (px) along each axis for `secs` seconds of the commanded rates `[primary, secondary]` (multiples of sidereal).
    fn moved(&mut self, rate: [f64; 2], secs: f64) -> (f64, f64) {
        let Some(a) = self.alt_az else { return (rate[0] * secs * PX_PER_SIDEREAL, rate[1] * secs * PX_PER_SIDEREAL) };
        // the altitude motor runs at tracking plus command; what the gears pass on, less the sky's own motion, moves the picture
        let track = if self.tracking { a.secondary_track } else { 0.0 };
        let motor = (track + rate[1]) * secs * PX_PER_SIDEREAL;
        let play = a.backlash_px.max(0.0);
        let at = self.play + motor;
        self.play = at.clamp(0.0, play);
        (rate[0] * secs * PX_PER_SIDEREAL * a.primary_gain, (at - self.play) - track * secs * PX_PER_SIDEREAL)
    }
}

#[derive(Clone, Debug)]
pub struct SimSky(Arc<Mutex<State>>, u64);

/// Where the simulated planet's moons are at a Unix time, in the planet's radii from its centre on the SCREEN (x right, y down; the simulated picture
/// is north up with east on the left). Set once by the server (which has the ephemeris; this crate does not), read by the camera simulator's planet scene
/// (`crate::sim::planet_moons_at`); until it is set, and in every test of the crates below the server, the scene draws its two fixed dots.
pub type PlanetMoonsSource = fn(f64) -> Vec<(f64, f64)>;
static PLANET_MOONS: std::sync::OnceLock<PlanetMoonsSource> = std::sync::OnceLock::new();
pub fn set_planet_moons_source(f: PlanetMoonsSource) { let _ = PLANET_MOONS.set(f); }
/// The simulated planet's moons at `unix`, or `None` when no source was set.
pub fn planet_moons_at(unix: f64) -> Option<Vec<(f64, f64)>> { PLANET_MOONS.get().map(|f| f(unix)) }

impl SimSky {
    /// A number no other simulated sky has: test hooks of the simulated mount are kept per sky, so tests that run side by side cannot take each other's.
    pub fn id(&self) -> u64 { self.1 }

    /// Tests only: the sky of this test is computed at the system clock moved by this many seconds (`crate::clock`). Set it before the engine starts.
    pub fn set_clock_offset_s(&self, offset_s: f64) { self.0.lock().unwrap().clock_offset_s = offset_s; }

    /// How far this sky's clock is from the system clock (0 outside tests).
    pub fn clock_offset_s(&self) -> f64 { self.0.lock().unwrap().clock_offset_s }

    /// Tests only (fault injection): the next `n` pictures of the simulated star field (scene 4) show no stars, as under a passing cloud.
    pub fn set_starless_frames(&self, n: u32) { self.0.lock().unwrap().starless = n; }

    /// Whether this picture of the star field is one of the blank ones (`set_starless_frames`); counts it off.
    pub fn take_starless_frame(&self) -> bool {
        let mut g = self.0.lock().unwrap();
        if g.starless == 0 { return false }
        g.starless -= 1;
        true
    }

    /// Where the simulated focuser looking at this sky is (None: no simulated focuser open). Written by the engine that owns it.
    pub fn set_focus(&self, position: Option<u32>) { self.0.lock().unwrap().focus = position; }

    /// The blur (pixels) the simulated focuser's position adds to this sky's picture; 0 with no simulated focuser open.
    pub fn focus_blur(&self) -> f64 {
        self.0.lock().unwrap().focus.map_or(0.0, |p| ((p as i64 - SIM_BEST_FOCUS).abs() as f64 * SIM_BLUR_PER_STEP).min(30.0))
    }

    /// The simulated collimation scene's screws and star (tests and the simulator route).
    pub fn collim(&self) -> CollimSim { self.0.lock().unwrap().collim }
    pub fn set_collim(&self, f: impl FnOnce(&mut CollimSim)) { f(&mut self.0.lock().unwrap().collim) }

    pub fn new() -> SimSky {
        static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        SimSky(Arc::new(Mutex::new(State {
            offset: Vec2::default(),
            last: Instant::now(),
            tracking: false,
            axis_rate: [0.0; 2],
            clock_offset_s: 0.0,
            turn: [1.0, 1.0],
            focus: None,
            starless: 0,
            no_drift: false,
            still: false,
            alt_az: None,
            play: 0.0,
            collim: CollimSim::default(),
        })), NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
    }

    fn advance(s: &mut State) {
        let now = Instant::now();
        let dt = now.duration_since(s.last).as_secs_f64();
        s.last = now;
        let (p, q) = axis_dirs();
        let v = if s.still { Vec2::default() } else if !s.tracking { FREE_DRIFT } else if s.no_drift { Vec2::default() } else { TRACKING_DRIFT };
        let rate = s.axis_rate;
        let (a, b) = s.moved(rate, dt);
        s.offset = s.offset + v * dt + p * (s.turn[0] * a) + q * (s.turn[1] * b);
    }

    /// The simulated mount's axes in alt-az mode (`None`: equatorial, the default).
    pub fn set_alt_az(&self, alt_az: Option<SimAltAz>) {
        let mut s = self.0.lock().unwrap();
        Self::advance(&mut s);
        if s.alt_az.is_none() { s.play = alt_az.map_or(0.0, |a| a.backlash_px / 2.0); }
        s.alt_az = alt_az;
    }

    /// Tests only: the tracking of this sky does not drift.
    pub fn set_no_drift(&self) { self.0.lock().unwrap().no_drift = true; }

    /// Tests only: the sky does not drift at all, tracking or not, so where the picture is after a slew does not depend on how long the slew took.
    pub fn set_still(&self) {
        let mut s = self.0.lock().unwrap();
        Self::advance(&mut s);
        s.still = true;
    }

    pub fn set_tracking(&self, on: bool) {
        let mut s = self.0.lock().unwrap();
        Self::advance(&mut s);
        s.tracking = on;
    }

    /// The rates the mount drives the two axes at now (a test reads whether the mount was stopped).
    pub fn axis_rates(&self) -> [f64; 2] { self.0.lock().unwrap().axis_rate }

    pub fn set_axis_rates(&self, primary: f64, secondary: f64) {
        let mut s = self.0.lock().unwrap();
        Self::advance(&mut s);
        s.axis_rate = [primary, secondary];
    }

    /// Moves the image as a guide pulse of `primary` and `secondary` sidereal-rate multiples times seconds (signed) would have, at once: the exact
    /// displacement of a timed pulse (`Mount::pulse_guide`), whatever the clock does.
    pub fn pulse(&self, primary_sidereal_s: f64, secondary_sidereal_s: f64) {
        let mut s = self.0.lock().unwrap();
        Self::advance(&mut s);
        let (p, q) = axis_dirs();
        // the pulse is a second of its own length at its own rate (the tracking's share of it is in `advance`)
        let track = s.alt_az.map(|a| a.secondary_track);
        if let Some(a) = s.alt_az.as_mut() { a.secondary_track = 0.0; }
        let (a, b) = s.moved([primary_sidereal_s, secondary_sidereal_s], 1.0);
        if let (Some(a), Some(t)) = (s.alt_az.as_mut(), track) { a.secondary_track = t; }
        s.offset = s.offset + p * (s.turn[0] * a) + q * (s.turn[1] * b);
    }

    /// Tests only: the picture after a meridian flip, as a real mount shows it: the guide axes move it the other way round (`-1`), the declination
    /// one unless the mount's Dec command reverses with the pier as well (the ZWO AM3: `secondary` stays `1`). The simulated picture is not turned.
    pub fn set_guide_turn(&self, primary: f64, secondary: f64) {
        let mut s = self.0.lock().unwrap();
        Self::advance(&mut s);
        s.turn = [primary, secondary];
    }

    /// Puts the image back at the frame centre (a new simulated scene starts there).
    pub fn recentre(&self) {
        let mut s = self.0.lock().unwrap();
        Self::advance(&mut s);
        s.offset = Vec2::default();
    }

    /// Moves the Sun image by `d` pixels at once (a test hook: a push off the target for the guider to correct).
    pub fn nudge(&self, d: Vec2) {
        let mut s = self.0.lock().unwrap();
        Self::advance(&mut s);
        s.offset = s.offset + d;
    }

    /// Current displacement of the Sun image from frame centre, in pixels.
    pub fn offset(&self) -> Vec2 {
        let mut s = self.0.lock().unwrap();
        Self::advance(&mut s);
        s.offset
    }
}

impl Default for SimSky {
    fn default() -> Self { Self::new() }
}
