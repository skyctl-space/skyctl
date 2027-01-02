// The subframe box of the star guider, after PHD2 (https://github.com/OpenPHDGuiding/phd2, commit 9174a18034f2423a5365bffea421b282a08f280c,
// BSD-3-Clause): src/guider_multistar.cpp `GuiderMultiStar::GetBoundingBox` (lines 538 to 593) and `SubframeRect` (533 to 536), the forcing of a
// whole frame in src/guider.cpp `Guider::ForceFullFrame` (276 to 283) and its release (1375 to 1380). Copyright (c) 2006-2010 Craig Stark,
// (c) 2012 Bret McKee, (c) 2013-2019 Open PHD Guiding development team, (c) 2013-2020 Bruce Waddington.
//
// Redistribution and use in source and binary forms, with or without modification, are permitted provided that the conditions of
// PHD2's BSD 3-Clause licence are met: the copyright notice, the list of conditions and the disclaimer are kept (they are in
// LICENSE.phd2 at the repository root, installed in /usr/share/doc/skyctl/), and neither the name of the copyright holders nor the
// names of the contributors are used to endorse or promote this product. THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND
// CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES ARE DISCLAIMED (the full disclaimer is in LICENSE.phd2). SkyCtl is not
// affiliated with or endorsed by the PHD2 project.
//
// What is changed: Rust, no wxWidgets; the star, the lock, the search region, the binning, the sensor and the camera's limits are arguments;
// the box keeps its size near an edge (PHD2 cuts it off at the frame: a driver has a smallest region); the box is aligned to the driver's
// limits (PHD2 leaves that to each camera class); the margin, the whole frame every minute for the picture and the whole frame when the
// lock leaves the box are SkyCtl's own (PHD2 has none of the three).

//! Which part of the guide camera's sensor to read while the star guider runs (stage 7 of the PHD2 parity plan).
//!
//! PHD2's rule (`GetBoundingBox`), as it is at the pinned commit:
//!
//! * The box is a square of `2 * searchRegion + 1` pixels (`SUBFRAME_BOUNDARY_PX` is 0), centred on the rounded position of the star, and cut
//!   off at the frame.
//! * A box is read only while the guider is in the selected, calibrating or guiding state and the primary star was found in the last frame;
//!   a star that was not found gives a whole frame, so the search can look everywhere.
//! * While guiding, the box is centred on the LOCK position as long as the star is within `searchRegion / 3` (integer division) of it, and on
//!   the star when it is further (the box follows the star).
//! * A whole frame is forced after the loop was stopped (and for an automatic selection of the star) and released when a star is selected again.
//!
//! SkyCtl adds: a margin of [`BOX_MARGIN_PX`] around the search region, a whole frame every [`FULL_FRAME_EVERY_S`] seconds (the guide picture),
//! a whole frame when the lock leaves the box (a dither), and whole frames during calibration, the guiding assistant and the selection of stars
//! (the star moves far there, and the secondaries are needed). The pure decision is [`Planner::decide`]; the engine applies it.

use skyctl_core::Vec2;
use skyctl_core::{fit_roi, Roi, RoiLimits};

/// Pixels added to the box on top of `2 * search + 1` (PHD2: none). The driver's smallest region (64 pixels on most cameras) usually decides.
pub const BOX_MARGIN_PX: u32 = 16;
/// The whole frame is read at least this often while a box is read (the picture of the Guiding card, and the secondary stars).
pub const FULL_FRAME_EVERY_S: f64 = 60.0;
/// The lock must lie this many pixels inside the box, on a side where the box does not touch the edge of the sensor.
const LOCK_INSET_PX: f64 = 2.0;

/// Where the box is centred: the lock position while the star is within `search / 3` of it (an integer comparison, as PHD2's
/// `(int) dist > m_searchRegion / 3`), else the star.
pub fn box_centre(star: Vec2, lock: Vec2, search: i32) -> Vec2 {
    if ((star - lock).len() as i32) > search / 3 { star } else { lock }
}

/// The side of the box in frame pixels.
pub fn box_side(search: i32) -> u32 { (2 * search.max(1) + 1) as u32 + BOX_MARGIN_PX }

/// The box, in sensor pixels, as the camera takes it: centred on `centre` (frame pixels), `search` pixels of search region, `bin` the binning
/// (a frame pixel is `bin` sensor pixels), the size rounded UP to the driver's steps and at least its smallest region, the corner inside the sensor.
/// `None` when the box would be as large as the sensor (nothing to gain) or the driver refuses it.
pub fn subframe_roi(centre: Vec2, search: i32, bin: u32, sensor: (u32, u32), lim: &RoiLimits) -> Option<Roi> {
    let b = bin.max(1);
    let up = |v: u32, st: u32| v.div_ceil(st.max(1)) * st.max(1);
    let side = box_side(search) * b;
    let (w, h) = (up(side.max(lim.min_w), lim.step_w), up(side.max(lim.min_h), lim.step_h));
    if w >= sensor.0 || h >= sensor.1 { return None; }
    let half = |n: u32| (n / 2) as i64;
    let x = ((centre.x.round() as i64) * b as i64 - half(w)).clamp(0, (sensor.0 - w) as i64) as u32;
    let y = ((centre.y.round() as i64) * b as i64 - half(h)).clamp(0, (sensor.1 - h) as i64) as u32;
    fit_roi(Roi { x, y, width: w, height: h }, sensor, lim).ok()
}

