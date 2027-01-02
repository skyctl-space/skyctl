// The square-spiral dither and the lock position's four reflections, ported from PHD2
// (https://github.com/OpenPHDGuiding/phd2, commit 9174a18034f2423a5365bffea421b282a08f280c, BSD-3-Clause): src/myframe.cpp
// `DitherSpiral::Reset` and `DitherSpiral::GetDither` (lines 2017 to 2068), src/guider.cpp `Guider::MoveLockPosition` (lines 838 to 929)
// with `edgeDist` and `SetLockPosition`'s bounds, src/guider_multistar.cpp `IsValidLockPosition` (1078 to 1084) and src/mount.cpp
// `Mount::TransformMountCoordinatesToCameraCoordinates` (1180 to 1220). Copyright (c) 2006-2010 Craig Stark, (c) 2012 Bret McKee,
// (c) 2013-2019 Open PHD Guiding development team, (c) 2013-2020 Bruce Waddington.
//
// Redistribution and use in source and binary forms, with or without modification, are permitted provided that the conditions of
// PHD2's BSD 3-Clause licence are met: the copyright notice, the list of conditions and the disclaimer are kept (they are in
// LICENSE.phd2 at the repository root, installed in /usr/share/doc/skyctl/), and neither the name of the copyright holders nor the
// names of the contributors are used to endorse or promote this product. THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND
// CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES ARE DISCLAIMED (the full disclaimer is in LICENSE.phd2). SkyCtl is not
// affiliated with or endorsed by the PHD2 project.
//
// What is changed: Rust, no wxWidgets, no debug log; the frame size, the search region, the calibration and the lock position are
// arguments (PHD2 reads them from its guider and mount objects); the checks that the mount is calibrated and that the guider has an image
// belong to the caller; the fast re-centre state is returned, not stored.

//! The spiral dither, the mount-to-camera transform of a lock move and the reflections that keep the lock inside the frame.

use super::output::MountCal;
use std::f64::consts::PI;

/// PHD2's `DitherSpiral`: the square spiral of dither steps, in mount-axis units (the caller multiplies by the amount).
///
/// With both axes the steps go (0, 1), (1, 0), (0, -1), (0, -1), (-1, 0), ...; RA only gives the positions 0, 1, -1, -2, 2, 3, ...
/// Switching between RA only and both axes starts the spiral again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DitherSpiral {
    x: i32,
    y: i32,
    dx: i32,
    dy: i32,
    prev_ra_only: bool,
}

impl Default for DitherSpiral {
    fn default() -> Self {
        DitherSpiral::new()
    }
}

impl DitherSpiral {
    pub fn new() -> DitherSpiral {
        DitherSpiral { x: 0, y: 0, dx: -1, dy: 0, prev_ra_only: false }
    }

    /// `Reset()`: PHD2 does it every time guiding starts.
    pub fn reset(&mut self) {
        *self = DitherSpiral::new();
    }

    /// `GetDither(amount, raOnly)`: the next step `(dRA, dDec)` in the mount's axes, in the unit of `amount` (pixels).
    pub fn get_dither(&mut self, amount: f64, ra_only: bool) -> (f64, f64) {
        // reset state when switching between ra only and ra/dec
        if ra_only != self.prev_ra_only {
            self.reset();
            self.prev_ra_only = ra_only;
        }
        if ra_only {
            // x = 0,1,-1,-2,2,3,-3,-4,4,5,...
            self.rot();
            let x0 = self.x;
            if self.dy == 0 {
                self.x = -self.x;
            } else {
                self.x += self.dy;
            }
            (f64::from(self.x - x0) * amount, 0.0)
        } else {
            let (x, y) = (self.x, self.y);
            if x == y || (x > 0 && x == -y) || (x <= 0 && y == 1 - x) {
                self.rot();
            }
            self.x += self.dx;
            self.y += self.dy;
            (f64::from(self.dx) * amount, f64::from(self.dy) * amount)
        }
    }

