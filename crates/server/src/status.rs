use skyctl_core::ControlDesc;
use skyctl_tracking::Calibration;
use serde::Serialize;

#[derive(Clone, Serialize, Default, schemars::JsonSchema)]
pub struct CameraStatus {
    pub driver: String,
    pub id: String,
    pub name: String,
    pub controls: Vec<ControlDesc>,
    /// Choices from a short list the camera offers (the read mode of a QHY CMOS camera): the page shows a labelled select for each; empty for most cameras.
    pub choices: Vec<skyctl_core::ChoiceDesc>,
    pub temperature_c: Option<f64>,
    /// The cooler of a cooled camera (`available: false` and nothing else for an uncooled one).
    pub cooler: CoolerView,
    /// The profile is Deep sky and this camera's gain or offset was last set under another profile: check them. Absent otherwise.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub gain_unchecked: bool,
    pub width: u32,
    pub height: u32,
    pub bits: u32,
    /// The camera's hardware binning now, and the factors it accepts (just [1] when it cannot bin). The frame is the region divided by the binning.
    pub binning: u32,
    pub binning_modes: Vec<u32>,
    /// Pictures received since the camera was opened: a screen that shows a long exposure counts from the change.
    pub frames: u64,
    /// Long exposure mode: the camera exposes only when asked, and whether an exposure is running now.
    pub manual_exposure: bool,
    pub exposing: bool,
    /// A picture is there to show (and to solve and save): always true while the camera exposes continuously; in long exposure mode only after the
    /// first exposure, so the screen can say "nothing exposed yet" instead of staying blank.
    pub picture_ready: bool,
    pub fps: f64,
    /// Colour filter layout of a one-shot-colour camera ("RGGB" ...); frames are raw mosaics. None for mono.
    pub bayer: Option<&'static str>,
    /// Mean level, 0..1 of full scale.
    pub mean: f64,
    /// Fraction of (subsampled) pixels at full scale: clipping indicator.
    pub saturated: f64,
    /// How bright the brightest part of the frame is: the 99.99th percentile of the sampled pixels, 0..1 of full scale. A planet covers
    /// a tenth of a percent of the frame, so `mean` and `saturated` cannot see it; the planet profile judges clipping by this.
    pub peak: f64,
    /// 256-bin normalised histogram over full scale (a 16-bit picture is binned into it).
    pub histogram: Vec<f32>,
    /// Colour (Bayer) cameras only: normalised R, G and B histograms of the raw mosaic, `[r, g, b]`, 256 bins each. Absent for mono.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub histogram_rgb: Option<[Vec<f32>; 3]>,
    /// Colour cameras only: fraction of each channel's photosites at full scale, `[r, g, b]`. `saturated` is the largest of them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saturated_rgb: Option<[f64; 3]>,
    /// How the camera is attached (USB cameras on Linux): the link speed and whether it is slower than the camera can do.
    pub usb: Option<UsbLinkStatus>,
    /// With the camera thread (the default; `SKYCTL_CAMERA_THREAD=0` switches it off) only: the camera has not answered for this many seconds (it is stuck inside its driver). The rest of
    /// the app keeps working; absent while the camera answers, and always absent without the camera thread.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stalled_s: Option<f64>,
}

/// The engine stopped reconnecting a camera that opened but never gave a picture (issue #329). Present until the camera is opened again by hand.
#[derive(Clone, Serialize, PartialEq, schemars::JsonSchema)]
pub struct CameraGaveUpStatus {
    /// The last error the camera gave.
    pub last_error: String,
    /// How many openings in a row gave no picture.
    pub tries: u32,
    /// Unix seconds when the engine stopped.
    pub at: u64,
}

