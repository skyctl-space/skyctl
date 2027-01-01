//! From a direction on the sky to a pixel of the live picture (design note `docs/project/live-overlay-design-2026-12-31.md`).
//!
//! Display only: nothing that moves the mount, places a mask or judges a frame may read this. The disc's centre and radius are the tracker's model
//! (`status.sun`, one model), never measured here; the orientation comes from the caller (rotator, plate solve, guiding calibration, the person).
//!
//! Pixels: `x` to the right, `y` DOWN, as the frame. The picture's orientation is the position angle of its top edge (`top_pa_deg`, the convention of
//! `/api/sky/framing` and the rotator: the sky direction that points to the top of the frame, from north through east) and its parity: `mirrored` when
//! east is clockwise from north on the screen (a diagonal, a Newtonian's odd number of mirrors, a flip of the picture).

/// How the picture lies on the sky.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Orientation {
    pub top_pa_deg: f64,
    pub mirrored: bool,
}

impl Orientation {
    /// North at the top, east on the left: the sky as the eye sees it, the overlay's assumption when nothing says otherwise.
    pub const NORTH_UP: Orientation = Orientation { top_pa_deg: 0.0, mirrored: false };

    /// The screen angle of sky north, degrees clockwise from the top of the frame.
    pub fn north_deg(&self) -> f64 {
        if self.mirrored { (-self.top_pa_deg).rem_euclid(360.0) } else { self.top_pa_deg.rem_euclid(360.0) }
    }

    /// A unit step on the sky `(east, north)` as a pixel step `(dx, dy)` (y down).
    pub fn to_screen(&self, east: f64, north: f64) -> (f64, f64) {
        let pa = east.atan2(north); // position angle of the offset, radians
        let len = east.hypot(north);
        let phi = self.north_deg().to_radians() + if self.mirrored { pa } else { -pa };
        (len * phi.sin(), -len * phi.cos())
    }
}

impl Orientation {
    /// The orientation of a picture in which sky east lies along `east` and sky north along `north` (image vectors, `x` right, `y` DOWN, any length):
    /// the guiding calibration's two axes turned into the sky. `None` when either is (nearly) nothing or when they are (nearly) parallel: a picture
    /// whose axes do not span the plane says nothing about its parity.
    pub fn from_axes(east: (f64, f64), north: (f64, f64)) -> Option<Orientation> {
        let (le, ln) = (east.0.hypot(east.1), north.0.hypot(north.1));
        if !(le.is_finite() && ln.is_finite()) || le < 1e-9 || ln < 1e-9 { return None; }
        let cross = (north.0 * east.1 - north.1 * east.0) / (le * ln); // y down: north up and east left is -1, east right +1
        if cross.abs() < 0.25 { return None; }
        let mirrored = cross > 0.0;
        let north_deg = north.0.atan2(-north.1).to_degrees().rem_euclid(360.0);
        let top_pa_deg = if mirrored { (-north_deg).rem_euclid(360.0) } else { north_deg };
        Some(Orientation { top_pa_deg, mirrored })
    }
}

/// Where a point `(east, north)` (in units of the disc's radius) lands on the frame, for a disc of `radius_px` centred at `centre`.
pub fn place(o: &Orientation, centre: (f64, f64), radius_px: f64, east: f64, north: f64) -> (f64, f64) {
    let (dx, dy) = o.to_screen(east, north);
    (centre.0 + dx * radius_px, centre.1 + dy * radius_px)
}

