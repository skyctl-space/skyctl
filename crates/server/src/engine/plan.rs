use super::*;

/// What was recording, to start it again after an automatic meridian flip paused it.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) enum ResumeSpec {
    Bursts { name: Option<String>, frames: Option<u32>, seconds: Option<f64>, interval_s: Option<f64>, bursts: Option<u32>, format: Option<String>, on_full: Option<String>, home_when_done: bool, #[serde(default)] filter: Option<String> },
    Lanes { name: Option<String>, kind: Option<String>, cycle_interval_s: Option<f64>, lanes: Vec<LaneSpec>, cycles: Option<u32>, format: Option<String>, on_full: Option<String>, home_when_done: bool },
}

/// What a restart of the service would put back, as the config keeps it: the tracking mode and radius, whether guiding was on (and whether it held the
/// middle of the frame), and when (Unix seconds).
pub(super) fn resume_to_json(mode: &str, radius: Option<f64>, guide: Option<bool>, at: u64) -> serde_json::Value {
    json!({ "mode": mode, "radius": radius, "guide": guide, "at": at })
}

/// The record back, when it is fresh (at most 15 minutes old: a restart for an update or after a crash, not a session from yesterday) and names a mode
/// that can be started again by itself (not an anchor, which needs a place).
pub(super) fn resume_from_json(v: &serde_json::Value, now_unix: u64, instant_now: Instant) -> Option<ResumeAfterDrop> {
    let at = v.get("at")?.as_u64()?;
    if now_unix.saturating_sub(at) > 900 { return None; }
    let mode: &'static str = match v.get("mode")?.as_str()? { "sun_disc" => "sun_disc", "limb" => "limb", "planet" => "planet", _ => return None };
    let guide = v.get("guide").and_then(|g| g.as_bool());
    Some(ResumeAfterDrop { since: instant_now, mode, radius: v.get("radius").and_then(|r| r.as_f64()), guide, last_try: instant_now })
}

/// Where a resumed recording carries on from (issue #299): read once by the capture handler.
pub(super) struct ResumeStart {
    /// The number of the last burst that was started: the next one is numbered after it.
    pub(super) burst_no: u32,
    pub(super) lanes_dir: Option<PathBuf>,
    /// `camera_drop`, `restart`, `pause` or `flip`, written into each burst's note with the gap.
    pub(super) after: &'static str,
    pub(super) gap_s: f64,
    pub(super) resumes: Vec<u64>,
    pub(super) started_unix: Option<u64>,
}

/// A sequence that is waiting to be started again by itself, and what it waits for.
pub(super) struct SeqPending {
    pub(super) plan: crate::seqplan::Plan,
    pub(super) after: &'static str,
    pub(super) due: Option<Instant>,
    pub(super) attempts: u32,
    pub(super) waiting: Option<String>,
}

/// The tracking and guiding a camera drop stopped, and when: they come back by themselves for ten minutes after it.
pub(super) struct ResumeAfterDrop {
    pub(super) since: Instant,
    pub(super) mode: &'static str,
    pub(super) radius: Option<f64>,
    /// `Some(centred)` when guiding was running: held at the middle of the frame, or where the target was.
    pub(super) guide: Option<bool>,
    pub(super) last_try: Instant,
}
