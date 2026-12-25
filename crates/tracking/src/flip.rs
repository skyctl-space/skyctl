//! Meridian flip bookkeeping: where things were before the flip, where they should be after, and how the image and the
//! guiding calibration change when the mount (and with it the camera) turns over.
//!
//! After a flip the camera has turned half a revolution about the optical axis, so the image is rotated by 180 degrees:
//! a point at (x, y) in a `w` x `h` frame appears at (w - x, h - y), and moving an axis in the same direction as before
//! now moves the image the opposite way, i.e. both calibration directions are negated, EXCEPT on a mount whose declination guide command
//! follows the pier side (the ZWO AM3, measured 2026-12-12 and 2026-12-13): there the declination command reverses with the pier as
//! well, which cancels the half turn of the picture, so only the right ascension direction is negated.

use crate::Calibration;
use skyctl_core::{Mat2, Vec2};

/// Where a frame position ends up after the image is rotated by 180 degrees.
pub fn flipped_position(p: Vec2, width: f64, height: f64) -> Vec2 {
    Vec2::new(width - p.x, height - p.y)
}

/// The guiding calibration for the flipped image (rates unchanged). The right ascension direction is always reversed. The declination direction is
/// reversed too, unless `dec_follows_pier`: the mount's declination guide command itself changes sense with the pier side (PHD2 calls the setting
/// "reverse Dec output after meridian flip"), so its picture direction is the same as before the flip.
pub fn flipped_calibration(c: &Calibration, dec_follows_pier: bool) -> Option<Calibration> {
    let p = Vec2::new(-c.primary_dir.x, -c.primary_dir.y);
    let s = if dec_follows_pier { c.secondary_dir } else { Vec2::new(-c.secondary_dir.x, -c.secondary_dir.y) };
    Some(Calibration { primary_dir: p, secondary_dir: s, img_to_axes: Mat2::from_cols(p, s).invert()?, rate: c.rate, altaz: c.altaz })
}

/// Which orientation the image has after the flip, decided from where the Sun actually appears: the mount may or may
/// not have turned over, so the target is whichever of "unchanged" and "rotated" is closer to the observed position.
/// Returns (target, rotated).
pub fn choose_target(before: Vec2, observed: Vec2, width: f64, height: f64) -> (Vec2, bool) {
    choose_target_in_region(before, observed, width, height, &RegionGeometry::whole_frame(width, height))
}

/// Where the camera's frame sits on the sensor: the frame is the whole sensor, or a region of interest (possibly binned).
/// A frame position (x, y) is the sensor position (`origin_x + x * scale`, `origin_y + y * scale`), `scale` being the sensor pixels
/// per frame pixel (the region's width in sensor pixels over the frame's width: 2 with 2x2 binning).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RegionGeometry {
    pub sensor_w: f64,
    pub sensor_h: f64,
    pub origin_x: f64,
    pub origin_y: f64,
    pub scale: f64,
}

impl RegionGeometry {
    /// No region: the frame is the sensor.
    pub fn whole_frame(width: f64, height: f64) -> Self {
        Self { sensor_w: width, sensor_h: height, origin_x: 0.0, origin_y: 0.0, scale: 1.0 }
    }

    /// The sensor position of a frame position.
    pub fn to_sensor(&self, p: Vec2) -> Vec2 {
        Vec2::new(self.origin_x + p.x * self.scale, self.origin_y + p.y * self.scale)
    }

    /// Where the optics put a point after the camera turns half a revolution about the optical axis, which is the middle of the
    /// SENSOR, in frame coordinates. It is `(w - x, h - y)` only when the frame is centred on the sensor; with an off-centre region
    /// it is `((sensor_w - 2 * origin_x) / scale - x, ...)`, and it can lie outside the frame (then the picture does not show it).
    pub fn landing(&self, p: Vec2) -> Vec2 {
        Vec2::new((self.sensor_w - 2.0 * self.origin_x) / self.scale - p.x, (self.sensor_h - 2.0 * self.origin_y) / self.scale - p.y)
    }

    /// Whether a frame position is inside the frame of `width` x `height`.
    pub fn in_frame(p: Vec2, width: f64, height: f64) -> bool {
        p.x >= 0.0 && p.y >= 0.0 && p.x <= width && p.y <= height
    }
}