/// For a point outside the frame (`w` x `h`): where the arrow toward it sits on the frame's edge, `margin` pixels in, and the direction it points
/// (degrees clockwise from the top). `None` when the point is inside the frame.
pub fn edge_arrow(centre: (f64, f64), p: (f64, f64), w: f64, h: f64, margin: f64) -> Option<((f64, f64), f64)> {
    if p.0 >= 0.0 && p.0 <= w && p.1 >= 0.0 && p.1 <= h {
        return None;
    }
    let (dx, dy) = (p.0 - centre.0, p.1 - centre.1);
    // the largest step along (dx, dy) from the centre that stays `margin` inside the frame
    let lim = |c: f64, d: f64, size: f64| if d > 0.0 { (size - margin - c) / d } else if d < 0.0 { (margin - c) / d } else { f64::INFINITY };
    let s = lim(centre.0, dx, w).min(lim(centre.1, dy, h)).clamp(0.0, 1.0);
    let dir = dx.atan2(-dy).to_degrees().rem_euclid(360.0);
    Some(((centre.0 + dx * s, centre.1 + dy * s), dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
    }

    #[test]
    fn north_up_puts_east_on_the_left_and_a_mirror_on_the_right() {
        let o = Orientation::NORTH_UP;
        assert!(near(o.to_screen(0.0, 1.0), (0.0, -1.0)), "north is up");
        assert!(near(o.to_screen(1.0, 0.0), (-1.0, 0.0)), "east is left");
        let m = Orientation { top_pa_deg: 0.0, mirrored: true };
        assert!(near(m.to_screen(1.0, 0.0), (1.0, 0.0)), "mirrored: east is right");
        assert!(near(m.to_screen(0.0, 1.0), (0.0, -1.0)));
    }

    #[test]
    fn the_top_edge_points_at_its_position_angle() {
        for top in [0.0, 30.0, 90.0, 200.0, 333.0] {
            for mirrored in [false, true] {
                let o = Orientation { top_pa_deg: top, mirrored };
                let (e, n) = (top.to_radians().sin(), top.to_radians().cos());
                assert!(near(o.to_screen(e, n), (0.0, -1.0)), "top {top} mirrored {mirrored}: {:?}", o.to_screen(e, n));
            }
        }
        // east at the top of a normal picture: the north-up view turned a quarter clockwise, so north is on the right
        let o = Orientation { top_pa_deg: 90.0, mirrored: false };
        assert!(near(o.to_screen(0.0, 1.0), (1.0, 0.0)));
    }

    #[test]
    fn the_axes_of_a_picture_give_its_orientation_and_parity_back() {
        // whatever the turn and the parity, the orientation built from where east and north lie on the picture places east and north there
        for top in [0.0, 17.0, 90.0, 181.0, 300.0] {
            for mirrored in [false, true] {
                let o = Orientation { top_pa_deg: top, mirrored };
                let (e, n) = (o.to_screen(1.0, 0.0), o.to_screen(0.0, 1.0));
                let got = Orientation::from_axes((e.0 * 3.0, e.1 * 3.0), (n.0 * 0.5, n.1 * 0.5)).unwrap();
                assert_eq!(got.mirrored, mirrored, "top {top}");
                assert!(near(got.to_screen(1.0, 0.0), e) && near(got.to_screen(0.0, 1.0), n), "top {top} mirrored {mirrored}: {got:?}");
            }
        }
        assert!(Orientation::from_axes((1.0, 0.0), (2.0, 0.1)).is_none(), "parallel axes");
        assert!(Orientation::from_axes((0.0, 0.0), (0.0, 1.0)).is_none());
    }

    #[test]
    fn an_arrow_sits_on_the_edge_toward_a_moon_outside() {
        let c = (400.0, 300.0);
        assert!(edge_arrow(c, (500.0, 300.0), 800.0, 600.0, 10.0).is_none());
        let ((x, y), dir) = edge_arrow(c, (1200.0, 300.0), 800.0, 600.0, 10.0).unwrap();
        assert!((x - 790.0).abs() < 1e-9 && (y - 300.0).abs() < 1e-9 && (dir - 90.0).abs() < 1e-9);
        let ((x, y), dir) = edge_arrow(c, (400.0, -500.0), 800.0, 600.0, 10.0).unwrap();
        assert!((x - 400.0).abs() < 1e-9 && (y - 10.0).abs() < 1e-9 && dir.abs() < 1e-9);
    }
}