    /// `ROT`: the direction turns a quarter.
    fn rot(&mut self) {
        let t = -self.dx;
        self.dx = self.dy;
        self.dy = t;
    }
}

/// `Mount::TransformMountCoordinatesToCameraCoordinates`: a vector along the mount's axes (RA, Dec) as the camera's pixels. A camera that is
/// mirrored (a Dec axis error over 90 degrees) turns the angle the other way. `None` when the vector is not finite.
pub fn mount_to_camera(cal: &MountCal, mount: (f64, f64)) -> Option<(f64, f64)> {
    if !(mount.0.is_finite() && mount.1.is_finite()) {
        return None;
    }
    let hyp = mount.0.hypot(mount.1);
    let mut mount_theta = if mount.0 != 0.0 || mount.1 != 0.0 { mount.1.atan2(mount.0) } else { 0.0 };
    if cal.y_angle_error().abs() > PI / 2.0 {
        mount_theta = -mount_theta;
    }
    let x_angle = mount_theta + cal.x_angle;
    Some((x_angle.cos() * hyp, x_angle.sin() * hyp))
}

/// What the lock position has to stay inside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LockFrame {
    /// The guide image's size in pixels.
    pub width: usize,
    pub height: usize,
    /// The search region (PHD2's default is 15 pixels): a lock nearer than `search_region + 1` to an edge would lose its star.
    pub search_region: i32,
}

impl LockFrame {
    /// `GuiderMultiStar::IsValidLockPosition`.
    pub fn is_valid_lock(&self, p: (f64, f64)) -> bool {
        let sr = f64::from(self.search_region);
        p.0 >= 1.0 + sr && p.0 + 1.0 + sr < self.width as f64 && p.1 >= 1.0 + sr && p.1 + 1.0 + sr < self.height as f64
    }

    /// PHD2's `edgeDist`: the distance to the nearest edge.
    pub fn edge_dist(&self, p: (f64, f64)) -> f64 {
        p.0.min((self.width as f64 - p.0).min(p.1.min(self.height as f64 - p.1)))
    }

    /// `SetLockPosition`'s bounds (an error outside the image).
    fn in_image(&self, p: (f64, f64)) -> bool {
        p.0.is_finite() && p.1.is_finite() && p.0 >= 0.0 && p.0 < self.width as f64 && p.1 >= 0.0 && p.1 < self.height as f64
    }
}

/// The fast re-centre state a lock move leaves (`m_ditherRecenterDir`, `m_ditherRecenterStep`): the signs to come back by and the step of each
/// axis, a bit less than the search region (0.7 of it) so that the star is not lost.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recenter {
    pub dir: (i32, i32),
    pub step: (f64, f64),
}

/// A lock move that was made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LockMove {
    /// The new lock position.
    pub lock: (f64, f64),
    /// The dither as asked for, turned to the reflection that was used (each component times 1 or -1), in the mount's axes.
    pub mount_delta: (f64, f64),
    /// The move of the lock in the camera's pixels.
    pub camera_delta: (f64, f64),
    /// The reflection used: `(sx, sy)`, each 1 or -1; `(1, 1)` is the dither as asked for.
    pub reflection: (i32, i32),
    /// Whether the new position is a valid lock position (false only when no reflection was, and the farthest from the edge was taken).
    pub valid: bool,
    /// The distance the picture has to come back: `|camera_delta|`, and `|mount RA|` (PHD2 adds both to its running average distances at once so
    /// the settle sees the dither right away).
    pub distance: f64,
    pub ra_distance: f64,
    pub recenter: Option<Recenter>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockMoveError {
    /// The dither is not a number.
    InvalidDelta,
    /// The reflection that was chosen leaves the image altogether (`SetLockPosition` refuses it): the lock is not moved.
    OutsideImage,
}

