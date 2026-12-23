//! Mosaic geometry (ADR 0092): where the panels of a `columns` x `rows` grid point. Pure arithmetic.
//!
//! * The panel centres are laid out on the **tangent plane at the mosaic's centre**, along the picture's own axes turned to the grid's position angle
//!   (that of the top edge, from north through east, as in [`crate::framing`]), a step of `(1 - overlap)` of a frame apart, and taken back to the sky
//!   with the inverse gnomonic projection. Row 0 is the top of the picture, column 0 its left.
//! * **One camera angle for every panel**: each frame's top edge sits at that angle from its own north. Away from the centre's meridian that differs
//!   from the grid (the meridians converge, about `delta RA * sin Dec`), so the panels fan a little. [`Grid::smallest_overlap_pct`] measures what is
//!   left of the overlap at the worst corner, on the panels' true corners; below zero is a gap.
//! * The right ascension wraps and the pole is no singular case, but a mosaic over the pole ([`Grid::covers_pole`]) turns too much to be useful and
//!   the server refuses it.

use crate::framing::{corners, inverse_gnomonic, Corner, Parity};

/// The grid. Angles in degrees, the centre's right ascension in hours; `overlap` is a fraction of the frame (0 to under 1).
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Grid {
    pub ra_hours: f64,
    pub dec_deg: f64,
    pub columns: u32,
    pub rows: u32,
    pub overlap: f64,
    pub angle_deg: f64,
    pub width_deg: f64,
    pub height_deg: f64,
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Panel {
    pub col: u32,
    pub row: u32,
    /// The centre on the tangent plane at the mosaic's centre: east and north (tangents of the angles).
    pub xi: f64,
    pub eta: f64,
    pub ra_hours: f64,
    pub dec_deg: f64,
}

/// The point at `(xi, eta)` on the tangent plane at `(ra_hours, dec_deg)`: `(ra_hours, dec_deg)`.
pub fn deproject(ra_hours: f64, dec_deg: f64, xi: f64, eta: f64) -> (f64, f64) {
    let c = inverse_gnomonic(ra_hours, dec_deg, xi, eta);
    (c.ra_hours, c.dec_deg)
}

/// The tangent-plane coordinates of a point about a centre; `None` on the far hemisphere.
fn project(ra_hours: f64, dec_deg: f64, p: (f64, f64)) -> Option<(f64, f64)> {
    let (d0, d, dr) = (dec_deg.to_radians(), p.1.to_radians(), ((p.0 - ra_hours) * 15.0).to_radians());
    let c = d0.sin() * d.sin() + d0.cos() * d.cos() * dr.cos();
    (c > 1e-6).then(|| (d.cos() * dr.sin() / c, (d0.cos() * d.sin() - d0.sin() * d.cos() * dr.cos()) / c))
}

impl Grid {
    /// The unit vectors of the picture on the tangent plane, as (east, north): to the right and up.
    fn axes(&self) -> ((f64, f64), (f64, f64)) {
        let a = self.angle_deg.to_radians();
        ((-a.cos(), a.sin()), (a.sin(), a.cos()))
    }

    /// Half a frame on the tangent plane: across and up.
    fn half(&self) -> (f64, f64) {
        ((self.width_deg / 2.0).to_radians().tan(), (self.height_deg / 2.0).to_radians().tan())
    }

    /// Half the covered size on the tangent plane.
    fn half_extent(&self) -> (f64, f64) {
        let (hx, hy) = self.half();
        let wide = |n: u32, h: f64| h + f64::from(n.saturating_sub(1)) * h * (1.0 - self.overlap);
        (wide(self.columns, hx), wide(self.rows, hy))
    }

    /// The covered width and height through the centre, degrees.
    pub fn extent_deg(&self) -> (f64, f64) {
        let (x, y) = self.half_extent();
        (2.0 * x.atan().to_degrees(), 2.0 * y.atan().to_degrees())
    }

    /// The farthest the mosaic reaches from its centre (a corner), degrees.
    pub fn radius_deg(&self) -> f64 {
        let (x, y) = self.half_extent();
        x.hypot(y).atan().to_degrees()
    }

    pub fn covers_pole(&self) -> bool {
        let (right, up) = self.axes();
        let (x, y) = self.half_extent();
        [90.0, -90.0].iter().any(|pole| {
            project(self.ra_hours, self.dec_deg, (self.ra_hours, *pole)).is_some_and(|(xi, eta)| (xi * right.0 + eta * right.1).abs() <= x && (xi * up.0 + eta * up.1).abs() <= y)
        })
    }

    /// The panels, row by row from the top, left to right.
    pub fn panels(&self) -> Vec<Panel> {
        let (right, up) = self.axes();
        let (hx, hy) = self.half();
        let (sx, sy) = (2.0 * hx * (1.0 - self.overlap), 2.0 * hy * (1.0 - self.overlap));
        let mut out = Vec::new();
        for row in 0..self.rows {
            for col in 0..self.columns {
                let u = (f64::from(col) - f64::from(self.columns - 1) / 2.0) * sx;
                let v = (f64::from(self.rows - 1) / 2.0 - f64::from(row)) * sy;
                let (xi, eta) = (u * right.0 + v * up.0, u * right.1 + v * up.1);
                let (ra_hours, dec_deg) = deproject(self.ra_hours, self.dec_deg, xi, eta);
                out.push(Panel { col, row, xi, eta, ra_hours, dec_deg });
            }
        }
        out
    }

    /// A panel's corners: top-left, top-right, bottom-right, bottom-left of its picture.
    pub fn corners_of(&self, p: &Panel) -> [Corner; 4] {
        corners(p.ra_hours, p.dec_deg, self.width_deg, self.height_deg, self.angle_deg, Parity::Normal)
    }

    /// The least overlap between neighbours, percent of the frame, at the worst of the facing corners. Below zero: a gap. `None` for one panel.
    pub fn smallest_overlap_pct(&self) -> Option<f64> {
        let (right, up) = self.axes();
        let (hx, hy) = self.half();
        let p = self.panels();
        let at = |col: u32, row: u32| &p[(row * self.columns + col) as usize];
        // the corner `k` of `b` in the picture coordinates of `a`
        let seen = |a: &Panel, b: &Panel, k: usize| {
            let c = self.corners_of(b)[k];
            let (xi, eta) = project(a.ra_hours, a.dec_deg, (c.ra_hours, c.dec_deg)).unwrap_or((f64::MAX, f64::MAX));
            (xi * right.0 + eta * right.1, xi * up.0 + eta * up.1)
        };
        let mut least: Option<f64> = None;
        let mut take = |v: f64| least = Some(least.map_or(v, |l| l.min(v)));
        for row in 0..self.rows {
            for col in 0..self.columns {
                let a = at(col, row);
                if col + 1 < self.columns {
                    for k in [0, 3] {
                        take((hx - seen(a, at(col + 1, row), k).0) / (2.0 * hx));
                    }
                }
                if row + 1 < self.rows {
                    for k in [0, 1] {
                        take((seen(a, at(col, row + 1), k).1 + hy) / (2.0 * hy));
                    }
                }
            }
        }
        least.map(|l| l * 100.0)
    }
}

#[cfg(test)]
mod tests {
    //! Against spherical trigonometry written out here (haversine and the destination formula), not the projection code above.
    use super::*;
    use crate::setup::Fov;

    fn rad(d: f64) -> f64 {
        d.to_radians()
    }

    fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
        let (d1, d2) = (rad(a.1), rad(b.1));
        let (dd, dr) = (d2 - d1, rad((b.0 - a.0) * 15.0));
        let h = (dd / 2.0).sin().powi(2) + d1.cos() * d2.cos() * (dr / 2.0).sin().powi(2);
        (2.0 * h.sqrt().min(1.0).asin()).to_degrees()
    }

    /// Where `delta` degrees along the great circle at bearing `th` ends.
    fn destination(from: (f64, f64), th: f64, delta: f64) -> (f64, f64) {
        let (d1, th, s) = (rad(from.1), rad(th), rad(delta));
        let d2 = (d1.sin() * s.cos() + d1.cos() * s.sin() * th.cos()).asin();
        let dra = (th.sin() * s.sin() * d1.cos()).atan2(s.cos() - d1.sin() * d2.sin());
        ((from.0 + dra.to_degrees() / 15.0).rem_euclid(24.0), d2.to_degrees())
    }

    fn grid(ra: f64, dec: f64, columns: u32, rows: u32, angle: f64) -> Grid {
        Grid { ra_hours: ra, dec_deg: dec, columns, rows, overlap: 0.15, angle_deg: angle, width_deg: 2.0, height_deg: 1.4 }
    }

    const PLACES: [(f64, f64); 6] = [(5.5, -5.4), (0.001, 0.0), (23.999, 41.0), (12.0, 80.0), (3.0, 89.6), (17.0, -89.9)];

    /// A tangent-plane offset (u to the picture's right, v up) is `atan(hypot(u, v))` along the great circle at bearing `angle - atan2(u, v)`.
    #[test]
    fn the_panel_centres_match_spherical_trigonometry_everywhere() {
        for (ra, dec) in PLACES {
            for angle in [0.0, 37.0, 90.0, 180.0, 301.5] {
                let g = grid(ra, dec, 4, 3, angle);
                let p = g.panels();
                assert_eq!(p.len(), 12);
                for q in &p {
                    let u = (f64::from(q.col) - 1.5) * 2.0 * rad(1.0).tan() * 0.85;
                    let v = (1.0 - f64::from(q.row)) * 2.0 * rad(0.7).tan() * 0.85;
                    let e = destination((ra, dec), angle - u.atan2(v).to_degrees(), u.hypot(v).atan().to_degrees());
                    assert!(dist((q.ra_hours, q.dec_deg), e) < 1e-6, "{ra} {dec} {angle} {q:?} vs {e:?}");
                    assert!((0.0..24.0).contains(&q.ra_hours) && q.dec_deg.abs() <= 90.0, "{q:?}");
                }
            }
        }
    }

    #[test]
    fn top_left_is_north_east_at_angle_zero_and_the_ra_wraps() {
        let p = grid(0.01, 10.0, 2, 2, 0.0).panels();
        assert_eq!(p.iter().map(|p| (p.col, p.row)).collect::<Vec<_>>(), [(0, 0), (1, 0), (0, 1), (1, 1)]);
        assert!(p[0].dec_deg > 10.0 && p[2].dec_deg < 10.0, "{p:?}");
        assert!(p[0].ra_hours > 0.01 && p[0].ra_hours < 1.0 && p[1].ra_hours > 23.0, "east is left, and west of 0 h wraps: {p:?}");
    }

    #[test]
    fn one_panel_is_the_frame_and_the_cover_is_by_hand() {
        let g = grid(1.0, 20.0, 1, 1, 45.0);
        let p = g.panels();
        assert!(dist((p[0].ra_hours, p[0].dec_deg), (1.0, 20.0)) < 1e-9);
        let f = Fov { scale_arcsec_px: 1.0, width_deg: 2.0, height_deg: 1.4, diagonal_deg: 0.0 };
        assert_eq!(g.corners_of(&p[0]), corners(p[0].ra_hours, p[0].dec_deg, f.width_deg, f.height_deg, 45.0, Parity::Normal));
        assert_eq!(g.smallest_overlap_pct(), None);
        let (w, h) = grid(1.0, 0.0, 3, 2, 0.0).extent_deg();
        assert!((w - (2.0 + 2.0 * 1.7)).abs() < 0.01 && (h - (1.4 + 1.19)).abs() < 0.01, "{w} {h}");
    }

    /// At the equator with north up the overlap on the sky is the one asked for.
    #[test]
    fn the_overlap_is_what_was_asked_at_the_equator_and_the_fan_eats_it_near_the_pole() {
        for angle in [0.0, 90.0] {
            let g = grid(6.0, 0.0, 3, 3, angle);
            let o = g.smallest_overlap_pct().unwrap();
            assert!((o - 15.0).abs() < 0.3, "{angle}: {o}");
            let p = g.panels();
            let step = dist((p[4].ra_hours, p[4].dec_deg), (p[5].ra_hours, p[5].dec_deg));
            assert!((step - 2.0 * 0.85).abs() < 0.01, "{step}");
        }
        let mid = grid(6.0, 60.0, 3, 2, 0.0).smallest_overlap_pct().unwrap();
        assert!(mid > 5.0 && mid < 15.0, "a little is lost at Dec 60: {mid}");
        let high = grid(6.0, 85.0, 3, 3, 0.0);
        assert!(high.smallest_overlap_pct().unwrap() < 0.0, "a gap near the pole: {:?}", high.smallest_overlap_pct());
        assert!(!high.covers_pole() && grid(6.0, 89.0, 3, 3, 0.0).covers_pole() && !grid(6.0, 41.0, 5, 5, 20.0).covers_pole());
    }

    /// Every point of the covered rectangle but a hair at its rim is inside a panel's picture (gnomonic, checked with its own projection).
    #[test]
    fn the_mosaic_has_no_holes_where_the_overlap_is_left() {
        for (ra, dec) in [(5.5, -5.4), (0.001, 0.0), (23.999, 41.0), (7.0, 62.0)] {
            for angle in [0.0, 30.0, 115.0] {
                let g = grid(ra, dec, 3, 3, angle);
                assert!(g.smallest_overlap_pct().unwrap() > 0.0, "{dec} {angle}");
                let (hx, hy) = g.half_extent();
                let a = rad(angle);
                let p = g.panels();
                for i in 0..41 {
                    for j in 0..41 {
                        let (u, v) = ((f64::from(i) / 20.0 - 1.0) * hx * 0.95, (f64::from(j) / 20.0 - 1.0) * hy * 0.95);
                        let q = destination((ra, dec), angle - u.atan2(v).to_degrees(), u.hypot(v).atan().to_degrees());
                        let inside = p.iter().any(|p| {
                            let Some((xi, eta)) = project(p.ra_hours, p.dec_deg, q) else { return false };
                            (-xi * a.cos() + eta * a.sin()).abs() <= rad(1.0).tan() + 1e-12 && (xi * a.sin() + eta * a.cos()).abs() <= rad(0.7).tan() + 1e-12
                        });
                        assert!(inside, "{ra} {dec} {angle}: hole at {i},{j}");
                    }
                }
            }
        }
    }
}
