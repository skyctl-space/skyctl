use super::*;

/// A meridian flip assist in progress: GoTo to the recorded pointing, then re-centre the Sun where it was.
pub(super) struct FlipState {
    pub(super) started: Instant,
    pub(super) pre: Value,
    pub(super) moved: bool,
    pub(super) last_check: Instant,
    pub(super) slew_done_at: Option<Instant>,
    pub(super) slew_s: Option<f64>,
    pub(super) phase: &'static str,
    /// Image position to centre on and whether the image turned over, once known.
    pub(super) centre: Option<((f64, f64), bool)>,
    pub(super) good_since: Option<Instant>,
    /// Guiding was running when the flip started: calibrate again afterwards (the axes may now point the other way).
    pub(super) was_guiding: bool,
    pub(super) cal_gen: u32,
    /// The tracking rate to restore after the turn: the target's (solar for the Sun, lunar for the Moon, sidereal for a planet).
    pub(super) rate: TrackingRate,
    /// The mount's own hour angle (hours) when the GoTo was sent, if it reports where it points.
    pub(super) mount_ha_h: Option<f64>,
    /// Whether the mount turned over, and how that is known: "the picture" (the target was measured after the slew) or "assumed" (it could not be
    /// seen, and a mount past its meridian that is sent to where it already points turns over).
    pub(super) turned: Option<(bool, &'static str)>,
    /// The calibration generation when the flip started: a recalibration during the flip replaces the stored calibration, which then needs no turning.
    pub(super) cal_gen0: u32,
    /// Since when the target has not been in view (after the slew), to stop waiting for it.
    pub(super) not_in_view_since: Option<Instant>,
    pub(super) flags_before: Option<String>,
    /// Started by the automatic flip (which tries again when the mount did not turn over).
    pub(super) auto: bool,
    /// Where the flip sent the mount (RA hours, Dec degrees): the search goes round it and, when it finds nothing, the mount is sent back to it.
    pub(super) sent: (f64, f64),
    /// The search for the target when it is not in view after the slew (ADR 0047, point 6), while it runs.
    pub(super) search: Option<FlipSearch>,
    /// What the search did, for the record of the flip: steps looked at and where it found the target (offset from `sent`, degrees), if it did.
    pub(super) searched: Option<Value>,
}

pub(super) struct FlipSearch {
    pub(super) steps: Vec<(f64, f64)>,
    /// The step the mount is at or going to (None before the first look).
    pub(super) i: Option<usize>,
    /// Whether the mount is still slewing to that step (else it is waiting for the tracker).
    pub(super) slewing: bool,
    pub(super) moved: bool,
    pub(super) since: Instant,
    pub(super) seen_since: Option<Instant>,
    pub(super) state_errors: u32,
    /// When the search began (for `FLIP_SEARCH_TOTAL_S`).
    pub(super) started: Instant,
    /// Since when the picture has been dark without a break (for `FLIP_SEARCH_DARK_S`); None while it is lit.
    pub(super) dark_since: Option<Instant>,
    /// Set when the search has given up: the result to finish the flip with once the mount is back at the aim (it was sent there) and tracking again.
    pub(super) giving_up: Option<String>,
    /// The dark floor (the lowest frame mean at any look), the highest mean at the current look, the looks that showed light and whether any did
    /// (`flipsearch`: a sighting is light over 1.5 times the floor; before one, a dark picture never stops the search).
    pub(super) floor: Option<f64>,
    pub(super) look_max: f64,
    pub(super) evidence: Vec<((f64, f64), f64)>,
    pub(super) sighted: bool,
    /// The distance of the axis looks, for the status, and how far from the middle of the frame the Sun's centre can be and a look still sees its limb.
    pub(super) step_deg: f64,
    pub(super) reach_deg: f64,
}

pub(super) const FLIP_SEARCH_AFTER_S: u64 = 8;

/// How long after a flip that turned the mount over its new side's pointing offset is learned as soon as the target is steady in view (the same ten minutes as the prompt).
pub(super) const FLIP_LEARN_WINDOW_S: u64 = 600;

/// The most time the whole search for the target may take, from its first look (ADR 0047, addendum 2026-12-15). The spiral has about 80 looks, each a
/// short slew and `FLIP_SEARCH_WAIT_S`: about 10 minutes at the slowest; past it the search gives up and the mount goes back to the aim.
pub(super) const FLIP_SEARCH_TOTAL_S: u64 = 600;

/// The most time the picture may stay dark, without a break, AFTER the target was sighted before the search gives up: a cloud has covered it (a break
/// of light starts the count again). Before a sighting a dark picture is the normal state of the search and stops nothing (ADR 0047, addendum 2026-12-15).
pub(super) const FLIP_SEARCH_DARK_S: u64 = 180;

/// How long the search waits at each step for the tracker to find the target.
pub(super) const FLIP_SEARCH_WAIT_S: u64 = 3;

/// The target must stay in view this long at a step to count as found.
pub(super) const FLIP_SEARCH_CONFIRM_S: u64 = 2;

pub(super) const FLIP_NOT_IN_VIEW_S: u64 = 20;

/// An automatic flip that did not turn the mount over tries again this much later, up to `FLIP_ATTEMPTS` times in all.
pub(super) const FLIP_RETRY_S: u64 = 120;

pub(super) const FLIP_ATTEMPTS: u32 = 3;
