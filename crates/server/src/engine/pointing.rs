use super::*;

/// A search round the point a flip sent the mount to: a look at each offset of `steps` in turn, nearest first, for the tracker to find the target.
/// What `pointing_ready` found: the object is on the optical axis (well enough), or off it and the offset has to be corrected for where it is.
pub(super) enum Readiness {
    Centred,
    OffCentre { d_frame: Vec2, off_px: f64 },
}

/// What `learn_pointing` did: the offset now in use for the side, and (an object off the axis) how far off in pixels and the correction (east, north) in degrees.
pub(super) struct Learned {
    pub(super) used: crate::pointing::Used,
    pub(super) off_centre: Option<(f64, (f64, f64))>,
}

/// After a Go to (or a flip that did not centre the object) the screen asks the owner to centre it this long after the mount stops, if nothing was
/// learned by itself in the meantime (learning needs the object centred for 5 s).
pub(super) const POINTING_PROMPT_AFTER_S: u64 = 15;
