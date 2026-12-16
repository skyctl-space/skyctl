use super::*;

/// A burst handed to the stacker that has not been answered yet.
#[derive(Default)]
pub(super) struct PendingCal {
    pub(super) kind: &'static str,
    pub(super) rel: String,
    pub(super) enabled: bool,
    pub(super) exposure_us: Option<f64>,
    pub(super) gain: Option<f64>,
    pub(super) why: String,
    /// The file is not there (another drive, or the folder is gone): normal at a new session, shown on the line, not as a warning.
    pub(super) absent: bool,
}
