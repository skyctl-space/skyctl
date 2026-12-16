use super::*;

pub(super) struct GotoState {
    pub(super) started: Instant,
    /// The mount has been seen slewing.
    pub(super) moved: bool,
    pub(super) last_check: Instant,
    /// What it is going to, and the tracking rate to start on arrival (solar, lunar or sidereal).
    pub(super) target: &'static str,
    pub(super) rate: TrackingRate,
    /// The Moon or planet it goes to (None for the Sun, which does not move enough to matter), and how many times it has been sent again.
    pub(super) body: Option<skyctl_tracking::bodies::Body>,
    pub(super) attempt: u8,
    /// Where the mount pointed when it was sent, and where it was sent (the target's place then): for the card on the picture.
    pub(super) from: Option<(f64, f64)>,
    pub(super) to: (f64, f64),
}

/// After a Go to to the Moon or a planet: how far (arcseconds) the mount's own reading may be from where the target is now before it is sent again,
/// the most it is sent again, and the largest difference that is believed (more means the reading is not comparable, and nothing is sent).
pub(super) const GOTO_RESIDUAL_ARCSEC: f64 = 15.0;

pub(super) const GOTO_MAX_RESENDS: u8 = 2;

pub(super) const GOTO_RESIDUAL_LIMIT_ARCSEC: f64 = 7200.0;
