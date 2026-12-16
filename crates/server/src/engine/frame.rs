use super::*;

/// Focus assist session: scores frames, summarises one-second bursts, keeps the history for the graph.
pub(super) struct FocusState {
    pub(super) started: Instant,
    pub(super) last_scored: Instant,
    pub(super) burst_started: Instant,
    pub(super) burst: Vec<f64>,
    pub(super) live: Option<f64>,
    /// (seconds since start, lucky score, its error) per burst, oldest first.
    pub(super) history: Vec<[f64; 3]>,
    /// The scoring window, fixed in the frame when the session starts (and whether the Sun was known then).
    pub(super) window: Option<(skyctl_tracking::focus::Window, bool)>,
}

/// Length of a focus burst: long enough to hold some frames of good seeing, short enough to follow the focuser.
pub(super) const FOCUS_BURST: Duration = Duration::from_millis(2500);

/// Bins of the histogram sent to the screen: 256 is a bin per level of an 8-bit picture and a fine curve for a 16-bit one, small enough for the status stream.
pub(super) const HIST_BINS: usize = 256;

/// Looks for the target in a frame, by profile: the disc and limb detector for the Sun and the Moon, the brightest small blob for a
/// planet (the Sun detector on a planet frame returns a confident phantom disc: see `target_tests`), nothing for an unknown target.
/// The time between two analyses of a frame (statistics, Sun location, tracking): 10 a second, as long as one analysis is short. The engine thread does the analysis
/// between frames, so it must not spend more than a quarter of its time on it: a frame of 61 MP (a QHY600) takes about 250 ms to analyse on a fast computer and about a
/// second on a Pi, and 4 times that is the gap then (never more than 5 s). Frames of the cameras of 12 MP and less take a few milliseconds and see no change. Audit of
/// 2026-12-14, ADR 0055.
pub(super) fn analysis_gap(analysis_ms: f64, pixels: u64) -> Duration {
    // only frames above 16 MP (a debug build, a loaded computer or a slow Pi must not slow the analysis of a planetary camera's frames)
    let wanted = if pixels > 16_000_000 && analysis_ms.is_finite() && analysis_ms > 0.0 { analysis_ms * 4.0 } else { 0.0 };
    Duration::from_millis(100).max(Duration::from_secs_f64(wanted / 1000.0)).min(Duration::from_secs(5))
}