/// USB trouble that was seen (never predicted): counted per session, with the last hour apart.
#[derive(Clone, Serialize, Default, schemars::JsonSchema)]
pub struct UsbTroubleStatus {
    /// Camera drops this session / in the last hour.
    pub camera_drops: u32,
    pub camera_drops_hour: u32,
    /// Capture drive lost (gone, read-only, a failed write while recording) this session / in the last hour.
    pub drive_losses: u32,
    pub drive_losses_hour: u32,
    /// Unix seconds of the last one.
    pub last_at: u64,
    /// What the last one was and why.
    pub last_what: String,
    /// Link speeds (Mbit/s) when the app knows them: the drive's, and the camera's as it was when it dropped.
    pub drive_link_mbps: Option<u32>,
    pub camera_link_mbps: Option<u32>,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct UsbLinkStatus {
    pub speed_mbps: u32,
    pub slow: bool,
}

/// What the Camera tab shows about the cooler: the camera's own report plus the sensor temperature and whether a gentle switch-off is running.
#[derive(Clone, Serialize, Default, schemars::JsonSchema)]
pub struct CoolerView {
    pub available: bool,
    pub on: bool,
    pub target_c: Option<f64>,
    pub target_min_c: Option<f64>,
    pub target_max_c: Option<f64>,
    pub power_pct: Option<f64>,
    pub temp_c: Option<f64>,
    pub fan: Option<bool>,
    pub heater: Option<bool>,
    /// A warm-up the person started is running (ADR 0099), or `None`.
    pub warmup: Option<WarmupView>,
    /// How the last warm-up of this camera ended, until the next one starts or the camera closes.
    pub warmup_last: Option<WarmupEnd>,
    /// The duration the person chose last for this camera (5, 10 or 20), `None` before the first.
    pub warmup_minutes: Option<u32>,
}

/// A camera that was disconnected with its cooler on and left so.
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct CoolerLeftOn {
    pub at_unix_ms: u64,
    pub temp_c: Option<f64>,
    pub driver: String,
}

/// A running warm-up: the target rises 1 degree at a time and the cooler is switched off when it has nothing left to do (ADR 0099).
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct WarmupView {
    pub started_unix_ms: u64,
    /// The sensor's temperature when it began (the first target, rounded up).
    pub from_c: f64,
    /// The present target of the ramp.
    pub target_c: f64,
    /// Only used to pace the steps and to say how long it takes.
    pub end_estimate_c: f64,
    pub minutes: u32,
    /// What follows: `stay`, `disconnect` or `shutdown`.
    pub then: &'static str,
    /// Who started it: `person`, `plan` or `shutdown`.
    pub by: &'static str,
    /// An estimate; it may grow while a step waits for the sensor.
    pub remaining_s: u64,
}

/// How a warm-up ended: `done` (the cooler is off), `cancelled`, `stopped` (the camera stopped answering, or the service stopped).
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct WarmupEnd {
    pub ended_by: &'static str,
    pub temp_c: Option<f64>,
    pub target_c: Option<f64>,
    pub at_unix_ms: u64,
    pub then: &'static str,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct FlipJumpStatus {
    pub dra_deg: f64,
    pub ddec_deg: f64,
    pub n: u32,
    pub age_s: i64,
    /// Unix seconds when it was last learned.
    pub learned_unix: i64,
    /// Which way the numbers go: `east_to_west` is what a flip from the east side adds to the mount's position (the west side's offset minus the east's).
    pub direction: &'static str,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct PointingOffsetStatus {
    pub side: String,
    pub dra_deg: f64,
    pub ddec_deg: f64,
    pub age_s: i64,
    pub derived: bool,
    pub old: bool,
}

/// Where the park position is: hour angle (hours, east negative) and declination (degrees).
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct ParkPosition {
    pub ha_hours: f64,
    pub dec_deg: f64,
}

/// Park on the connected mount.
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct ParkStatus {
    /// `mount`: the mount parks itself. `box`: the computer keeps the position, goes there and switches tracking off (and remembers it is parked).
    pub kind: &'static str,
    /// Why park cannot be used now: `alt_az` (the mount is in altazimuth mode). None: it can.
    pub unavailable: Option<&'static str>,
    /// The park position the computer knows: what was set here. None with `kind: "mount"` means the mount's own, unknown to the computer; with `"box"`, none is set.
    pub position: Option<ParkPosition>,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct MountStatus {
    /// Whether the Pi sends its site and time by itself when it connects to a mount whose clock or place is off (setting `auto_sync_site_time`).
    pub auto_sync_site_time: bool,
    pub info: String,
    /// Whether the mount is tracking, as last read back from the mount itself.
    pub tracking: bool,
    /// The tracking rate in use or last chosen: solar, lunar or sidereal.
    pub rate: skyctl_core::TrackingRate,
    /// Where `rate` comes from: `read` (the mount said so when it was connected), `set` (the app chose it this session, or it is what the app will send when
    /// tracking is switched on), `record` (the app's own record, see `rate_record_unix`) or `unknown` (the mount was found tracking, cannot say at what rate and
    /// there is no record: `rate` is then NOT known, show none; choose a rate to set it).
    pub rate_source: &'static str,
    /// When the rate shown is the app's own record (unix seconds) and not read from the mount: a mount that cannot report its rate (Sky-Watcher,
    /// OnStep) shows the last rate the app set, kept across a restart; a hand controller may have changed it since. None when read from the mount.
    pub rate_record_unix: Option<i64>,
    /// The learned pointing offset for the pier side the mount is on (ADR 0047): mount minus the sky, in degrees on the sky. A Go to and a flip add it to
    /// their target. `derived`: worked out from the other side and the flip jump; `old`: learned more than 12 hours ago.
    pub pointing_offset: Option<PointingOffsetStatus>,
    /// How far this mount's pointing jumps between the two sides of the pier at this site (west minus east), once a flip has learned it (ADR 0079).
    pub flip_jump: Option<FlipJumpStatus>,
    /// The object (`sun`, `moon` or a planet's id) the screen asks the owner to centre and say so, after a Go to or a flip, so that the offset can be learned
    /// (`POST /api/mount/pointing-offset {"learn":true}`); None when nothing is asked.
    pub pointing_prompt: Option<String>,
    pub slewing: Option<bool>,
    /// Null when the mount does not say, and while `power_on_doubt` is set (issue #600).
    pub at_home: Option<bool>,
    pub park: Option<skyctl_core::ParkState>,
    /// What park is on this mount (ADR 0074): whose it is, the position the computer knows and why it cannot park, if it cannot.
    pub park_info: ParkStatus,
    pub alt_az: Option<bool>,
    /// `usb` or `ble`, and whether that link is alive (a Bluetooth link can drop; the engine then drops the mount).
    pub link: Option<&'static str>,
    pub link_up: bool,
    /// Guide pulses that did not end when told to (ZWO: the mount's guide flag stayed on after the stop; the journal has `guide_pulse_stuck` for each).
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub guide_pulses_stuck: u32,
    /// `position` or `home`: the mount has no absolute encoders and its link was lost since it was last trusted, so it may have been switched on
    /// again away from home (issue #600). `position`: a Go to, a flip and Home are refused until it is synced; `home`: Home still is, until the owner
    /// says the mount was switched on at its home position (`POST /api/mount/home` with `switched_on_at_home`). Absent when trusted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub power_on_doubt: Option<&'static str>,
    /// The manual slew speeds this mount offers (multiples of sidereal), from the driver: the UI builds its list from them.
    pub slew_speeds: Vec<f64>,
    /// The Go to top speed setting of a mount that has one (Sky-Watcher, `PUT /api/mount/goto-speed`, issue #678): `x` in force (0 is the board's own),
    /// the board's `default` and `max`, and whether the driver `applies` it on this board's command set. Absent for a mount that sets its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub goto_speed: Option<skyctl_core::GotoSpeed>,
    /// Whether the driver can search for the mechanical home position (`POST /api/mount/search-home`).
    pub can_search_home: bool,
    /// Which of the telescope's two poses the mount is in (`1` or `-1`), where the driver can tell (Sky-Watcher: from the declination axis). It has no
    /// east or west: it only changes when the mount turns over the pier, which is how the night flip checks that it did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pier_pose: Option<i8>,
    /// The driver can sync the mount's pointing model to a known object (the Aim tab's Sync).
    pub can_sync: bool,
    /// The driver can be sent the Pi's site and time (`POST /api/mount/sync-site-time`), whether or not it can report its own (`site_time`).
    pub can_set_site_time: bool,
    /// The mount's motors take no timed guide pulse: calibration and guiding are refused (Celestron).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_guide_pulses: bool,
    /// The tracking rate is chosen on the mount's hand control (a Celestron in alt-az).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub rate_on_hand_control: bool,
    /// When the Pi last gave the mount its site and time on this connection (Unix seconds): the automatic send, the button, a Go to, a Sync or
    /// a flip. `None` before the first. For a mount that cannot report its own (`site_time` null), the only sign that it has them.
    pub site_time_sent_unix: Option<i64>,
    /// The site and clock the mount itself holds against the Pi's (issue #104). `None` when the driver cannot read them or nothing was read yet.
    pub site_time: Option<crate::sitetime::SiteTimeStatus>,
    /// Where the mount says it points, read every few seconds (30 s on a mount with slow replies); `None` when the driver does not report it or nothing was read yet.
    pub pointing: Option<PointingStatus>,
}

/// What the mount points at: its own coordinates, and with a saved site the altitude, azimuth and how long until it crosses the meridian (the flip).
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct PointingStatus {
    pub ra_hours: f64,
    pub dec_deg: f64,
    pub altitude_deg: Option<f64>,
    pub azimuth_deg: Option<f64>,
    /// Hour angle in hours (negative: before the meridian) and minutes until it crosses the meridian at the sidereal rate (negative: since).
    pub hour_angle_h: Option<f64>,
    pub minutes_to_meridian: Option<f64>,
    /// Seconds since the mount was asked.
    pub age_s: f64,
}

/// Something the user should know about that stays on screen until they dismiss it: a fallback, a lost frame, a failed stack.
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct Notice {
    pub id: u64,
    /// `error` (data may be lost), `warning` (something did not go as asked, nothing is lost) or `info` (good news worth a line).
    pub level: &'static str,
    /// The message in English: for the logs, the API and agents, and the page's fallback.
    pub text: String,
    /// A stable name for this message and its parameters (strings): the page translates by `key` (ADR 0053) and shows `text` when it has no
    /// translation. Absent on a notice that has not been given a key yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// The parameters of the message (strings). A value that starts with `@` and is an id of the catalog's `term.*` (`@sun`, `@moon`, `@east`) is a word the
    /// page writes in its language with the right article; `text` has the English word, as ever.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<serde_json::Map<String, serde_json::Value>>,
    pub at: String,
    pub acked: bool,
}

/// What happens after each burst (docs/guide/recording-modes.md), and whether the stacker is there to do it.
#[derive(Clone, Serialize, Default, schemars::JsonSchema)]
pub struct AfterBurstStatus {
    pub mode: String,
    pub stack_keep_percent: f64,
    pub raw_keep_percent: f64,
    pub margin: f64,
    pub stacker_connected: bool,
    /// Bursts handed to the stacker that have no answer yet, including those whose video was written meanwhile.
    pub stacking: usize,
    /// Stacks made from memory since the program started, and the latest one.
    pub stacked: u32,
    pub last: Option<String>,
    /// Seconds the stacker needs per frame (measured), to plan with.
    pub stack_s_per_frame: f64,
    /// Seconds the stacker is expected to need to finish the bursts handed to it (their frames times `stack_s_per_frame`, less the time they
    /// have run; 0 when it has run longer than expected). Null when nothing is being stacked.
    pub stack_left_s: Option<f64>,
    /// How many frames of the bursts being stacked are not yet done (the sum of their frames); null when nothing is being stacked.
    pub stack_frames: Option<usize>,
    /// The stacker was asked to give way (guiding frames were late while a burst was flushed or stacked); it lifts by itself.
    pub stacker_yielding: bool,
    /// Guiding frames that arrived late (over three times the usual gap, and over a second) while a burst was flushed or stacked, since the program started.
    pub guide_late_frames: u32,
    /// The longest such gap, seconds; null when none was late.
    pub guide_worst_gap_s: Option<f64>,
    /// The engine and camera threads' priority (raised for guiding) and why a raise was refused.
    pub guiding_priority: crate::threadprio::GuidingPriority,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct TrackingStatus {
    pub mode: &'static str,
    pub x: f64,
    pub y: f64,
    pub radius: Option<f64>,
    /// Target lost (e.g. no disc in frame); the tracker keeps retrying.
    pub lost: bool,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct GuidingStatus {
    /// "off" | "calibrating" | "guiding"
    pub state: &'static str,
    pub calibration: Option<Calibration>,
    /// When the calibration in use was saved, when it is one restored from an earlier session (the camera may have been turned since).
    pub calibration_from: Option<String>,
    /// When the saved calibration found at a new session was refused (it may be for the other side of the pier): calibrate before guiding. Absent when none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub calibration_refused: Option<String>,
    /// The calibration in use was restored and something may have moved since (a restart of the computer, hours, the camera away, the rotator):
    /// the next guiding corrections are compared with it. Absent when there is no doubt.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub calibration_unchecked: bool,
    pub target: Option<(f64, f64)>,
    pub error_px: Option<f64>,
    /// The target was lost while guiding: pulses are paused and guiding resumes by itself when the limb is found again.
    pub held: bool,
    /// The Sun cannot be seen, but guiding goes on from the drift measured while it could.
    pub dead_reckoning: bool,
    /// Guide pulses started while frames were being captured to the recording, since the last recording started.
    pub pulses_capturing: u32,
    /// Guide pulses started at any other time (between bursts, no recording) since the last recording started.
    pub pulses_between: u32,
    /// Times a correction was held back because frames were being captured ("Pause corrections while recording" on).
    pub pulses_held: u32,
    /// Times the held correction was sent during a capture anyway (the error grew too large or it was held 10 minutes).
    pub pulses_forced: u32,
    /// A correction is being held back right now because frames are being captured.
    pub correction_held: bool,
    /// Why the last forced correction was sent, with the time (UTC, HH:MM:SS).
    pub last_forced: Option<String>,
    /// The steady drift along declination the guider has learned, image px per minute (signed), while it guides. Absent when not known (issue #541).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dec_drift_px_min: Option<f64>,
    /// The drift stayed over the threshold, one way, for five minutes: a better polar alignment would reduce it. Absent when off.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub polar_advice: bool,
}

#[derive(Clone, Default, Serialize, schemars::JsonSchema)]
pub struct DirectIoStatus {
    /// The setting.
    pub wanted: bool,
    /// Used for the recording that is running or was last started.
    pub active: bool,
    pub problem: Option<String>,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct CaptureStatus {
    /// "idle" | "single" | "sequence" | "flats"
    pub state: &'static str,
    /// Human-readable phase, e.g. "finding exposure (3)".
    pub phase: String,
    pub done: u32,
    pub total: Option<u32>,
    pub file: Option<String>,
    pub last_file: Option<String>,
    /// Bursts: current burst number, total (None = until stopped), seconds until the next one starts.
    pub burst: Option<u32>,
    pub bursts_total: Option<u32>,
    pub next_in_s: Option<f64>,
    /// Repeated bursts: the start-to-start seconds asked for, and between the last two bursts that started (longer when a burst
    /// takes longer than asked, or the camera waits for the drive).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interval_s: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub achieved_interval_s: Option<f64>,
    /// RAM buffer: frames queued for the disk / capacity, configured size, memory available, disk speed.
    /// Frames dropped because the RAM buffer was full (only with the "drop" policy; 0 otherwise).
    pub dropped: u64,
    pub buffer_queued: usize,
    pub buffer_capacity: usize,
    pub buffer_mb: u64,
    /// What the drive being recorded to sustains for minutes (MB/s) from its USB link, and the link speed (Mbit/s); `None` when not known.
    pub drive_mb_s: Option<f64>,
    pub drive_link_mbps: Option<u32>,
    pub ram_available_mb: Option<u64>,
    /// MB/s handed to the file system over the last 5 s of the recording (comparable with the camera's rate; not a drive benchmark).
    pub disk_mb_s: f64,
    /// A recording is paused (by you or for a meridian flip) and can be resumed, and why.
    pub paused: bool,
    pub paused_reason: Option<String>,
    /// Why the last recording stopped on its own (drive removed, disk full, write error) and what was lost. It stays until the
    /// next recording starts, unlike `error`, which any later command clears.
    pub stopped_early: Option<String>,
    /// Set when a finished recording lost frames (drop mode, the drive could not keep up): says how many, in which file; kept until the next recording starts.
    pub frames_lost: Option<String>,
    /// Seconds until the running recording ends, as far as can be told (None: it runs until stopped).
    pub eta_s: Option<f64>,
    /// The running recording was started with "send the mount home when it finishes by itself": the screen says what will happen at the end.
    pub home_when_done: bool,
    /// Direct writes (O_DIRECT) for recordings: the setting, and whether the last recording used them.
    pub direct_io: DirectIoStatus,
    /// Stop was pressed while the buffer was still being written or stacks were still running: nothing is cancelled and no new burst starts;
    /// this says what is being waited for. Null otherwise (cleared when both counts reach 0).
    pub stopping: Option<StoppingStatus>,
    /// The running plan as it is kept on the app's own disk (null when nothing is running that could be resumed), the resumes done in the last
    /// hour, the last resume, a resume that is pending, and the setting (issue #299).
    pub plan: Option<PlanStatus>,
    pub resumes: u32,
    pub last_resume: Option<LastResumeStatus>,
    pub resume_pending: Option<ResumePendingStatus>,
    pub auto_resume: AutoResumeStatus,
    /// A dark, flat or flat dark run, structured (null when none is running): the same numbers as `done` and `total`, and which run it is.
    pub calibration: Option<CalibrationProgress>,
    /// The lanes of the recording that is running (null when it has none or nothing runs).
    pub lanes: Option<Vec<RunningLane>>,
    /// The running recording is one file that goes on until Stop (no frame or time goal).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub until_stopped: bool,
    /// A recording until Stop: how long it has been running, and how long the drive has room for at this rate (both seconds).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub running_s: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_left_s: Option<f64>,
    /// The last recording until Stop ended because the drive was full: what was kept. Stays until the next recording starts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub full_stop: Option<FullStopStatus>,
}

/// See `CaptureStatus::full_stop`.
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct FullStopStatus {
    pub seconds: f64,
    pub frames: u32,
    pub bytes: u64,
    /// The file, relative to the storage folder (on a FAT32 drive its first part).
    pub file: String,
}

/// Progress of a dark or flat run (the sheet "Darks and flats" reads it instead of guessing from the English `phase`).
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct CalibrationProgress {
    /// "dark" | "flat" | "flat_dark".
    pub kind: &'static str,
    pub done: u32,
    pub total: u32,
    /// "finding_exposure" (a flat looking for its exposure) | "taking" (frames are being taken and added to the master). The master is saved and checked within the turn that takes the last frame, so no state of its own is seen.
    pub state: &'static str,
    /// Set when this dark is one of a series; `done` and `total` above are this item's own.
    pub series: Option<DarkSeriesStatus>,
}

/// What the stacks of this recording got from the calibration library, one entry per lane (the latest stack of each lane).
#[derive(Clone, Default, Serialize, schemars::JsonSchema)]
pub struct CalibrationUseStatus {
    pub lanes: Vec<LaneCalibration>,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct LaneCalibration {
    /// The lane's name; null for a recording without lanes.
    pub lane: Option<String>,
    pub exposure_us: Option<f64>,
    pub gain: Option<f64>,
    pub dark: LanePick,
    pub flat: LanePick,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct LanePick {
    /// How the library matched (`exact`, `temperature`, `short`, `nearest`, `none`, `skipped`, `pin_not_fitting`, `pin_missing`).
    #[serde(rename = "match")]
    pub quality: &'static str,
    pub differs: Vec<&'static str>,
    /// The exposure of the master used (`short`: another one than the recording's, both under 2 ms).
    pub exposure_us: Option<f64>,
    /// Why the stacks of this lane are made without it: `differs` (a master exists and does not fit), `missing` (none of this kind fits),
    /// `pin_not_fitting` or `pin_missing` (the one chosen). Null: applied, skipped by choice, or nothing was expected.
    pub problem: Option<&'static str>,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct RunningLane {
    pub name: String,
    pub exposure_us: f64,
    /// Null: the gain the camera had when the recording started.
    pub gain: Option<f64>,
    pub filter: Option<String>,
}

/// A run of several darks (`/capture/darks` with `series`): where it is.
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct DarkSeriesStatus {
    /// The item being taken, from 0.
    pub index: u32,
    pub done_frames: u32,
    pub total_frames: u32,
    pub items: Vec<DarkSeriesItem>,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct DarkSeriesItem {
    pub exposure_us: f64,
    pub gain: f64,
    pub frames: u32,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct PlanStatus {
    /// "bursts" or "lanes".
    pub kind: &'static str,
    pub name: Option<String>,
    /// The number of the last burst started, and the total of the plan (null: until stopped).
    pub burst: u32,
    pub bursts_total: Option<u32>,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct LastResumeStatus {
    /// Unix seconds.
    pub at: u64,
    /// "camera_drop" or "restart".
    pub after: &'static str,
    /// Seconds between the last sign of life and the resume.
    pub gap_s: f64,
    /// The number of the first burst after the resume.
    pub burst: u32,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct ResumePendingStatus {
    /// "camera_drop" or "restart".
    pub after: &'static str,
    /// Seconds until the sequence starts again; null while something is still awaited.
    pub in_s: Option<f64>,
    /// What is awaited (the camera, the drive, tracking), when `in_s` is null.
    pub waiting_for: Option<String>,
    /// The burst that will start.
    pub burst: u32,
    pub bursts_total: Option<u32>,
    /// Failed attempts so far.
    pub attempts: u32,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct AutoResumeStatus {
    /// "Resume an interrupted sequence by itself" (default on).
    pub enabled: bool,
    /// A plan whose last sign of life is older than this many minutes is not resumed (default 15).
    pub window_min: u32,
}

impl Default for AutoResumeStatus {
    fn default() -> Self { AutoResumeStatus { enabled: true, window_min: crate::seqplan::DEFAULT_WINDOW_MIN } }
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct StoppingStatus {
    /// Frames still queued for the disk (null when no buffer is known).
    pub writing_frames: Option<usize>,
    /// Bursts still being stacked.
    pub stacks_pending: usize,
    /// Seconds since Stop was pressed.
    pub since_s: f64,
}

#[derive(Clone, Serialize, Default, schemars::JsonSchema)]
pub struct OpticsStatus {
    /// Native focal length of the telescope.
    pub focal_length_mm: Option<f64>,
    /// Barlow (> 1) / reducer (< 1) factor, and the resulting effective focal length.
    pub focal_multiplier: f64,
    pub effective_focal_mm: Option<f64>,
    /// Manual pixel-size override (µm); `None` = use the camera's.
    pub pixel_size_override_um: Option<f64>,
    /// Pixel size actually used, and where it came from ("camera" | "manual").
    pub pixel_size_um: Option<f64>,
    pub pixel_size_source: Option<&'static str>,
    pub binning: u32,
    pub scale_arcsec_per_px: Option<f64>,
    /// Apparent solar radius today, arcseconds.
    pub solar_radius_arcsec: f64,
    /// Apparent radius of what the profile images (the Sun's, the Moon's from its distance, a planet's globe), arcseconds. None for `other`.
    pub target_radius_arcsec: Option<f64>,
    /// Expected solar radius in pixels (needs focal length and pixel size).
    pub expected_radius_px: Option<f64>,
    /// Radius measured from the limb when it disagrees with the optics, and the effective focal length and
    /// Barlow/reducer factor that would explain it (shown as a suggestion: the optics may simply be mis-entered).
    pub measured_radius_px: Option<f64>,
    pub suggested_effective_focal_mm: Option<f64>,
    pub suggested_multiplier: Option<f64>,
    /// What the suggestion above is made from: `stars` (a plate solve measured the picture's scale; preferred, it needs no disc) or `disc` (the size of
    /// the Sun, Moon or planet in the picture). None when there is no suggestion.
    pub measured_source: Option<&'static str>,
    /// The picture's scale in arcseconds per pixel as the plate solve measured it (at the binning now), when that is the source.
    pub measured_scale_arcsec_px: Option<f64>,
    /// The named optical setup in use, and whether the optics or the profile were changed after it was saved.
    pub setup: SetupStatus,
}

#[derive(Clone, Serialize, Default, schemars::JsonSchema)]
pub struct SetupStatus {
    pub active: Option<String>,
    pub modified: bool,
}

/// The Moon's disc across the Sun's in an eclipse, in picture pixels.
#[derive(Clone, Copy, Serialize, schemars::JsonSchema)]
pub struct OccluderStatus {
    pub x: f64,
    pub y: f64,
    pub r: f64,
    /// Not measured in this frame: carried on from earlier ones (in totality there is nothing to measure).
    pub predicted: bool,
}

/// How eclipses are handled: `auto` (the Moon is fitted when the Sun is in view and drawn once three fits agree), `off` (never), `force` (any profile
/// but the planets, drawn from the first fit). `trace`: start a session log with key frames by itself when an eclipse is possible, for the post-mortem.
#[derive(Clone, Serialize, PartialEq, schemars::JsonSchema)]
pub struct EclipseSettings {
    pub mode: &'static str,
    pub trace: bool,
    /// A trace is being written now (started by the eclipse, or the session log was already on).
    pub trace_running: bool,
    /// Full frames kept with their notes in `logs/<date>/eclipse` since the service started.
    pub keyframes: u32,
}

/// A rehearsal: the simulated Moon crosses the simulated Sun at the pace of a real eclipse (or faster), through the real tracker, guider and Moon model.
#[derive(Clone, Serialize, PartialEq, schemars::JsonSchema)]
pub struct RehearsalStatus {
    /// `total` or `partial`.
    pub mode: &'static str,
    /// `lead` (before first contact), `partial`, `totality`, `partial_out`, `tail` (the Moon has gone and the end is being seen).
    pub phase: &'static str,
    pub progress: f64,
    pub wall_elapsed_s: f64,
    pub wall_total_s: f64,
    pub speed: f64,
    pub totality_s: Option<f64>,
    pub depth_pct: Option<f64>,
}

/// The Pi powering itself off after a recording that finished by itself.
#[derive(Clone, Serialize, PartialEq, schemars::JsonSchema)]
pub struct PowerOffStatus {
    /// `armed` (waiting for a recording to finish), `waiting_mount`, `waiting_stacker`, `countdown`.
    pub phase: &'static str,
    /// Whole seconds left of the countdown.
    pub seconds_left: Option<u32>,
    pub message: String,
}

/// What the software believes about an eclipse of the Sun, and on what grounds: the ephemeris (when the site is known) and the picture.
#[derive(Clone, Serialize, PartialEq, schemars::JsonSchema)]
pub struct EclipseStatus {
    /// `possible`: the ephemeris says one can be going on and none is seen in the picture; `partial`: the Moon is measured across the Sun;
    /// `carried`: the Moon has not been measured for a while (totality, or it is out of sight) and its place is carried on at its speed.
    pub state: &'static str,
    /// The Sun to Moon separation from the ephemeris (degrees), the cover it implies, and the cover measured in the picture (fractions of the disc).
    pub separation_deg: Option<f64>,
    pub expected_obscuration: Option<f64>,
    pub measured_obscuration: Option<f64>,
    /// Seconds since the Moon was last measured, when it is carried on.
    pub carried_s: Option<f64>,
    /// Something that does not add up (the picture shows the Moon across the Sun and the ephemeris says there is no eclipse).
    pub warning: Option<String>,
}

/// The open guide camera (ADR 0083). A block of its own: the main camera's `status.camera` does not change shape.
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct GuideCameraStatus {
    pub connected: bool,
    pub driver: String,
    pub id: String,
    pub name: String,
    pub exposure_s: f64,
    pub gain: Option<f64>,
    pub binning: u32,
    pub binning_modes: Vec<u32>,
    /// The guide optics (settings of this camera): the focal length of the guide scope, the pixel size (the driver's when it reports one), and the scale they give.
    pub focal_mm: Option<f64>,
    /// The active setup guides off axis, so `focal_mm` is the telescope's (with its reducer), not the camera's own setting.
    #[serde(default)]
    pub focal_from_setup: bool,
    pub pixel_um: Option<f64>,
    pub scale_arcsec_px: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// The exposure loop runs.
    pub loop_running: bool,
    pub frames: u64,
    pub last_frame_unix: Option<u64>,
    /// Stars found in the last frame, when something counts them (the star guider, a later slice).
    pub stars: Option<u32>,
    pub stalled_s: Option<f64>,
    /// The camera reports a region of interest, so *Use subframes* can work (stage 7 of the PHD2 parity plan).
    pub roi_supported: bool,
    /// While the guider reads only a box: the box and how long ago the whole frame was last read.
    pub subframe: Option<SubframeStatus>,
    /// While boxes are on and the whole frame is read: why (`start`, `lost`, `picture`, `lock_moved`); absent otherwise.
    pub whole_frame_because: Option<&'static str>,
}

/// The box the guide camera reads around the star, in frame pixels (binned), and the whole frame it lies in.
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct SubframeStatus {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub full_width: u32,
    pub full_height: u32,
    /// Seconds since the last whole frame (the picture of the Guiding card is that frame).
    pub full_age_s: Option<f64>,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct GuideAssistantStatus {
    /// `measuring` (nothing moves) or `backlash` (Dec guide pulses).
    pub phase: &'static str,
    pub elapsed_s: f64,
    pub seconds: f64,
    /// The backlash test follows the measurement.
    pub backlash: bool,
}

/// The star guider (ADR 0083, slice G5): present only while it runs or waits for its camera.
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct StarGuideStatus {
    /// `idle`, `calibrating`, `selecting` (looking for stars), `guiding`, `lost` (no star: the run goes on unguided) or `waiting_camera` (the guide camera dropped).
    pub state: &'static str,
    /// Where the pictures come from: `guide_camera`.
    pub source: &'static str,
    /// Stars the last offset was made from, and stars followed.
    pub stars: u32,
    pub tracked: u32,
    pub lost: bool,
    /// Frames now are not guided (stars lost, camera gone).
    pub unguided: bool,
    pub error_px: Option<f64>,
    /// Root mean square of the error over the last measured frames, in guide camera pixels (total, along RA, along Dec) and in arcseconds when the scale is known.
    pub rms_px: Option<f64>,
    pub rms_ra_px: Option<f64>,
    pub rms_dec_px: Option<f64>,
    pub rms_arcsec: Option<f64>,
    pub snr: Option<f64>,
    pub frames: u64,
    pub measured: u64,
    /// Correction pulses sent since it started.
    pub pulses: u32,
    /// The lock position and the places of the followed stars at it (guide picture pixels), for the marks on the picture.
    pub lock: Option<(f64, f64)>,
    pub marks: Vec<(f64, f64)>,
    pub calibrated: bool,
    /// The calibration in use, when there is one.
    pub calibration: Option<StarCalStatus>,
    /// While a calibration runs: the leg it is on and the steps measured so far.
    pub calibrating: Option<StarCalProgress>,
    /// The dither of the run, once one was asked for.
    pub dither: Option<StarDitherStatus>,
    /// Dec guide mode and backlash compensation.
    pub dec: StarDecStatus,
    /// The Guiding Assistant while it runs: corrections are off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assistant: Option<GuideAssistantStatus>,
}

/// The star guider's Dec corrections and what is in use (`/api/guide/settings` has all the settings).
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct StarDecStatus {
    /// The chosen mode: `both`, `north_only`, `south_only` or `off`.
    pub mode: String,
    /// The mode in use: north and south swap on the other side of the pier on a mount whose Dec guide command changes sense with the side.
    pub effective_mode: &'static str,
    /// The backlash compensation in use (milliseconds, as adjusted while guiding; 0 is off).
    pub backlash_ms: f64,
    /// The amount that was set.
    pub backlash_set_ms: f64,
    pub backlash_adjust: bool,
    /// What the calibration in use measured (0: none above the noise).
    pub backlash_measured_ms: Option<f64>,
    /// A one-way mode and a Dec drift it cannot correct.
    pub drifting_against: bool,
}

/// The dither through the star guider: the walk so far and whether the last one is still settling.
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct StarDitherStatus {
    pub count: u32,
    /// Dithers whose settle ran out of time (the run went on).
    pub not_settled: u32,
    pub settling: bool,
    /// Where the picture sits relative to where the walk began, arcseconds of sky along RA and Dec (when the scale is known).
    pub at_ra_arcsec: Option<f64>,
    pub at_dec_arcsec: Option<f64>,
    /// `walk`, `random` or `spiral`: the pattern of this run's dithers, and the amount of a step (arcseconds of sky).
    pub mode: String,
    pub arcsec: Option<f64>,
}

/// What the calibration of the star guider says (the angles are where RA+ and Dec+ move the star in the guide picture, degrees, x right and y down).
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct StarCalStatus {
    pub ra_angle_deg: f64,
    pub dec_angle_deg: f64,
    pub ra_rate_px_s: f64,
    pub dec_rate_px_s: f64,
    pub dec_deg: f64,
    /// When it was made (or saved), seconds since 1970; absent for one put in by a test.
    pub at_unix: Option<i64>,
    /// The side of the pier it holds for (`east` or `west`), when known.
    pub side: Option<&'static str>,
    /// It was brought back from an earlier session (the camera may have been turned since), and turned over for the other side of the pier.
    pub restored: bool,
    pub turned_over: bool,
    /// The steps the calibration took on each axis (absent for one saved before they were kept).
    pub ra_steps: Option<u32>,
    pub dec_steps: Option<u32>,
    /// PHD2's advice about it (plan stage 3): never a refusal, guiding works. Absent when there is none.
    pub alert: Option<StarCalAlertStatus>,
}

/// One piece of advice about the star guider's calibration: the code (`steps`, `square`, `ratio`, `changed`, `high`), the numbers its text names
/// (`ra`, `dec`, `deg`, `pct`, `expected`, `actual`) and PHD2's own details line.
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct StarCalAlertStatus {
    pub code: &'static str,
    pub params: std::collections::BTreeMap<String, String>,
    pub details: String,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct StarCalProgress {
    /// The direction of the last step: `West`, `East`, `Backlash`, `North` or `South`, absent before the first.
    pub leg: Option<&'static str>,
    pub steps: u32,
}

/// An open rotator (a camera angle adjuster): where it is, in its own (mechanical) degrees and as a sky position angle. See ADR 0045.
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct RotatorStatus {
    pub driver: String,
    pub id: String,
    pub name: String,
    /// The name the owner gave it (saved under its identity); `null` when none.
    pub label: Option<String>,
    /// The rotator's own serial number (what its settings are saved under); `null` when it has none.
    pub identity: Option<String>,
    pub firmware: Option<String>,
    /// Where it is in the rotator's own degrees (0 to 360 for a CAA).
    pub angle_deg: f64,
    /// The sky position angle the picture is at: the angle plus the offset the owner synced (`sync`), 0 to 360.
    pub sky_pa_deg: f64,
    /// Added to the angle to get the sky position angle.
    pub offset_deg: f64,
    /// Where it was last sent (in its own degrees), until it is there.
    pub target_deg: Option<f64>,
    pub moving: bool,
    /// It is being turned with its hand control: it cannot be stopped from here.
    pub hand_control: bool,
    /// Moving for longer than it should (the limit grows with the distance): it may never say it arrived; disconnecting and connecting it again clears it.
    pub stuck: bool,
    /// The lowest and highest angle it can reach.
    pub min_deg: f64,
    pub max_deg: f64,
    /// The motor runs the other way (`null`: this rotator has no such setting).
    pub reverse: Option<bool>,
}

/// An open filter wheel: where it is and what is in it. Slots count from 0; the screen shows them from 1.
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct FilterWheelStatus {
    pub driver: String,
    pub id: String,
    pub name: String,
    /// The wheel's own serial number (what its filter names are saved under); `None` when it has none.
    pub identity: Option<String>,
    pub slots: u32,
    /// The slot counts it can be set to (empty: it knows by itself).
    pub slot_choices: Vec<u32>,
    /// The slot in the light path; `None` while it turns.
    pub position: Option<u32>,
    /// Where it was last sent, until it is there.
    pub target: Option<u32>,
    pub moving: bool,
    /// Still turning after 15 s: the wheel may never say it arrived; disconnecting and connecting it again clears it.
    pub stuck: bool,
    /// The filter names by slot ("Slot N" where none was given).
    pub filters: Vec<String>,
    /// The filter in the light path now.
    pub filter: Option<String>,
}

/// An open flat cover (a motorised cap, with a flat light behind it or not).
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct FlatCoverStatus {
    pub driver: String,
    pub id: String,
    pub name: String,
    /// `closed`, `open`, `moving`, `stuck` (the device gave up on a move) or `unknown`.
    pub cap: skyctl_core::CapState,
    /// Where it was last sent (`true` open), until it is there.
    pub target_open: Option<bool>,
    pub has_light: bool,
    pub light_on: bool,
    pub brightness: Option<u32>,
    pub brightness_max: u32,
}

/// An open focuser: where it is, what it is doing and what it keeps in itself.
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct FocuserStatus {
    pub driver: String,
    pub id: String,
    pub name: String,
    /// The firmware version, when the driver can read it (shown with the unit's specs).
    pub firmware: Option<String>,
    pub position: u32,
    /// Where it was last sent (what the move in progress is heading for).
    pub target: Option<u32>,
    pub moving: bool,
    pub hand_control: bool,
    pub temperature_c: Option<f64>,
    pub max_step: u32,
    pub hardware_max_step: u32,
    pub backlash: u32,
    pub reverse: bool,
    pub beep: bool,
    /// The active optical setup's name and where the focuser was in focus with it (None: none saved, or no setup is active).
    pub setup: Option<String>,
    pub setup_position: Option<u32>,
    /// The autofocus sweep: running, or how the last one ended (kept until the next).
    pub autofocus: Option<AutofocusStatus>,
    /// The ranges of Find focus and Refocus now (steps either side), and whether the person set them or they are learned or the default.
    pub ranges: FocusRangesStatus,
    /// The last focus found with the active optical setup (else since the app started).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub found: Option<crate::setups::FocusFound>,
    /// Where Undo goes back to: the position before the last successful run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub undo_to: Option<u32>,
    /// Refocus during a recording (decision D7): the setting and where it stands.
    pub refocus: RefocusStatus,
}

/// Refocus during a recording: off by default; every N minutes or when the picture gets softer. It waits for the end of a burst, pauses the recording
/// (plan kept), runs the Refocus and resumes it.
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct RefocusStatus {
    pub enabled: bool,
    /// "interval" or "softer".
    pub trigger: &'static str,
    pub interval_min: u32,
    pub softer_pct: u32,
    /// "off", "idle" (on, no recording), "waiting", "held" (held back, trying again), "running", "stopped" (stopped for this recording after two failures).
    pub state: &'static str,
    /// When the next one is due (Unix seconds): the interval's end, or the retry after a hold. Absent when no time applies.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_unix: Option<f64>,
    /// Why the last one was held back or skipped: "flat", "noisy", "changed", "flip", "tracking", "last_bursts" or "failed", with its key suffix.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hold: Option<&'static str>,
    /// The softer trigger: how much softer the last bursts are than right after the last focus (percent), once there are enough of them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub softer_now_pct: Option<f64>,
    /// Failures in a row in this recording.
    pub failures: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last: Option<RefocusLast>,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct RefocusLast {
    pub at_unix: u64,
    /// "moved", "kept" (the new place was not better: went back), "held", "failed", "stopped".
    pub outcome: &'static str,
    pub from: u32,
    pub to: u32,
}

fn is_zero(n: &usize) -> bool { *n == 0 }

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct FocusRangesStatus {
    pub find: u32,
    pub find_set: bool,
    pub refocus: u32,
    pub refocus_set: bool,
    /// The Refocus range comes from the width the last Find focus measured (not set, not the default).
    pub refocus_learned: bool,
    /// The width (steps, end to end) the night's autofocus on stars learned for this optical setup, or `None` before a sweep worked: the plan's sweep
    /// takes it, and borrows twice the Refocus range until it exists.
    pub star_span: Option<u32>,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct AutofocusStatus {
    /// `running`, `done`, `failed` or `stopped`.
    pub state: String,
    /// What it is doing, or what it found and why.
    pub message: String,
    /// The key and parameters of `message` (ADR 0053).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_params: Option<serde_json::Map<String, serde_json::Value>>,
    pub step: usize,
    pub of: usize,
    /// (position, lucky score, its error) per point measured.
    pub points: Vec<[f64; 3]>,
    /// Where it went to (the fitted peak) when it is done.
    pub best: Option<u32>,
    pub start: u32,
    /// `find`, `refocus` or `sweep`, and the pass it is in of how many (a Find focus has two: wide, fine).
    pub mode: String,
    pub pass: u8,
    pub passes: u8,
    /// Where in `points` the pass in progress (or the last one) began: the points before it are the wide pass.
    #[serde(skip_serializing_if = "is_zero")]
    pub pass_from: usize,
    /// The score where the focuser started and at the place it chose (a Find focus and a Refocus measure both).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub score_before: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub score_after: Option<f64>,
    /// Started by itself after a meridian flip (not by the person): it measures where it starts, sweeps, checks the result and goes back to
    /// where it started when in doubt (`kept`). Left out when false.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub after_flip: bool,
}

#[derive(Clone, Serialize, Default, schemars::JsonSchema)]
pub struct StartupStatus {
    /// Reconnect the remembered camera and mount automatically.
    pub enabled: bool,
    pub camera: Option<String>,
    pub mount: Option<String>,
    /// Currently trying to reconnect (e.g. just after boot).
    pub retrying: bool,
}

/// The search for a target by hand (issue #1333): `searching`, then `found`, `not_found`, `stopped` or `failed`. Kept after it ends until the next search.
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct HandSearchStatus {
    pub state: &'static str,
    /// The look being made (or the one that found it), of `looks`.
    pub look: u32,
    pub looks: u32,
    /// Where that look is from where the search started, arcminutes, east and north positive.
    pub east_arcmin: f64,
    pub north_arcmin: f64,
}

/// Observer site (east-positive longitude), as saved on the Pi.
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct SiteStatus {
    pub latitude: f64,
    pub longitude: f64,
    /// The magnetic declination here and now from the World Magnetic Model (degrees, magnetic north east of true north positive), rounded to a tenth; computed on the
    /// box from the site, nothing is sent out. Information for a rough polar alignment with a compass; `null` outside the model's years. Never drives the mount.
    pub magnetic_declination_deg: Option<f64>,
}

/// Where the Sun is in the sky now, for the saved site (shown next to Go to Sun).
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct SkySun {
    pub altitude_deg: f64,
    pub azimuth_deg: f64,
    pub ra_hours: f64,
    pub dec_deg: f64,
    /// Hour angle in hours (negative: before the meridian) and minutes until the Sun crosses it (negative: since).
    pub hour_angle_h: f64,
    pub minutes_to_meridian: f64,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct TargetStatus {
    pub id: &'static str,
    pub name: &'static str,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct FlipTargetStatus {
    pub id: &'static str,
    pub name: &'static str,
    pub ra_hours: f64,
    pub dec_deg: f64,
    /// Hour angle in hours (negative: before the meridian) and minutes until the target crosses it (negative: since), at the target's own rate.
    pub hour_angle_h: f64,
    pub minutes_to_meridian: f64,
    /// The tracking rate restored after a flip.
    pub rate: skyctl_core::TrackingRate,
}

/// The picture's axes from the guiding calibration (`Status::picture_axes`): where sky east and north point on the picture, as unit vectors in
/// frame pixels (x right, y down). The engine only says what it owns; the overlay route turns them into an angle and a parity.
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct PictureAxes {
    pub east: (f64, f64),
    pub north: (f64, f64),
    /// The side of the pier the calibration holds for (`east` or `west`), when known.
    pub side: Option<&'static str>,
    /// The calibration was restored and something may have moved since (the camera turned, a restart): the overlay says so.
    pub unchecked: bool,
}

/// The Moon and bright planets for the saved site (the targets of Go to besides the Sun).
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct SkyTarget {
    pub id: &'static str,
    pub name: &'static str,
    pub altitude_deg: f64,
    pub azimuth_deg: f64,
    pub ra_hours: f64,
    pub dec_deg: f64,
}

/// A Sync to this target would be refused now: the mount has tracked across the meridian since it was positioned (a Go to, a Sync or a solve), so its pier
/// side may not fit the target. Listed before anybody tries, so the screen greys the Sync with the reason (issue #551); the refusal says the same.
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct SyncCrossed {
    /// `sun`, `moon` or a planet's id.
    pub target: &'static str,
    /// The target's hour angle (hours, `+1.25` style) when the mount was last positioned, and now.
    pub then_h: f64,
    pub now_h: f64,
}

/// The Pi's clock decides the Sun's computed position and what the mount is told the time is.
#[derive(Clone, Serialize, Default, schemars::JsonSchema)]
pub struct ClockStatus {
    /// `systemd` says the clock is synchronised to a time server (None where that cannot be read).
    pub ntp_synchronized: Option<bool>,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct FlipAskStatus {
    pub px: f64,
    /// Across (right positive) and down (down positive) in picture pixels: where the target is relative to its framing.
    pub dx: f64,
    pub dy: f64,
    pub tolerance_px: f64,
    pub remaining_s: f64,
    /// Unix seconds when the flip goes on by itself (the deadline of the question).
    pub deadline_unix: f64,
    /// Why the flip asks (`framing_not_reached`) and the answers `PUT /api/mount/flip/answer` takes.
    pub reason: &'static str,
    pub allowed: Vec<&'static str>,
}

/// What the flip needs from the person (ADR 0079). The recording stays paused, guiding is off, the framing is kept.
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct FlipHelpStatus {
    /// `search_failed`, `paused_by_user`, `not_turned_over`, `link_lost` or `cloud_wait` (the search ended because the picture stayed dark).
    pub reason: &'static str,
    pub since_unix: f64,
    /// When the mount stops tracking by itself (about 19 minutes past its meridian); only before the turn-over, else null.
    pub deadline_unix: Option<f64>,
    /// The answers `PUT /api/mount/flip/answer` takes now: `resume`, `search_again`, `keep_waiting` (looks again with the cloud patience), `flip_again`, `abort`.
    pub actions: Vec<&'static str>,
    /// What an abort may do with the paused recording: `leave_paused` or `end` (the body's `recording`).
    pub recording_paused: bool,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct FlipStatus {
    pub phase: &'static str,
    pub elapsed_s: f64,
    /// A short text for the phase ("step 7 of 90" while searching). Kept for older pages; read `search` for the numbers.
    pub detail: String,
    /// Started by the automatic flip (else by Flip and re-centre or Restore).
    pub auto: bool,
    /// Guiding was running when the flip started, so it is calibrated again afterwards.
    pub guiding_was_on: bool,
    /// The search round the aim, present while the phase is "searching".
    pub search: Option<FlipSearchStatus>,
    /// Where the target is to be framed (picture pixels) and how far it is now (pixels, None while it is not in view), once the flip knows.
    pub target_px: Option<[f64; 2]>,
    pub error_px: Option<f64>,
    /// True while the search is looking: `pause_search` ends it at once and goes to `flip_help`.
    pub can_pause_search: bool,
    /// Set while the flip waits for the target without searching or moving the mount: why (`target_out_of_view`: the tracker has not had it for a
    /// while; `cloud`: the picture was dark when the flip began, so the search waits for the light) and the Unix second at which the wait ends and the
    /// flip asks for the person.
    pub waiting: Option<FlipWaitingStatus>,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct FlipWaitingStatus {
    pub reason: &'static str,
    pub deadline_unix: f64,
}

/// Where the search after a flip stands (ADR 0047, point 6): the grid of looks, the one the mount is at, and the numbers that make the grid.
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct FlipSearchStatus {
    /// The look the mount is at or going to, counted from 1 (0 before the first look).
    pub look: u32,
    /// How many looks the whole search has.
    pub of: u32,
    /// The distance between looks and how far from the aim the search goes, in degrees.
    pub step_deg: f64,
    pub radius_deg: f64,
    /// How far the current look is from the aim, in degrees (None before the first look).
    pub radius_deg_now: Option<f64>,
    /// Every look in the order they are visited, as (x, y) degrees from the aim on the sky (RA already times cos dec), rounded to 0.001.
    pub offsets: Vec<[f64; 2]>,
}

/// Recording (and optionally live-view) frames turned 180 degrees after a meridian flip turned the mount over
/// (issue #81): both options off by default, and both only take effect while `active` (a flip that turned the
/// mount over happened in this run; a second one turns it back and clears `active`).
/// Focusing after a meridian flip (Sun, Moon and planets): once the target is back in its framing and before the paused recording goes on, a short
/// autofocus sweep runs around the focuser's position, when a focuser is connected and this is on (the default). The recording goes on whatever it found.
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct FlipAutofocusStatus {
    pub enabled: bool,
    /// Steps either side of the focuser's position the sweep covers: the one set here, else the Refocus range.
    pub span: u32,
    /// `span` was set (a Refocus range of its own for the flip); else it follows the Refocus range.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub span_set: bool,
    /// A focuser is connected (without one nothing runs).
    pub focuser: bool,
    /// The focus after a flip is running now (the recording waits for it).
    pub running: bool,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct FlipRotationStatus {
    /// Record frames after the flip rotated 180 degrees, so the session keeps one orientation.
    pub rotate_recordings: bool,
    /// Also rotate the live view the same way (the browser turns the picture; tracking keeps sensor coordinates).
    pub rotate_live: bool,
    /// The mount has turned over (an odd number of times, by a flip assist) since the app started.
    pub active: bool,
    /// When that flip finished (Unix seconds); None while not active.
    pub flip_unix: Option<i64>,
    /// How the turn-over was known ("the picture", or "assumed" when the target was not in view).
    pub turned_over_from: Option<&'static str>,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct AutoFlipStatus {
    pub enabled: bool,
    pub record_min: f64,
    pub flip_min: f64,
    /// off, waiting (for the meridian), recorded (position saved), flipping, done (for this crossing)
    pub stage: &'static str,
    /// What is going on, in words, for the status bar and the overlay (empty when there is nothing worth saying).
    pub message: String,
    /// Which clock the flip follows: `mount` (the mount's own hour angle, which decides when the flip starts) or `sun` (the Sun's, when the mount's
    /// position is not known). A Sun larger than the frame is framed by its limb, so the two can differ by minutes.
    pub clock: &'static str,
    /// Minutes to the meridian by the Sun's hour angle and by the mount's own (negative after it); None when not known.
    pub sun_min: Option<f64>,
    pub mount_min: Option<f64>,
    /// A recording was paused for the flip and starts again afterwards.
    pub resume_pending: bool,
}

/// Plate solving: whether it can run here (the `solve-field` program and enough index files for the picture's field), what the user asked for
/// (the longest focal length and the storage limit) and what that comes to, and the background download of the index files.
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct SolverStatus {
    /// The `solve-field` program is installed (the package `astrometry.net`).
    pub program: bool,
    pub settings: crate::solverdata::SolverSettings,
    /// What the settings come to: the bands to install and their size.
    pub plan: crate::solverdata::Plan,
    pub installed: Vec<crate::solverdata::Installed>,
    /// The height of the picture the camera gives now in arcminutes (None without a camera and optical setup).
    pub field_arcmin: Option<f64>,
    /// A solve can run now; when not, `reason` says what to do.
    pub ready: bool,
    pub reason: Option<String>,
    pub download: crate::solverdata::DownloadState,
    /// Where the index files go.
    pub dir: String,
}

/// The last plate solve: where the picture says the telescope points, and how far from where the mount says.
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct SolveStatus {
    /// "solving", "solved", "failed" or "cancelled" (the user pressed Cancel).
    pub phase: &'static str,
    pub message: String,
    /// The key and parameters of `message` when it has them (ADR 0053).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_params: Option<serde_json::Map<String, serde_json::Value>>,
    pub at_unix: f64,
    /// While solving: the seconds since it started (updated every second); after: how long it took.
    pub seconds: Option<f64>,
    /// While solving: the seconds the solver is given before it gives up.
    pub limit_seconds: Option<u32>,
    pub stars: Option<u32>,
    /// The centre of the picture (the equinox of date, as the mount and the sky list use it).
    pub ra_hours: Option<f64>,
    pub dec_deg: Option<f64>,
    pub ra_j2000_hours: Option<f64>,
    pub dec_j2000_deg: Option<f64>,
    /// How far the mount's own reading is from the solved centre, arcminutes.
    pub offset_arcmin: Option<f64>,
    pub rotation_deg: Option<f64>,
    pub scale_arcsec_px: Option<f64>,
    /// The mount has been synced to this solution.
    pub synced: bool,
    /// Simulated camera: the answer is made up from the mount's reading.
    pub simulated: bool,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct GotoStatus {
    pub target: &'static str,
    /// "starting" until the mount reports motion, then "slewing".
    pub phase: &'static str,
    /// Where it is sent (of date) and where the mount pointed when it was sent.
    pub ra_hours: f64,
    pub dec_deg: f64,
    pub from_ra_hours: Option<f64>,
    pub from_dec_deg: Option<f64>,
    /// How far the mount's own reading is from the target now (None until it has been read).
    pub distance_deg: Option<f64>,
    /// 0 for the first move; 1 and up after the mount was sent again to correct a miss (the second step).
    pub attempt: u8,
    /// A Go to a coordinate: the target's name (cleaned and capped by the server); absent for the Sun, the Moon and the planets.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct FlatsStatus {
    pub available: bool,
    /// The live view is flat-corrected right now.
    pub applied: bool,
    pub name: Option<String>,
    /// What differs between the settings the flat was taken with and the camera's now (empty when it fits or when not known).
    pub differs: Vec<&'static str>,
    /// The master dark (taken at the flat's own exposure) that was taken off this flat before its gains were made; null when the flat carries
    /// its own dark current.
    pub flat_dark: Option<String>,
    /// The saved flat could not be read (the drive is away) and is tried again: why. Null when there is nothing pending.
    pub load_error: Option<String>,
    /// The saved master's file is not on this drive (a new drive or folder): a calm state, not an error. Absent when false.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub not_on_drive: bool,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct GuideParamsStatus {
    pub window_s: f64,
    pub deadband_px: f64,
    pub gain: f64,
    pub speed: f64,
    pub fast_speed: f64,
    pub fast_above_px: f64,
    /// Pause the routine corrections while frames are being captured to a recording (they are sent between bursts).
    pub pause_while_recording: bool,
    /// The setting "real-length pulses" (issue #540): guide pulses as long as the calibrated rate asks, over USB only. Absent while off.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub real_pulses: bool,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct SessionLogStatus {
    /// Saving the frame whenever tracking is lost, and how many were saved since the service started.
    pub lost_frames: bool,
    pub lost_saved: u32,
    pub enabled: bool,
    pub lines: u64,
    pub frames: u64,
    pub bytes: u64,
    pub file: Option<String>,
}

/// Where the engine thread spends its time (smoothed milliseconds per occurrence), for performance work.
#[derive(Clone, Serialize, Default, schemars::JsonSchema)]
pub struct PerfStatus {
    /// Whole `on_frame` (every camera frame).
    pub frame_ms: f64,
    /// The ~10 Hz analysis block: statistics, histogram, Sun location, tracking.
    pub analysis_ms: f64,
    pub locate_ms: f64,
    /// Mean, saturation and histogram of the frame (one pass).
    pub stats_ms: f64,
    /// The tracker's measurement and the guider's step.
    pub track_ms: f64,
    /// Cloning the frame for the preview thread and for `last_frame`.
    pub clone_ms: f64,
    /// Recording path (`step_job`).
    pub job_ms: f64,
    pub publish_ms: f64,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct RoiStatus {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub sensor_width: u32,
    pub sensor_height: u32,
    /// Multiples and minimum the camera takes, so the UI snaps the same way the engine does.
    pub limits: skyctl_core::RoiLimits,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct DarksStatus {
    pub available: bool,
    pub applied: bool,
    pub name: Option<String>,
    pub exposure_us: Option<f64>,
    pub gain: Option<f64>,
    /// The camera's current exposure and gain equal the ones the dark was taken at (otherwise it does not help).
    pub matches_camera: bool,
    /// What differs between the settings the dark was taken with and the camera's now: camera, region, bit depth, gain, offset, exposure, temperature.
    pub differs: Vec<&'static str>,
    /// The sensor temperature (Celsius) the master dark was taken at, from its calibration key. Absent when unknown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temp_c: Option<f64>,
    /// The saved dark could not be read (the drive is away) and is tried again: why. Null when there is nothing pending.
    pub load_error: Option<String>,
    /// The saved master's file is not on this drive (a new drive or folder): a calm state, not an error. Absent when false.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub not_on_drive: bool,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct ColourStatus {
    pub mode: &'static str,
    pub r: f64,
    pub b: f64,
    /// Gains in effect (red, green, blue).
    pub applied: [f64; 3],
}

/// Focus assist: live and lucky sharpness scores and their history while the user turns the focuser.
#[derive(Clone, Serialize, Default, schemars::JsonSchema)]
pub struct FocusStatus {
    pub enabled: bool,
    /// Smoothed score of the latest frames (immediate feedback while turning).
    pub live: Option<f64>,
    /// Lucky score of the last finished burst (mean of its sharpest quarter).
    pub lucky: Option<f64>,
    /// The error of that score (standard error of the mean of the frames that counted): differences below it are noise.
    pub lucky_err: Option<f64>,
    /// The peak of the smoothed history since the session started or was reset, its error, and how long ago it was reached.
    pub best: Option<f64>,
    pub best_err: Option<f64>,
    pub best_age_s: Option<f64>,
    /// (seconds since start, lucky score, error) per burst of about 2.5 s, oldest first.
    pub history: Vec<[f64; 3]>,
    pub note: Option<String>,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct CoronagraphStatus {
    pub enabled: bool,
    pub scale: f64,
}

/// The power section of the status. The readings are the sampler's (`power.rs`); the rest is what the engine decided.
#[derive(Clone, Default, Serialize, schemars::JsonSchema)]
pub struct PowerStatus {
    pub is_pi: bool,
    /// A Raspberry Pi's account of its supply: the input voltage (a Pi 5), under-voltage and throttling now and since boot.
    pub pi: Option<crate::power::PiPower>,
    pub battery: Option<crate::power::Battery>,
    /// This machine can be suspended and/or has a lid: where there is nothing to prevent, the screen hides the keep-awake choice.
    pub can_sleep: bool,
    pub has_lid: bool,
    pub settings: crate::power::PowerSettings,
    /// The computer is being kept awake now (a logind inhibitor lock is held), and why it could not be if it was wanted.
    pub awake_held: bool,
    pub awake_error: Option<String>,
    /// Under-voltage episodes since SkyCtl started, and the lowest input voltage seen (a Pi 5).
    pub undervoltage_events: u32,
    pub lowest_input_v: Option<f64>,
    /// `stopped` after the low-battery stop has run (a recording stopped and flushed), `poweroff` while the computer is about to power off.
    pub low_battery_action: Option<&'static str>,
}

#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct Status {
    /// The software version, and for a local build the commit it was built from (`0.7.1 (local 48fb5bc)`): shown in a corner of every screen.
    pub version: String,
    pub coronagraph: CoronagraphStatus,
    pub focus: FocusStatus,
    pub colour: ColourStatus,
    /// What is being imaged (`sun_white`, `sun_ha`, `moon`, `planet`, `other`): the UI adapts its words and what it enables, the engine names the target in the FITS headers.
    pub profile: &'static str,
    pub darks: DarksStatus,
    pub perf: PerfStatus,
    /// Region of interest of the open camera (None: no camera or not supported).
    pub roi: Option<RoiStatus>,
    pub session_log: SessionLogStatus,
    /// Eclipse mode and the eclipse trace (a session log with key frames, started by itself for the post-mortem).
    pub eclipse_settings: EclipseSettings,
    /// Power the Pi off when a recording finishes by itself: armed, or waiting for the mount and the stacking, or counting down.
    pub power_off: Option<PowerOffStatus>,
    /// What the computer runs on, and what SkyCtl is doing about it (the awake lock, a low battery, a Raspberry Pi's under-voltage).
    pub power: PowerStatus,
    /// The permission to power the Pi off is installed (the package's polkit rule): without it the switch is greyed with the reason.
    pub power_off_available: bool,
    /// Switch the camera's cooler off when a recording finishes by itself, without powering the Pi off.
    pub cooler_off_when_done: bool,
    /// The person disconnected a camera whose cooler was on and left it so (ADR 0099): a warning stays until a camera opens.
    pub camera_closed_cooler_on: Option<CoolerLeftOn>,
    /// A rehearsal of an eclipse on the simulated camera, while one runs.
    pub rehearsal: Option<RehearsalStatus>,
    pub guide_params: GuideParamsStatus,
    pub flats: FlatsStatus,
    /// What the stacks of the running (or last) recording got, per lane.
    pub calibration: CalibrationUseStatus,
    pub site: Option<SiteStatus>,
    pub sky_sun: Option<SkySun>,
    /// What the profile images (None for `other`, and for the planet profile until a planet was gone to).
    pub target: Option<TargetStatus>,
    /// The body the meridian flip follows (the Sun for the Sun profiles; the Moon, or the planet last gone to): where it is and when it
    /// crosses the meridian. For the Sun it is the same numbers as `sky_sun`. Needs a saved site.
    pub flip_target: Option<FlipTargetStatus>,
    pub sky_targets: Vec<SkyTarget>,
    /// Where sky north lies on the picture and whether the picture is mirrored, from the guiding calibration in use (the live overlay's best source, see
    /// `pointing::picture_axes`). Absent without a calibration, or when the mount does not say what its guide axes do on the sky. Display only: nothing reads it back.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture_axes: Option<PictureAxes>,
    /// The targets a Sync would refuse now because the mount tracked across the meridian since it was positioned. Absent when there are none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sync_crossed: Vec<SyncCrossed>,
    pub clock: ClockStatus,
    pub goto: Option<GotoStatus>,
    pub solver: SolverStatus,
    pub solve: Option<SolveStatus>,
    /// The polar alignment run (PA-3): its state, the pictures, the turn, the measurement, the live value and the cross-hair, all in keys and numbers. Absent
    /// while no run exists. The shape is in `docs/reference/api.md`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub polar: Option<serde_json::Value>,
    /// The search for a target by hand, while it runs and after it ends (`null` before the first).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hand_search: Option<HandSearchStatus>,
    pub flip: Option<FlipStatus>,
    /// Set while the flip waits for the owner after a framing that was not reached (ADR 0079): how far off and which way, and the seconds left.
    pub flip_ask: Option<FlipAskStatus>,
    /// The flip stopped and waits for the person (ADR 0079); null otherwise. Answers: `PUT /api/mount/flip/answer`.
    pub flip_help: Option<FlipHelpStatus>,
    /// A flip is running or armed, so `PUT /api/mount/flip/answer` `{answer: "abort"}` does something.
    pub flip_abortable: bool,
    pub auto_flip: AutoFlipStatus,
    /// Turning the picture over after a meridian flip (issue #81), its options and whether it is in effect now.
    pub flip_rotation: FlipRotationStatus,
    /// Focusing after a meridian flip: the option (on by default), its sweep and whether it runs now.
    pub flip_autofocus: FlipAutofocusStatus,
    /// The last recorded flip (pre-flip pointing and Sun position; after a flip also its duration and result).
    pub last_flip: Option<serde_json::Value>,
    pub startup: StartupStatus,
    pub optics: OpticsStatus,
    pub camera: Option<CameraStatus>,
    /// The guide camera (ADR 0083). Absent while none is open.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guide_camera: Option<GuideCameraStatus>,
    /// The star guider (ADR 0083). Present while a guide camera is open or the guider runs; `state` is `idle` when it does not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guide: Option<StarGuideStatus>,
    /// Sun location in the latest frame, whether or not tracking is on (centring aid).
    pub sun: Option<skyctl_tracking::SunLocation>,
    pub mount: Option<MountStatus>,
    /// The focuser, when one is open.
    pub focuser: Option<FocuserStatus>,
    /// The filter wheel, when one is open.
    pub filter_wheel: Option<FilterWheelStatus>,
    /// The rotator (camera angle adjuster), when one is open.
    pub rotator: Option<RotatorStatus>,
    /// The flat cover, when one is open.
    pub flat_cover: Option<FlatCoverStatus>,
    /// In an eclipse: the Moon's disc against the Sun (fitted from the bite while some of the Sun is lit, carried on at its speed in totality).
    pub occluder: Option<OccluderStatus>,
    /// What we believe about an eclipse and why (the ephemeris, the picture): see [`EclipseStatus`].
    pub eclipse: Option<EclipseStatus>,
    pub tracking: Option<TrackingStatus>,
    pub guiding: GuidingStatus,
    pub capture: CaptureStatus,
    pub after_burst: AfterBurstStatus,
    /// Memory of the machine, the recorder and the stacker, and the frame ring, sampled every 5 s (issue #300).
    pub memory: crate::memory::MemoryStatus,
    pub notices: Vec<Notice>,
    /// USB trouble that was actually seen this session (a camera that stopped answering, a capture drive that vanished or failed a write): None until it happens.
    pub usb_trouble: Option<UsbTroubleStatus>,
    /// Seconds since the engine thread last turned, when that is over 5 s (a device call that does not return); None while it is healthy. Set by the HTTP side from the engine's heartbeat, never by the engine (ADR 0052), so every other value in the status is then that old.
    pub engine_stalled_s: Option<f64>,
    /// The seq of the last journalled event (ADR 0054): a client that holds this seq has seen every event. Set by the HTTP side.
    pub event_head: u64,
    /// Which run of the server the seqs belong to: it changes when the server restarts (and the seqs start again at 1). Set by the HTTP side.
    pub epoch: String,
    /// The server's clock when this status was sent (Unix ms): the page uses it to see a jump, never to show a time.
    pub server_time_unix_ms: i64,
    /// The computer's own time zone (IANA name and the UTC offset now), where the system names it, else null. File and folder names are in this local time (ADR 0031). Set by the HTTP side.
    pub server_tz: Option<crate::servertz::ServerTz>,
    /// The computer's id, name and mode (ADR 0060, 0061). Set by the HTTP side from the settings (`boxinfo.rs`), never by the engine.
    #[serde(rename = "box")]
    pub box_info: Option<crate::boxinfo::BoxStatus>,
    /// The system the server runs on: `linux`, `windows` or `macos`. On Windows the page greys what is left to
    /// Windows itself or not built there, with the reason.
    pub platform: &'static str,
    /// Windows only: a phone or tablet cannot reach the computer as things are (the network is Public, or the firewall keeps them out). Set by the HTTP side.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phone_blocked: Option<crate::wifi::winnet::PhoneBlocked>,
    /// Where the first-run setup stands (the next step to show; `done` once finished): the computer keeps it, so every client resumes at the same place. Set by the HTTP side.
    pub setup: Option<crate::boxinfo::SetupStatus>,
    /// Whether sign-in is needed: `mode` is `open` (no password, everyone is an admin: the page shows the reminder) or `password` (ADR 0064). The same for every caller; a caller's own role is `GET /api/auth/me`. Set by the HTTP side.
    pub access: Option<crate::access_http::AccessStatus>,
    /// The newest pairing grant an admin made, while it waits or just ended (`waiting`, `used`, `expired`, `burned`): the page shows "Phone connected". Never the code or the secret. Set by the HTTP side.
    pub pairing: Option<crate::access_http::PairingStatus>,
    /// The optical setup in use, the camera and the mount, for the top bar (`rig.rs`). Set by the HTTP side.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rig: Option<crate::rig::RigStatus>,
    /// The filter plan of the night (`POST /api/night/plan`): the step it is in and how far it is. Set by the HTTP side.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filter_plan: Option<crate::night::PlanStatus>,
    /// What the computer found and did after a restart that cut a deep-sky run (`runcheck.rs`); absent when no run was interrupted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_recovery: Option<crate::runcheck::RunRecovery>,
    /// The run took itself up again after a restart because nothing had to move (`runcheck.rs`); absent otherwise. Set by the HTTP side.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_carried_on: Option<crate::runcheck::CarriedOn>,
    /// The last hand run: a "Start N frames" recording that was given a run id so its frames are in Image history (`handrun.rs`). Omitted when none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hand_run: Option<crate::handrun::HandRun>,
    /// The live stack (EAA, `livestack.rs`, `/api/live-stack`): the counts and what the page needs to ask for the picture. Omitted until one was started.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live_stack: Option<crate::livestack::LiveStackStatus>,
    /// The plan's run while its executor works (`POST /api/run`, `planrun.rs`): where it is and what it waits for; absent when none ran since the start.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_run: Option<crate::planrun::ExecStatus>,
    /// The running night was started or resumed from another computer's page (ADR 0093, Manage): from which, and when. Set by the HTTP side.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote_run: Option<crate::access_http::RemoteRun>,
    /// The re-centre loop on a catalogue object (`POST /api/night/recentre`): where it is and the offsets it measured. Set by the HTTP side.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recentre: Option<crate::recentre::RecentreStatus>,
    /// Downloads from the file manager that run or wait, and whether a capture slows them (`downloads.rs`). Absent when none. Set by the HTTP side.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub downloads: Option<crate::downloads::DownloadsStatus>,
    /// The copy or move between drives that runs, waits or finished a moment ago (`transfer.rs`). Absent when none. Set by the HTTP side.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transfer: Option<serde_json::Value>,
    /// The computer's Wi-Fi as the root helper keeps it (ADR 0081): the mode, the base station and hotspot names, the hotspot's countdown, the change that waits for Keep and how the last one ended. Absent on a computer where Wi-Fi control is not available. Set by the HTTP side.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wifi: Option<crate::wifi::WifiStatus>,
    /// The Secure address (ADR 0085): the name, the state (off, registering, waiting for the clock, ordering, issued, renewing, error), when the certificate ends and the last error's key. Never a key or a token. Absent while it is off and was never turned on. Set by the HTTP side.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secure_address: Option<crate::securename::SecureAddressStatus>,
    /// The computer's switched 12 V outputs (ADR 0095). Absent on a computer that declares none. Set by the HTTP side.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub power_outputs: Option<crate::powerout::PowerOutputsStatus>,
    /// The autofocus on stars (`POST /api/night/autofocus`): the half-flux radius at each position of the sweep, and where it went. Set by the HTTP side.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub star_focus: Option<crate::starfocus::StarFocusStatus>,
    /// The collimation aid while it runs (`POST /api/collimation/start`): the averaged ring, the two circles, the offset, the screws and the next turn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collimation: Option<crate::collim_status::CollimationStatus>,
    /// What the active optical setup remembers of collimation (when no session runs and a learning is kept): the Focus tab's row says it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collimation_saved: Option<crate::collim_status::CollimationSaved>,
    /// Set when the camera opened but gave no picture several times in a row and the app stopped reconnecting it (issue #329); cleared by opening the camera by hand.
    pub camera_gave_up: Option<CameraGaveUpStatus>,
    /// Cameras that are plugged in but cannot be used because the maker's library is not installed (or would not load), with what to do about it: said in the status bar instead of a camera that is silently not listed.
    pub camera_sdk: Vec<crate::sdkcheck::SdkProblem>,
    /// macOS only: set on a Mac too old for ZWO's EAF library, to the macOS it needs (27); the Focuser panel then says so.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eaf_needs_macos: Option<u32>,
    /// The ToupTek SDK (libtoupcam) as the About block acknowledges it: its version (the loaded library's, else the packaged one) and whether it is the bundled copy.
    pub toupcam_sdk: crate::sdkcheck::ToupSdkInfo,
    /// The QHY SDK (libqhyccd) as the About block acknowledges it (ADR 0055): its version (the loaded library's, else the packaged one) and whether it is the bundled copy.
    pub qhy_sdk: crate::sdkcheck::QhySdkInfo,
    /// Last asynchronous error, shown by the UI until a new action succeeds.
    pub error: Option<String>,
    /// The key and parameters of `error` when it has them (ADR 0053): the page translates by key and shows `error` otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_key: Option<String>,
    /// The parameters of `error`; a value `@id` is a term id, as in a notice's `params`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_params: Option<serde_json::Map<String, serde_json::Value>>,
    pub seq: u64,
    /// Deep sky is a mode this box offers. Absent otherwise. Set by the HTTP side; not in the published schema until the mode ships.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(skip)]
    pub deepsky: Option<bool>,
    /// Always `true` (ADR 0093, addendum of 2026-12-31): older pages read it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fleet: Option<bool>,
}

impl Default for Status {
    fn default() -> Self {
        Status {
            version: build_version(),
            rehearsal: None,
            power_off: None,
            power: PowerStatus::default(),
            power_off_available: false,
            cooler_off_when_done: false,
            camera_closed_cooler_on: None,
            eclipse_settings: EclipseSettings { mode: "auto", trace: true, trace_running: false, keyframes: 0 },
            session_log: SessionLogStatus { lost_frames: true, lost_saved: 0, enabled: false, lines: 0, frames: 0, bytes: 0, file: None },
            roi: None,
            perf: PerfStatus::default(),
            darks: DarksStatus { available: false, applied: false, name: None, exposure_us: None, gain: None, matches_camera: false, differs: vec![], temp_c: None, load_error: None, not_on_drive: false },
            coronagraph: CoronagraphStatus { enabled: false, scale: 1.03 },
            focus: FocusStatus::default(),
            colour: ColourStatus { mode: "auto", r: 1.0, b: 1.0, applied: [1.0; 3] },
            profile: "sun_ha",
            guide_params: GuideParamsStatus { window_s: 10.0, deadband_px: 3.0, gain: 0.7, speed: 0.2, fast_speed: 0.8, fast_above_px: 20.0, pause_while_recording: false, real_pulses: false },
            flats: FlatsStatus { available: false, applied: false, name: None, differs: vec![], flat_dark: None, load_error: None, not_on_drive: false },
            calibration: CalibrationUseStatus::default(),
            site: None,
            sky_sun: None,
            target: None,
            flip_target: None,
            sky_targets: Vec::new(),
            picture_axes: None,
            sync_crossed: Vec::new(),
            clock: ClockStatus::default(),
            goto: None,
            solver: SolverStatus { program: false, settings: Default::default(), plan: crate::solverdata::plan(13.9, 0), installed: vec![], field_arcmin: None, ready: false, reason: None, download: Default::default(), dir: String::new() },
            solve: None,
            flip: None,
            flip_ask: None,
            flip_help: None,
            flip_abortable: false,
            auto_flip: AutoFlipStatus { enabled: false, record_min: 5.0, flip_min: 1.0, stage: "off", message: String::new(), clock: "sun", sun_min: None, mount_min: None, resume_pending: false },
            flip_autofocus: FlipAutofocusStatus { enabled: true, span: 100, span_set: false, focuser: false, running: false },
            flip_rotation: FlipRotationStatus { rotate_recordings: false, rotate_live: false, active: false, flip_unix: None, turned_over_from: None },
            last_flip: None,
            startup: StartupStatus::default(),
            optics: OpticsStatus::default(),
            camera: None,
            guide_camera: None,
            polar: None,
            hand_search: None,
            guide: None,
            sun: None,
            mount: None,
            focuser: None,
            filter_wheel: None,
            rotator: None,
            flat_cover: None,
            occluder: None,
            eclipse: None,
            tracking: None,
            guiding: GuidingStatus { state: "off", calibration: None, calibration_from: None, calibration_refused: None, calibration_unchecked: false, target: None, error_px: None, held: false, dead_reckoning: false, pulses_capturing: 0, pulses_between: 0, pulses_held: 0, pulses_forced: 0, correction_held: false, last_forced: None, dec_drift_px_min: None, polar_advice: false },
            capture: CaptureStatus { state: "idle", phase: String::new(), done: 0, total: None, file: None, last_file: None, burst: None, bursts_total: None, next_in_s: None, interval_s: None, achieved_interval_s: None, dropped: 0, buffer_queued: 0, buffer_capacity: 0, buffer_mb: 1024, drive_mb_s: None, drive_link_mbps: None, ram_available_mb: None, disk_mb_s: 0.0, paused: false, paused_reason: None, stopped_early: None, frames_lost: None, eta_s: None, home_when_done: false, direct_io: DirectIoStatus::default(), stopping: None, plan: None, resumes: 0, last_resume: None, resume_pending: None, auto_resume: AutoResumeStatus::default(), calibration: None, lanes: None, until_stopped: false, running_s: None, space_left_s: None, full_stop: None },
            after_burst: AfterBurstStatus::default(),
            memory: Default::default(),
            notices: Vec::new(),
            usb_trouble: None,
            engine_stalled_s: None,
            event_head: 0,
            epoch: String::new(),
            server_time_unix_ms: 0,
            server_tz: None,
            box_info: None,
            platform: std::env::consts::OS,
            phone_blocked: None,
            setup: None,
            access: None,
            pairing: None,
            rig: None,
            filter_plan: None,
            run_recovery: None,
            run_carried_on: None,
            hand_run: None,
            live_stack: None,
            plan_run: None,
            remote_run: None,
            recentre: None,
            star_focus: None,
            collimation: None,
            collimation_saved: None,
            wifi: None,
            power_outputs: None,
            secure_address: None,
            downloads: None,
            transfer: None,
            camera_gave_up: None,
            camera_sdk: vec![],
            eaf_needs_macos: crate::sdkcheck::eaf_needs_macos(),
            toupcam_sdk: crate::sdkcheck::toupcam_info(),
            qhy_sdk: crate::sdkcheck::qhy_info(),
            error: None,
            error_key: None,
            error_params: None,
            seq: 0,
            deepsky: None,
            fleet: None,
        }
    }
}

/// `0.7.1`, or `0.7.1 (local 48fb5bc)` when the build script says it is a local build (`SKYCTL_BUILD`).
pub fn build_version() -> String {
    match option_env!("SKYCTL_BUILD") {
        Some(b) if !b.is_empty() => format!("{} ({b})", env!("CARGO_PKG_VERSION")),
        _ => env!("CARGO_PKG_VERSION").to_string(),
    }
}

/// The use profiles, in the order the UI offers them.
pub const PROFILES: [&str; 6] = ["sun_white", "sun_ha", "moon", "planet", "deep_sky", "other"];

/// What is being imaged (ADR 0021): the profile adapts the screen and the tracker's defaults, it never makes the API refuse anything.
/// The status keeps emitting its id as a string (`as_str`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile { SunWhite, SunHa, Moon, Planet, DeepSky, Other }

impl Profile {
    /// The profile of an id, `None` for an unknown one (the callers decide: the settings file falls back to `sun_ha`, a command refuses).
    pub fn from_id(id: &str) -> Option<Profile> {
        match id { "sun_white" => Some(Profile::SunWhite), "sun_ha" => Some(Profile::SunHa), "moon" => Some(Profile::Moon), "planet" => Some(Profile::Planet), "deep_sky" => Some(Profile::DeepSky), "other" => Some(Profile::Other), _ => None }
    }
    /// The id in the status, the settings file and the API (one of `PROFILES`).
    pub fn as_str(self) -> &'static str {
        match self { Profile::SunWhite => "sun_white", Profile::SunHa => "sun_ha", Profile::Moon => "moon", Profile::Planet => "planet", Profile::DeepSky => "deep_sky", Profile::Other => "other" }
    }
    pub fn is_sun(self) -> bool { matches!(self, Profile::SunWhite | Profile::SunHa) }
    /// The word for the thing in the picture where the engine speaks (a key of the message terms).
    pub fn noun_key(self) -> &'static str {
        match self { Profile::Moon => "moon", Profile::Planet => "planet", Profile::DeepSky | Profile::Other => "target", _ => "sun" }
    }
    /// The same word, capitalised where the Sun and the Moon are names.
    pub fn noun(self) -> &'static str {
        match self { Profile::Moon => "Moon", Profile::Planet => "planet", Profile::DeepSky | Profile::Other => "target", _ => "Sun" }
    }
    /// What the profile says is being imaged: `Some(None)` the Sun, `Some(Some(body))` the Moon or a planet, `None` when nothing is known
    /// (`other`, or `planet` before any Go to a planet, whose body is `planet_target`).
    pub fn target_body(self, planet_target: Option<skyctl_tracking::bodies::Body>) -> Option<Option<skyctl_tracking::bodies::Body>> {
        use skyctl_tracking::bodies::Body;
        match self { Profile::Moon => Some(Some(Body::Moon)), Profile::Planet => planet_target.map(Some), Profile::DeepSky | Profile::Other => None, _ => Some(None) }
    }
    /// The share of the usual light a picture must fall under to be called dark, and the share it must come back to: (fall, resume). The Sun's are a
    /// quarter and 30 percent. On the Moon at a long focal length the frame is full of lunar surface, and its mean swings with WHAT is in the frame
    /// (a mare against the bright highlands, the terminator, a limb with sky) by a factor of three or more, with nothing over the telescope: a quarter
    /// called such a frame dark and raised `tracking_lost` with the Moon still in the field (#217). A cloud or a shadow takes the light away much
    /// further than that (the 2026-11-26 shadow fell to 5 percent), so the Moon waits for a tenth.
    pub fn dark_shares(self) -> (f64, f64) {
        if self == Profile::Moon { (0.10, 0.15) } else { (0.25, 0.30) }
    }
    /// The smallest believable step of the model of where the target is, in pixels (a planet's a few tens of pixels).
    pub fn gate_floor(self) -> f64 {
        if self == Profile::Planet { 8.0 } else { 0.0 }
    }
}

/// The FITS `OBJECT` of a profile (`None`: do not claim a target).
pub fn profile_object(profile: &str) -> Option<String> {
    match profile {
        "sun_white" | "sun_ha" => Some("Sun".into()),
        "moon" => Some("Moon".into()),
        "planet" => Some("Planet".into()),
        _ => None,
    }
}

#[cfg(test)]
mod profile_tests {
    use super::*;

    #[test]
    fn every_profile_names_its_target_or_none() {
        assert_eq!(profile_object("sun_ha").as_deref(), Some("Sun"));
        assert_eq!(profile_object("moon").as_deref(), Some("Moon"));
        assert_eq!(profile_object("other"), None);
        assert_eq!(profile_object("deep_sky"), None);
        assert!(PROFILES.iter().all(|p| matches!(*p, "other" | "deep_sky") || profile_object(p).is_some()));
    }
}

fn is_zero_u32(n: &u32) -> bool { *n == 0 }

#[cfg(test)]
mod deep_sky_profile_tests {
    use super::*;

    #[test]
    fn every_profile_id_round_trips_and_deep_sky_follows_no_body() {
        for id in PROFILES {
            assert_eq!(Profile::from_id(id).map(|p| p.as_str()), Some(id));
        }
        let p = Profile::from_id("deep_sky").unwrap();
        assert!(!p.is_sun() && p.target_body(None).is_none());
        assert_eq!(p.noun(), "target");
    }
}

/// What a mount calls itself, without the device it was found on: "ZWO AM5 on /dev/serial/by-id/usb-..._SERIAL-if00" is "ZWO AM5". The path carries the
/// device's serial number, and no screen (nor a screenshot somebody shares) should. What follows the path (" (advanced command set)") stays.
pub fn shown_device_name(info: &str) -> String {
    match info.split_once(" on ") {
        Some((name, rest)) if rest.starts_with('/') || rest.starts_with("COM") => match rest.split_once(' ') {
            Some((_, tail)) => format!("{name} {tail}"),
            None => name.to_string(),
        },
        _ => info.to_string(),
    }
}

#[cfg(test)]
mod shown_device_name_tests {
    use super::shown_device_name;

    #[test]
    fn a_device_path_and_its_serial_number_are_never_part_of_a_name() {
        assert_eq!(shown_device_name("ZWO AM5 on /dev/serial/by-id/usb-ZWO_Systems_ZWO_Device_123456-if00"), "ZWO AM5");
        assert_eq!(shown_device_name("Wave 150i on /dev/ttyUSB0 (advanced command set)"), "Wave 150i (advanced command set)");
        assert_eq!(shown_device_name("Simulated mount"), "Simulated mount");
        assert_eq!(shown_device_name("A mount on Bluetooth"), "A mount on Bluetooth");
    }
}
