use super::*;

/// What the recorder does with a burst once it is captured.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum AfterMode {
    /// 1: write the video; stacking, if wanted, happens later from the file.
    Video,
    /// 2: write the video and stack the burst from memory.
    VideoStack,
    /// 3: stack from memory and write no video.
    StackOnly,
    /// 4: stack from memory and write only the best frames.
    BestFrames,
}

impl AfterMode {
    pub(super) fn id(self) -> &'static str {
        match self {
            AfterMode::Video => "video",
            AfterMode::VideoStack => "video_stack",
            AfterMode::StackOnly => "stack_only",
            AfterMode::BestFrames => "best_frames",
        }
    }
    pub(super) fn from_id(s: &str) -> Option<AfterMode> {
        Some(match s {
            "video" => AfterMode::Video,
            "video_stack" => AfterMode::VideoStack,
            "stack_only" => AfterMode::StackOnly,
            "best_frames" => AfterMode::BestFrames,
            _ => return None,
        })
    }
    /// The burst's frames wait in the ring until the stack says what to write.
    pub(super) fn defers(self) -> bool { matches!(self, AfterMode::StackOnly | AfterMode::BestFrames) }
}

#[derive(Clone, Debug)]
pub(super) struct AfterBurst {
    pub(super) mode: AfterMode,
    /// Percentage of the frames of a burst that go into its stack.
    pub(super) stack_keep_percent: f64,
    /// Percentage of the frames written to disk in mode 4.
    pub(super) raw_keep_percent: f64,
    /// A stack is planned to take this many times its measured time: the safety margin against the camera overwriting the burst.
    pub(super) margin: f64,
}

impl AfterBurst {
    pub(super) fn load(v: &Value) -> AfterBurst {
        let num = |k: &str, d: f64, lo: f64, hi: f64| v[k].as_f64().unwrap_or(d).clamp(lo, hi);
        AfterBurst {
            mode: v["mode"].as_str().and_then(AfterMode::from_id).unwrap_or(AfterMode::Video),
            stack_keep_percent: num("stack_keep_percent", 25.0, 1.0, 100.0),
            raw_keep_percent: num("raw_keep_percent", 25.0, 1.0, 100.0),
            margin: num("margin", 2.0, 1.0, 5.0),
        }
    }
    pub(super) fn to_json(&self) -> Value {
        json!({ "mode": self.mode.id(), "stack_keep_percent": self.stack_keep_percent, "raw_keep_percent": self.raw_keep_percent, "margin": self.margin })
    }
}

/// The burst being captured has been planned for the stacker.
#[derive(Copy, Clone, Debug)]
pub(super) struct CurStack {
    pub(super) deferred: bool,
    pub(super) mode: AfterMode,
}

pub(super) struct StackJob {
    /// Why this burst is stacked without a dark and/or flat although the library has masters for the camera (None: calibrated, or nothing to use).
    pub(super) uncalibrated: Option<String>,
    pub(super) sink_no: u64,
    pub(super) burst_id: u64,
    pub(super) first: u64,
    pub(super) count: usize,
    pub(super) stem: PathBuf,
    pub(super) rel: String,
    pub(super) mode: AfterMode,
    pub(super) deferred: bool,
    pub(super) sent: Instant,
    pub(super) est_s: f64,
}

/// Seconds left for stacks handed to the stacker as `(when sent, estimated seconds)`: the estimates add up (the stacker takes one burst after
/// the other) less the time since the oldest was sent. None when there are none; 0 when it has run longer than expected.
pub(super) fn stack_left(jobs: impl Iterator<Item = (Instant, f64)>) -> Option<f64> {
    let (mut oldest, mut total, mut n) = (None::<Instant>, 0.0, 0);
    for (sent, est) in jobs {
        oldest = Some(oldest.map_or(sent, |o| o.min(sent)));
        total += est;
        n += 1;
    }
    (n > 0).then(|| (total - oldest.unwrap().elapsed().as_secs_f64()).max(0.0))
}

/// Whether the camera will overwrite a burst before its stack is done. `budget` frames can still be captured before the burst's first
/// frame goes; the next burst will capture `next_frames`; the stack needs `remaining_s` more seconds, planned `margin` times over.
/// Safe if the next burst leaves the frames alone, or the stack is done before the camera gets there, with the margin.
pub(super) fn wrap_unsafe(budget: f64, next_frames: f64, remaining_s: f64, margin: f64, fps: f64) -> bool {
    if next_frames <= budget {
        return false;
    }
    remaining_s * margin > budget / fps.max(1.0)
}
