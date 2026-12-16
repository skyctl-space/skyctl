use super::*;

pub(super) enum CapPhase {
    Waiting { next_at: Instant },
    Capturing { stem: PathBuf, started: Instant, taken: u32 },
}

/// A sequence (one burst) or a schedule of bursts. Frames go through `sink`: a RAM buffer drained to disk
/// by a writer thread, so slow storage never throttles the camera (ADR 0012).
/// One HDR bracket lane: an exposure setting captured into its own directory.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct LaneSpec {
    pub name: String,
    pub exposure_us: f64,
    pub gain: Option<f64>,
    pub frames: Option<u32>,
    pub seconds: Option<f64>,
    /// Coronagraph: black out the Sun's disc in the recorded frames of this lane (otherwise frames are raw).
    #[serde(default)]
    pub mask_disc: bool,
    /// The filter of this lane (its name on the filter wheel): the wheel turns to it before the lane's first frame, and only when it is not there
    /// already. `None`: the wheel is left where it is (ADR 0042).
    #[serde(default)]
    pub filter: Option<String>,
}

/// Lane cycling state of a capture job: lanes are visited in order, each burst goes to the next lane.
pub(super) struct Lanes {
    pub(super) specs: Vec<LaneSpec>,
    pub(super) dir: PathBuf,
    pub(super) original: (f64, Option<f64>),
    /// Start-to-start time of one pass through all lanes (time-lapse cadence); None = back to back.
    pub(super) cycle_interval: Option<Duration>,
    pub(super) cycle_started: Instant,
    /// Index of the lane being recorded.
    pub(super) current: usize,
    /// Frames to discard after a setting change so the first kept frame has the new exposure.
    pub(super) skip: u32,
}

pub(super) struct CaptureJob {
    pub(super) lanes: Option<Lanes>,
    pub(super) name: String,
    pub(super) kind: &'static str,
    pub(super) format: Format,
    pub(super) burst_frames: Option<u32>,
    pub(super) burst_seconds: Option<f64>,
    /// Start-to-start spacing of bursts; `None` = a single burst.
    pub(super) interval: Option<Duration>,
    pub(super) total_bursts: Option<u32>,
    pub(super) burst_no: u32,
    pub(super) phase: CapPhase,
    /// Largest file the target filesystem can hold (FAT32: 4 GiB); SER files roll over before reaching it.
    pub(super) max_file: Option<u64>,
    pub(super) last_check: Instant,
    pub(super) sink: FrameSink,
    /// RAM buffer full: drop the new frame (keeps the camera at full speed) instead of waiting for the disk.
    pub(super) drop_when_full: bool,
    /// Which sink this is, so a stack job can find the ring it belongs to.
    pub(super) sink_no: u64,
    /// The burst being captured is handed to the stacker (set at its start, taken at its end).
    pub(super) cur: Option<CurStack>,
    /// The "stacker is not available" warning has been shown for this recording.
    pub(super) warned_no_stacker: bool,
    /// Prominence lane with the coronagraph: where the Sun's model put the disc in each saved frame of the burst (x, y, radius; radius 0 = Sun not in view).
    /// The frames themselves stay raw; the stacker draws the black disc after stacking (docs/guide/stacking.md).
    pub(super) disc_track: Vec<[f32; 3]>,
    /// Send the mount home when this recording finishes by itself (not when stopped, paused or failed).
    pub(super) home_when_done: bool,
    /// Bursts finished so far and their total time, to estimate when the recording will end.
    pub(super) bursts_done: u32,
    pub(super) burst_time_sum: f64,
    /// This run carries on an earlier one (`camera_drop`, `restart`, `pause`) and the gap before it: written into each burst's note.
    pub(super) resumed: Option<(&'static str, f64)>,
    /// The filter of a burst or sequence recording (a lane has its own in its spec); the wheel is turned to it before every burst.
    pub(super) filter: Option<String>,
    /// This burst's frames are turned 180 degrees before they reach the disk (issue #81): decided when the burst
    /// begins, so switching the option mid-burst cannot turn half a burst. `flip_rotation` is its sidecar fragment.
    pub(super) rotate180: bool,
    pub(super) flip_rotation: Option<Value>,
    /// Since when the next burst has been waiting for the filter wheel to arrive (`None`: it is not turning for this recording), and the
    /// seconds the last turn took (written into the burst's note; the burst's own timing starts after it).
    pub(super) turn_began: Option<Instant>,
    pub(super) turn_s: Option<f64>,
    /// Since when the next burst has been waiting for a wheel that is not connected.
    pub(super) wheel_wait: Option<Instant>,
    /// Frames to throw away after a turn (the ones that were exposed while the wheel moved), like a lane's `skip` after an exposure change.
    pub(super) turn_skip: u32,
}

/// The range of a flat's target level (a fraction of full scale); a request outside it is moved into it (issue #435).
pub(super) const FLAT_LEVEL_MIN: f64 = 0.1;

pub(super) const FLAT_LEVEL_MAX: f64 = 0.9;

pub(super) enum FlatPhase {
    Adjust { iter: u32, skip: u32 },
    Collect { writer: SerWriter, acc: FlatAccumulator },
}

pub(super) struct Flats {
    pub(super) stem: PathBuf,
    pub(super) target: FlatTarget,
    pub(super) frames: u32,
    pub(super) phase: FlatPhase,
    pub(super) original_exposure: f64,
    pub(super) exposure_used: f64,
}

pub(super) enum Job {
    Idle,
    Single { stem: PathBuf, fits: bool },
    Capture(Box<CaptureJob>),
    Flats(Box<Flats>),
    Prominence(Box<Prominence>),
    Darks(Box<Darks>),
}

/// Dark-frame capture: N frames at the current exposure and gain (cap on), averaged into a master dark.
pub(super) struct Darks {
    pub(super) stem: PathBuf,
    pub(super) frames: u32,
    pub(super) acc: FlatAccumulator,
    pub(super) exposure_us: f64,
    pub(super) gain: f64,
    pub(super) skip: u32,
    /// The raw dark frames, kept next to the master so any stacker can build its own (raw data is the product).
    pub(super) raw: Option<SerWriter>,
    /// A flat dark: the flat (its `.ser`, relative to the storage folder) it was taken for.
    pub(super) flat_for: Option<String>,
    /// The exposure to put back when this ends (a flat dark is taken at the flat's exposure, not the imaging one).
    pub(super) restore_exposure: Option<f64>,
}

/// Two-exposure prominence capture: the disc at the current exposure, then a much longer one.
pub(super) struct Prominence {
    pub(super) stem: PathBuf,
    pub(super) factor: f64,
    pub(super) original_exposure: f64,
    pub(super) long_exposure: f64,
    /// Disc frame and the Sun's position when it was taken.
    pub(super) disc: Option<(Frame, (f64, f64, f64))>,
    /// Frames still to discard after the exposure change so the long frame really has the new exposure.
    pub(super) skip: u32,
}

/// The lane whose frames show the disc properly: the shortest exposure among the lanes that are not coronagraph-masked.
pub(super) fn reference_lane(specs: &[LaneSpec]) -> usize {
    specs.iter().enumerate().filter(|(_, l)| !l.mask_disc).min_by(|a, b| a.1.exposure_us.total_cmp(&b.1.exposure_us)).map_or(0, |(i, _)| i)
}
