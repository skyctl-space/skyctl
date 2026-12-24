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
    /// Tests only: no drift while tracking (a perfectly polar aligned mount), see `set_no_drift`.
    no_drift: bool,
    /// Tests only: no drift at all, also while not tracking (during a slew), see `set_still`.
    still: bool,
}

#[derive(Clone, Debug)]
pub struct SimSky(Arc<Mutex<State>>, u64);

impl SimSky {
    /// A number no other simulated sky has: test hooks of the simulated mount are kept per sky, so tests that run side by side cannot take each other's.
    pub fn id(&self) -> u64 { self.1 }

    /// Tests only: the sky of this test is computed at the system clock moved by this many seconds (`crate::clock`). Set it before the engine starts.
    pub fn set_clock_offset_s(&self, offset_s: f64) { self.0.lock().unwrap().clock_offset_s = offset_s; }

    /// How far this sky's clock is from the system clock (0 outside tests).
    pub fn clock_offset_s(&self) -> f64 { self.0.lock().unwrap().clock_offset_s }

    /// Where the simulated focuser looking at this sky is (None: no simulated focuser open). Written by the engine that owns it.
    pub fn set_focus(&self, position: Option<u32>) { self.0.lock().unwrap().focus = position; }

    /// The blur (pixels) the simulated focuser's position adds to this sky's picture; 0 with no simulated focuser open.
    pub fn focus_blur(&self) -> f64 {
        self.0.lock().unwrap().focus.map_or(0.0, |p| ((p as i64 - SIM_BEST_FOCUS).abs() as f64 * SIM_BLUR_PER_STEP).min(30.0))
    }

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
            no_drift: false,
            still: false,
        })), NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
    }

    fn advance(s: &mut State) {
        let now = Instant::now();
        let dt = now.duration_since(s.last).as_secs_f64();
        s.last = now;
        let (p, q) = axis_dirs();
        let mut v = if s.still { Vec2::default() } else if !s.tracking { FREE_DRIFT } else if s.no_drift { Vec2::default() } else { TRACKING_DRIFT };
        v = v + p * (s.turn[0] * s.axis_rate[0] * PX_PER_SIDEREAL) + q * (s.turn[1] * s.axis_rate[1] * PX_PER_SIDEREAL);
        s.offset = s.offset + v * dt;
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
        s.offset = s.offset + p * (s.turn[0] * primary_sidereal_s * PX_PER_SIDEREAL) + q * (s.turn[1] * secondary_sidereal_s * PX_PER_SIDEREAL);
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
