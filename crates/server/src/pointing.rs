//! The mount's pointing offset per pier side (ADR 0047, issue #280).
//!
//! A mount's own coordinates are not the sky's: its polar alignment error shifts them, and across a meridian flip the optical axis not being
//! square to the Dec axis shifts them again, the other way. With the object centred, `mount position - the object's true position` is that
//! offset. It is learned per pier side, kept per mount, and added to the target of the next Go to and flip so the object lands in the frame.
//!
//! Units: degrees. The RA part is already multiplied by cos(dec), so it is an angle on the sky. The side is the one the mount took when it was
//! last sent somewhere (`calstore::Side`, the hour angle's sign at that moment), not the current hour angle, because a mount left unflipped past
//! the meridian is still on its first side.

use crate::calstore::Side;
use skyctl_core::Vec2;
use skyctl_tracking::Calibration;
use serde::{Deserialize, Serialize};

/// A learned offset is used for this long; after `FRESH_S` it is still used but marked as old (the polar alignment may have moved).
pub const MAX_AGE_S: i64 = 3 * 86_400;
pub const FRESH_S: i64 = 12 * 3600;
/// The other side's offset and the jump are only combined when the other side was learned this recently.
const PAIR_WINDOW_S: i64 = 6 * 3600;
/// No believable offset is larger than this: a bigger one means the wrong thing was centred.
pub const MAX_OFFSET_DEG: f64 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Offset {
    /// RA difference times cos(dec), degrees (mount minus truth).
    pub dra_deg: f64,
    pub ddec_deg: f64,
    pub at: i64,
    /// How many centrings it is smoothed from.
    pub n: u32,
}

/// What a Go to or a flip was given: the offset, which side it is for and whether it was derived from the other side and the flip jump.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Used {
    pub side: Side,
    pub dra_deg: f64,
    pub ddec_deg: f64,
    pub derived: bool,
    pub old: bool,
}

/// The offsets of one mount. `jump` is west minus east: the part that reverses with a flip (it belongs to the telescope on the mount, so it
/// survives a new set-up while the offsets do not).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Store {
    pub east: Option<Offset>,
    pub west: Option<Offset>,
    pub jump: Option<(f64, f64, i64)>,
    /// The last raw value learned with the object centred (dra, ddec, time), per side: the reference an off-centre save is checked against.
    /// An off-centre save never becomes a reference.
    #[serde(default)]
    pub centred_east: Option<(f64, f64, i64)>,
    #[serde(default)]
    pub centred_west: Option<(f64, f64, i64)>,
}

/// The most an off-centre save may correct for (degrees on the sky): more means the picture's orientation or scale is not to be trusted.
pub const OFF_CENTRE_MAX_DEG: f64 = 0.35;
/// An off-centre value must agree with a centred one learned in the last `FRESH_S` within this (degrees): the safety net against a wrong sign.
pub const REFERENCE_AGREE_DEG: f64 = 0.1;

/// Where an object is relative to the optical axis, on the sky: (east, north) in degrees, object minus axis, the east part an angle on the sky
/// (not an RA difference).
///
/// `d_img`: the object's position minus the optical axis, in picture pixels (x right, y down). `cal`: the guiding calibration for the side of the
/// pier the mount is on (its directions are the picture's, so a mirrored or turned picture is covered). `signs`: what a positive guide on axis 1 and
/// on axis 2 does to the pointing (`+1` east / north, `-1` west / south, `Mount::guide_sky_signs`).
///
/// Derivation. Pointing the telescope east by `e` moves the object's image by `+primary_dir * k * e` (`k` pixels per degree), and the object's
/// position relative to the axis changes by `-e`. The same for north with `secondary_dir`. So an object at (E, N) from the axis is at
/// `d_img = -k * (primary_dir * E + secondary_dir * N)` pixels, and `img_to_axes * d_img = (c1, c2)` with `d_img = c1 * primary_dir + c2 * secondary_dir`
/// gives `E = -c1 / k`, `N = -c2 / k`. A mount whose positive axis 1 is west (`signs.0 = -1`) has the opposite sign for that axis.
pub fn object_off_axis(d_img: Vec2, cal: &Calibration, scale_arcsec_px: f64, signs: (f64, f64)) -> Option<(f64, f64)> {
    if !(scale_arcsec_px.is_finite() && scale_arcsec_px > 0.0) || !(d_img.x.is_finite() && d_img.y.is_finite()) { return None; }
    let k = 3600.0 / scale_arcsec_px;
    let c = cal.img_to_axes.apply(d_img);
    let (e, n) = (-c.x * signs.0 / k, -c.y * signs.1 / k);
    (e.is_finite() && n.is_finite()).then_some((e, n))
}

/// The signs for `object_off_axis` on the side of the pier the mount is on. A mount whose declination guide command follows the pier (the ZWO AM3,
/// like PHD2's "reverse Dec output after meridian flip") moves the pointing north with `:Mgn#` on the east side and SOUTH on the west side, while
/// `:Mge#` stays east on both: so the Dec sign reverses with the side. East is the side where `:Mgn#` is north (measured on the AM3, 2026-12-13).
pub fn effective_signs(signs: (f64, f64), dec_follows_pier: bool, side: Side) -> (f64, f64) {
    (signs.0, if dec_follows_pier && side == Side::West { -signs.1 } else { signs.1 })
}

