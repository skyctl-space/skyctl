use super::*;

/// A calibration rides out blinks of the target (it works from medians); once it has had no measurement for this long it is over (#434).
pub(super) const CAL_LOST_LIMIT: Duration = Duration::from_secs(30);

/// True when a calibration has been fed nothing for `CAL_LOST_LIMIT`: counted from the last measurement it was given, so a loss that
/// flickers (found for a frame, lost again) neither resets the count nor adds up, and a target that is only predicted does not count as seen.
pub(super) fn calibration_blind(last_fed: Instant, now: Instant) -> bool {
    now.saturating_duration_since(last_fed) >= CAL_LOST_LIMIT
}

/// What the guider is given on a frame: a measured position, only the time (a pulse may need to end), or the order to
/// judge what was collected (the end of a burst of measurements in a lane recording).
pub(super) enum GuideInput {
    Pos(Vec2),
    Tick,
    Judge,
}

pub(super) enum GuideState {
    Off,
    Calibrating(Calibrator),
    Guiding(Guider),
}

/// The guider's dead band floor on the Planets profile, in arcseconds (the Sun's is 2.5): offsets below it are left alone.
pub(super) const PLANET_DEADBAND_ARCSEC: f64 = 1.5;