/// `choose_target` for a frame that may be a region of interest. Whether the image turned over is decided against where the optics
/// put the Sun (`region.landing(before)`), not the middle of the region. The TARGET after a turned-over flip is still `(w - x, h - y)`
/// in frame coordinates: turning the recorded region half a revolution about its own centre then shows the Sun framed as before.
/// Returns (target, rotated).
pub fn choose_target_in_region(before: Vec2, observed: Vec2, width: f64, height: f64, region: &RegionGeometry) -> (Vec2, bool) {
    let landed = region.landing(before);
    if (observed - landed).len() < (observed - before).len() { (flipped_position(before, width, height), true) } else { (before, false) }
}

/// Hour angle of the Sun in hours (-12..12; negative = before the meridian) from its right ascension and the local
/// sidereal time, and the minutes until (negative: since) it crosses the meridian, using the Sun's own day length.
pub fn meridian_timing(ra_hours: f64, lst_hours: f64) -> (f64, f64) {
    let mut ha = (lst_hours - ra_hours).rem_euclid(24.0);
    if ha > 12.0 {
        ha -= 24.0;
    }
    (ha, -ha * 60.0 * 1.002738)
}

/// Hour angle in hours and minutes to the meridian for a body whose hour angle grows by `rate` hours per hour of time (see
/// `bodies::hour_angle_rate`). Negative minutes: it crossed that long ago.
pub fn meridian_timing_at_rate(ra_hours: f64, lst_hours: f64, rate: f64) -> (f64, f64) {
    let (ha, _) = meridian_timing(ra_hours, lst_hours);
    (ha, -ha * 60.0 / rate.max(0.1))
}

/// A pointing, then a pointing after the flip with the aim of landing in the same place.
/// Target of the flip GoTo: where the user pointed, carried along by the Sun's own motion in the meantime.
pub fn carried_target(pointing: (f64, f64), sun_then: (f64, f64), sun_now: (f64, f64)) -> (f64, f64) {
    ((pointing.0 + (sun_now.0 - sun_then.0)).rem_euclid(24.0), (pointing.1 + (sun_now.1 - sun_then.1)).clamp(-90.0, 90.0))
}