/// Does the box hold the lock position (frame pixels), with [`LOCK_INSET_PX`] to spare on every side that is not the edge of the sensor?
pub fn box_holds_lock(roi: &Roi, lock: Vec2, bin: u32, sensor: (u32, u32)) -> bool {
    let b = bin.max(1) as f64;
    let (x0, x1) = (roi.x as f64 / b, (roi.x + roi.width) as f64 / b);
    let (y0, y1) = (roi.y as f64 / b, (roi.y + roi.height) as f64 / b);
    let inset = |edge: bool| if edge { 0.0 } else { LOCK_INSET_PX };
    lock.x >= x0 + inset(roi.x == 0) && lock.x < x1 - inset(roi.x + roi.width >= sensor.0)
        && lock.y >= y0 + inset(roi.y == 0) && lock.y < y1 - inset(roi.y + roi.height >= sensor.1)
}

/// What the planner looks at for one frame.
#[derive(Clone, Copy, Debug)]
pub struct Inputs {
    /// The person wants boxes, and the camera can read one.
    pub wanted: bool,
    /// The guider is guiding (not selecting, calibrating or running the assistant).
    pub guiding: bool,
    /// Where the star was in the last measured frame (frame pixels), `None` when it was not found.
    pub star: Option<Vec2>,
    pub lock: Vec2,
    pub search: i32,
    pub bin: u32,
    pub sensor: (u32, u32),
    /// Seconds on any steady clock.
    pub now_s: f64,
}

/// What to read next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Decision {
    Full(FullReason),
    Box(Roi),
}

/// Why the whole frame is read (for the log and the status).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FullReason {
    /// Boxes are not wanted, or not possible, or the guider is not guiding: nothing special.
    Off,
    /// No whole frame has been seen since the box began, or no star was measured yet.
    Start,
    /// The star was not found in the last frame.
    Lost,
    /// A minute since the last whole frame.
    Picture,
    /// The lock left the box (a dither), or the box would not fit.
    LockMoved,
}

/// The decision, frame by frame. It remembers when the whole frame was last seen.
#[derive(Clone, Debug, Default)]
pub struct Planner {
    last_full_s: Option<f64>,
}

impl Planner {
    pub fn new() -> Planner { Planner::default() }

    /// A whole frame came (whatever the reason it was read).
    pub fn note_full_frame(&mut self, now_s: f64) { self.last_full_s = Some(now_s); }

    /// Seconds since the last whole frame.
    pub fn full_age_s(&self, now_s: f64) -> Option<f64> { self.last_full_s.map(|t| (now_s - t).max(0.0)) }

