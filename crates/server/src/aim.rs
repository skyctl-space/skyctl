//! Where a plan run (or the Frame screen's Go there now) really points for a catalogue object: the object, plus the offset of the frame's centre from it
//! (the Frame screen lets the person drag the sensor off the object). Everything that sends a Go to for an object takes an [`Aim`], not a bare id,
//! so the offset cannot be left behind by accident. The offset is applied to the position the SERVER resolved (ADR 0070 R1), before the Sun guard and
//! the limits, which therefore judge the real destination.

/// The largest offset either way, arcminutes.
pub const MAX_OFFSET_ARCMIN: f64 = 600.0;

/// The frame's centre from the object, arcminutes on the sky: `east` toward increasing right ascension, `north` toward increasing declination.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Offset {
    pub east_arcmin: f64,
    pub north_arcmin: f64,
    /// A panel of a mosaic (ADR 0092): the frame's centre is its point on the tangent plane at the object plus the offsets. Never read from a request.
    pub panel: Option<crate::mosaic::PanelPoint>,
}

impl Offset {
    /// From the two optional wire fields (left out: zero).
    pub fn new(east_arcmin: Option<f64>, north_arcmin: Option<f64>) -> Offset {
        Offset { east_arcmin: east_arcmin.unwrap_or(0.0), north_arcmin: north_arcmin.unwrap_or(0.0), panel: None }
    }

    pub fn is_zero(&self) -> bool {
        self.east_arcmin == 0.0 && self.north_arcmin == 0.0 && self.panel.is_none()
    }

    /// Both are numbers within [`MAX_OFFSET_ARCMIN`].
    pub fn is_valid(&self) -> bool {
        [self.east_arcmin, self.north_arcmin].iter().all(|v| v.is_finite() && v.abs() <= MAX_OFFSET_ARCMIN)
    }

    /// The position (RA hours, Dec degrees) this offset from the given one: dec + north, and RA + east / cos(dec of the object).
    pub fn apply(&self, ra_hours: f64, dec_deg: f64) -> (f64, f64) {
        // a panel: its point of the tangent plane at the mosaic's centre, which is the object plus the offsets
        if let Some(p) = self.panel {
            let (ra, dec) = Offset { panel: None, ..*self }.apply(ra_hours, dec_deg);
            return skyctl_sky::mosaic::deproject(ra, dec, p.xi, p.eta);
        }
        if self.is_zero() {
            return (ra_hours, dec_deg);
        }
        let cos = dec_deg.to_radians().cos().max(1e-6);
        ((ra_hours + self.east_arcmin / 60.0 / cos / 15.0).rem_euclid(24.0), (dec_deg + self.north_arcmin / 60.0).clamp(-90.0, 90.0))
    }
}

/// What a Go to for an object is sent with.
#[derive(Clone, Debug, PartialEq)]
pub struct Aim {
    pub object_id: String,
    pub offset: Offset,
}

impl Aim {
    pub fn new(object_id: &str, offset: Offset) -> Aim {
        Aim { object_id: object_id.to_string(), offset }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn east_is_more_right_ascension_divided_by_cos_dec_and_north_more_declination() {
        let (ra, dec) = Offset { east_arcmin: 60.0, north_arcmin: -30.0, panel: None }.apply(1.0, 60.0);
        assert!((ra - (1.0 + 2.0 / 15.0)).abs() < 1e-9 && (dec - 59.5).abs() < 1e-9, "{ra} {dec}");
        let (ra, _) = Offset { east_arcmin: -60.0, north_arcmin: 0.0, panel: None }.apply(0.0, 0.0);
        assert!((ra - (24.0 - 1.0 / 15.0)).abs() < 1e-9, "wraps: {ra}");
        assert_eq!(Offset::default().apply(3.0, 90.0), (3.0, 90.0));
        assert!(!Offset { east_arcmin: 600.5, north_arcmin: 0.0, panel: None }.is_valid() && !Offset { east_arcmin: f64::NAN, north_arcmin: 0.0, panel: None }.is_valid());
    }
}