/// Where sky east and sky north lie on the picture (image vectors, `x` right, `y` down, unit length), from the guiding calibration of the side of the
/// pier the mount is on: the live overlay's best source of the picture's orientation and parity (`skyctl_sky::overlay::Orientation::from_axes`).
/// The same derivation as `object_off_axis`: pointing the telescope east moves the picture's content by `+primary_dir`, so east lies along `-primary_dir`
/// (times the mount's sign for axis 1), and north along `-secondary_dir` (times the effective Dec sign for the side). `None` when the driver does not say
/// what its guide axes do on the sky (`signs`), or when the Dec command follows the pier and the side is not known.
pub fn picture_axes(cal: &Calibration, signs: (f64, f64), dec_follows_pier: bool, side: Option<Side>) -> Option<((f64, f64), (f64, f64))> {
    if dec_follows_pier && side.is_none() { return None; }
    let (s0, s1) = effective_signs(signs, dec_follows_pier, side.unwrap_or(Side::East));
    let (p, q) = (cal.primary_dir, cal.secondary_dir);
    Some(((-s0 * p.x, -s0 * p.y), (-s1 * q.x, -s1 * q.y)))
}

/// The correction (east, north degrees) for an object `d_img` pixels from the axis, all of it in one place: the calibration of this side, the scale,
/// the mount's guide signs and whether its Dec command follows the pier.
pub fn off_centre_correction(d_img: Vec2, cal: &Calibration, scale_arcsec_px: f64, signs: (f64, f64), dec_follows_pier: bool, side: Side) -> Option<(f64, f64)> {
    object_off_axis(d_img, cal, scale_arcsec_px, effective_signs(signs, dec_follows_pier, side))
}

/// Where a FRAMED object is from the optical axis, for a flip's aim that must keep the framing: `off_centre_correction` on the side of the pier the
/// picture was made on, except that the declination part is left out on the west side of a mount whose Dec guide command follows the pier (the
/// direction of a Dec Go to there is not verified, 2026-12-22): a part left out is at most an error of its own size, a wrong sign twice that.
pub fn framing_off_axis(d_img: Vec2, cal: &Calibration, scale_arcsec_px: f64, signs: (f64, f64), dec_follows_pier: bool, side: Side) -> Option<(f64, f64)> {
    let (e, n) = off_centre_correction(d_img, cal, scale_arcsec_px, signs, dec_follows_pier, side)?;
    Some((e, if dec_follows_pier && side == Side::West { 0.0 } else { n }))
}

/// What to send the mount to so that the object lands where it was framed: its true position, plus the offset of the side the mount goes to, less where
/// the object is from the axis (`off_axis`, east and north, degrees): the axis is `truth - off_axis` and the mount reads `axis + offset`.
pub fn framed_aim(truth: (f64, f64), offset: (f64, f64), off_axis: (f64, f64)) -> (f64, f64) {
    apply(truth, offset.0 - off_axis.0, offset.1 - off_axis.1)
}

/// The mount's offset (mount minus truth) from an object that is NOT on the optical axis: `measured` is `mount - truth`, `off_axis` where the object is
/// from the axis (`object_off_axis`). The axis is where the mount really points, `truth - off_axis`, so offset = `mount - axis` = `measured + off_axis`.
pub fn corrected_offset(measured: (f64, f64), off_axis: (f64, f64)) -> (f64, f64) {
    (measured.0 + off_axis.0, measured.1 + off_axis.1)
}

/// Whether two offsets (degrees) agree within `tol` (the distance between them).
pub fn agree(a: (f64, f64), b: (f64, f64), tol: f64) -> bool {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt() <= tol
}

/// `mount - truth`: the RA difference in degrees on the sky (times cos of the object's Dec) and the Dec difference. Positions are
/// (RA hours, Dec degrees); an RA difference across 0 h is wrapped.
pub fn measure(mount: (f64, f64), truth: (f64, f64)) -> (f64, f64) {
    let mut dh = mount.0 - truth.0;
    if dh > 12.0 { dh -= 24.0; }
    if dh < -12.0 { dh += 24.0; }
    (dh * 15.0 * truth.1.to_radians().cos(), mount.1 - truth.1)
}

/// `truth + offset` as a position to send the mount to (RA hours, Dec degrees).
pub fn apply(truth: (f64, f64), dra_deg: f64, ddec_deg: f64) -> (f64, f64) {
    let c = truth.1.to_radians().cos().abs().max(0.05);
    let mut ra = truth.0 + dra_deg / (15.0 * c);
    if ra < 0.0 { ra += 24.0; }
    if ra >= 24.0 { ra -= 24.0; }
    (ra, (truth.1 + ddec_deg).clamp(-90.0, 90.0))
}

/// The search after a flip or a Go to that did not bring the object into the picture (ADR 0047, point 6): the offsets from the target to try, in
/// degrees on the sky (RA already times cos dec), nearest first, on a grid of `step_deg` out to `radius_deg`. The target itself (0, 0) is not in
/// the list, it was just tried. Ties go round by angle, so the same radius is searched evenly and not along one side.
pub fn search_offsets(step_deg: f64, radius_deg: f64) -> Vec<(f64, f64)> {
    let n = (radius_deg / step_deg).floor() as i32;
    let mut v: Vec<(f64, f64)> = Vec::new();
    for i in -n..=n {
        for j in -n..=n {
            if i == 0 && j == 0 { continue; }
            let (x, y) = (i as f64 * step_deg, j as f64 * step_deg);
            if (x * x + y * y).sqrt() <= radius_deg + 1e-9 { v.push((x, y)); }
        }
    }
    let key = |p: &(f64, f64)| ((p.0 * p.0 + p.1 * p.1).sqrt(), (p.1.atan2(p.0) + std::f64::consts::PI * 2.0) % (std::f64::consts::PI * 2.0));
    v.sort_by(|a, b| { let (ka, kb) = (key(a), key(b)); ka.0.partial_cmp(&kb.0).unwrap().then(ka.1.partial_cmp(&kb.1).unwrap()) });
    v
}