/// `Guider::MoveLockPosition`: moves the lock position by a dither given along the mount's axes. The dither is turned to camera pixels through
/// the calibration; if the new place is not a valid lock position (too near an edge for the search region), the four reflections of the
/// dither, (+,+), (-,+), (+,-) and (-,-) along the RA and Dec axes, are tried in that order and the first that is valid is used, else the one that
/// ends farthest from the edge.
///
/// `fast_recenter` asks for PHD2's fast re-centre state (which the star guider does not use yet); `max_move_px` is the search region.
pub fn move_lock_position(lock: (f64, f64), mount_delta: (f64, f64), cal: &MountCal, frame: &LockFrame, fast_recenter: bool) -> Result<LockMove, LockMoveError> {
    if !(mount_delta.0.is_finite() && mount_delta.1.is_finite()) {
        return Err(LockMoveError::InvalidDelta);
    }
    let mut best: Option<((f64, f64), (f64, f64), (i32, i32), f64)> = None;
    let mut chosen: Option<((f64, f64), (f64, f64), (i32, i32))> = None;
    for q in 0..4 {
        let sx = 1 - ((q & 1) << 1);
        let sy = 1 - (q & 2);
        let tmp_mount = (mount_delta.0 * f64::from(sx), mount_delta.1 * f64::from(sy));
        let tmp_camera = mount_to_camera(cal, tmp_mount).ok_or(LockMoveError::InvalidDelta)?;
        let at = (lock.0 + tmp_camera.0, lock.1 + tmp_camera.1);
        if frame.is_valid_lock(at) {
            chosen = Some((tmp_camera, tmp_mount, (sx, sy)));
            break;
        }
        let d = frame.edge_dist(at);
        if q == 0 || best.is_none_or(|b| d > b.3) {
            best = Some((tmp_camera, tmp_mount, (sx, sy), d));
        }
    }
    let (camera_delta, mount_delta, reflection) = chosen.unwrap_or_else(|| {
        let b = best.expect("four tries were made");
        (b.0, b.1, b.2)
    });
    let new_lock = (lock.0 + camera_delta.0, lock.1 + camera_delta.1);
    if !frame.in_image(new_lock) {
        return Err(LockMoveError::OutsideImage);
    }
    let distance = camera_delta.0.hypot(camera_delta.1);
    let ra_distance = mount_delta.0.abs();
    // A zero-length dither is allowed as a way of starting a settle, but it has no direction to come back by.
    let recenter = (fast_recenter && distance != 0.0).then(|| {
        let remaining = (mount_delta.0.abs(), mount_delta.1.abs());
        let dir = (if mount_delta.0 < 0.0 { 1 } else { -1 }, if mount_delta.1 < 0.0 { 1 } else { -1 });
        let f = (f64::from(frame.search_region) * 0.7) / remaining.0.hypot(remaining.1);
        Recenter { dir, step: (f * remaining.0, f * remaining.1) }
    });
    Ok(LockMove { lock: new_lock, mount_delta, camera_delta, reflection, valid: frame.is_valid_lock(new_lock), distance, ra_distance, recenter })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cal(x: f64, y: f64) -> MountCal {
        MountCal { x_angle: x, y_angle: y, x_rate: 1.0, y_rate: 1.0 }
    }

    #[test]
    fn the_spiral_goes_round_and_ra_only_goes_out_and_back() {
        let mut s = DitherSpiral::new();
        let first: Vec<(f64, f64)> = (0..8).map(|_| s.get_dither(1.0, false)).collect();
        assert_eq!(first, vec![(0.0, 1.0), (1.0, 0.0), (0.0, -1.0), (0.0, -1.0), (-1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, 1.0)]);
        let mut r = DitherSpiral::new();
        let mut x = 0.0;
        let xs: Vec<f64> = (0..10)
            .map(|_| {
                let (d, dec) = r.get_dither(1.0, true);
                assert_eq!(dec, 0.0);
                x += d;
                x
            })
            .collect();
        // PHD2's comment: x = 0,1,-1,-2,2,3,-3,-4,4,5
        assert_eq!(xs, vec![1.0, -1.0, -2.0, 2.0, 3.0, -3.0, -4.0, 4.0, 5.0, -5.0]);
    }

    #[test]
    fn switching_between_ra_only_and_both_axes_starts_again() {
        let mut s = DitherSpiral::new();
        let a = s.get_dither(2.0, false);
        s.get_dither(2.0, false);
        s.get_dither(2.0, true);
        assert_eq!(s.get_dither(2.0, false), a);
    }

    #[test]
    fn a_lock_far_from_the_edge_moves_as_asked() {
        let f = LockFrame { width: 1280, height: 960, search_region: 15 };
        let m = move_lock_position((640.0, 480.0), (3.0, 4.0), &cal(0.0, PI / 2.0), &f, false).unwrap();
        assert_eq!(m.reflection, (1, 1));
        assert!((m.camera_delta.0 - 3.0).abs() < 1e-12 && (m.camera_delta.1 - 4.0).abs() < 1e-12, "{:?}", m.camera_delta);
        assert!((m.distance - 5.0).abs() < 1e-12 && m.ra_distance == 3.0 && m.valid && m.recenter.is_none());
    }

    #[test]
    fn near_an_edge_the_dither_is_reflected_and_a_lock_in_a_corner_takes_the_best_it_can() {
        let f = LockFrame { width: 200, height: 200, search_region: 15 };
        // 17 from the left edge: a dither of -4 along x would end at 13, inside the search margin (16): the reflection (-1, 1) goes the other way
        let m = move_lock_position((17.0, 100.0), (-4.0, 0.0), &cal(0.0, PI / 2.0), &f, false).unwrap();
        assert_eq!(m.reflection, (-1, 1));
        assert!((m.lock.0 - 21.0).abs() < 1e-12 && m.valid);
        // a frame so small that nothing is valid: the farthest from the edge
        let tiny = LockFrame { width: 30, height: 30, search_region: 15 };
        let m = move_lock_position((13.0, 15.0), (-2.0, 0.0), &cal(0.0, PI / 2.0), &tiny, false).unwrap();
        assert!(!m.valid);
        assert_eq!(m.reflection, (-1, 1), "13 + 2 is nearer the middle than 11");
        assert_eq!(move_lock_position((13.0, 15.0), (f64::NAN, 0.0), &cal(0.0, 0.0), &tiny, false), Err(LockMoveError::InvalidDelta));
        // a dither that leaves the image is refused, the lock stays
        assert_eq!(move_lock_position((5.0, 5.0), (-50.0, -50.0), &cal(0.0, PI / 2.0), &LockFrame { width: 20, height: 20, search_region: 15 }, false), Err(LockMoveError::OutsideImage));
    }

    #[test]
    fn a_mirrored_camera_turns_the_dec_axis_the_other_way() {
        // Dec axis error near 180 degrees: a positive Dec step goes to the other side of the RA axis
        let plain = mount_to_camera(&cal(0.0, PI / 2.0), (0.0, 1.0)).unwrap();
        let mirrored = mount_to_camera(&cal(0.0, -PI / 2.0), (0.0, 1.0)).unwrap();
        assert!((plain.1 - 1.0).abs() < 1e-12 && (mirrored.1 + 1.0).abs() < 1e-12, "{plain:?} {mirrored:?}");
    }

    #[test]
    fn the_fast_recentre_step_is_seven_tenths_of_the_search_region() {
        let f = LockFrame { width: 1280, height: 960, search_region: 20 };
        let m = move_lock_position((640.0, 480.0), (-3.0, 4.0), &cal(0.0, PI / 2.0), &f, true).unwrap();
        let r = m.recenter.unwrap();
        assert_eq!(r.dir, (1, -1));
        assert!((r.step.0 - 8.4).abs() < 1e-12 && (r.step.1 - 11.2).abs() < 1e-12, "{:?}", r.step);
        assert!(move_lock_position((640.0, 480.0), (0.0, 0.0), &cal(0.0, PI / 2.0), &f, true).unwrap().recenter.is_none());
    }
}