/// A mount that is past its meridian when it is sent to the position it was already at turns over: the firmware puts it on the other side.
/// Used when the Sun cannot be seen after the flip (the image cannot say), and nothing in the mount's reply is known to say it.
pub fn expect_turn_over(mount_hour_angle_h: f64) -> bool {
    mount_hour_angle_h > 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mount_past_its_meridian_turns_over() {
        assert!(expect_turn_over(0.05) && !expect_turn_over(-0.03), "2.7 minutes short of its meridian the mount did not turn over");
    }

    use super::*;

    #[test]
    fn the_image_rotates_a_half_turn() {
        let p = flipped_position(Vec2::new(300.0, 200.0), 1000.0, 800.0);
        assert_eq!((p.x, p.y), (700.0, 600.0));
        let back = flipped_position(p, 1000.0, 800.0);
        assert_eq!((back.x, back.y), (300.0, 200.0));
    }

    #[test]
    fn calibration_flips_sign_and_still_inverts() {
        let c = Calibration::from_motion(Vec2::new(10.0, 1.0), Vec2::new(-1.0, 10.0), 4.0, 0.5).unwrap();
        let f = flipped_calibration(&c, false).unwrap();
        assert!((f.primary_dir.x + c.primary_dir.x).abs() < 1e-12 && (f.secondary_dir.y + c.secondary_dir.y).abs() < 1e-12);
        // a pixel offset needs the opposite axis command after the flip
        let off = Vec2::new(30.0, -20.0);
        let (a, b) = (c.guiding_direction(off).unwrap(), f.guiding_direction(off).unwrap());
        assert!((a.x + b.x).abs() < 1e-9 && (a.y + b.y).abs() < 1e-9);
        assert_eq!(f.rate, c.rate);
    }

    #[test]
    fn the_target_follows_what_the_image_actually_did() {
        let before = Vec2::new(300.0, 200.0);
        let (t, rot) = choose_target(before, Vec2::new(690.0, 610.0), 1000.0, 800.0);
        assert!(rot && (t.x, t.y) == (700.0, 600.0));
        let (t, rot) = choose_target(before, Vec2::new(310.0, 190.0), 1000.0, 800.0);
        assert!(!rot && (t.x, t.y) == (300.0, 200.0), "the mount did not turn over: keep the old position");
    }

    /// A 400 x 300 frame at (100, 50) on a 1000 x 800 sensor, no binning.
    fn off_centre() -> RegionGeometry {
        RegionGeometry { sensor_w: 1000.0, sensor_h: 800.0, origin_x: 100.0, origin_y: 50.0, scale: 1.0 }
    }

    #[test]
    fn an_off_centre_region_sees_the_sun_land_by_the_sensor_centre_not_the_region_centre() {
        let g = off_centre();
        // frame (300, 200) is sensor (400, 250); turned about the sensor centre (500, 400) it is sensor (600, 550), frame (500, 500)
        let l = g.landing(Vec2::new(300.0, 200.0));
        assert_eq!((l.x, l.y), (500.0, 500.0));
        let s = g.to_sensor(Vec2::new(300.0, 200.0));
        let back = g.to_sensor(l);
        assert_eq!((s.x + back.x, s.y + back.y), (1000.0, 800.0), "the two sensor positions are mirrored about the sensor centre");
        // a centred region lands where the plain rotation says
        let c = RegionGeometry { sensor_w: 1000.0, sensor_h: 800.0, origin_x: 300.0, origin_y: 250.0, scale: 1.0 };
        let (a, b) = (c.landing(Vec2::new(300.0, 200.0)), flipped_position(Vec2::new(300.0, 200.0), 400.0, 300.0));
        assert_eq!((a.x, a.y), (b.x, b.y));
    }

    #[test]
    fn with_an_off_centre_region_the_decision_follows_where_the_optics_put_the_sun() {
        // a 600 x 600 region at (100, 50) on a 1000 x 800 sensor: not centred
        let g = RegionGeometry { sensor_w: 1000.0, sensor_h: 800.0, origin_x: 100.0, origin_y: 50.0, scale: 1.0 };
        let (w, h) = (600.0, 600.0);
        let before = Vec2::new(350.0, 150.0);
        let landed = g.landing(before);
        assert_eq!((landed.x, landed.y), (450.0, 550.0));
        let plain = flipped_position(before, w, h);
        assert_eq!((plain.x, plain.y), (250.0, 450.0), "the region's own mirror is somewhere else");
        // seen where the optics put it: the mount turned over, and the target is still the region's mirror
        let (t, rot) = choose_target_in_region(before, Vec2::new(452.0, 548.0), w, h, &g);
        assert!(rot && (t.x, t.y) == (250.0, 450.0), "{t:?}");
        // seen nearer the region's mirror than its old place, but nowhere near where the optics put it: the plain rule takes it for a turn
        let odd = Vec2::new(290.0, 310.0);
        assert!(choose_target(before, odd, w, h).1);
        assert!(!choose_target_in_region(before, odd, w, h, &g).1);
        // not turned over: seen where it was
        let (t, rot) = choose_target_in_region(before, Vec2::new(348.0, 155.0), w, h, &g);
        assert!(!rot && (t.x, t.y) == (350.0, 150.0));
    }

    #[test]
    fn binning_scales_the_landing_position() {
        // a 2x2 binned frame of 800 x 600 over the sensor region at (200, 100): a frame pixel is two sensor pixels
        let g = RegionGeometry { sensor_w: 2000.0, sensor_h: 1500.0, origin_x: 200.0, origin_y: 100.0, scale: 2.0 };
        let p = Vec2::new(150.0, 100.0);
        let s = g.to_sensor(p);
        assert_eq!((s.x, s.y), (500.0, 300.0));
        let l = g.landing(p);
        assert_eq!((l.x, l.y), (650.0, 550.0));
        let ls = g.to_sensor(l);
        assert_eq!((s.x + ls.x, s.y + ls.y), (2000.0, 1500.0), "mirrored about the sensor centre");
        let (t, rot) = choose_target_in_region(p, Vec2::new(652.0, 548.0), 800.0, 600.0, &g);
        assert!(rot && (t.x, t.y) == (650.0, 500.0), "{t:?}");
    }

    #[test]
    fn no_region_behaves_as_before() {
        let before = Vec2::new(300.0, 200.0);
        for obs in [Vec2::new(690.0, 610.0), Vec2::new(310.0, 190.0), Vec2::new(500.0, 400.0)] {
            let g = RegionGeometry::whole_frame(1000.0, 800.0);
            assert_eq!(choose_target(before, obs, 1000.0, 800.0), choose_target_in_region(before, obs, 1000.0, 800.0, &g));
        }
        let l = RegionGeometry::whole_frame(1000.0, 800.0).landing(before);
        let f = flipped_position(before, 1000.0, 800.0);
        assert_eq!((l.x, l.y), (f.x, f.y));
    }

    #[test]
    fn the_landing_can_fall_outside_the_frame() {
        let g = off_centre(); // a 400 x 300 frame
        let l = g.landing(Vec2::new(50.0, 50.0));
        assert!(!RegionGeometry::in_frame(l, 400.0, 300.0), "{l:?}: the picture does not show it, the search has to find it");
    }

    #[test]
    fn meridian_timing_signs() {
        assert!((meridian_timing(10.0, 9.5).0 + 0.5).abs() < 1e-9, "Sun still east: negative hour angle");
        let (ha, mins) = meridian_timing(10.0, 10.25);
        assert!(ha > 0.0 && mins < 0.0, "past the meridian");
        assert!((meridian_timing(23.9, 0.1).0 - 0.2).abs() < 1e-9, "wraps over midnight");
    }

    #[test]
    fn the_moon_reaches_the_meridian_later_than_the_hour_angle_alone_says() {
        let (ha, mins) = meridian_timing_at_rate(10.0, 9.0, 0.966);
        assert!((ha + 1.0).abs() < 1e-9);
        assert!((mins - 60.0 / 0.966).abs() < 1e-9, "{mins}");
        assert!(mins > 62.0, "later than the 60 minutes of a body that keeps pace with the clock");
    }

    #[test]
    fn carried_target_moves_with_the_sun() {
        let t = carried_target((15.80, -19.90), (15.800, -19.900), (15.8005, -19.8995));
        assert!((t.0 - 15.8005).abs() < 1e-9 && (t.1 + 19.8995).abs() < 1e-9);
        assert!((carried_target((23.99, 0.0), (23.99, 0.0), (0.01, 0.0)).0 - 0.0).abs() < 0.03, "wraps");
    }

    #[test]
    fn a_mount_whose_dec_command_follows_the_pier_keeps_its_secondary_direction_across_a_flip() {
        // 2026-12-12 on the ZWO AM3, measured before and after a real flip: the primary direction reversed (about 154 degrees) and the secondary
        // stayed (about 7 degrees); 2026-12-13 the secondary pushed the Sun the wrong way when it had been reversed too
        let p = Vec2::new(0.31, 0.95);
        let s = Vec2::new(-0.82, 0.58);
        let c = Calibration { primary_dir: p, secondary_dir: s, img_to_axes: Mat2::from_cols(p, s).invert().unwrap(), rate: [16.0, 14.0], altaz: None };
        let both = flipped_calibration(&c, false).unwrap();
        assert_eq!((both.primary_dir.x, both.secondary_dir.x), (-0.31, 0.82));
        let ra_only = flipped_calibration(&c, true).unwrap();
        assert_eq!((ra_only.primary_dir.x, ra_only.primary_dir.y), (-0.31, -0.95));
        assert_eq!((ra_only.secondary_dir.x, ra_only.secondary_dir.y), (-0.82, 0.58));
        assert_eq!(ra_only.rate, c.rate);
        // the matrix follows the directions: an image move along the kept secondary direction is all secondary
        let a = ra_only.img_to_axes.apply(ra_only.secondary_dir * 10.0);
        assert!(a.x.abs() < 1e-9 && (a.y - 10.0).abs() < 1e-9, "{a:?}");
    }
}