/// How far the search goes from the target and the step between looks: under one frame (the frame is about 0.46 degrees wide at the owner's scale),
/// out to 1.8 degrees, which covers the 1.7 degree miss of the first flip of a new set-up.
pub const SEARCH_STEP_DEG: f64 = 0.35;
pub const SEARCH_RADIUS_DEG: f64 = 1.8;

impl Store {
    fn side(&self, s: Side) -> Option<Offset> { match s { Side::East => self.east, Side::West => self.west } }
    fn side_mut(&mut self, s: Side) -> &mut Option<Offset> { match s { Side::East => &mut self.east, Side::West => &mut self.west } }

    pub fn is_empty(&self) -> bool { self.east.is_none() && self.west.is_none() && self.jump.is_none() }

    /// Takes one centring: `weight` 1 for the Sun and the Moon's limb, lower for a planet. A first value, or one that has gone stale, replaces
    /// what was there; otherwise it moves the smoothed value a third of the way (less for a low weight). Refused beyond `MAX_OFFSET_DEG`.
    pub fn learn(&mut self, side: Side, dra_deg: f64, ddec_deg: f64, weight: f64, now: i64) -> bool {
        self.learn_as(side, dra_deg, ddec_deg, weight, now, true)
    }

    /// As `learn`; `centred` false for a value corrected from an off-centre object: it is smoothed in like any other but is not kept as the
    /// reference that later off-centre values are checked against.
    pub fn learn_as(&mut self, side: Side, dra_deg: f64, ddec_deg: f64, weight: f64, now: i64, centred: bool) -> bool {
        if !(dra_deg.is_finite() && ddec_deg.is_finite()) || dra_deg.abs() > MAX_OFFSET_DEG || ddec_deg.abs() > MAX_OFFSET_DEG {
            return false;
        }
        let w = weight.clamp(0.05, 1.0);
        if centred {
            match side { Side::East => self.centred_east = Some((dra_deg, ddec_deg, now)), Side::West => self.centred_west = Some((dra_deg, ddec_deg, now)) }
        }
        let slot = self.side_mut(side);
        *slot = Some(match *slot {
            Some(o) if now - o.at <= FRESH_S => {
                let a = 0.33 * w;
                Offset { dra_deg: o.dra_deg + (dra_deg - o.dra_deg) * a, ddec_deg: o.ddec_deg + (ddec_deg - o.ddec_deg) * a, at: now, n: o.n.saturating_add(1) }
            }
            _ => Offset { dra_deg, ddec_deg, at: now, n: 1 },
        });
        // both sides learned in the same set-up: the part that reverses with the flip
        if let (Some(e), Some(w)) = (self.east, self.west) {
            if (e.at - w.at).abs() <= PAIR_WINDOW_S {
                self.jump = Some((w.dra_deg - e.dra_deg, w.ddec_deg - e.ddec_deg, now));
            }
        }
        true
    }

    /// The offset to add for a target on `side`: its own if known and not older than `MAX_AGE_S`; otherwise the other side's plus or minus the
    /// jump (west is east plus the jump); otherwise none.
    pub fn offset_for(&self, side: Side, now: i64) -> Option<Used> {
        let usable = |o: Option<Offset>| o.filter(|o| (0..=MAX_AGE_S).contains(&(now - o.at)));
        if let Some(o) = usable(self.side(side)) {
            return Some(Used { side, dra_deg: o.dra_deg, ddec_deg: o.ddec_deg, derived: false, old: now - o.at > FRESH_S });
        }
        let (other, sign) = match side { Side::East => (Side::West, -1.0), Side::West => (Side::East, 1.0) };
        let o = usable(self.side(other))?;
        let (jra, jdec, jat) = self.jump.filter(|j| (0..=i64::MAX).contains(&(now - j.2)))?;
        let _ = jat;
        Some(Used { side, dra_deg: o.dra_deg + sign * jra, ddec_deg: o.ddec_deg + sign * jdec, derived: true, old: now - o.at > FRESH_S })
    }

    /// The last value learned with the object centred on this side, when it is younger than `FRESH_S`.
    pub fn centred_reference(&self, side: Side, now: i64) -> Option<(f64, f64)> {
        let r = match side { Side::East => self.centred_east, Side::West => self.centred_west }?;
        (0..=FRESH_S).contains(&(now - r.2)).then_some((r.0, r.1))
    }