    /// The next frame: a box, or the whole frame and the reason.
    pub fn decide(&self, i: &Inputs, lim: &RoiLimits) -> Decision {
        if !i.wanted || !i.guiding { return Decision::Full(FullReason::Off); }
        let Some(star) = i.star else { return Decision::Full(FullReason::Lost) };
        let Some(last) = self.last_full_s else { return Decision::Full(FullReason::Start) };
        if i.now_s - last >= FULL_FRAME_EVERY_S { return Decision::Full(FullReason::Picture); }
        let Some(roi) = subframe_roi(box_centre(star, i.lock, i.search), i.search, i.bin, i.sensor, lim) else { return Decision::Full(FullReason::Off) };
        if !box_holds_lock(&roi, i.lock, i.bin, i.sensor) { return Decision::Full(FullReason::LockMoved); }
        Decision::Box(roi)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASI: RoiLimits = RoiLimits { step_x: 2, step_y: 2, step_w: 8, step_h: 2, min_w: 64, min_h: 64 };
    const SENSOR: (u32, u32) = (1280, 960);

    fn inputs(star: Option<Vec2>, lock: Vec2) -> Inputs {
        Inputs { wanted: true, guiding: true, star, lock, search: 12, bin: 1, sensor: SENSOR, now_s: 10.0 }
    }

    #[test]
    fn the_centre_is_the_lock_until_the_star_is_more_than_a_third_of_the_search_region_away() {
        let lock = Vec2::new(500.0, 400.0);
        assert_eq!(box_centre(Vec2::new(503.9, 400.0), lock, 12), lock, "3.9 px: the int is 3, not over 4");
        assert_eq!(box_centre(Vec2::new(504.9, 400.0), lock, 12), lock, "4.9 truncates to 4: still the lock");
        assert_eq!(box_centre(Vec2::new(505.1, 400.0), lock, 12), Vec2::new(505.1, 400.0));
        assert_eq!(box_centre(Vec2::new(500.0, 408.0), lock, 15), Vec2::new(500.0, 408.0), "15 / 3 = 5: 8 px is more");
    }

    #[test]
    fn the_box_is_phd2s_square_plus_the_margin_and_the_drivers_smallest_region() {
        assert_eq!(box_side(15), 31 + BOX_MARGIN_PX);
        let r = subframe_roi(Vec2::new(640.0, 480.0), 12, 1, SENSOR, &ASI).unwrap();
        assert_eq!((r.width, r.height), (64, 64), "41 px asked, the camera reads at least 64");
        assert_eq!((r.x, r.y), (608, 448));
        let big = subframe_roi(Vec2::new(640.0, 480.0), 50, 1, SENSOR, &ASI).unwrap();
        assert_eq!((big.width, big.height), (120, 117 + 1), "101 + 16 = 117: rounded up to the steps (8 wide, 2 high)");
        // binned 2x: a frame pixel is two sensor pixels
        let r2 = subframe_roi(Vec2::new(320.0, 240.0), 12, 2, SENSOR, &ASI).unwrap();
        assert_eq!((r2.width, r2.height), (88, 82), "41 frame px = 82 sensor px: 88 wide (8 steps), 82 high");
    }

    #[test]
    fn a_box_as_big_as_the_sensor_is_no_box() {
        assert_eq!(subframe_roi(Vec2::new(30.0, 30.0), 12, 1, (64, 64), &ASI), None);
        assert_eq!(subframe_roi(Vec2::new(30.0, 30.0), 12, 1, (640, 64), &ASI), None);
    }

    #[test]
    fn near_every_edge_and_corner_the_box_keeps_its_size_stays_inside_and_holds_a_lock_three_pixels_from_the_edge() {
        for (x, y) in [(3.0, 480.0), (1276.0, 480.0), (640.0, 3.0), (640.0, 956.0), (3.0, 3.0), (1276.0, 3.0), (3.0, 956.0), (1276.0, 956.0)] {
            let p = Vec2::new(x, y);
            let r = subframe_roi(box_centre(p, p, 12), 12, 1, SENSOR, &ASI).unwrap();
            assert_eq!((r.width, r.height), (64, 64), "{x},{y}");
            assert!(r.x + r.width <= SENSOR.0 && r.y + r.height <= SENSOR.1, "{r:?} inside the sensor");
            assert_eq!((r.x % 2, r.y % 2, r.width % 8), (0, 0, 0), "aligned to the driver's steps: {r:?}");
            assert!(p.x >= r.x as f64 && p.x < (r.x + r.width) as f64 && p.y >= r.y as f64 && p.y < (r.y + r.height) as f64, "the box holds {x},{y}: {r:?}");
            assert!(box_holds_lock(&r, p, 1, SENSOR), "{x},{y} counts as inside at the edge: {r:?}");
        }
    }

    #[test]
    fn the_planner_reads_the_whole_frame_for_every_reason_and_a_box_otherwise() {
        let lock = Vec2::new(640.0, 480.0);
        let lim = ASI;
        let mut p = Planner::new();
        assert_eq!(p.decide(&inputs(Some(lock), lock), &lim), Decision::Full(FullReason::Start), "no whole frame seen yet");
        p.note_full_frame(5.0);
        assert!(matches!(p.decide(&inputs(Some(lock), lock), &lim), Decision::Box(_)));
        assert_eq!(p.decide(&inputs(None, lock), &lim), Decision::Full(FullReason::Lost), "a lost star: whole frame at once");
        assert_eq!(p.decide(&Inputs { wanted: false, ..inputs(Some(lock), lock) }, &lim), Decision::Full(FullReason::Off));
        assert_eq!(p.decide(&Inputs { guiding: false, ..inputs(Some(lock), lock) }, &lim), Decision::Full(FullReason::Off), "calibrating, selecting, the assistant");
        assert_eq!(p.decide(&Inputs { now_s: 5.0 + FULL_FRAME_EVERY_S, ..inputs(Some(lock), lock) }, &lim), Decision::Full(FullReason::Picture));
        assert!(matches!(p.decide(&Inputs { now_s: 5.0 + FULL_FRAME_EVERY_S - 0.1, ..inputs(Some(lock), lock) }, &lim), Decision::Box(_)));
        // a dither that leaves the box: the star is still here, the lock is 40 px away
        assert_eq!(p.decide(&inputs(Some(lock), Vec2::new(680.0, 480.0)), &lim), Decision::Full(FullReason::LockMoved));
        // a small dither stays in the box
        assert!(matches!(p.decide(&inputs(Some(lock), Vec2::new(646.0, 484.0)), &lim), Decision::Box(_)));
        p.note_full_frame(100.0);
        assert!(matches!(p.decide(&Inputs { now_s: 101.0, ..inputs(Some(lock), lock) }, &lim), Decision::Box(_)));
        assert_eq!(p.full_age_s(130.0), Some(30.0));
    }
}
