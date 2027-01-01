// PHD2's camera-to-mount transform, for the replay's transform check.
//
// Derived from PHD2 (https://github.com/OpenPHDGuiding/phd2, commit 9174a180), src/mount.cpp, Mount::TransformCameraCoordinatesToMountCoordinates
// and Mount::SetCalibration (m_yAngleError). PHD2 is BSD-3-Clause, Copyright (c) 2006-2010 Craig Stark, (c) 2012 Bret McKee,
// (c) 2013-2019 Open PHD Guiding development team, (c) 2013-2020 Bruce Waddington. The licence text is LICENSE.phd2 at the repository root.
// This is a test helper, not shipped; stage 2 brings the product's version into `crates/tracking/src/phd2/output.rs`.

use std::f64::consts::PI;

fn norm_angle(v: f64) -> f64 {
    (v + PI).rem_euclid(2.0 * PI) - PI
}

/// The star's offset in camera pixels to the offset along the mount's two axes, from the calibration angles the log prints (degrees).
pub fn camera_to_mount(dx: f64, dy: f64, x_angle_deg: f64, y_angle_deg: f64) -> (f64, f64) {
    let x_angle = x_angle_deg.to_radians();
    let y_angle_error = norm_angle(x_angle - y_angle_deg.to_radians() + PI / 2.0);
    let hyp = dx.hypot(dy);
    let theta = dy.atan2(dx);
    ((theta - x_angle).cos() * hyp, (theta - (x_angle + y_angle_error)).sin() * hyp)
}
