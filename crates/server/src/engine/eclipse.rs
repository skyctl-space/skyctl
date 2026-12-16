use super::*;

/// A rehearsed eclipse: the Moon moves at one pace from first to last contact (as the real one does), so a long totality has long partial phases around it
/// and `speed` shortens the whole of it.
pub(super) struct Rehearsal {
    pub(super) started: Instant,
    pub(super) mode: &'static str,
    pub(super) speed: f64,
    pub(super) totality_s: Option<f64>,
    pub(super) depth_pct: Option<f64>,
    /// First to last contact, in seconds of the eclipse (not of the wall clock).
    pub(super) scenario_s: f64,
    pub(super) last_progress: f64,
    pub(super) last_status: Instant,
}

/// Wall seconds before first contact and after the Moon has gone: the tracker settles, and the end of the eclipse is seen.
pub(super) const REH_LEAD_S: f64 = 20.0;

pub(super) const REH_TAIL_S: f64 = 40.0;

/// A partial eclipse rehearsed lasts this long from first to last contact (an hour or two for a real one).
pub(super) const REH_PARTIAL_S: f64 = 1800.0;

/// The Moon's radius over the Sun's in an annular rehearsal (the real ones range from about 0.93 to 0.99).
pub(super) const REH_ANNULAR_RATIO: f64 = 0.95;