    pub fn clear(&mut self) { *self = Store::default(); }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The live overlay's orientation from a guiding calibration, on both sides of the pier, for a picture turned any way and mirrored or not, for a mount
    /// whose axis 1 is east or west and whose Dec command follows the pier or not: the model of the sky (east and north lie where `Orientation` puts them,
    /// the turn over the meridian is half a turn of the picture) gives the calibration a mount would measure, and `picture_axes` must give the
    /// orientation back. A mount that does not say what its axes do (`signs` None) is never guessed.
    #[test]
    fn the_calibration_gives_the_pictures_north_and_parity_on_both_sides_of_the_pier() {
        use skyctl_sky::overlay::Orientation;
        for follows in [false, true] {
            for signs in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
                for mirrored in [false, true] {
                    for top in [0.0, 33.0, 128.0, 290.0] {
                        for side in [Side::East, Side::West] {
                            // the picture on the west side is the east side's turned half a turn
                            let o = Orientation { top_pa_deg: if side == Side::West { (top + 180.0) % 360.0 } else { top }, mirrored };
                            let (e, n) = (o.to_screen(1.0, 0.0), o.to_screen(0.0, 1.0));
                            let eff = effective_signs(signs, follows, side);
                            // pointing east moves the content along -east, pointing north along -north, times what a positive command does
                            let primary = Vec2::new(-signs.0 * e.0, -signs.0 * e.1);
                            let secondary = Vec2::new(-eff.1 * n.0, -eff.1 * n.1);
                            let cal = Calibration::from_motion(primary * 40.0, secondary * 40.0, 10.0, 1.0).unwrap();
                            let (ea, na) = picture_axes(&cal, signs, follows, Some(side)).unwrap();
                            let got = Orientation::from_axes(ea, na).unwrap();
                            let why = format!("follows {follows} signs {signs:?} mirrored {mirrored} top {top} side {side:?}");
                            assert_eq!(got.mirrored, mirrored, "{why}");
                            let d = (got.north_deg() - o.north_deg() + 540.0) % 360.0 - 180.0;
                            assert!(d.abs() < 1e-6, "{why}: north {} want {}", got.north_deg(), o.north_deg());
                        }
                    }
                }
            }
        }
        // the Dec command follows the pier and the side is not known (a mount at home): no orientation rather than a guess
        let cal = Calibration::from_motion(Vec2::new(40.0, 0.0), Vec2::new(0.0, 40.0), 10.0, 1.0).unwrap();
        assert!(picture_axes(&cal, (1.0, 1.0), true, None).is_none());
        assert!(picture_axes(&cal, (1.0, 1.0), false, None).is_some());
    }

    /// The framing is kept by the flip's aim on both sides of the pier, and a wrong sign of the off-centre correction doubles the error. The model of
    /// the sky: `axes` are where the picture moves a fixed object when the pointing goes east and north (px per degree, the other way round), per side
    /// (the camera turns with the telescope); the mount's Dec command follows the pier (the AM3) or not, so the calibration's secondary direction is
    /// the picture's north on the east side and its SOUTH on the west side when it does.
    #[test]
    fn the_flip_aim_keeps_the_framing_on_both_sides_and_a_wrong_sign_doubles_the_error() {
        let k = 4500.0; // px per degree
        let scale = 3600.0 / k;
        let truth = (16.0, -20.0);
        let offset_new = (-0.3, 0.2);
        for follows in [false, true] {
            for side in [Side::East, Side::West] {
                let turn = if side == Side::West { -1.0 } else { 1.0 }; // the picture turned half a turn
                let (ex, ny) = (Vec2::new(0.8 * turn, 0.6 * turn), Vec2::new(-0.6 * turn, 0.8 * turn));
                let dec_cmd = if follows && side == Side::West { -1.0 } else { 1.0 };
                let cal = Calibration { primary_dir: ex, secondary_dir: ny * dec_cmd, img_to_axes: skyctl_core::Mat2::from_cols(ex, ny * dec_cmd).invert().unwrap(), rate: [10.0, 10.0], altaz: None };
                // the object is framed 0.18 degrees east and 0.03 north of the axis
                let (e, n) = (0.18, 0.03);
                let d_img = ex * (-k * e) + ny * (-k * n);
                let (ge, gn) = framing_off_axis(d_img, &cal, scale, (1.0, 1.0), follows, side).unwrap();
                let dec_left_out = follows && side == Side::West;
                assert!((ge - e).abs() < 1e-9, "follows {follows} {side:?}: east {ge}");
                assert!((gn - if dec_left_out { 0.0 } else { n }).abs() < 1e-9, "follows {follows} {side:?}: north {gn}");
                // where the object lands: it is (truth - axis) from the axis, the axis being what was sent less the offset
                let landed = |aim: (f64, f64)| {
                    let axis = apply(aim, -offset_new.0, -offset_new.1);
                    let (de, dn) = measure(truth, axis);
                    (de - e).hypot(dn - n)
                };
                let off = |aim_off: (f64, f64)| landed(framed_aim(truth, offset_new, aim_off));
                assert!(off((ge, gn)) <= if dec_left_out { n + 1e-3 } else { 1e-3 }, "follows {follows} {side:?}: {}", off((ge, gn)));
                let ignored = landed(apply(truth, offset_new.0, offset_new.1));
                assert!((ignored - e.hypot(n)).abs() < 1e-3, "without the correction the framing is lost: {ignored}");
                assert!((off((-e, -n)) - 2.0 * e.hypot(n)).abs() < 1e-3, "a wrong sign doubles it: {}", off((-e, -n)));
            }
        }
    }

    // the numbers measured on the real AM3 on 2026-12-12 (ADR 0047): mount minus the Sun with the Sun centred
    const EAST: (f64, f64) = (0.225, -1.109);
    const WEST: (f64, f64) = (-0.263, 0.533);
    const T0: i64 = 1_800_000_000;

    #[test]
    fn measuring_then_applying_returns_the_mounts_own_position() {
        let truth = (17.3254, -23.1118);
        let mount = apply(truth, EAST.0, EAST.1);
        let (dra, ddec) = measure(mount, truth);
        assert!((dra - EAST.0).abs() < 1e-9 && (ddec - EAST.1).abs() < 1e-9, "{dra} {ddec}");
        assert!((mount.1 - (-24.2208)).abs() < 1e-3, "{mount:?}");
    }

    #[test]
    fn ra_is_wrapped_across_zero_hours() {
        let (dra, _) = measure((0.01, 10.0), (23.99, 10.0));
        assert!((dra - 0.02 * 15.0 * 10f64.to_radians().cos()).abs() < 1e-9, "{dra}");
        let (ra, _) = apply((23.99, 10.0), 0.5, 0.0);
        assert!(ra < 1.0, "{ra}");
    }

    #[test]
    fn the_first_centring_is_taken_and_the_next_moves_it_a_third_of_the_way() {
        let mut s = Store::default();
        assert!(s.learn(Side::East, EAST.0, EAST.1, 1.0, T0));
        assert_eq!(s.east.unwrap().n, 1);
        s.learn(Side::East, EAST.0 + 0.03, EAST.1, 1.0, T0 + 600);
        let o = s.east.unwrap();
        assert!((o.dra_deg - (EAST.0 + 0.03 * 0.33)).abs() < 1e-9 && o.n == 2, "{o:?}");
        // a planet counts for less
        let mut p = Store::default();
        p.learn(Side::East, EAST.0, EAST.1, 1.0, T0);
        p.learn(Side::East, EAST.0 + 0.1, EAST.1, 0.3, T0 + 10);
        assert!((p.east.unwrap().dra_deg - (EAST.0 + 0.1 * 0.33 * 0.3)).abs() < 1e-9);
    }

    #[test]
    fn a_stale_value_is_replaced_not_smoothed() {
        let mut s = Store::default();
        s.learn(Side::East, 0.2, -1.0, 1.0, T0);
        s.learn(Side::East, 0.5, -0.5, 1.0, T0 + FRESH_S + 10);
        let o = s.east.unwrap();
        assert_eq!((o.dra_deg, o.ddec_deg, o.n), (0.5, -0.5, 1));
    }

    #[test]
    fn a_wild_offset_is_refused() {
        let mut s = Store::default();
        assert!(!s.learn(Side::East, 6.0, 0.0, 1.0, T0));
        assert!(!s.learn(Side::East, f64::NAN, 0.0, 1.0, T0));
        assert!(s.is_empty());
    }

    #[test]
    fn both_sides_learned_together_give_the_flip_jump_and_one_side_alone_is_derived_from_the_other() {
        let mut s = Store::default();
        s.learn(Side::East, EAST.0, EAST.1, 1.0, T0);
        assert!(s.jump.is_none());
        s.learn(Side::West, WEST.0, WEST.1, 1.0, T0 + 3600);
        let (jra, jdec, _) = s.jump.unwrap();
        assert!((jra - (-0.488)).abs() < 1e-9 && (jdec - 1.642).abs() < 1e-9, "{jra} {jdec}"); // the 1.7 degrees of #280
        // another day: only the east side is learned (the Sun centred in the morning); the west offset for the flip comes from the jump
        let mut next = Store { jump: s.jump, ..Store::default() };
        next.learn(Side::East, EAST.0 + 0.1, EAST.1 - 0.2, 1.0, T0 + 86_400);
        let w = next.offset_for(Side::West, T0 + 86_400 + 60).unwrap();
        assert!(w.derived && !w.old);
        assert!((w.dra_deg - (WEST.0 + 0.1)).abs() < 1e-9 && (w.ddec_deg - (WEST.1 - 0.2)).abs() < 1e-9, "{w:?}");
        // and back
        let e = next.offset_for(Side::East, T0 + 86_400 + 60).unwrap();
        assert!(!e.derived);
    }

    #[test]
    fn nothing_is_offered_without_a_known_offset_or_after_three_days() {
        let mut s = Store::default();
        assert!(s.offset_for(Side::East, T0).is_none());
        s.learn(Side::East, EAST.0, EAST.1, 1.0, T0);
        assert!(s.offset_for(Side::East, T0 + FRESH_S + 1).unwrap().old);
        assert!(s.offset_for(Side::East, T0 + MAX_AGE_S + 1).is_none());
        assert!(s.offset_for(Side::West, T0 + 10).is_none(), "no jump known: the other side says nothing");
    }

    #[test]
    fn the_flip_lands_within_a_few_hundredths_of_a_degree_with_the_learned_pair() {
        // the day's flip, replayed: the Sun's true position, the offsets learned on each side, the target the app would now send
        let truth = (17.3256, -23.1118);
        let mut s = Store::default();
        s.learn(Side::East, EAST.0, EAST.1, 1.0, T0);
        s.learn(Side::West, WEST.0, WEST.1, 1.0, T0 + 3600);
        let used = s.offset_for(Side::West, T0 + 3700).unwrap();
        let target = apply(truth, used.dra_deg, used.ddec_deg);
        // the mount reads (truth + offset) where it really points at the Sun on that side: the Sun is centred
        let (dra, ddec) = measure(target, truth);
        assert!((dra - WEST.0).abs() < 1e-9 && (ddec - WEST.1).abs() < 1e-9);
        // what the app sent before (the pre-flip coordinates): 1.68 degrees from where the Sun is on the new side
        let before = apply(truth, EAST.0, EAST.1);
        let miss = ((measure(before, target).0).powi(2) + (measure(before, target).1).powi(2)).sqrt();
        assert!((miss - 1.71).abs() < 0.05, "{miss}");
    }

    #[test]
    fn the_search_goes_out_from_the_target_in_steps_under_a_frame_and_stops_at_the_radius() {
        let v = search_offsets(SEARCH_STEP_DEG, SEARCH_RADIUS_DEG);
        assert!(!v.contains(&(0.0, 0.0)));
        assert!(v.iter().all(|p| (p.0 * p.0 + p.1 * p.1).sqrt() <= SEARCH_RADIUS_DEG + 1e-9));
        // nearest first
        let d: Vec<f64> = v.iter().map(|p| (p.0 * p.0 + p.1 * p.1).sqrt()).collect();
        assert!(d.windows(2).all(|w| w[0] <= w[1] + 1e-12));
        assert!((d[0] - 0.35).abs() < 1e-9, "{:?}", d[0]);
        // the real miss of 2026-12-12 (-0.47, +1.62: 1.69 degrees) has a look within half a step of it
        let near = v.iter().map(|p| ((p.0 + 0.47).powi(2) + (p.1 - 1.62).powi(2)).sqrt()).fold(f64::MAX, f64::min);
        assert!(near < 0.25, "{near}");
        // a few dozen looks, not hundreds: about 3 s of waiting and a short slew each
        assert!(v.len() > 40 && v.len() < 120, "{}", v.len());
    }

    // ---- an object off the optical axis ----

    /// A synthetic camera: the picture shows the sky turned by `theta_deg`, mirrored or not, `scale` arcseconds per pixel, with north up and east to the
    /// left at theta 0 (the usual view). Sky displacement from the axis (east, north) in degrees -> picture displacement in pixels (x right, y down).
    /// This is the physics, written without the calibration or the derivation under test.
    fn image_of(sky: (f64, f64), theta_deg: f64, mirrored: bool, scale: f64) -> Vec2 {
        let k = 3600.0 / scale;
        let (x0, y0) = (-sky.0 * k, -sky.1 * k); // east left, north up
        let y0 = if mirrored { -y0 } else { y0 };
        let t = theta_deg.to_radians();
        Vec2::new(t.cos() * x0 - t.sin() * y0, t.sin() * x0 + t.cos() * y0)
    }

    /// The calibration the guider would measure: pulse axis 1 and axis 2 in the positive direction (east and north for `signs` = (1, 1)) and see where
    /// the picture of a fixed object goes. Pointing east by `e` makes the object's sky displacement from the axis `-e`.
    fn measured_calibration(theta_deg: f64, mirrored: bool, scale: f64, signs: (f64, f64)) -> Calibration {
        let one = 0.01; // degrees of pointing change
        let (a, b) = (image_of((-signs.0 * one, 0.0), theta_deg, mirrored, scale), image_of((0.0, -signs.1 * one), theta_deg, mirrored, scale));
        Calibration::from_motion(a, b, 4.0, 0.5).expect("the two directions are independent")
    }

    /// One saved-off-centre round trip: the axis is at a known place, the object at `d_sky` from it, the mount's reading is wrong by `off_true`.
    fn recovered(cal: &Calibration, theta: f64, mirrored: bool, scale: f64, signs: (f64, f64), d_sky: (f64, f64), off_true: (f64, f64)) -> (f64, f64) {
        let truth = (10.0, 20.0);
        let axis = apply(truth, -d_sky.0, -d_sky.1); // where the telescope really points
        let mount = apply(axis, off_true.0, off_true.1); // what the mount says
        let measured = measure(mount, truth);
        let d_img = image_of(d_sky, theta, mirrored, scale);
        let seen = object_off_axis(d_img, cal, scale, signs).expect("a usable calibration");
        corrected_offset(measured, seen)
    }

    #[test]
    fn an_off_centre_object_gives_back_the_mounts_true_offset_for_any_orientation_and_parity() {
        let off_true = (0.21, -0.83);
        for scale in [0.5, 1.1, 2.3] {
            for mirrored in [false, true] {
                for theta in [0.0, 37.0, 90.0, 135.0, -80.0, 180.0, 209.0] {
                    let signs = (1.0, 1.0);
                    let cal = measured_calibration(theta, mirrored, scale, signs);
                    for d_sky in [(0.08, -0.05), (-0.12, 0.03), (0.0, 0.1), (-0.07, -0.09)] {
                        let (a, b) = recovered(&cal, theta, mirrored, scale, signs, d_sky, off_true);
                        assert!((a - off_true.0).abs() < 0.01 && (b - off_true.1).abs() < 0.01,
                            "theta {theta} mirrored {mirrored} scale {scale} object {d_sky:?}: got ({a:.4}, {b:.4}), the mount's own is {off_true:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_other_side_of_the_pier_turns_the_picture_and_its_calibration_and_still_gives_the_same_answer() {
        let off_true = (-0.26, 0.53);
        for mirrored in [false, true] {
            for theta in [0.0, 52.0, 140.0] {
                let signs = (1.0, 1.0);
                let east = measured_calibration(theta, mirrored, 0.8, signs);
                // after the flip the picture is turned half a revolution: the calibration is the flipped one (as the flip does it) and measuring it afresh agrees
                let west = skyctl_tracking::flip::flipped_calibration(&east, false).unwrap();
                let fresh = measured_calibration(theta + 180.0, mirrored, 0.8, signs);
                for (a, b) in [(west.primary_dir, fresh.primary_dir), (west.secondary_dir, fresh.secondary_dir)] {
                    assert!((a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9, "the flipped calibration is the one of a picture turned 180 degrees");
                }
                let (x, y) = recovered(&west, theta + 180.0, mirrored, 0.8, signs, (0.06, -0.11), off_true);
                assert!((x - off_true.0).abs() < 0.01 && (y - off_true.1).abs() < 0.01, "({x}, {y})");
                // the pre-flip calibration used on the turned picture is the wrong-side mistake: the answer is off by about twice the displacement
                let (wx, wy) = recovered(&east, theta + 180.0, mirrored, 0.8, signs, (0.06, -0.11), off_true);
                assert!(!agree((wx, wy), off_true, REFERENCE_AGREE_DEG) || (0.06f64).hypot(0.11) < 0.05, "the other side's calibration must not pass unnoticed");
            }
        }
    }

    #[test]
    fn a_mount_whose_positive_guide_is_west_and_south_is_covered_by_its_signs() {
        let off_true = (0.1, 0.4);
        let signs = (-1.0, -1.0);
        let cal = measured_calibration(25.0, false, 1.0, signs);
        let (a, b) = recovered(&cal, 25.0, false, 1.0, signs, (0.09, 0.07), off_true);
        assert!((a - off_true.0).abs() < 0.01 && (b - off_true.1).abs() < 0.01, "({a}, {b})");
        // with the wrong signs the same picture gives the wrong answer, far outside what the reference check allows
        let (a, b) = recovered(&cal, 25.0, false, 1.0, (1.0, 1.0), (0.09, 0.07), off_true);
        assert!(!agree((a, b), off_true, REFERENCE_AGREE_DEG), "({a}, {b})");
    }

    #[test]
    fn an_object_on_the_axis_needs_no_correction_and_nonsense_gives_nothing() {
        let cal = measured_calibration(10.0, false, 1.0, (1.0, 1.0));
        let (e, n) = object_off_axis(Vec2::new(0.0, 0.0), &cal, 1.0, (1.0, 1.0)).unwrap();
        assert!(e.abs() < 1e-12 && n.abs() < 1e-12);
        assert!(object_off_axis(Vec2::new(10.0, 10.0), &cal, 0.0, (1.0, 1.0)).is_none());
        assert!(object_off_axis(Vec2::new(f64::NAN, 1.0), &cal, 1.0, (1.0, 1.0)).is_none());
    }

    #[test]
    fn only_a_centred_value_is_a_reference_and_it_goes_stale() {
        let mut s = Store::default();
        assert!(s.learn_as(Side::East, 0.2, -1.0, 1.0, T0, false));
        assert!(s.centred_reference(Side::East, T0 + 10).is_none(), "an off-centre value is never the reference");
        assert!(s.learn(Side::East, 0.22, -1.1, 1.0, T0 + 60));
        assert_eq!(s.centred_reference(Side::East, T0 + 70), Some((0.22, -1.1)));
        assert!(s.centred_reference(Side::West, T0 + 70).is_none());
        assert!(s.centred_reference(Side::East, T0 + 60 + FRESH_S + 1).is_none(), "older than 12 hours");
        // an off-centre one afterwards does not replace it
        s.learn_as(Side::East, 0.3, -1.0, 1.0, T0 + 120, false);
        assert_eq!(s.centred_reference(Side::East, T0 + 130), Some((0.22, -1.1)));
    }

    #[test]
    fn an_am3_like_mount_reverses_its_dec_command_with_the_pier_and_both_sides_give_the_true_offset() {
        let off_true = (-0.03, 0.37);
        for mirrored in [false, true] {
            for theta in [0.0, 33.0, 115.0, -70.0] {
                // east: :Mge east and :Mgn north; the calibration is measured there
                let east = measured_calibration(theta, mirrored, 0.78, (1.0, 1.0));
                // west, after the flip: the picture is turned half a revolution, :Mge is still east, :Mgn is now SOUTH
                let west_signs = (1.0, -1.0);
                let west = measured_calibration(theta + 180.0, mirrored, 0.78, west_signs);
                // the flip's own turn-over for such a mount (RA direction only) gives exactly what measuring it there gives
                let turned = skyctl_tracking::flip::flipped_calibration(&east, true).unwrap();
                for (a, b) in [(turned.primary_dir, west.primary_dir), (turned.secondary_dir, west.secondary_dir)] {
                    assert!((a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9, "theta {theta}");
                }
                for d_sky in [(0.06, -0.11), (-0.1, 0.05), (0.2, 0.15)] {
                    let eff_e = effective_signs((1.0, 1.0), true, Side::East);
                    let eff_w = effective_signs((1.0, 1.0), true, Side::West);
                    assert_eq!((eff_e, eff_w), ((1.0, 1.0), (1.0, -1.0)));
                    let (a, b) = recovered(&east, theta, mirrored, 0.78, eff_e, d_sky, off_true);
                    assert!((a - off_true.0).abs() < 0.01 && (b - off_true.1).abs() < 0.01, "east: ({a}, {b})");
                    let (a, b) = recovered(&west, theta + 180.0, mirrored, 0.78, eff_w, d_sky, off_true);
                    assert!((a - off_true.0).abs() < 0.01 && (b - off_true.1).abs() < 0.01, "west: ({a}, {b})");
                    // with the Dec sign of the east side on the west side the answer is wrong
                    let (_, b) = recovered(&west, theta + 180.0, mirrored, 0.78, (1.0, 1.0), d_sky, off_true);
                    assert!((b - off_true.1).abs() > 0.015, "the Dec sign has to follow the pier");
                }
            }
        }
    }

    /// What a Sync tells the mount for an object off the axis: the true position minus the object's displacement (what the engine does).
    fn sync_position(truth: (f64, f64), d_img: Vec2, cal: &Calibration, scale: f64, signs: (f64, f64), dec_pier: bool, side: Side) -> Option<((f64, f64), (f64, f64))> {
        let (e, n) = off_centre_correction(d_img, cal, scale, signs, dec_pier, side)?;
        Some((apply(truth, -e, -n), (e, n)))
    }

    #[test]
    fn a_sync_off_the_axis_gives_the_mount_the_true_axis_position_on_both_sides_of_the_pier() {
        let truth = (10.0, 20.0);
        for mirrored in [false, true] {
            for theta in [0.0, 33.0, 115.0, -70.0] {
                let east = measured_calibration(theta, mirrored, 0.78, (1.0, 1.0));
                let west = measured_calibration(theta + 180.0, mirrored, 0.78, (1.0, -1.0)); // :Mgn# is south there
                for (cal, th, side) in [(&east, theta, Side::East), (&west, theta + 180.0, Side::West)] {
                    for d_sky in [(0.06, -0.11), (-0.1, 0.05), (0.2, 0.15), (0.0, 0.0)] {
                        let axis = apply(truth, -d_sky.0, -d_sky.1); // where the telescope really points
                        let d_img = image_of(d_sky, th, mirrored, 0.78);
                        let (pos, (e, n)) = sync_position(truth, d_img, cal, 0.78, (1.0, 1.0), true, side).unwrap();
                        let off = measure(pos, axis);
                        assert!(off.0.abs() < 0.01 && off.1.abs() < 0.01, "{side:?} theta {th} mirrored {mirrored} object {d_sky:?}: synced {pos:?}, the axis is {axis:?}");
                        assert!((e - d_sky.0).abs() < 0.01 && (n - d_sky.1).abs() < 0.01);
                    }
                }
                // the Dec sign of the east side used on the west side puts the sync wrong in Dec
                let d_sky = (0.0, 0.15);
                let (pos, _) = sync_position(truth, image_of(d_sky, theta + 180.0, mirrored, 0.78), &west, 0.78, (1.0, 1.0), false, Side::West).unwrap();
                assert!(measure(pos, apply(truth, -d_sky.0, -d_sky.1)).1.abs() > 0.1);
            }
        }
    }

    #[test]
    fn a_sync_position_is_refused_for_a_scale_or_picture_that_cannot_be_used() {
        let cal = measured_calibration(10.0, false, 1.0, (1.0, 1.0));
        assert!(sync_position((1.0, 2.0), Vec2::new(10.0, 10.0), &cal, 0.0, (1.0, 1.0), true, Side::East).is_none());
        assert!(sync_position((1.0, 2.0), Vec2::new(f64::NAN, 1.0), &cal, 1.0, (1.0, 1.0), true, Side::East).is_none());
    }

    #[test]
    fn the_real_am3_numbers_of_2026_12_13_give_the_offset_measured_with_the_sun_centred() {
        // west calibration measured after the flip, 0.78 arcsec/px (1172.5 mm, 4.5 um); the Sun 379 px right and 726 px below the frame centre
        let (p, q) = (Vec2::new(-0.391, -0.921), Vec2::new(-0.813, 0.583));
        let cal = Calibration { primary_dir: p, secondary_dir: q, img_to_axes: skyctl_core::Mat2::from_cols(p, q).invert().unwrap(), rate: [1.0, 1.0], altaz: None };
        // c = img_to_axes * d = (-830.5, -66.7); k = 3600 / 0.78 = 4615 px per degree: east = 830.5 / 4615 = +0.180; north = 66.7 / 4615 * (-1 on the west side) = -0.0145
        let (e, n) = off_centre_correction(Vec2::new(379.0, 726.0), &cal, 0.78, (1.0, 1.0), true, Side::West).unwrap();
        assert!((e - 0.180).abs() < 0.002 && (n + 0.0145).abs() < 0.002, "({e}, {n})");
        let (a, b) = corrected_offset((-0.209, 0.397), (e, n));
        assert!((a + 0.03).abs() < 0.03 && (b - 0.37).abs() < 0.03, "({a}, {b})");
        // the Dec sign of the east side would have given the wrong north part here
        let (_, n2) = off_centre_correction(Vec2::new(379.0, 726.0), &cal, 0.78, (1.0, 1.0), false, Side::West).unwrap();
        assert!(n2 > 0.0 && n < 0.0);
    }
}
