//! The engine owns every piece of hardware and all capture state on one thread.
//! HTTP handlers talk to it with [`Command`]s and read published [`Status`] (ADR 0004).

use crate::preview;
use crate::storage::Storage;
use crate::status::*;
use skyctl_camera as cams;
use skyctl_capture::{read_png, write_png, BurstSpec, FlatAccumulator, FlatDecision, FlatTarget, Format, FrameSink, SerWriter};
use skyctl_core::camera::CTRL_EXPOSURE_US;
use skyctl_core::sim::SimSky;
use crate::stackbridge::{Bridge, Event as BridgeEvent};
use crate::status::AfterBurstStatus;
use skyctl_capture::Resolution;
use skyctl_core::{Axis, Camera, CameraDriver, Error, Frame, Mount, MountState, ParkState, RadPerSec, SiteTime, SlewSpeed, TrackingRate, Vec2, SIDEREAL_RATE};
use skyctl_tracking::*;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{oneshot, watch};

pub type Reply = Result<Value, String>;

mod solve;
mod wheel;
mod rotator;
#[cfg(test)]
mod rotator_tests;
#[cfg(test)]
mod scenarios;
mod cover;

/// What to reconnect at startup. Saved in the settings file under `startup`.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Startup {
    pub enabled: bool,
    pub camera: Option<(String, String)>,         // (driver, id)
    pub mount: Option<(String, Option<String>)>,  // (driver, serial device)
    pub focuser: Option<(String, String)>,        // (driver, id)
    pub filter_wheel: Option<(String, String)>,   // (driver, id)
    /// The identity (serial number) of that wheel, when it has one: the id the SDK gives changes when the wheel is plugged in again (a ZWO
    /// EFW was 0, then 1), so the wheel is found again by this (`engine/wheel.rs`, `find_wheel`).
    pub filter_wheel_identity: Option<String>,
    /// The rotator to reconnect, and its identity (the SDK id changes when it is plugged in again: `engine/rotator.rs`, ADR 0045).
    pub rotator: Option<(String, String)>,         // (driver, id)
    pub rotator_identity: Option<String>,
    pub flat_cover: Option<(String, String)>,     // (driver, id)
}

impl Default for Startup {
    fn default() -> Self { Startup { enabled: true, camera: None, mount: None, focuser: None, filter_wheel: None, filter_wheel_identity: None, rotator: None, rotator_identity: None, flat_cover: None } }
}

/// Observer site, saved in the settings file under `site`. Longitude is east-positive.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct Site {
    pub latitude: f64,
    pub longitude: f64,
}

/// What was recording, to start it again after an automatic meridian flip paused it.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) enum ResumeSpec {
    Bursts { name: Option<String>, frames: Option<u32>, seconds: Option<f64>, interval_s: Option<f64>, bursts: Option<u32>, format: Option<String>, on_full: Option<String>, home_when_done: bool, #[serde(default)] filter: Option<String> },
    Lanes { name: Option<String>, kind: Option<String>, cycle_interval_s: Option<f64>, lanes: Vec<LaneSpec>, cycles: Option<u32>, format: Option<String>, on_full: Option<String>, home_when_done: bool },
}

/// Unattended meridian flip, saved in the settings file under `auto_flip`.
/// `record_min`: minutes before the meridian at which the pointing and the Sun's place in the picture are recorded.
/// `flip_min`: minutes after the meridian at which the flip starts (sooner if the mount has stopped tracking by itself).
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct AutoFlip {
    pub enabled: bool,
    pub record_min: f64,
    pub flip_min: f64,
}
impl Default for AutoFlip {
    fn default() -> Self { AutoFlip { enabled: false, record_min: 5.0, flip_min: 1.0 } }
}

/// A flip that turned the mount over, remembered so frames recorded afterwards can be turned back (issue #81):
/// the picture after the flip is rotated about 180 degrees, so rotating the recorded frames by 180 degrees keeps
/// the whole session in one orientation. A second turned-over flip clears it (the raw picture is back as it was).
#[derive(Clone, Copy, Debug)]
pub(crate) struct FlipRotation {
    /// When the flip finished (Unix seconds), written into the sidecar of every burst turned by it.
    flip_unix: i64,
    /// How the turn-over was known: "the picture" or "assumed".
    turned_over_from: &'static str,
}

impl FlipRotation {
    /// The sidecar fragment (`details.flip_rotation`) of a burst whose frames were turned by this flip.
    fn sidecar(&self) -> Value {
        json!({ "rotated180": true, "flip_unix": self.flip_unix,
            "flip_utc": chrono::DateTime::from_timestamp(self.flip_unix, 0).map(|t| t.to_rfc3339()),
            "turned_over_from": self.turned_over_from })
    }
}

/// A meridian flip assist in progress: GoTo to the recorded pointing, then re-centre the Sun where it was.
struct FlipState {
    started: Instant,
    pre: Value,
    moved: bool,
    last_check: Instant,
    slew_done_at: Option<Instant>,
    slew_s: Option<f64>,
    phase: &'static str,
    /// Image position to centre on and whether the image turned over, once known.
    centre: Option<((f64, f64), bool)>,
    good_since: Option<Instant>,
    /// Guiding was running when the flip started: calibrate again afterwards (the axes may now point the other way).
    was_guiding: bool,
    cal_gen: u32,
    /// The tracking rate to restore after the turn: the target's (solar for the Sun, lunar for the Moon, sidereal for a planet).
    rate: TrackingRate,
    /// The mount's own hour angle (hours) when the GoTo was sent, if it reports where it points.
    mount_ha_h: Option<f64>,
    /// Whether the mount turned over, and how that is known: "the picture" (the target was measured after the slew) or "assumed" (it could not be
    /// seen, and a mount past its meridian that is sent to where it already points turns over).
    turned: Option<(bool, &'static str)>,
    /// The calibration generation when the flip started: a recalibration during the flip replaces the stored calibration, which then needs no turning.
    cal_gen0: u32,
    /// Since when the target has not been in view (after the slew), to stop waiting for it.
    not_in_view_since: Option<Instant>,
    flags_before: Option<String>,
    /// Started by the automatic flip (which tries again when the mount did not turn over).
    auto: bool,
    /// Where the flip sent the mount (RA hours, Dec degrees): the search goes round it and, when it finds nothing, the mount is sent back to it.
    sent: (f64, f64),
    /// The search for the target when it is not in view after the slew (ADR 0047, point 6), while it runs.
    search: Option<FlipSearch>,
    /// What the search did, for the record of the flip: steps looked at and where it found the target (offset from `sent`, degrees), if it did.
    searched: Option<Value>,
}

/// A search round the point a flip sent the mount to: a look at each offset of `steps` in turn, nearest first, for the tracker to find the target.
/// What `pointing_ready` found: the object is on the optical axis (well enough), or off it and the offset has to be corrected for where it is.
enum Readiness {
    Centred,
    OffCentre { d_frame: Vec2, off_px: f64 },
}

/// What `learn_pointing` did: the offset now in use for the side, and (an object off the axis) how far off in pixels and the correction (east, north) in degrees.
struct Learned {
    used: crate::pointing::Used,
    off_centre: Option<(f64, (f64, f64))>,
}

struct FlipSearch {
    steps: Vec<(f64, f64)>,
    /// The step the mount is at or going to (None before the first look).
    i: Option<usize>,
    /// Whether the mount is still slewing to that step (else it is waiting for the tracker).
    slewing: bool,
    moved: bool,
    since: Instant,
    seen_since: Option<Instant>,
    state_errors: u32,
    /// When the search began (for `FLIP_SEARCH_TOTAL_S`).
    started: Instant,
    /// Since when the picture has been dark without a break (for `FLIP_SEARCH_DARK_S`); None while it is lit.
    dark_since: Option<Instant>,
    /// Set when the search has given up: the result to finish the flip with once the mount is back at the aim (it was sent there) and tracking again.
    giving_up: Option<String>,
}

/// The target out of view this long after the slew and the flip starts looking for it (ADR 0047).
/// A calibration rides out blinks of the target (it works from medians); once it has had no measurement for this long it is over (#434).
const CAL_LOST_LIMIT: Duration = Duration::from_secs(30);

/// True when a calibration has been fed nothing for `CAL_LOST_LIMIT`: counted from the last measurement it was given, so a loss that
/// flickers (found for a frame, lost again) neither resets the count nor adds up, and a target that is only predicted does not count as seen.
fn calibration_blind(last_fed: Instant, now: Instant) -> bool {
    now.saturating_duration_since(last_fed) >= CAL_LOST_LIMIT
}

const FLIP_SEARCH_AFTER_S: u64 = 8;
/// The most time the whole search for the target may take, from its first look (ADR 0047, addendum 2026-12-15). The spiral has about 80 looks, each a
/// short slew and `FLIP_SEARCH_WAIT_S`: about 10 minutes at the slowest; past it the search gives up and the mount goes back to the aim.
const FLIP_SEARCH_TOTAL_S: u64 = 600;
/// The most time the picture may stay dark, without a break, during the search before it gives up: the target is then behind cloud or something else
/// that no look round the aim will find (a break of light, even a short one, starts the count again). Started by the flip's own darkness judgement.
const FLIP_SEARCH_DARK_S: u64 = 180;
/// After a Go to (or a flip that did not centre the object) the screen asks the owner to centre it this long after the mount stops, if nothing was
/// learned by itself in the meantime (learning needs the object centred for 5 s).
const POINTING_PROMPT_AFTER_S: u64 = 15;
/// How long the search waits at each step for the tracker to find the target.
const FLIP_SEARCH_WAIT_S: u64 = 3;
/// The target must stay in view this long at a step to count as found.
const FLIP_SEARCH_CONFIRM_S: u64 = 2;

/// The target out of view this long after the slew and the flip stops waiting for it.
/// A camera that opened and failed without one picture this many times in a row is not reconnected any more (issue #329).
const MAX_EMPTY_OPENS: u32 = 3;
const FLIP_NOT_IN_VIEW_S: u64 = 20;
/// An automatic flip that did not turn the mount over tries again this much later, up to `FLIP_ATTEMPTS` times in all.
const FLIP_RETRY_S: u64 = 120;
const FLIP_ATTEMPTS: u32 = 3;

/// Focus assist session: scores frames, summarises one-second bursts, keeps the history for the graph.
struct FocusState {
    started: Instant,
    last_scored: Instant,
    burst_started: Instant,
    burst: Vec<f64>,
    live: Option<f64>,
    /// (seconds since start, lucky score, its error) per burst, oldest first.
    history: Vec<[f64; 3]>,
    /// The scoring window, fixed in the frame when the session starts (and whether the Sun was known then).
    window: Option<(skyctl_tracking::focus::Window, bool)>,
}

/// Length of a focus burst: long enough to hold some frames of good seeing, short enough to follow the focuser.
const FOCUS_BURST: Duration = Duration::from_millis(2500);

/// Bins of the histogram sent to the screen: 256 is a bin per level of an 8-bit picture and a fine curve for a 16-bit one, small enough for the status stream.
const HIST_BINS: usize = 256;

struct GotoState {
    started: Instant,
    /// The mount has been seen slewing.
    moved: bool,
    last_check: Instant,
    /// What it is going to, and the tracking rate to start on arrival (solar, lunar or sidereal).
    target: &'static str,
    rate: TrackingRate,
    /// The Moon or planet it goes to (None for the Sun, which does not move enough to matter), and how many times it has been sent again.
    body: Option<skyctl_tracking::bodies::Body>,
    attempt: u8,
    /// Where the mount pointed when it was sent, and where it was sent (the target's place then): for the card on the picture.
    from: Option<(f64, f64)>,
    to: (f64, f64),
}

/// After a Go to to the Moon or a planet: how far (arcseconds) the mount's own reading may be from where the target is now before it is sent again,
/// the most it is sent again, and the largest difference that is believed (more means the reading is not comparable, and nothing is sent).
const GOTO_RESIDUAL_ARCSEC: f64 = 15.0;
const GOTO_MAX_RESENDS: u8 = 2;
const GOTO_RESIDUAL_LIMIT_ARCSEC: f64 = 7200.0;

/// Optical setup, persisted in the settings file; gives the expected solar radius in pixels.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct OpticsSettings {
    /// Native focal length of the telescope, before any Barlow or reducer.
    pub focal_length_mm: Option<f64>,
    /// Barlow (> 1) or focal reducer (< 1) factor; the effective focal length is `focal_length_mm * focal_multiplier`.
    pub focal_multiplier: f64,
    /// Manual pixel size (µm); when unset the camera's own value is used.
    pub pixel_size_um: Option<f64>,
    pub binning: u32,
}

impl Default for OpticsSettings {
    fn default() -> Self { OpticsSettings { focal_length_mm: None, focal_multiplier: 1.0, pixel_size_um: None, binning: 1 } }
}

/// The key of the saved read mode in the per-camera settings (`camera_controls`), beside the control values.
const READ_MODE_KEY: &str = "read_mode";

/// The choices a camera offers for the status: its read modes as one select (none for a camera that has no read mode at all; one mode is listed too, and the page greys it).
fn choices_of(cam: &dyn skyctl_core::Camera) -> Vec<skyctl_core::ChoiceDesc> {
    let modes = cam.read_modes();
    if modes.is_empty() {
        return vec![];
    }
    vec![skyctl_core::ChoiceDesc { id: skyctl_core::camera::CHOICE_READ_MODE.into(), label: "Read mode".into(), options: modes.into_iter().map(|m| m.name).collect(), value: cam.read_mode() }]
}

pub enum Command {
    ListCameras,
    ListFilterWheels,
    OpenFilterWheel { driver: String, id: String },
    CloseFilterWheel,
    /// Turn the filter wheel to a slot (from 0) or to the filter of that name.
    FilterWheelSelect { slot: Option<u32>, name: Option<String> },
    /// Filter names by slot and, for a wheel that takes it, its slot count.
    FilterWheelSettings { names: Option<Vec<String>>, slots: Option<u32> },
    ListRotators,
    OpenRotator { driver: String, id: String },
    CloseRotator,
    /// Turn the rotator: to a mechanical angle (`to`), to a sky position angle (`sky`) or by an amount from where it is (`by`); exactly one.
    RotatorMove { to: Option<f64>, by: Option<f64>, sky: Option<f64> },
    RotatorHalt,
    /// The direction and the name of the open rotator.
    RotatorSettings { reverse: Option<bool>, label: Option<String> },
    /// Says the picture is NOW at this sky position angle: the offset between the rotator's angle and the sky is kept.
    RotatorSync { sky_deg: f64 },
    ListFlatCovers,
    OpenFlatCover { driver: String, id: String },
    CloseFlatCover,
    /// Open (`true`) or close the flat cover's cap.
    FlatCoverCap { open: bool },
    /// The flat light on or off, and/or its brightness.
    FlatCoverLight { on: Option<bool>, brightness: Option<u32> },
    ListFocusers,
    OpenFocuser { driver: String, id: String },
    CloseFocuser,
    /// Move to a position (`to`) or by a number of steps from where it is (`by`, negative is inward). One of the two.
    FocuserMove { to: Option<u32>, by: Option<i32> },
    FocuserHalt,
    /// Remember the focuser's position for the active optical setup.
    FocuserSavePosition,
    /// Sweep the focuser across `span` steps either side of where it is in `points` steps, score each with the focus assist and go to the peak.
    AutofocusStart { span: Option<u32>, points: Option<u32>, bursts: Option<u32> },
    AutofocusStop,
    /// Eclipse mode (`auto`, `off`, `force`) and the automatic eclipse trace.
    SetEclipse { mode: Option<String>, trace: Option<bool> },
    /// The next eclipse of the Sun at the site within `days` that is above the horizon at its middle, with its contact times (good to about a minute).
    EclipseNext { days: f64 },
    /// Tell the mount that where it points now is where `target` (`sun`, `moon`, `mars`, `jupiter`, `saturn`) is: the object must be centred in the picture.
    MountSync { target: String, allow_unsynced_clock: bool },
    /// The mount's pointing offset (ADR 0047): `learn` takes the centred object now, `clear` forgets what was learned.
    PointingOffset { learn: bool, clear: bool },
    /// Plate solve the picture on the screen (in the background): where does it point, and how far is the mount from that. Moves nothing.
    /// Plate solve the picture on the screen. `blind`: without the optical setup's scale (the focal length is unknown or wrong).
    PlateSolve { blind: bool },
    /// Stops the plate solve that is running (the solver program is killed and its files removed). Answers an error if none runs.
    SolveCancel,
    /// For tests and the demo: the scale (arcsec per pixel) the simulated solve answers; None the optical setup's own.
    SimSolveScale { scale: Option<f64> },
    /// For tests: how many seconds the simulated solve takes (so Cancel can be pressed while it runs); 0 answers at once.
    SimSolveDelay { seconds: f64 },
    /// After a solve: tell the mount where the picture points (and with `goto`, then Go to that target: `moon`, `sun`, a planet).
    SolveSync { goto: Option<String>, allow_unsynced_clock: bool },
    /// The longest focal length and the storage limit for plate solving's index files.
    SolverSettings { settings: crate::solverdata::SolverSettings },
    /// `start` or `stop` the background download of the index files.
    SolverDownload { action: String },
    /// Arm or disarm powering the Pi off when a recording finishes by itself (never when it is stopped, and never with the cooler on).
    SetPowerOff { enabled: bool },
    /// Arm or disarm switching the camera's cooler off when a recording finishes by itself.
    SetCoolerOffWhenDone { enabled: bool },
    /// Rehearse an eclipse on the simulated camera: `start` (mode `total` with a totality of `totality_s`, or `partial` with a maximum cover of
    /// `depth_pct`; `speed` times faster than real) or `stop`.
    EclipseRehearsal { action: String, mode: Option<String>, totality_s: Option<f64>, depth_pct: Option<f64>, speed: Option<f64> },
    /// Settings the focuser keeps; fields left out stay as they are. `position` calls the current position that number (a new zero).
    FocuserSettings { max_step: Option<u32>, backlash: Option<u32>, reverse: Option<bool>, beep: Option<bool>, position: Option<u32> },
    OpenCamera { driver: String, id: String },
    CloseCamera,
    SetControl { id: String, value: f64 },
    /// Cooler on/off, target temperature, fan, anti-dew heater. Switching off is immediate.
    SetCooler { req: skyctl_core::CoolerRequest },
    ConnectMount { driver: String, device: Option<String> },
    DisconnectMount,
    /// `enabled: None` with a rate changes the rate only and leaves tracking as it is (on or off)
    MountTracking { enabled: Option<bool>, rate: Option<TrackingRate> },
    /// `lease_ms`: a dead-man lease for a held move (issue #446, `PAD_LEASE_MIN_MS` to `PAD_LEASE_MAX_MS`): the axis is stopped when no renewal (the same request again) comes in time.
    MountSlew { axis: Axis, speed: f64, lease_ms: Option<u64>, renew: bool },
    MountStop,
    /// Moves the mount to its home (zero) position; the API asks for explicit confirmation.
    MountHome,
    /// Finds the mount's mechanical zero with its homing sensors (iOptron `:MSH#`) and makes it the new zero. Moves the mount.
    MountSearchHome,
    /// Sync site and time, slew to the target's current position, then switch tracking on at the target's rate. Moves the mount.
    /// `target`: "sun" (the default) or a body id (moon, mars, jupiter, saturn). Below the horizon only with `allow_below_horizon`.
    MountGoto { target: String, allow_unsynced_clock: bool, allow_below_horizon: bool },
    /// Observer site (decimal degrees, east-positive longitude).
    SetSite { latitude: f64, longitude: f64 },
    /// Sends the Pi's saved site and clock to the mount (`Mount::set_site_time`) and reads them back. Moves nothing.
    SyncSiteTime,
    /// Switches the automatic site and time sync on connecting on or off (saved in the settings file; on by default).
    SetAutoSiteSync { enabled: bool },
    /// Test hook, simulator only: what the simulated mount holds as its site and clock.
    /// Test hook, simulated camera only: the camera drops as if unplugged.
    SimCameraDrop,
    /// Test hook (no route): while on, the engine does not read frames from the simulated camera, so it opens and gives no picture.
    SimCameraSilent { on: bool },
    /// Resume an interrupted sequence by itself: the switch and the window (minutes) a plan may wait (issue #299).
    SetSequenceResume { enabled: Option<bool>, window_min: Option<u32> },
    /// Cancels a resume that is pending ("Resuming in N s"): the plan is forgotten.
    CancelSequenceResume,
    /// Test hook, simulated camera only: what the power readings say (a battery, an under-voltage), instead of the machine's own.
    SimPower { battery_percent: Option<f64>, charging: bool, on_ac: bool, undervoltage: bool, input_v: Option<f64>, can_sleep: bool, has_lid: bool, clear: bool },
    /// Sets the power choices: the awake mode, the low-battery stop and the under-voltage stop.
    SetPowerSettings { patch: serde_json::Value },
    SimMountClock { time_offset_s: i64, latitude_deg: Option<f64>, longitude_east_deg: Option<f64> },
    /// Meridian flip assist. `record_only`: just remember the pointing and Sun position. `restore`: the flip was done by
    /// hand, GoTo the recorded pointing and re-centre. Otherwise: record, GoTo (the mount turns over if it decides to), re-centre.
    StartFlip { record_only: bool, restore: bool },
    /// Debugging: engine internals as JSON.
    DebugState,
    /// Test hook: shortens the limits of the flip's search for the target (seconds: whole search, dark without a break) and, when asked, makes the
    /// darkness judge trust the light it sees now as its reference, as it does after a minute of analysis (so a test does not depend on how long the engine has been up).
    #[cfg(test)]
    TestFlipSearch { total_s: Option<f64>, dark_s: Option<f64>, settle_light_reference: bool },
    CalibrationLibrary,
    /// Debugging: save the latest frame and a note now; returns the path under the storage folder.
    DebugSnapshot,
    /// Save the frame and a note whenever tracking is lost (debugging).
    SetLostFrames { enabled: bool },
    /// Keep the individual frames of a new dark or flat next to its master (debugging; off by default, ADR 0033).
    SetKeepCalibrationFrames { enabled: bool },
    /// Automatic meridian flip on/off and its timing (minutes before the meridian to record, minutes after to flip).
    SetAutoFlip { enabled: bool, record_min: f64, flip_min: f64 },
    /// Turning frames over after a flip that turned the mount over (issue #81); a field left out stays as it is.
    SetFlipRotation { rotate_recordings: Option<bool>, rotate_live: Option<bool> },
    /// Region of interest: either centred, covering `fraction` of the sensor in each direction (1.0 = full frame), or a custom `region`
    /// in sensor pixels. The engine rounds it to what the camera takes and answers with the effective region.
    SetRoi { fraction: Option<f64>, region: Option<skyctl_core::Roi> },
    /// The camera's hardware binning (1, 2, 3 or 4 where it accepts them). Reads out the whole sensor again; not while recording.
    SetBinning { bin: u32 },
    /// Changes the camera's read mode (an index of the list the status gives under `camera.choices`); remembered per camera.
    SetReadMode { index: usize },
    /// Long exposure mode: the camera exposes only when asked (`Expose`), not continuously. Refused while tracking or guiding runs (they need the live picture).
    SetManualExposure { enabled: bool },
    /// One exposure at the current settings, shown on the live view and kept as the picture a plate solve uses. Needs manual exposure on.
    Expose,
    /// Saves the picture the last exposure gave (no new exposure), as FITS or PNG.
    SaveLastExposure { format: Option<String> },
    /// Opt-in session log (JSON lines plus small frames) for regression fixtures.
    SetSessionLog { enabled: bool, frame_every_s: Option<f64> },
    /// Disc frame plus a `factor` times longer exposure for prominences, and their composite.
    CaptureProminence { name: Option<String>, factor: f64 },
    /// Master dark from `frames` frames at the current exposure and gain.
    CaptureDarks { name: Option<String>, frames: u32 },
    /// Master dark at a flat's own exposure, gain and offset (cap on), linked to that flat (default: the flat in the live view).
    CaptureFlatDarks { flat: Option<String>, frames: u32 },
    SetDarkApplied { enabled: bool },
    /// Prominence view: mask the Sun's disc in the live view (display only).
    SetCoronagraph { enabled: bool, scale: f64 },
    /// What is being imaged: one of `status::PROFILES`.
    SetProfile { id: String },
    /// White balance of a colour camera: mode off / auto / manual, manual red and blue gains (green = 1).
    SetColour { mode: String, r: f64, b: f64 },
    /// Focus assist on or off; `reset` clears the history and the best score.
    SetFocus { enabled: bool, reset: bool },
    /// Rebuild `catalog.json` in the recording folders under `path` (a day or one folder, relative to the storage folder; none: every day).
    RefreshCatalog { path: Option<String> },
    /// Copy the calibration files a folder's catalog names into the folder (`calibration/`) and point the catalog at the copies.
    ExportCatalog { path: String },
    /// The tags used in folder and file names (cameras and optical setups), and the rename of one.
    GetTags,
    SetTag { scope: String, full: String, tag: String },
    /// Guiding tuning; takes effect the next time guiding starts.
    SetGuideParams { window_s: f64, deadband_px: f64, gain: f64, speed: f64, fast_speed: f64, fast_above_px: f64, pause_while_recording: Option<bool> },
    /// Switch flat-field correction of the live view on or off (a master flat must exist).
    SetFlatApplied { enabled: bool },
    StartTracking { mode: String, x: Option<f64>, y: Option<f64>, radius: Option<f64> },
    StopTracking,
    Calibrate,
    /// `center`: steer the target to the frame centre instead of holding the current position.
    StartGuiding { center: bool },
    StopGuiding,
    CaptureSingle { name: Option<String>, format: Option<String> },
    /// One burst (`interval_s` = None) or a schedule of bursts, recorded through the RAM buffer.
    /// `frames` / `seconds`: when a burst ends. `interval_s`: start-to-start spacing. `bursts`: None = until stopped.
    /// HDR bracketing: cycle through lanes (own exposure, own directory); `cycles` None = until stopped.
    CaptureLanes { name: Option<String>, kind: Option<String>, cycle_interval_s: Option<f64>, lanes: Vec<LaneSpec>, cycles: Option<u32>, format: Option<String>, on_full: Option<String>, home_when_done: bool },
    CaptureBursts { name: Option<String>, frames: Option<u32>, seconds: Option<f64>, interval_s: Option<f64>, bursts: Option<u32>, format: Option<String>, on_full: Option<String>, home_when_done: bool, filter: Option<String> },
    SetBuffer { mb: u64 },
    SetAfterBurst { patch: Value },
    /// Write recordings with O_DIRECT (skipping the page cache) instead of through it; see `skyctl_capture::set_direct_io`.
    SetDirectIo { enabled: bool },
    /// A read-only question to the mount (see `Mount::query`), for diagnosing it.
    MountQuery { what: String },
    AckNotices { id: Option<u64> },
    /// Reconnect the last camera and mount automatically at startup (and after a camera error).
    SetStartup { enabled: bool },
    CaptureFlats { name: Option<String>, frames: u32, level: Option<f64> },
    CaptureStop,
    /// Stops writing but remembers what was recording (with the cycles or bursts that are left): `CaptureResume` carries on.
    CapturePause,
    CaptureResume,
    SetOptics { focal_length_mm: Option<f64>, focal_multiplier: f64, pixel_size_um: Option<f64>, binning: u32 },
    /// The named optical setups: `{ active, modified, setups }`.
    ListSetups,
    /// The sampling report of the optical setup in use (`seeing`: good, average or poor), see `sampling.rs`.
    OpticsSampling { seeing: String },
    /// Saves a setup under `name` from `body` (missing fields come from what is in use now).
    SaveSetup { name: String, body: Value },
    DeleteSetup { name: String },
    /// Makes a setup the current optics and profile and re-selects its flat and dark. Moves and starts nothing.
    ApplySetup { name: String },
}

struct Request {
    cmd: Command,
    /// The id of the HTTP request that sent it (`X-Request-Id`, ADR 0057): the journal events raised while it runs carry it.
    request_id: Option<String>,
    reply: oneshot::Sender<Reply>,
}

/// Cloneable handle used by the HTTP layer.
#[derive(Clone)]
pub struct Handle {
    tx: mpsc::Sender<Request>,
    pub status: watch::Receiver<Status>,
    pub preview: watch::Receiver<Option<Arc<Vec<u8>>>>,
    /// The engine's last turn: read without the engine thread, so it still works when the engine sleeps in a device call.
    pub heartbeat: Arc<crate::heartbeat::Heartbeat>,
    /// The event journal (ADR 0054): every `Engine::event`, with a position.
    pub journal: Arc<crate::journal::Journal>,
}

impl Handle {
    /// The status as the HTTP side must show it: the last published one, with `engine_stalled_s` set from the heartbeat.
    pub fn status_now(&self) -> Status {
        let mut s = self.status.borrow().clone();
        self.mark_stall(&mut s);
        s
    }

    /// Sets `engine_stalled_s` on a status (and logs the first sight of a stall).
    pub fn mark_stall(&self, s: &mut Status) {
        s.event_head = self.journal.head();
        s.epoch = self.journal.epoch().to_string();
        s.server_time_unix_ms = chrono::Utc::now().timestamp_millis();
        s.server_tz = crate::servertz::current();
        s.engine_stalled_s = self.heartbeat.stalled_s(crate::heartbeat::STALL_AFTER);
        if let Some(secs) = s.engine_stalled_s {
            if self.heartbeat.first_sight() { log::error!("the engine has not turned for {secs:.0} s: a device call is not returning, and the status below is old"); }
        }
    }

    pub async fn call(&self, cmd: Command) -> Reply {
        let (reply, rx) = oneshot::channel();
        let request_id = crate::idempotency::REQUEST_ID.try_with(|id| id.clone()).ok();
        self.tx.send(Request { cmd, request_id, reply }).map_err(|_| "engine stopped".to_string())?;
        rx.await.map_err(|_| "engine stopped".to_string())?
    }
}

/// What the guider is given on a frame: a measured position, only the time (a pulse may need to end), or the order to
/// judge what was collected (the end of a burst of measurements in a lane recording).
enum GuideInput {
    Pos(Vec2),
    Tick,
    Judge,
}

enum GuideState {
    Off,
    Calibrating(Calibrator),
    Guiding(Guider),
}

enum CapPhase {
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
struct Lanes {
    specs: Vec<LaneSpec>,
    dir: PathBuf,
    original: (f64, Option<f64>),
    /// Start-to-start time of one pass through all lanes (time-lapse cadence); None = back to back.
    cycle_interval: Option<Duration>,
    cycle_started: Instant,
    /// Index of the lane being recorded.
    current: usize,
    /// Frames to discard after a setting change so the first kept frame has the new exposure.
    skip: u32,
}

struct CaptureJob {
    lanes: Option<Lanes>,
    name: String,
    kind: &'static str,
    format: Format,
    burst_frames: Option<u32>,
    burst_seconds: Option<f64>,
    /// Start-to-start spacing of bursts; `None` = a single burst.
    interval: Option<Duration>,
    total_bursts: Option<u32>,
    burst_no: u32,
    phase: CapPhase,
    /// Largest file the target filesystem can hold (FAT32: 4 GiB); SER files roll over before reaching it.
    max_file: Option<u64>,
    last_check: Instant,
    sink: FrameSink,
    /// RAM buffer full: drop the new frame (keeps the camera at full speed) instead of waiting for the disk.
    drop_when_full: bool,
    /// Which sink this is, so a stack job can find the ring it belongs to.
    sink_no: u64,
    /// The burst being captured is handed to the stacker (set at its start, taken at its end).
    cur: Option<CurStack>,
    /// The "stacker is not available" warning has been shown for this recording.
    warned_no_stacker: bool,
    /// Prominence lane with the coronagraph: where the Sun's model put the disc in each saved frame of the burst (x, y, radius; radius 0 = Sun not in view).
    /// The frames themselves stay raw; the stacker draws the black disc after stacking (docs/guide/stacking.md).
    disc_track: Vec<[f32; 3]>,
    /// Send the mount home when this recording finishes by itself (not when stopped, paused or failed).
    home_when_done: bool,
    /// Bursts finished so far and their total time, to estimate when the recording will end.
    bursts_done: u32,
    burst_time_sum: f64,
    /// This run carries on an earlier one (`camera_drop`, `restart`, `pause`) and the gap before it: written into each burst's note.
    resumed: Option<(&'static str, f64)>,
    /// The filter of a burst or sequence recording (a lane has its own in its spec); the wheel is turned to it before every burst.
    filter: Option<String>,
    /// This burst's frames are turned 180 degrees before they reach the disk (issue #81): decided when the burst
    /// begins, so switching the option mid-burst cannot turn half a burst. `flip_rotation` is its sidecar fragment.
    rotate180: bool,
    flip_rotation: Option<Value>,
    /// Since when the next burst has been waiting for the filter wheel to arrive (`None`: it is not turning for this recording), and the
    /// seconds the last turn took (written into the burst's note; the burst's own timing starts after it).
    turn_began: Option<Instant>,
    turn_s: Option<f64>,
    /// Since when the next burst has been waiting for a wheel that is not connected.
    wheel_wait: Option<Instant>,
    /// Frames to throw away after a turn (the ones that were exposed while the wheel moved), like a lane's `skip` after an exposure change.
    turn_skip: u32,
}

/// The range of a flat's target level (a fraction of full scale); a request outside it is moved into it (issue #435).
const FLAT_LEVEL_MIN: f64 = 0.1;
const FLAT_LEVEL_MAX: f64 = 0.9;

enum FlatPhase {
    Adjust { iter: u32, skip: u32 },
    Collect { writer: SerWriter, acc: FlatAccumulator },
}

struct Flats {
    stem: PathBuf,
    target: FlatTarget,
    frames: u32,
    phase: FlatPhase,
    original_exposure: f64,
    exposure_used: f64,
}

enum Job {
    Idle,
    Single { stem: PathBuf, fits: bool },
    Capture(Box<CaptureJob>),
    Flats(Box<Flats>),
    Prominence(Box<Prominence>),
    Darks(Box<Darks>),
}

/// Dark-frame capture: N frames at the current exposure and gain (cap on), averaged into a master dark.
struct Darks {
    stem: PathBuf,
    frames: u32,
    acc: FlatAccumulator,
    exposure_us: f64,
    gain: f64,
    skip: u32,
    /// The raw dark frames, kept next to the master so any stacker can build its own (raw data is the product).
    raw: Option<SerWriter>,
    /// A flat dark: the flat (its `.ser`, relative to the storage folder) it was taken for.
    flat_for: Option<String>,
    /// The exposure to put back when this ends (a flat dark is taken at the flat's exposure, not the imaging one).
    restore_exposure: Option<f64>,
}

/// Two-exposure prominence capture: the disc at the current exposure, then a much longer one.
struct Prominence {
    stem: PathBuf,
    factor: f64,
    original_exposure: f64,
    long_exposure: f64,
    /// Disc frame and the Sun's position when it was taken.
    disc: Option<(Frame, (f64, f64, f64))>,
    /// Frames still to discard after the exposure change so the long frame really has the new exposure.
    skip: u32,
}

/// The lane whose frames show the disc properly: the shortest exposure among the lanes that are not coronagraph-masked.
fn reference_lane(specs: &[LaneSpec]) -> usize {
    specs.iter().enumerate().filter(|(_, l)| !l.mask_disc).min_by(|a, b| a.1.exposure_us.total_cmp(&b.1.exposure_us)).map_or(0, |(i, _)| i)
}

/// An open focuser and what is known of it between two polls.
/// One autofocus sweep: positions to visit (rising, so every measurement is approached from the same side), a score for each, then the move to the peak.
struct AutoFocus {
    start: u32,
    plan: Vec<u32>,
    idx: usize,
    phase: AfPhase,
    /// Moves still to make before the phase ends (the first goes a little past, then to the target, so the last move is always upward).
    moves: std::collections::VecDeque<u32>,
    points: Vec<[f64; 3]>,
    /// When the focus bursts that count began (seconds on the focus session's clock).
    t0: f64,
    phase_since: Instant,
    best: Option<u32>,
    message: String,
    /// Focus bursts averaged at each point (more of them for a finer pass: seeing averages out).
    bursts: usize,
}

/// The low-battery stop that has run: when, and when the computer is to be powered off (when that is switched on).
struct LowBatteryStop {
    at: Instant,
    poweroff_at: Option<Instant>,
}

fn load_power_settings(storage: &Storage) -> crate::power::PowerSettings {
    crate::config::read(storage.config_file()).get("power").and_then(|v| serde_json::from_value::<crate::power::PowerSettings>(v.clone()).ok()).filter(|s| s.validate().is_ok()).unwrap_or_default()
}

/// What a restart of the service would put back, as the config keeps it: the tracking mode and radius, whether guiding was on (and whether it held the
/// middle of the frame), and when (Unix seconds).
fn resume_to_json(mode: &str, radius: Option<f64>, guide: Option<bool>, at: u64) -> serde_json::Value {
    json!({ "mode": mode, "radius": radius, "guide": guide, "at": at })
}

/// The record back, when it is fresh (at most 15 minutes old: a restart for an update or after a crash, not a session from yesterday) and names a mode
/// that can be started again by itself (not an anchor, which needs a place).
fn resume_from_json(v: &serde_json::Value, now_unix: u64, instant_now: Instant) -> Option<ResumeAfterDrop> {
    let at = v.get("at")?.as_u64()?;
    if now_unix.saturating_sub(at) > 900 { return None; }
    let mode: &'static str = match v.get("mode")?.as_str()? { "sun_disc" => "sun_disc", "limb" => "limb", "planet" => "planet", _ => return None };
    let guide = v.get("guide").and_then(|g| g.as_bool());
    Some(ResumeAfterDrop { since: instant_now, mode, radius: v.get("radius").and_then(|r| r.as_f64()), guide, last_try: instant_now })
}

/// The setting of the sequence resume: on or off, the window in minutes, and the wait in seconds before a resume starts (not in the screen: a test sets it).
fn load_seq_setting(storage: &Storage) -> (bool, u32, f64) {
    let c = crate::config::read(storage.config_file());
    let v = c.get("sequence_resume");
    let on = v.and_then(|v| v.get("enabled")).and_then(|v| v.as_bool()).unwrap_or(true);
    let win = v.and_then(|v| v.get("window_min")).and_then(|v| v.as_u64()).map(|w| w as u32).filter(|w| crate::seqplan::WINDOW_RANGE_MIN.contains(w)).unwrap_or(crate::seqplan::DEFAULT_WINDOW_MIN);
    let delay = v.and_then(|v| v.get("delay_s")).and_then(|v| v.as_f64()).filter(|d| (0.0..=300.0).contains(d)).unwrap_or(10.0);
    (on, win, delay)
}

fn load_resume(storage: &Storage) -> Option<ResumeAfterDrop> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let r = resume_from_json(crate::config::read(storage.config_file()).get("resume")?, now, Instant::now());
    if r.is_some() { log::info!("a restart: tracking and guiding are put back once the camera and the target are found"); }
    r
}

/// Where a resumed recording carries on from (issue #299): read once by the capture handler.
struct ResumeStart {
    /// The number of the last burst that was started: the next one is numbered after it.
    burst_no: u32,
    lanes_dir: Option<PathBuf>,
    /// `camera_drop`, `restart`, `pause` or `flip`, written into each burst's note with the gap.
    after: &'static str,
    gap_s: f64,
    resumes: Vec<u64>,
    started_unix: Option<u64>,
}

/// A sequence that is waiting to be started again by itself, and what it waits for.
struct SeqPending {
    plan: crate::seqplan::Plan,
    after: &'static str,
    due: Option<Instant>,
    attempts: u32,
    waiting: Option<String>,
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The tracking and guiding a camera drop stopped, and when: they come back by themselves for ten minutes after it.
struct ResumeAfterDrop {
    since: Instant,
    mode: &'static str,
    radius: Option<f64>,
    /// `Some(centred)` when guiding was running: held at the middle of the frame, or where the target was.
    guide: Option<bool>,
    last_try: Instant,
}

#[derive(Copy, Clone, PartialEq)]
enum AfPhase { Moving, Settling(Instant), Measuring, Returning }

/// The guider's dead band floor on the Planets profile, in arcseconds (the Sun's is 2.5): offsets below it are left alone.
const PLANET_DEADBAND_ARCSEC: f64 = 1.5;

/// Bursts averaged at each point, and the wait after a move for the picture to settle.
const AF_BURSTS: usize = 2;
const AF_SETTLE: Duration = Duration::from_millis(1200);
/// A phase that takes longer than this has failed (a focuser that does not arrive, a picture that gives no score).
const AF_TIMEOUT: Duration = Duration::from_secs(90);

/// A rehearsed eclipse: the Moon moves at one pace from first to last contact (as the real one does), so a long totality has long partial phases around it
/// and `speed` shortens the whole of it.
struct Rehearsal {
    started: Instant,
    mode: &'static str,
    speed: f64,
    totality_s: Option<f64>,
    depth_pct: Option<f64>,
    /// First to last contact, in seconds of the eclipse (not of the wall clock).
    scenario_s: f64,
    last_progress: f64,
    last_status: Instant,
}

/// Wall seconds before first contact and after the Moon has gone: the tracker settles, and the end of the eclipse is seen.
const REH_LEAD_S: f64 = 20.0;
const REH_TAIL_S: f64 = 40.0;
/// A partial eclipse rehearsed lasts this long from first to last contact (an hour or two for a real one).
const REH_PARTIAL_S: f64 = 1800.0;
/// The Moon's radius over the Sun's in an annular rehearsal (the real ones range from about 0.93 to 0.99).
const REH_ANNULAR_RATIO: f64 = 0.95;

/// The hour angle (hours, -12 to 12) of a position with right ascension `ra_hours` when the local sidereal time is `lst_hours`.
pub(crate) fn hour_angle_wrapped(lst_hours: f64, ra_hours: f64) -> f64 {
    let h = (lst_hours - ra_hours).rem_euclid(24.0);
    if h > 12.0 { h - 24.0 } else { h }
}

/// The mount has tracked across the meridian between two hour angles (hours): the signs differ, unless both are within a minute or so of it.
pub(crate) fn crossed_meridian(then: f64, now: f64) -> bool {
    then * now < 0.0 && (then.abs() > 0.02 || now.abs() > 0.02)
}

/// Powering the Pi off when a recording finishes by itself: the mount goes home, the stacking finishes, a countdown the owner can cancel, then
/// `systemctl poweroff` (allowed by the package's polkit rule, for that action only). Never after a stopped or failed recording, never with the camera's
/// cooler on (the cooler is the owner's), and not left armed for ever.
struct PowerOff {
    armed_at: Instant,
    phase: PowerOffPhase,
    since: Instant,
    countdown_until: Option<Instant>,
}

#[derive(Copy, Clone, PartialEq)]
enum PowerOffPhase { Armed, WaitingMount, WaitingStacker, Countdown }

const POWER_OFF_ARMED_FOR: Duration = Duration::from_secs(24 * 3600);
const POWER_OFF_MOUNT_WAIT: Duration = Duration::from_secs(10 * 60);
const POWER_OFF_STACKER_WAIT: Duration = Duration::from_secs(3 * 3600);
/// The countdown before the power-off: 60 s (2 s in tests; `SKYCTL_POWER_OFF_COUNTDOWN_S` sets it, for the browser tests).
fn power_off_countdown() -> Duration {
    if cfg!(test) { return Duration::from_secs(2); }
    Duration::from_secs(std::env::var("SKYCTL_POWER_OFF_COUNTDOWN_S").ok().and_then(|v| v.parse().ok()).unwrap_or(60))
}
/// `SKYCTL_POWER_OFF_DRY_RUN` set: the power-off is announced and not done (the browser tests run the whole flow on it).
fn power_off_dry_run() -> bool { std::env::var_os("SKYCTL_POWER_OFF_DRY_RUN").is_some() }
/// Calls of the power-off in tests (it is counted, never run).
#[cfg(test)]
pub(crate) static POWER_OFF_CALLS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The permission to power the Pi off is there: the polkit rule the package installs.
fn power_off_available() -> bool {
    if cfg!(test) || power_off_dry_run() {
        return true;
    }
    // Asked of polkit itself: the rules folder is not readable by the account that runs the recorder, so the rule file cannot be looked for.
    // A yes is kept; a no is asked again after a minute (polkit may not have loaded the package's rule yet when the server starts).
    static ASKED: std::sync::Mutex<Option<(Instant, bool)>> = std::sync::Mutex::new(None);
    let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, ok)) = *asked {
        if ok || at.elapsed() < Duration::from_secs(60) {
            return ok;
        }
    }
    let ok = std::process::Command::new("pkcheck")
        .args(["--action-id", "org.freedesktop.login1.power-off", "--process", &std::process::id().to_string()])
        .stdin(std::process::Stdio::null())
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    *asked = Some((Instant::now(), ok));
    ok
}

struct OpenFocuser {
    driver: String,
    id: String,
    dev: Box<dyn skyctl_core::Focuser>,
    target: Option<u32>,
    settings: skyctl_core::FocuserSettings,
    state: skyctl_core::FocuserState,
}

pub struct Engine {
    drivers: Vec<Box<dyn CameraDriver>>,
    focuser_drivers: Vec<Box<dyn skyctl_core::FocuserDriver>>,
    focuser: Option<OpenFocuser>,
    wheel_drivers: Vec<Box<dyn skyctl_core::FilterWheelDriver>>,
    wheel: Option<wheel::OpenWheel>,
    wheel_settings: wheel::WheelSettings,
    last_wheel_poll: Instant,
    last_wheel_try: Instant,
    rotator_drivers: Vec<Box<dyn skyctl_core::RotatorDriver>>,
    rotator: Option<rotator::OpenRotator>,
    rotator_settings: rotator::RotatorSettings,
    last_rotator_poll: Instant,
    /// The next time the remembered rotator is looked for, and how many tries in a row have failed (the wait grows).
    rotator_retry: rotator::Retry,
    /// When the last "stopped answering" notice was shown (a rotator that comes and goes does not fill the screen with them).
    last_rotator_notice: Option<Instant>,
    cover_drivers: Vec<Box<dyn skyctl_core::FlatCoverDriver>>,
    cover: Option<cover::OpenCover>,
    last_cover_poll: Instant,
    last_cover_try: Instant,
    occluder: crate::occluder::OccluderModel,
    last_focuser_poll: Instant,
    /// The detector's latest location of the target: when, whether it was a partial disc, its radius, and whether the occluder model has counted it yet.
    /// The detector runs on every 20th analysis and the Moon fit twice a second: they do not fall on the same frame, so the model reads this.
    last_detect: Option<(Instant, bool, f64, bool)>,
    eclipse_mode: &'static str,
    eclipse_trace: bool,
    /// The trace's session log was started by the eclipse (and is stopped by it, a few minutes after the eclipse ends); a session log the owner
    /// started is never stopped here.
    trace_by_us: bool,
    trace_idle_since: Option<Instant>,
    eclipse_keyframes: u32,
    last_keyframe: Option<Instant>,
    /// Why a key frame is wanted at the next frame (a change of state), set by `refresh_eclipse_status`.
    keyframe_due: Option<&'static str>,
    /// The trace could not be started (said once, so a full drive does not raise a notice every second).
    trace_failed: bool,
    /// The eclipse state last logged and whether its warning was, so that a change is an event and a steady state is not.
    eclipse_logged: (&'static str, bool),
    rehearsal: Option<Rehearsal>,
    /// The mount's hour angle (hours) when we last positioned it (a Go to or a sync): a sync is refused once the mount has tracked across the meridian since.
    sync_ha_ref: Option<f64>,
    /// The mount's pointing offset per pier side (ADR 0047), loaded when a mount connects, and the learning state.
    pointing: crate::pointing::Store,
    pointing_centred_since: Option<Instant>,
    pointing_last_learn: Option<Instant>,
    /// What the last Go to or flip was given, for the status.
    pointing_used: Option<crate::pointing::Used>,
    /// From when the screen asks the owner to centre the object and say so (set when a Go to or a flip ends; it ends when an offset is learned, after 10 minutes, or when cleared).
    pointing_prompt_after: Option<Instant>,
    power_off: Option<PowerOff>,
    /// Switching the cooler off when a recording finishes by itself is armed (since when), and its notice is due when the cooler is off.
    cooler_off_armed: Option<Instant>,
    autofocus: Option<AutoFocus>,
    autofocus_result: Option<AutofocusStatus>,
    last_focuser_try: Instant,
    sky: SimSky,
    camera: Option<Box<dyn Camera>>,
    mount: Option<Box<dyn Mount>>,
    mount_tracking: bool,
    /// The rate the mount tracks at (or will when tracking is switched on): the Sun's unless a Go to or the user chose another.
    mount_rate: TrackingRate,
    /// The rate last written to the record (`persist_mount_rate`), to write it only when it changes.
    rate_persisted: Option<TrackingRate>,
    /// The rate and the time of the app's own record it was restored from after a connect, while it still stands.
    rate_record: Option<(TrackingRate, i64)>,
    /// What the mount itself last reported (it can be changed from outside: its buttons, another app).
    mount_state: MountState,
    last_mount_poll: Instant,
    /// Where the mount said it points, and when it was asked.
    mount_pointing: Option<((f64, f64), Instant)>,
    /// The mount was moving (or just had) when `mount_pointing` was read: such a position says nothing about where it stopped.
    pointing_read_moving: bool,
    /// After a stop of ours the mount's tracking flag may change (a board that ends its tracking with the stop): followed without a notice until then.
    own_stop_until: Option<Instant>,
    last_pointing_read: Option<Instant>,
    /// How long the last position read took (ms): a mount that answers `:GEP#` in tens of milliseconds can be asked every second while the pad moves it.
    pointing_read_ms: Option<u128>,
    /// What the mount said about its own site and clock, with the Pi's clock when it said it and when (Unix seconds) it was read. Compared with the Pi's saved site at publish time.
    mount_site_time: Option<(skyctl_core::MountSiteTime, f64, i64)>,
    /// Whether the driver reports its own site and clock: `None` until a read has answered on this connection, `Some(false)` for one that cannot
    /// (a Sky-Watcher board), which the automatic send then serves without comparing.
    mount_reports_site_time: Option<bool>,
    /// When the Pi's site and time were last given to the mount on this connection (the Pi's Unix seconds): by the automatic send, the button,
    /// a Go to, a Sync or a flip. What the Aim tab shows for a mount that cannot report its own.
    site_time_sent: Option<i64>,
    last_site_time_read: Option<Instant>,
    /// The automatic site and time sync has been decided for this connection (sent, or not needed): it happens once per connection.
    auto_sync_done: bool,
    /// The saved setting `auto_sync_site_time` (on by default).
    auto_sync_pref: bool,
    /// Plate solving: the user's longest focal length and storage, the index-file downloader, the solve running and the last answer.
    solver_settings: crate::solverdata::SolverSettings,
    solver_dl: crate::solverdata::Downloader,
    solver_program: Option<std::path::PathBuf>,
    solver_refresh: Option<Instant>,
    solver_installed: Vec<crate::solverdata::Installed>,
    solve_job: Option<solve::SolveJob>,
    last_solve: Option<solve::SolvedPosition>,
    exposure_astrometry: Option<solve::ExposureAstrometry>,
    mount_poll_failures: u32,
    site: Option<Site>,
    guide_params: GuideParams,
    /// "Pause corrections while recording": the routine guiding corrections wait for the gap between bursts (skyctl.json `guide.pause_while_recording`).
    pause_guide_while_recording: bool,
    /// Since when a correction has been wanted but held back while frames were captured (for the 10 minute limit).
    guide_held_since: Option<Instant>,
    /// The held correction was forced during this hold (so the event is written once, not on every frame).
    guide_forced: bool,
    /// "Centre and hold" is still bringing the target to the middle: those pulses are not recording corrections and are never held.
    guide_centring: bool,
    goto: Option<GotoState>,
    focus: Option<FocusState>,
    flip: Option<FlipState>,
    last_flip: Option<Value>,
    cal_generation: u32,
    /// the camera, optics and mount a restore of the saved guiding calibration was last tried for (once each)
    cal_restore_tried: Option<crate::calstore::Context>,
    /// since when the restore waits for the mount's first position (its side of the pier is read from the hour angle)
    cal_restore_since: Option<Instant>,
    /// Debug aid: keep the frame (and what the software knew) whenever tracking is lost. Setting `debug.lost_frames`, on by default.
    save_lost: bool,
    /// Keep the raw frames of a dark or flat after its master was saved. Setting `calibration_frames.keep`, off by default (ADR 0033).
    keep_cal_frames: bool,
    /// Last trustworthy Sun measurement (with the frame size): held for the mask and overlays while clouds hide the limb.
    sun_model: crate::sunmodel::SunModel,
    /// What the mount does on its own, learned while guiding works.
    drift_model: DriftModel,
    /// While the Sun cannot be seen: the guider is fed a dead-reckoned position so the framing holds.
    dead: Option<DeadReckoning>,
    /// Last trustworthy guide position: when, where, and the guider's applied motion then.
    last_good: Option<(Instant, Vec2, Vec2)>,
    /// A guide pulse is running (or just ended): the image moves on purpose, so the gate must follow the measurements.
    pulsing: bool,
    was_analysing: bool,
    /// Lane recordings: the last position seen in a long-exposure frame, to turn the next one into a displacement.
    lane_prev: Option<(Instant, Vec2)>,
    pulse_settle_until: Instant,
    manual_slew_until: Instant,
    /// Confirms the stops we send (see stopwatch.rs) and the axes the slew pad is moving now.
    stop_watch: crate::stopwatch::StopWatch,
    pad_axes: [bool; 2],
    /// The speed each held pad axis was last given (a renewal is the same request again) and its lease: the deadline and the lease in ms.
    pad_speed: [f64; 2],
    pad_lease: [Option<(Instant, u64)>; 2],
    /// The mount reports tracking off and no move of ours explains it: since when, and whether the user has been told.
    tracking_off_since: Option<Instant>,
    tracking_off_noticed: bool,
    sun_held: bool,
    /// Mean frame brightness (0..1) seen while the Sun was being measured well: what "good light" means for this setup.
    good_level: Option<f64>,
    /// When the tracker started failing (it is only called lost after a couple of seconds: shadows come and go).
    fail_since: Option<Instant>,
    /// when the running calibration was last given a measurement (or started): `calibration_blind`
    cal_fed: Instant,
    fail_saved: bool,
    last_sun_event: Instant,
    /// Guiding that was running when the target was lost: target spot and calibration, resumed when the limb is found again.
    guide_hold: Option<(Vec2, Calibration)>,
    lost_saved: u32,
    last_lost_saved: Option<Instant>,
    last_exposure_change: Instant,
    /// A slow average of the picture's brightness while it was normal: when the picture falls far below it (a shadow over the telescope, thick cloud)
    /// the limb fit finds edges in noise and the Sun model followed them (2026-11-26: 400 px off in seconds, then 300 px of wrong corrections).
    bright_ref: f64,
    /// Since when the tracker has been returning "held" (the fit jumped further than half a radius and was ignored)
    held_since: Option<Instant>,
    /// The engine's own darkness decision of the last analysis (with its hysteresis)
    dark_now: bool,
    /// the sensitivity (exposure times gain) when the picture last turned dark: a picture that is bright only because the exposure was raised since is not light
    dark_sens: f64,
    /// The limits of the flip's search for the target (`FLIP_SEARCH_TOTAL_S`, `FLIP_SEARCH_DARK_S`); a field so that a test can shorten them.
    flip_search_limits: (Duration, Duration),
    last_occluder_fit: Instant,
    auto_flip: AutoFlip,
    /// Turn recordings over after a turned-over flip (issue #81; the saved setting `flip_rotation.rotate_recordings`, off by default).
    flip_rotate_recordings: bool,
    /// Also turn the live view over then (the saved setting `flip_rotation.rotate_live`, off by default).
    flip_rotate_live: bool,
    /// A flip assist turned the mount over in this run and no second one turned it back: frames recorded while
    /// this is set (and the matching option is on) are rotated 180 degrees. In memory only, on purpose: a new
    /// session starts unrotated, whatever yesterday's last flip did.
    flip_rotation: Option<FlipRotation>,
    /// Pointing and Sun position recorded shortly before the meridian by the automatic flip.
    auto_pre: Option<Value>,
    /// The last capture that was started, and (while an automatic flip has paused one) the one to start again afterwards.
    last_capture: Option<ResumeSpec>,
    /// A recording paused for the automatic flip: what it was, and where its numbering carries on (the name does not change).
    resume_after_flip: Option<(ResumeSpec, ResumeStart)>,
    resume_at: Option<Instant>,
    /// When the guiding calibration in use was saved, if it is one restored from an earlier session (not made now): shown on the Track tab (issue #135).
    cal_restored_from: Option<String>,
    /// When the saved guiding calibration was refused at restore (the pier side rule): shown on the guiding card, not as a notice.
    cal_refused_from: Option<String>,
    /// The side of the pier the guiding calibration in use is for (measured on it, restored for it, or turned over to it): None when that is not known.
    cal_side: Option<crate::calstore::Side>,
    /// What each guiding correction was expected to do and what the picture did (guidediag.rs): for the event log.
    gdiag: crate::guidediag::Diag,
    /// What a camera drop took (tracking, guiding), to put back when the picture and the target are back (issue #95).
    resume_after_drop: Option<ResumeAfterDrop>,
    /// When the resume record (what a restart would put back) was last written.
    last_resume_save: Instant,
    /// Power: the sampler's snapshot, the settings, the awake lock and the state of the rules that read the battery and the supply (power.rs).
    power_src: Arc<Mutex<crate::power::Snapshot>>,
    /// What the bus check says about cameras whose library is missing (the thread of `sdkcheck`).
    sdk_src: Arc<Mutex<Vec<crate::sdkcheck::SdkProblem>>>,
    power_override: Option<crate::power::Snapshot>,
    power_settings: crate::power::PowerSettings,
    awake: Option<crate::power::AwakeLock>,
    awake_retry: Instant,
    low_batt: crate::power::LowBatteryRule,
    batt_warn: crate::power::BatteryWarnings,
    uv_prev: bool,
    uv_since: Option<Instant>,
    uv_stopped: bool,
    uv_events: u32,
    lowest_v: Option<f64>,
    low_stop: Option<LowBatteryStop>,
    last_power_step: Instant,
    awake_error: Option<String>,
    power_sig: String,
    /// A recording paused by the user: what it was, and where the numbering carries on.
    paused: Option<ResumeSpec>,
    paused_start: Option<ResumeStart>,
    /// The running plan, as kept in `sequence.plan` on the app's own disk, and when it was last written (issue #299).
    plan: Option<crate::seqplan::Plan>,
    plan_saved: Instant,
    plan_checked: bool,
    seq_pending: Option<SeqPending>,
    resume_start: Option<ResumeStart>,
    /// Tracking did not come back after a camera drop: the recording is not started either.
    drop_resume_failed: bool,
    last_resume: Option<LastResumeStatus>,
    /// The setting (More > Resume an interrupted sequence by itself), the window in minutes, and the wait before a resume starts.
    seq_on: bool,
    seq_window_min: u32,
    seq_delay: Duration,
    trace_dir: Option<std::path::PathBuf>,
    last_prune: Option<Instant>,
    /// What the capture-state file last said and when (it is rewritten on a change and every 10 s as a heartbeat).
    state_file: Option<(String, Instant)>,
    /// File writes (event log, state file) happen on a low-priority thread, never on this one.
    alog: crate::asynclog::AsyncLog,
    /// Gaps between camera frames much longer than usual, to trace what stalled capture.
    last_gap_event: Option<Instant>,
    /// How long the engine spent on the previous frame (analysis, preview, pushing it to the recorder), to tell a stall in the
    /// camera's USB transfer from one in our own work (issue #86).
    last_frame_work: Duration,
    /// The automatic flip has been started (or given up) for this crossing of the meridian.
    auto_done: bool,
    /// The automatic flip was switched on after the moment to flip, with nothing recorded before it: it does nothing this crossing
    /// (the mount may already have been flipped by hand, and flipping it back would turn the Sun away).
    auto_late: bool,
    /// When the last automatic or manual flip started: for a while after it the mount's own hour angle reading is not trusted to say a new crossing
    /// is coming or that the flip is late (it jumps while the mount turns over; on 2026-12-09 a finished flip raised "late").
    flip_started_at: Option<Instant>,
    /// Tries of the automatic flip at this crossing (the mount did not turn over), the earliest time of the next, and whether the flip being
    /// started is an automatic one.
    auto_attempts: u32,
    auto_not_before: Option<Instant>,
    flip_auto: bool,
    /// What the last flip did, in words, for the status line.
    flip_summary: Option<String>,
    last_auto_check: Instant,
    last_auto_warn: Option<Instant>,
    ntp_sync: Option<bool>,
    last_ntp_check: Instant,
    /// A Bluetooth connection attempt running on its own thread (auto-reconnect must not stall the engine).
    pending_mount: Option<Receiver<Result<Box<dyn Mount>, String>>>,
    tracker: Option<Tracker>,
    lost: bool,
    guide: GuideState,
    calibration: Option<Calibration>,
    job: Job,
    /// Sink of a finished/aborted capture that is still writing its buffered frames to disk.
    draining: Option<FrameSink>,
    draining_no: u64,
    /// The finished recording's sink stays open until the bursts waiting for a stack are answered.
    close_when_stacked: bool,
    bridge: Bridge,
    after: AfterBurst,
    /// The user's choice of direct writes (saved); whether it is in use is decided per recording against the drive.
    direct_io: bool,
    stack_jobs: std::collections::HashMap<u64, StackJob>,
    /// Saved masters that could not be read (the drive was away) and are tried again, and the camera whose masters are loaded.
    pending_cal: Vec<PendingCal>,
    pending_cal_at: Instant,
    cal_camera: Option<String>,
    /// When each "stacks made without a dark/flat" warning was last raised (once per 10 minutes per reason), and whether the "library has none" note was given.
    uncalibrated_warned: std::collections::HashMap<String, Instant>,
    no_library_noted: bool,
    /// Stop was pressed while the buffer was still draining or stacks were running: when, and whether it is reported done.
    stopping_since: Option<Instant>,
    job_no: u64,
    sink_counter: u64,
    ring_sent: Option<u64>,
    stack_s_per_frame: f64,
    stacked_count: u32,
    last_stack_note: Option<String>,
    notice_id: u64,
    buffer_mb: u64,
    buffer_cap: usize,
    /// Memory as last sampled (every 5 s while the engine publishes), when, and when a low-memory notice was last raised / a memory event last logged.
    mem_at: Option<Instant>,
    low_mem_noticed: Option<Instant>,
    mem_event_at: Option<Instant>,
    /// Real write speed of the most recent finished capture (MB/s), kept after the writer is gone.
    last_disk_mb_s: f64,
    last_analysis: Instant,
    last_mean: f64,
    last_frame: Option<Frame>,
    /// When the last frame came (or the camera was opened): a camera that sends none for twice the exposure and ten seconds has failed.
    frame_wait: Instant,
    /// Manual (long) exposure: the live loop waits for `Expose` instead of exposing all the time.
    manual_exposure: bool,
    expose_pending: bool,
    /// When `last_frame` was taken: it is refreshed at most twice a second (a 5.7 MB copy), which is plenty for snapshots and flats.
    last_frame_saved: Instant,
    /// Counts analyses, to run the Sun detector now and then while the tracker is on.
    analysis_n: u32,
    storage: Arc<Storage>,
    optics: OpticsSettings,
    /// Named optical setups (trains), and which one is in use.
    setups: crate::setups::Setups,
    startup: Startup,
    /// Control values to re-apply when each camera is opened, keyed `driver/id`; written back lazily.
    camera_controls: serde_json::Map<String, Value>,
    controls_dirty: Option<Instant>,
    /// While set, keep trying to reconnect the remembered camera/mount (they may not be enumerated yet at boot).
    auto_until: Option<Instant>,
    last_auto_try: Instant,
    camera_pixel_um: Option<f64>,
    /// Expected solar radius in pixels (from optics), used to make partial-disc fits reliable.
    expected_radius: Option<f64>,
    /// The planet last gone to: what the planet profile's meridian flip follows.
    planet_target: Option<skyctl_tracking::bodies::Body>,
    /// Recent radii measured from the limb when the optics' radius did not fit the data (see `fit_limb_auto`).
    radius_samples: std::collections::VecDeque<f64>,
    /// Median of those, used as the radius hint once it is stable: it fixes the radius-centre degeneracy of short arcs.
    measured_radius: Option<f64>,
    /// What the last plate solve measured: arcseconds per SENSOR pixel (it stays true when the binning changes). Forgotten when another camera is opened.
    measured_scale: Option<f64>,
    /// consecutive partial-limb fits that agreed with the optics: a measured size is forgotten only after a run of them
    radius_agree: u32,
    status: Status,
    status_tx: watch::Sender<Status>,
    preview_tx: SyncSender<Frame>,
    flat: skyctl_capture::SharedFlat,
    /// Keys read from the notes of masters (by master path), so a master's settings are read once.
    master_keys: std::collections::HashMap<String, crate::calkey::CalKey>,
    /// When each recording folder's catalog was last written (finished bursts rewrite it at most every 30 s).
    catalog_written: std::collections::HashMap<PathBuf, Instant>,
    /// Folders whose catalog is out of date because a burst finished within 30 s of the last write: written when the drive is done or 30 s have passed.
    catalog_pending: std::collections::HashSet<PathBuf>,
    /// The recording drive's USB link speed, read at most every 30 s.
    drive_link: Option<(Instant, Option<u32>)>,
    /// USB trouble seen (unix seconds, `camera` or `drive`): the status carries the counts, the last hour apart.
    usb_events: Vec<(u64, &'static str)>,
    /// Issue #329: the camera now open has delivered a frame; openings in a row that failed without one; the reconnecting was given up (until a manual Open).
    frame_since_open: bool,
    empty_opens: u32,
    camera_gave_up: bool,
    /// Test hook: no frame is read.
    sim_silent: bool,
    corona: preview::SharedCorona,
    /// Auto-stretch to the brightest part of the frame instead of the 99.8th percentile (the planet profile: a planet covers well under 0.2 % of the frame).
    peak_stretch: Arc<std::sync::atomic::AtomicBool>,
    colour: preview::SharedColour,
    demand: Arc<preview::Demand>,
    slog: crate::sessionlog::SessionLog,
    last_preview: Instant,
    /// Stamped on every turn of the loop and every publish; the HTTP side reads it to say the engine stalled (ADR 0052).
    heartbeat: Arc<crate::heartbeat::Heartbeat>,
    journal: Arc<crate::journal::Journal>,
    last_publish: Instant,
    last_temp: Instant,
    fps_ema: f64,
    rate_meter: crate::ratemeter::RateMeter,
    last_frame_at: Option<Instant>,
}

/// Starts the engine thread.
pub fn spawn(storage: Arc<Storage>, stretch: Arc<std::sync::atomic::AtomicBool>, demand: Arc<preview::Demand>) -> (Handle, std::thread::JoinHandle<()>) {
    spawn_with_sky(storage, stretch, demand, SimSky::new())
}

/// As `spawn`, with the simulated sky given: a test that holds a clone of it can read where the simulated Sun really is.
pub fn spawn_with_sky(storage: Arc<Storage>, stretch: Arc<std::sync::atomic::AtomicBool>, demand: Arc<preview::Demand>, sky: SimSky) -> (Handle, std::thread::JoinHandle<()>) {
    let heartbeat = Arc::new(crate::heartbeat::Heartbeat::default());
    // the box's id is made once and kept in the settings file (ADR 0054); it is random, never a serial number or the host name
    let box_id = match crate::config::read(storage.config_file()).get("box_id").and_then(|v| v.as_str()) {
        Some(id) if !id.is_empty() => id.to_string(),
        _ => { let id = crate::journal::new_id("b_"); let _ = crate::config::set(storage.config_file(), "box_id", json!(id)); id }
    };
    let journal = Arc::new(crate::journal::Journal::new(box_id, crate::journal::new_id("e_")));
    let (tx, rx) = mpsc::channel();
    let guide_params = load_guide_params(&storage);
    let mut first_status = Status::default();
    first_status.guide_params = GuideParamsStatus { window_s: guide_params.window.as_secs_f64(), deadband_px: guide_params.deadband_px, gain: guide_params.gain, speed: guide_params.speed, fast_speed: guide_params.fast_speed, fast_above_px: guide_params.fast_above_px, pause_while_recording: load_pause_guide(&storage) };
    first_status.profile = crate::config::read(storage.config_file()).get("profile").and_then(|v| v.as_str()).and_then(|v| crate::status::PROFILES.iter().find(|p| **p == v).copied()).unwrap_or("sun_ha");
    let peak_stretch = Arc::new(std::sync::atomic::AtomicBool::new(first_status.profile == "planet"));
    let (status_tx, status_rx) = watch::channel(first_status.clone());
    let (jpeg_tx, jpeg_rx) = watch::channel(None);
    let corona: preview::SharedCorona = Default::default();
    let colour: preview::SharedColour = Default::default();
    {
        let c = crate::config::read(storage.config_file());
        if let Some(v) = c.get("colour") {
            let mut g = colour.lock().unwrap();
            g.mode = match v.get("mode").and_then(|m| m.as_str()) { Some("off") => "off", Some("manual") => "manual", _ => "auto" };
            g.r = v.get("r").and_then(|x| x.as_f64()).unwrap_or(1.0).clamp(0.25, 4.0);
            g.b = v.get("b").and_then(|x| x.as_f64()).unwrap_or(1.0).clamp(0.25, 4.0);
        }
    }
    {
        let c = crate::config::read(storage.config_file());
        let mut g = corona.lock().unwrap();
        g.enabled = c.get("coronagraph").and_then(|v| v.get("enabled")).and_then(|v| v.as_bool()).unwrap_or(false);
        g.scale = c.get("coronagraph").and_then(|v| v.get("scale")).and_then(|v| v.as_f64()).filter(|s| (0.8..=1.2).contains(s)).unwrap_or(1.03);
    }
    let flat: skyctl_capture::SharedFlat = Default::default();
    // masters are loaded when a camera opens: each camera has its own (see `load_calibration_for_camera`)
    let engine = Engine {
        drivers: cams::drivers(sky.clone()),
        focuser_drivers: skyctl_focuser::drivers(),
        focuser: None,
        wheel_drivers: skyctl_filterwheel::drivers(),
        wheel: None,
        wheel_settings: wheel::WheelSettings::default(), // loaded per wheel when it opens
        last_wheel_poll: Instant::now(),
        last_wheel_try: Instant::now(),
        rotator_drivers: skyctl_rotator::drivers(),
        rotator: None,
        rotator_settings: rotator::RotatorSettings::default(), // loaded per rotator when it opens
        last_rotator_poll: Instant::now(),
        rotator_retry: rotator::Retry::default(),
        last_rotator_notice: None,
        cover_drivers: skyctl_cover::drivers(),
        cover: None,
        last_cover_poll: Instant::now(),
        last_cover_try: Instant::now(),
        occluder: Default::default(),
        last_focuser_poll: Instant::now(),
        last_detect: None,
        eclipse_mode: match crate::config::read(storage.config_file()).get("eclipse").and_then(|v| v.get("mode")).and_then(|v| v.as_str()) { Some("off") => "off", Some("force") => "force", _ => "auto" },
        eclipse_trace: crate::config::read(storage.config_file()).get("eclipse").and_then(|v| v.get("trace")).and_then(|v| v.as_bool()).unwrap_or(true),
        trace_by_us: false,
        trace_idle_since: None,
        eclipse_keyframes: 0,
        last_keyframe: None,
        keyframe_due: None,
        trace_failed: false,
        eclipse_logged: ("none", false),
        rehearsal: None,
        sync_ha_ref: None,
        pointing: crate::pointing::Store::default(),
        pointing_centred_since: None,
        pointing_last_learn: None,
        pointing_used: None,
        pointing_prompt_after: None,
        power_off: None,
        cooler_off_armed: None,
        autofocus: None,
        autofocus_result: None,
        last_focuser_try: Instant::now(),
        sky,
        camera: None,
        mount: None,
        mount_tracking: false,
        mount_rate: TrackingRate::Solar,
        rate_persisted: None,
        rate_record: None,
        mount_state: MountState::default(),
        last_mount_poll: Instant::now(),
        mount_pointing: None,
        pointing_read_moving: false,
        own_stop_until: None,
        last_pointing_read: None,
        pointing_read_ms: None,
        mount_site_time: None,
        mount_reports_site_time: None,
        site_time_sent: None,
        last_site_time_read: None,
        auto_sync_done: false,
        auto_sync_pref: crate::config::read(storage.config_file()).get("auto_sync_site_time").and_then(|v| v.as_bool()).unwrap_or(true),
        solver_settings: Default::default(),
        solver_dl: crate::solverdata::Downloader::new(),
        solver_program: None,
        solver_refresh: None,
        solver_installed: Vec::new(),
        solve_job: None,
        last_solve: None,
        exposure_astrometry: None,
        mount_poll_failures: 0,
        site: crate::config::read(storage.config_file()).get("site").and_then(|v| serde_json::from_value(v.clone()).ok()),
        goto: None,
        focus: None,
        flip: None,
        auto_flip: crate::config::read(storage.config_file()).get("auto_flip").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default(),
        flip_rotate_recordings: crate::config::read(storage.config_file()).get("flip_rotation").and_then(|v| v.get("rotate_recordings")).and_then(|v| v.as_bool()).unwrap_or(false),
        flip_rotate_live: crate::config::read(storage.config_file()).get("flip_rotation").and_then(|v| v.get("rotate_live")).and_then(|v| v.as_bool()).unwrap_or(false),
        flip_rotation: None,
        cal_generation: 0,
        cal_restore_tried: None,
        cal_restore_since: None,
        sun_model: { let mut m = crate::sunmodel::SunModel::default(); m.set_gate_floor(model_gate_floor(first_status.profile)); m },
        drift_model: DriftModel::default(),
        dead: None,
        last_good: None,
        pulsing: false,
        was_analysing: false,
        lane_prev: None,
        pulse_settle_until: Instant::now(),
        manual_slew_until: Instant::now(),
        stop_watch: Default::default(),
        pad_axes: [false; 2],
        pad_speed: [0.0; 2],
        pad_lease: [None; 2],
        tracking_off_since: None,
        tracking_off_noticed: false,
        sun_held: false,
        good_level: None,
        fail_since: None,
        cal_fed: Instant::now(),
        fail_saved: false,
        last_sun_event: Instant::now() - Duration::from_secs(60),
        keep_cal_frames: crate::config::read(storage.config_file()).get("calibration_frames").and_then(|d| d.get("keep")).and_then(|v| v.as_bool()).unwrap_or(false),
        save_lost: crate::config::read(storage.config_file()).get("debug").and_then(|d| d.get("lost_frames")).and_then(|v| v.as_bool()).unwrap_or(true),
        lost_saved: 0,
        guide_hold: None,
        last_lost_saved: None,
        last_exposure_change: Instant::now(),
        bright_ref: 0.0,
        held_since: None,
        dark_now: false,
        dark_sens: 0.0,
        flip_search_limits: (Duration::from_secs(FLIP_SEARCH_TOTAL_S), Duration::from_secs(FLIP_SEARCH_DARK_S)),
        last_occluder_fit: Instant::now(),
        auto_pre: None,
        last_capture: None,
        resume_after_flip: None,
        resume_at: None,
        cal_restored_from: None,
        cal_refused_from: None,
        cal_side: None,
        gdiag: Default::default(),
        resume_after_drop: load_resume(&storage),
        last_resume_save: Instant::now(),
        power_src: if cfg!(test) { Arc::new(Mutex::new(crate::power::Snapshot::default())) } else { crate::power::spawn() },
        sdk_src: if cfg!(test) { Arc::new(Mutex::new(vec![])) } else { crate::sdkcheck::spawn() },
        power_override: None,
        power_settings: load_power_settings(&storage),
        awake: None,
        awake_retry: Instant::now(),
        low_batt: Default::default(),
        batt_warn: Default::default(),
        uv_prev: false,
        uv_since: None,
        uv_stopped: false,
        uv_events: 0,
        lowest_v: None,
        low_stop: None,
        last_power_step: Instant::now() - Duration::from_secs(10),
        awake_error: None,
        power_sig: String::new(),
        paused: None,
        paused_start: None,
        plan: None,
        plan_saved: Instant::now(),
        plan_checked: false,
        seq_pending: None,
        resume_start: None,
        drop_resume_failed: false,
        last_resume: None,
        seq_on: load_seq_setting(&storage).0,
        seq_window_min: load_seq_setting(&storage).1,
        seq_delay: Duration::from_secs_f64(load_seq_setting(&storage).2),
        trace_dir: None,
        last_prune: None,
        state_file: None,
        alog: crate::asynclog::AsyncLog::new(),
        last_gap_event: None,
        last_frame_work: Duration::ZERO,
        auto_done: false,
        auto_late: false,
        flip_started_at: None,
        auto_attempts: 0,
        auto_not_before: None,
        flip_auto: false,
        flip_summary: None,
        last_auto_check: Instant::now(),
        last_auto_warn: None,
        last_flip: crate::config::read(storage.config_file()).get("last_flip").cloned(),
        guide_params,
        pause_guide_while_recording: load_pause_guide(&storage),
        guide_held_since: None,
        guide_forced: false,
        guide_centring: false,
        ntp_sync: None,
        last_ntp_check: Instant::now() - Duration::from_secs(120),
        pending_mount: None,
        tracker: None,
        lost: false,
        guide: GuideState::Off,
        calibration: None,
        job: Job::Idle,
        draining: None,
        draining_no: 0,
        close_when_stacked: false,
        bridge: Bridge::start(&storage.config_file().with_file_name("stack.sock")),
        direct_io: crate::config::read(storage.config_file()).get("direct_io").and_then(|v| v.as_bool()).unwrap_or(false),
        after: AfterBurst::load(&crate::config::read(storage.config_file()).get("after_burst").cloned().unwrap_or(Value::Null)),
        stack_jobs: Default::default(),
        pending_cal: Vec::new(),
        pending_cal_at: Instant::now(),
        cal_camera: None,
        uncalibrated_warned: Default::default(),
        no_library_noted: false,
        stopping_since: None,
        job_no: 0,
        sink_counter: 0,
        ring_sent: None,
        stack_s_per_frame: 0.06,
        stacked_count: 0,
        last_stack_note: None,
        notice_id: 0,
        buffer_mb: crate::config::read(storage.config_file()).get("capture").and_then(|c| c["buffer_mb"].as_u64()).unwrap_or(1024).clamp(64, 8192),
        buffer_cap: 0,
        mem_at: None,
        low_mem_noticed: None,
        mem_event_at: None,
        last_disk_mb_s: 0.0,
        last_analysis: Instant::now() - Duration::from_secs(1),
        last_mean: 0.0,
        last_frame: None,
        frame_wait: Instant::now(),
        manual_exposure: false,
        expose_pending: false,
        last_frame_saved: Instant::now(),
        analysis_n: 0,
        optics: skyctl_config_optics(&storage),
        setups: crate::setups::Setups::load(storage.config_file()),
        startup: crate::config::read(storage.config_file()).get("startup").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default(),
        camera_controls: crate::config::read(storage.config_file()).get("camera_controls").and_then(|v| v.as_object().cloned()).unwrap_or_default(),
        controls_dirty: None,
        auto_until: Some(Instant::now() + Duration::from_secs(120)),
        last_auto_try: Instant::now() - Duration::from_secs(10),
        camera_pixel_um: None,
        expected_radius: None,
        planet_target: crate::config::read(storage.config_file()).get("planet_target").and_then(|v| v.as_str()).and_then(skyctl_tracking::bodies::Body::from_id),
        radius_samples: Default::default(),
        measured_radius: None,
        measured_scale: None,
        radius_agree: 0,
        storage,
        status: first_status,
        status_tx,
        preview_tx: preview::spawn(jpeg_tx, stretch, peak_stretch.clone(), flat.clone(), corona.clone(), colour.clone()),
        peak_stretch,
        flat,
        master_keys: Default::default(),
        catalog_written: Default::default(),
        catalog_pending: Default::default(),
        drive_link: None,
        usb_events: Vec::new(),
        frame_since_open: false,
        empty_opens: 0,
        camera_gave_up: false,
        sim_silent: false,
        corona,
        colour,
        demand,
        slog: Default::default(),
        last_preview: Instant::now(),
        heartbeat: heartbeat.clone(),
        journal: journal.clone(),
        last_publish: Instant::now(),
        last_temp: Instant::now(),
        fps_ema: 0.0,
        rate_meter: Default::default(),
        last_frame_at: None,
    };
    let jh = std::thread::Builder::new().name("engine".into()).spawn(move || engine.run(rx)).expect("spawn engine");
    (Handle { tx, status: status_rx, preview: jpeg_rx, heartbeat, journal }, jh)
}

fn s<E: std::fmt::Display>(e: E) -> String { e.to_string() }

fn skyctl_config_optics(storage: &Storage) -> OpticsSettings {
    crate::config::read(storage.config_file()).get("optics").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
}

fn sanitize(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).take(40).collect()
}

/// Guiding tuning saved in the settings file (key `guide`); anything missing or out of range keeps the default.
fn load_guide_params(storage: &Storage) -> GuideParams {
    let mut p = GuideParams::default();
    if let Some(g) = crate::config::read(storage.config_file()).get("guide") {
        let f = |k: &str| g.get(k).and_then(|v| v.as_f64());
        if let Some(v) = f("window_s").filter(|v| (2.0..=60.0).contains(v)) { p.window = Duration::from_secs_f64(v); }
        if let Some(v) = f("deadband_px").filter(|v| (0.0..=30.0).contains(v)) { p.deadband_px = v; }
        if let Some(v) = f("gain").filter(|v| (0.05..=1.0).contains(v)) { p.gain = v; }
        if let Some(v) = f("speed").filter(|v| (0.1..=0.9).contains(v)) { p.speed = v; }
        if let Some(v) = f("fast_speed").filter(|v| (0.1..=0.9).contains(v)) { p.fast_speed = v; }
        if let Some(v) = f("fast_above_px").filter(|v| (2.0..=200.0).contains(v)) { p.fast_above_px = v; }
    }
    p
}

fn load_pause_guide(storage: &Storage) -> bool {
    crate::config::read(storage.config_file()).get("guide").and_then(|g| g.get("pause_while_recording")).and_then(|v| v.as_bool()).unwrap_or(false)
}

/// The master of a library entry as the 16-bit frame the live view works with. `p` is the master's picture (`..._master.png`, the name the
/// settings remember) or its FITS: when the float master (ADR 0033) is there it is read, rounded to 16 bits, and the picture is the
/// fallback for a library that has only pictures.
fn read_master_frame(p: &std::path::Path) -> Result<Frame, String> {
    let fits = skyctl_stack::master::master_path(&skyctl_stack::master::stem_of(p));
    if fits.exists() {
        match skyctl_stack::master::read(&fits) {
            Ok(m) => {
                let data: Vec<u8> = m.data.iter().flat_map(|v| (v.round().clamp(0.0, 65535.0) as u16).to_le_bytes()).collect();
                return Ok(Frame::new(m.width as u32, m.height as u32, skyctl_core::PixelFormat::Mono16, data));
            }
            Err(e) => log::warn!("{}: {e}: the picture is used instead", fits.display()),
        }
    }
    read_png(p).map_err(|e| e.to_string())
}

/// Loads a master flat from the storage folder (`rel` relative to it) and installs it.
/// `flat_dark` is the master picture of the dark taken at the flat's own exposure (see `Engine::flat_dark_png_for`); it is taken off the flat
/// first, and a flat dark that cannot be read is left out (the flat still loads, without it).
fn load_flat(storage: &Storage, flat: &skyctl_capture::SharedFlat, rel: &str, enabled: bool, flat_dark: Option<&str>) -> Result<(), String> {
    let m = crate::files::resolve(&storage.dir(), rel).and_then(|p| read_master_frame(&p))?;
    let fd = flat_dark.and_then(|n| {
        let r = crate::files::resolve(&storage.dir(), n).and_then(|p| read_master_frame(&p)).and_then(|f| skyctl_capture::DarkFrame::from_master(&f).map_err(|e| e.to_string()));
        r.map_err(|e| log::warn!("flat dark {n} not used: {e}")).ok().map(|d| (n.to_string(), d))
    });
    let (ff, used) = match skyctl_capture::FlatField::from_master_with_dark(&m, fd.as_ref().map(|(_, d)| d)) {
        Ok(ff) => (ff, fd.map(|(n, _)| n)),
        Err(e) if fd.is_some() => {
            log::warn!("flat dark not used for {rel}: {e}");
            (skyctl_capture::FlatField::from_master(&m).map_err(|e| e.to_string())?, None)
        }
        Err(e) => return Err(e.to_string()),
    };
    let mut s = flat.lock().unwrap();
    s.field = Some(std::sync::Arc::new(ff));
    s.enabled = enabled;
    s.name = Some(rel.to_string());
    s.flat_dark_name = used;
    Ok(())
}

/// Loads a master dark the same way; its exposure and gain are given when known.
fn load_dark(storage: &Storage, flat: &skyctl_capture::SharedFlat, rel: &str, enabled: bool, exposure_us: Option<f64>, gain: Option<f64>) -> Result<(), String> {
    let m = crate::files::resolve(&storage.dir(), rel).and_then(|p| read_master_frame(&p))?;
    let df = skyctl_capture::DarkFrame::from_master(&m).map_err(|e| e.to_string())?;
    let mut s = flat.lock().unwrap();
    s.dark = Some(std::sync::Arc::new(df));
    s.dark_enabled = enabled;
    s.dark_name = Some(rel.to_string());
    s.dark_exposure_us = exposure_us;
    s.dark_gain = gain;
    Ok(())
}

impl Command {
    /// The command that starts what `spec` describes, with its name as it is.
    fn from_spec(spec: ResumeSpec) -> Command {
        Engine::spec_command(spec, "")
    }
}

/// The range of the dead-man lease a held pad move may ask for (`lease_ms` of `POST /api/mount/slew`), in milliseconds.
pub const PAD_LEASE_MIN_MS: u64 = 200;
pub const PAD_LEASE_MAX_MS: u64 = 5000;

impl Engine {
    fn run(mut self, rx: Receiver<Request>) {
        // saved settings (site, flat, guiding) are in the status from the first request, not only after the first event
        self.load_solver_settings();
        self.sweep_calibration_orphans();
        self.publish();
        loop {
            self.beat();
            self.poll_sink();
            self.poll_stack();
            self.retry_calibration();
            self.step_stopping();
            self.auto_connect_tick();
            self.poll_mount();
            self.poll_focuser();
            self.poll_wheel();
            if let Some(c) = self.camera.as_mut() { c.housekeeping(); } // the driver's small regular chores (the QHY cooler's once-a-second call)
            self.poll_rotator();
            self.poll_cover();
            self.step_autofocus();
            self.step_rehearsal();
            self.step_power_off();
            self.step_goto();
            self.step_solve();
            self.step_solver_data();
            self.step_flip();
            self.step_auto_flip();
            self.step_resume();
            self.step_resume_after_drop();
            self.step_seq_resume();
            self.touch_plan(false);
            self.persist_resume();
            self.step_power(false);
            self.sync_mount_trace();
            self.flush_controls();
            if self.draining.is_some() && self.last_publish.elapsed() >= Duration::from_millis(200) {
                self.publish();
            }
            loop {
                match rx.try_recv() {
                    Ok(r) => self.dispatch(r),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return self.shutdown(),
                }
            }
            self.step_pad_lease(); // after the queue is drained: a renewal that waited for a busy turn must count
            if self.camera.is_none() {
                match rx.recv_timeout(Duration::from_millis(100)) {
                    Ok(r) => self.dispatch(r),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return self.shutdown(),
                }
                continue;
            }
            // Manual exposure: nothing is exposed until `Expose` (tracking, guiding, autofocus and recordings need frames and run as usual)
            if self.manual_exposure && !self.expose_pending && matches!(self.job, Job::Idle) && self.tracker.is_none() && matches!(self.guide, GuideState::Off) && self.autofocus.is_none() && self.rehearsal.is_none() {
                match rx.recv_timeout(Duration::from_millis(100)) {
                    Ok(r) => self.dispatch(r),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return self.shutdown(),
                }
                continue;
            }
            // Wait for a frame in one-second slices, so commands (a mount STOP, a new exposure) are served within a second while a long exposure runs;
            // the camera only counts as failed when no frame has come for twice the exposure and ten seconds. The slice must stay well above the time a
            // frame takes to come over the cable: the Player One SDK answers "operation failed" when a wait ends in the middle of a transfer (seen with
            // 250 ms on a USB 2 port, where a full frame takes about 200 ms), which is why it is not shorter.
            if self.sim_silent && self.status.camera.as_ref().is_some_and(|c| c.driver == "simulator") {
                match rx.recv_timeout(Duration::from_millis(50)) {
                    Ok(r) => self.dispatch(r),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return self.shutdown(),
                }
                continue;
            }
            let wait = self.capture_wait();
            match self.camera.as_mut().unwrap().capture(wait) {
                Err(Error::Timeout) if self.frame_wait.elapsed() < Duration::from_secs_f64((self.exposure() / 1e6) * 2.0 + 10.0) => {}
                Ok(mut frame) => {
                    self.frame_wait = Instant::now();
                    self.frame_since_open = true;
                    self.empty_opens = 0; // a camera that gives pictures between its drops is reconnected as long as it comes back
                    let was_manual = self.expose_pending;
                    frame.bayer = self.camera.as_ref().and_then(|c| c.bayer());
                    if let Some(c) = self.status.camera.as_mut() {
                        c.bayer = frame.bayer.map(|b| b.name());
                    }
                    self.on_frame(frame);
                    if was_manual {
                        // one picture per trigger: the camera stops exposing until the next one
                        self.expose_pending = false;
                        if let Some(c) = self.camera.as_mut() { c.halt_stream(); }
                        self.publish();
                    }
                }
                Err(e) => self.camera_failed(e),
            }
        }
    }

    /// How long the frame wait may last: a second, shorter (never under 250 ms, see the comment where it is used) while a pad lease runs, so that
    /// a lease that runs out is noticed within a quarter of a second even while a long exposure is waited for.
    fn capture_wait(&self) -> Duration {
        let now = Instant::now();
        match self.pad_lease.iter().flatten().map(|(t, _)| t.saturating_duration_since(now)).min() {
            Some(left) => left.clamp(Duration::from_millis(250), Duration::from_millis(1000)),
            None => Duration::from_millis(1000),
        }
    }

    /// The dead-man lease of a held pad move (issue #446): an axis whose lease ran out without a renewal is stopped like a release (a stop of ours,
    /// confirmed through the stop watch only when the pad moves nothing else), and an event and a notice say so. The flag and the lease are
    /// cleared even when the mount does not take the command: the stop watch then resends it. A lease touches nothing but the pad (a Go to, a
    /// flip, a pulse and a calibration are refused while the pad moves, and have no lease).
    fn step_pad_lease(&mut self) {
        let now = Instant::now();
        for axis_no in 0..2 {
            let Some((deadline, lease_ms)) = self.pad_lease[axis_no] else { continue };
            if now < deadline {
                continue;
            }
            self.pad_lease[axis_no] = None;
            self.pad_speed[axis_no] = 0.0;
            let was_moving = self.pad_axes[axis_no];
            self.pad_axes[axis_no] = false;
            if !was_moving {
                continue;
            }
            // A Go to, a flip, a pulse or a calibration took the mount over since the press: a zero-speed command now would cut into it. The lease only ever stops its own pad move.
            if self.goto.is_some() || self.flip.is_some() || self.pulsing || matches!(self.guide, GuideState::Calibrating(_)) {
                continue;
            }
            let axis = if axis_no == 0 { Axis::Primary } else { Axis::Secondary };
            let sent = Instant::now();
            let error = match self.mount.as_mut() {
                Some(m) => m.slew(axis, SlewSpeed::zero()).err().map(|e| e.to_string()),
                None => Some("no mount connected".into()),
            };
            self.manual_slew_until = Instant::now() + Duration::from_secs(3);
            if !self.pad_axes.iter().any(|a| *a) {
                self.stop_watch.arm(sent, Instant::now());
            }
            let silent_s = ((now.saturating_duration_since(deadline).as_secs_f64() + lease_ms as f64 / 1000.0) * 10.0).round() / 10.0;
            self.event("pad_lease_expired", json!({ "axis": if axis_no == 0 { "primary" } else { "secondary" }, "lease_s": lease_ms as f64 / 1000.0, "silent_s": silent_s, "error": error }));
            self.notice_key("warning", "notice.the_pad_button_was_held_but_the_page", &[]);
            self.publish();
        }
    }

    /// Stamps the heartbeat. A gap of more than the stall threshold since the last stamp means a device call held the engine: the log and the events say how long.
    fn beat(&self) {
        let gap = self.heartbeat.beat();
        if gap >= crate::heartbeat::STALL_AFTER {
            self.heartbeat.recovered();
            log::warn!("the engine turned again after {:.1} s without a turn (a device call held it)", gap.as_secs_f64());
            self.event("engine_stalled", json!({ "seconds": (gap.as_secs_f64() * 10.0).round() / 10.0 }));
        }
    }

    fn shutdown(&mut self) {
        self.touch_plan(true); // the plan stays on file: the next start may carry on from it
        self.abort_job("shutting down");
        self.stop_guiding_quietly();
        self.draining = None; // joins the writer: buffered frames are flushed before exit
        self.mount = None; // drivers stop motion on drop
    }

    fn dispatch(&mut self, r: Request) {
        crate::journal::set_current_request(r.request_id);
        let res = self.handle(r.cmd);
        self.check_link();
        if res.is_ok() {
            self.status.error = None;
        }
        self.publish();
        crate::journal::set_current_request(None);
        let _ = r.reply.send(res);
    }

    /// What the profile says is being imaged: `Some(None)` the Sun, `Some(Some(body))` the Moon or a planet, `None` when nothing is
    /// known (the `other` profile, or the planet profile before any Go to a planet).
    fn target_body(&self) -> Option<Option<skyctl_tracking::bodies::Body>> {
        use skyctl_tracking::bodies::Body;
        match self.status.profile {
            "moon" => Some(Some(Body::Moon)),
            "planet" => self.planet_target.map(Some),
            "other" => None,
            _ => Some(None),
        }
    }

    /// The name a recording gets when none was typed: the target's for the Moon and planets, nothing for the Sun (as it always was).
    fn default_file_name(&self) -> Option<String> {
        match self.status.profile {
            "moon" => Some("Moon".into()),
            "planet" => Some(self.planet_target.map_or("Planet", |b| b.name()).into()),
            _ => None,
        }
    }

    /// The word the engine uses for the thing in the picture where it speaks (errors, notes, the flip's messages).
    fn noun_term(&self) -> String {
        crate::msg::term(match self.status.profile { "moon" => "moon", "planet" => "planet", "other" => "target", _ => "sun" })
    }

    fn noun(&self) -> &'static str {
        match self.status.profile { "moon" => "Moon", "planet" => "planet", "other" => "target", _ => "Sun" }
    }

    /// Right ascension (hours) and declination (degrees) of a target now: the Sun, or a body for the saved site.
    fn target_equatorial(&self, t: Option<Option<skyctl_tracking::bodies::Body>>, unix: f64) -> Option<(f64, f64)> {
        match t? {
            None => Some(skyctl_tracking::solar::sun_equatorial(unix)),
            Some(b) => self.site.map(|st| skyctl_tracking::bodies::equatorial(b, unix, st.latitude, st.longitude)),
        }
    }

    /// The radius to expect: measured from the data if the optics' value turned out wrong, else the optics'.
    fn radius_hint(&self) -> Option<f64> {
        self.measured_radius.or(self.expected_radius)
    }

    /// Tracks the radius measured from partial-disc limb fits that disagree with the optics.
    fn learn_radius(&mut self, sun: Option<&SunLocation>) {
        // a free fit through the edge points of an eclipsed disc (the Sun's limb and the bite's) has the wrong radius: nothing is learned while the Moon
        // is across the Sun
        if self.status.occluder.is_some() { self.radius_samples.clear(); return; }
        match sun {
            Some(s) if s.partial && s.radius_from_optics == Some(false) => {
                self.radius_agree = 0;
                self.radius_samples.push_back(s.radius);
                if self.radius_samples.len() > 30 {
                    self.radius_samples.pop_front();
                }
                if self.radius_samples.len() >= 10 {
                    let mut v: Vec<f64> = self.radius_samples.iter().copied().collect();
                    v.sort_by(|a, b| a.total_cmp(b));
                    self.measured_radius = Some(v[v.len() / 2]);
                }
            }
            Some(s) if s.partial && s.radius_from_optics == Some(true) => {
                // the optics are consistent with the data: nothing to correct, once that has held for a while (one fit that
                // happens to agree must not make a suggestion vanish a few seconds after it appeared)
                self.radius_agree += 1;
                if self.radius_agree >= 20 {
                    self.radius_samples.clear();
                    self.measured_radius = None;
                }
            }
            _ => {}
        }
    }

    fn refresh_optics(&mut self) {
        use chrono::Datelike;
        use skyctl_tracking::solar;
        let day = chrono::Utc::now().ordinal();
        let (pixel, source) = match (self.optics.pixel_size_um, self.camera_pixel_um) {
            (Some(p), _) => (Some(p), Some("manual")),
            (None, Some(p)) => (Some(p), Some("camera")),
            _ => (None, None),
        };
        // a camera that bins itself says so; for one that cannot, the binning typed into the optical setup is all there is
        let bin = self.camera.as_ref().filter(|c| c.binning_modes().len() > 1).map(|c| c.binning()).unwrap_or(self.optics.binning).max(1);
        let effective = self.optics.focal_length_mm.map(|f| f * self.optics.focal_multiplier);
        let scale = effective.zip(pixel).map(|(f, p)| solar::plate_scale_arcsec_per_px(f, p, bin));
        let now_unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        // the radius of what the profile says is imaged, in arcseconds: the Sun's of the day, the Moon's from its distance, a planet's globe
        let target_arcsec = match self.target_body() {
            Some(None) => Some(solar::angular_radius_arcsec(day)),
            Some(Some(b)) => Some(skyctl_tracking::bodies::angular_radius_arcsec(b, now_unix)),
            None => None,
        };
        self.expected_radius = effective.zip(pixel).zip(target_arcsec).map(|((f, p), r)| r / solar::plate_scale_arcsec_per_px(f, p, bin));
        // the effective focal length the picture implies: from the stars' scale when a plate solve measured it (no disc needed, and the better number),
        // else from the size of the disc the tracker measured. 206.265 * pixel (um) / scale (arcsec per sensor pixel) is millimetres.
        let stars = self.measured_scale;
        let eff_suggestion = match (stars, pixel) {
            (Some(s), Some(p)) if s > 0.0 => Some(206.265 * p / s),
            _ => self.measured_radius.zip(pixel).zip(target_arcsec).map(|((r, p), a)| 206.265 * p * bin as f64 * r / a),
        };
        self.status.optics = OpticsStatus {
            focal_length_mm: self.optics.focal_length_mm,
            focal_multiplier: self.optics.focal_multiplier,
            effective_focal_mm: effective,
            pixel_size_override_um: self.optics.pixel_size_um,
            pixel_size_um: pixel,
            pixel_size_source: source,
            binning: bin,
            scale_arcsec_per_px: scale,
            solar_radius_arcsec: solar::angular_radius_arcsec(day),
            expected_radius_px: self.expected_radius,
            measured_radius_px: self.measured_radius,
            target_radius_arcsec: target_arcsec,
            suggested_effective_focal_mm: eff_suggestion,
            suggested_multiplier: eff_suggestion.zip(self.optics.focal_length_mm).map(|(e, f)| e / f),
            measured_source: if eff_suggestion.is_none() { None } else if stars.is_some() { Some("stars") } else { Some("disc") },
            measured_scale_arcsec_px: stars.map(|s| s * bin as f64),
            setup: crate::status::SetupStatus { active: self.setups.active.clone(), modified: self.setups.modified(&self.current_use()) },
        };
    }

    /// Is the Pi's clock synchronised to a time server? (`timedatectl`; None where it cannot be read.) Checked at most
    /// once a minute while it is not known to be synced, and every 10 minutes once it is (each call wakes systemd-timedated
    /// and fills the journal), unless forced.
    fn refresh_ntp(&mut self, force: bool) {
        let every = if self.ntp_sync == Some(true) { Duration::from_secs(600) } else { Duration::from_secs(60) };
        if !force && self.last_ntp_check.elapsed() < every {
            return;
        }
        self.last_ntp_check = Instant::now();
        self.ntp_sync = std::process::Command::new("timedatectl")
            .args(["show", "-p", "NTPSynchronized", "--value"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| match String::from_utf8_lossy(&o.stdout).trim() {
                "yes" => Some(true),
                "no" => Some(false),
                _ => None,
            });
    }

    /// Follows a GoTo: once the mount has slewed and stopped, switch solar tracking on (the point of "Go to Sun").
    fn step_goto(&mut self) {
        let (started, moved, rate, target) = match self.goto.as_mut() {
            Some(g) if g.last_check.elapsed() >= Duration::from_secs(1) => {
                g.last_check = Instant::now();
                (g.started, g.moved, g.rate, g.target)
            }
            _ => return,
        };
        let Some(m) = self.mount.as_mut() else {
            self.goto = None;
            return;
        };
        let Ok(st) = m.state() else { return };
        let moved = moved || st.slewing == Some(true);
        if let Some(g) = self.goto.as_mut() {
            g.moved = moved;
        }
        if started.elapsed() > Duration::from_secs(300) {
            self.goto = None;
            self.status.error = Some(crate::msg::keyed("error.the_goto_did_not_finish_within", &[]));
            return;
        }
        if st.slewing == Some(false) && (moved || started.elapsed() > Duration::from_secs(8)) {
            if self.goto_second_look() {
                self.publish(); // the card on the picture shows the second step
                return;
            }
            let Some(m) = self.mount.as_mut() else { self.goto = None; return };
            self.goto = None;
            let r = m.set_tracking_rate(rate).and_then(|_| m.set_tracking(true));
            match r {
                Ok(()) => {
                    self.mount_tracking = true;
                    self.mount_rate = rate;
                    self.rate_persisted = None; // the record gets the time of now, the same rate or not (#437)
                    log::info!("GoTo {target} finished; tracking is on");
                    self.arm_pointing_prompt();
                }
                Err(e) => self.status.error = Some(crate::msg::keyed("error.the_mount_arrived_but_tracking_could", &[("e", e.to_string())])),
            }
            self.publish();
        }
    }

    /// The mount has stopped after a Go to the Moon or a planet: read where it says it points, work out where the target is *now* (the Moon has moved
    /// on during the slew) and, if the two differ by more than `GOTO_RESIDUAL_ARCSEC`, send the Go to again (at most `GOTO_MAX_RESENDS` times).
    /// Every look is written to the event log, so the mount's own landing error can be read afterwards. Returns true if it was sent again.
    /// It corrects the target's motion and a mount that stopped short; it cannot correct the mount's pointing model, since the same coordinates
    /// give the same landing.
    fn goto_second_look(&mut self) -> bool {
        let Some((body, attempt, target)) = self.goto.as_ref().and_then(|g| g.body.map(|b| (b, g.attempt, g.target))) else { return false };
        let Some(site) = self.site else { return false };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        let (ra, dec) = skyctl_tracking::bodies::equatorial(body, now, site.latitude, site.longitude);
        let Some(m) = self.mount.as_mut() else { return false };
        let Some((mra, mdec)) = m.equatorial().ok().flatten() else { return false };
        let residual = skyctl_tracking::solar::angular_separation_deg(mra, mdec, ra, dec) * 3600.0;
        let resend = residual > GOTO_RESIDUAL_ARCSEC && residual < GOTO_RESIDUAL_LIMIT_ARCSEC && attempt < GOTO_MAX_RESENDS;
        let sent = resend && m.goto_equatorial(ra, dec).is_ok();
        if sent {
            self.mount_tracking = false;
            if let Some(g) = self.goto.as_mut() {
                g.attempt += 1;
                g.to = (ra, dec);
                g.moved = false;
                g.started = Instant::now();
                g.last_check = Instant::now();
            }
        }
        self.event("goto_residual", json!({ "target": target, "attempt": attempt, "residual_arcsec": (residual * 10.0).round() / 10.0, "sent_again": sent, "limit_arcsec": GOTO_RESIDUAL_ARCSEC }));
        sent
    }

    /// Where the mount points and where the Sun is in the picture right now, for the flip to come back to.
    fn snapshot_pre(&mut self, now_unix: f64) -> Result<Value, String> {
        let cam = self.status.camera.as_ref().ok_or("no camera open")?;
        let (w, h) = (cam.width as f64, cam.height as f64);
        let sun = self.status.sun.as_ref().ok_or_else(|| format!("the {} must be in view to record its position", self.noun()))?;
        let (sx, sy, sr) = (sun.pos.x, sun.pos.y, sun.radius);
        let m = self.mount.as_mut().ok_or("no mount connected")?;
        let (ra, dec) = m.equatorial().map_err(s)?.ok_or("this mount does not report where it points, so the position cannot be recorded")?;
        let site = self.site.map(|st| skyctl_tracking::solar::local_sidereal_hours(now_unix, st.longitude));
        // the target's own place in the sky (the keys keep their old names; for the Sun they are the Sun's, as they always were)
        let target = self.target_body();
        let (tra, tdec) = self.target_equatorial(target, now_unix).unwrap_or_else(|| skyctl_tracking::solar::sun_equatorial(now_unix));
        let mut pre = json!({ "unix": now_unix, "ra_hours": ra, "dec_deg": dec, "sun_x": sx, "sun_y": sy, "sun_radius": sr, "frame_w": w, "frame_h": h, "lst_hours": site,
                "sun_ra_hours": tra, "sun_dec_deg": tdec });
        if let Some(Some(b)) = target { pre["target"] = json!(b.id()); }
        Ok(pre)
    }

    fn spec_command(spec: ResumeSpec, suffix: &str) -> Command {
        let more = |n: Option<String>| {
            if suffix.is_empty() { return n; } // carrying on keeps the name as it was (issue #299)
            let base = n.unwrap_or_else(|| "seq".into());
            let base = base.trim_end_matches("-after-flip").trim_end_matches("-resumed").to_string();
            Some(format!("{base}{suffix}"))
        };
        match spec {
            ResumeSpec::Bursts { name, frames, seconds, interval_s, bursts, format, on_full, home_when_done, filter } => Command::CaptureBursts { name: more(name), frames, seconds, interval_s, bursts, format, on_full, home_when_done, filter },
            ResumeSpec::Lanes { name, kind, cycle_interval_s, lanes, cycles, format, on_full, home_when_done } => Command::CaptureLanes { name: more(name), kind, cycle_interval_s, lanes, cycles, format, on_full, home_when_done },
        }
    }

    /// Keeps the mount command log pointed at today's storage folder (it can change at run time).
    /// Tells other programs on this machine (the stacker) whether the recorder is busy and where it writes: `capture.state` next to the
    /// settings file, `{"state":"idle","busy":false,"next_in_s":null,"dir":"...","updated":<unix seconds>}`. `busy` is true while
    /// frames are being recorded or written out; a recording that is waiting for its next burst is not busy and says how long the
    /// gap is. It is rewritten on a change and every 10 s: a file that has not been refreshed for a while means the recorder is not
    /// running (so nothing is recording).
    fn write_state_file(&mut self) {
        let c = &self.status.capture;
        let busy = c.state != "idle" && c.next_in_s.is_none();
        let key = format!("{}/{}", c.state, busy);
        if let Some((last, at)) = &self.state_file {
            if *last == key && at.elapsed() < Duration::from_secs(10) {
                return;
            }
        }
        let path = self.storage.config_file().with_file_name("capture.state");
        let updated = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let body = json!({ "state": c.state, "busy": busy, "next_in_s": c.next_in_s, "dir": self.storage.dir().to_string_lossy(), "updated": updated }).to_string();
        self.alog.replace(path, body);
        self.state_file = Some((key, Instant::now()));
    }

    fn sync_mount_trace(&mut self) {
        self.write_state_file();
        let dir = self.storage.internal_log_dir();
        if self.trace_dir.as_ref() != Some(&dir) {
            skyctl_mount::trace::set_dir(Some(dir.clone()));
            self.trace_dir = Some(dir);
        }
        // keep the always-on logs inside their limit: at start and then once an hour
        if self.last_prune.map_or(true, |t| t.elapsed() > Duration::from_secs(3600)) {
            self.last_prune = Some(Instant::now());
            let today = crate::layout::local_stamp_now().0;
            let n = crate::logs::prune(&self.trace_dir.clone().unwrap_or_default(), crate::logs::MAX_TOTAL_BYTES, crate::logs::MAX_DAYS, &today);
            if n > 0 { log::info!("logs: removed {n} old day folder(s)"); }
        }
    }

    /// After a camera drop: once the camera is back and sending pictures, starts the tracker again, and guiding when it was running (with the
    /// calibration the mount still has), for up to ten minutes. Anything the user does meanwhile (starting tracking, stopping it) cancels this.
    fn step_resume_after_drop(&mut self) {
        let Some(r) = self.resume_after_drop.as_mut() else { return };
        if r.since.elapsed() > Duration::from_secs(600) {
            self.clear_resume();
            self.drop_resume_failed = true;
            self.notice_key("warning", "notice.the_camera_is_back_too_late", &[]);
            return;
        }
        if self.camera.is_none() || self.last_frame.is_none() || r.last_try.elapsed() < Duration::from_secs(2) { return; }
        r.last_try = Instant::now();
        let (mode, radius, guide) = (r.mode, r.radius, r.guide);
        if self.tracker.is_none() {
            if self.handle(Command::StartTracking { mode: mode.to_string(), x: None, y: None, radius }).is_err() { return; }
            self.event("tracking_resumed", json!({ "mode": mode, "after": "camera drop" }));
        }
        if self.lost { return; }
        if let Some(centre) = guide {
            if self.calibration.is_none() || !self.mount_tracking || self.handle(Command::StartGuiding { center: centre }).is_err() { return; }
            self.event("guiding_resumed", json!({ "after": "camera drop" }));
        }
        self.resume_after_drop = None;
        if guide.is_some() {
            self.notice_key("info", "notice.camera_back_tracking_guiding_restarted", &[]);
        } else {
            self.notice_key("info", "notice.camera_back_tracking_restarted", &[]);
        }
        self.publish();
    }

    // ------------------------------------------------------------ persistent sequences (issue #299, ADR 0032)

    fn plan_file(&self) -> PathBuf {
        crate::seqplan::path(self.storage.config_file())
    }

    /// A recording was started (or carried on): keep its plan on the app's own disk, and say where the counter stands.
    fn begin_plan(&mut self, spec: ResumeSpec, total: Option<u32>, lanes_dir: Option<PathBuf>, start: Option<ResumeStart>) {
        self.seq_pending = None;
        let now = unix_now();
        let plan = crate::seqplan::Plan {
            version: crate::seqplan::new_version(),
            spec,
            lanes_dir: lanes_dir.map(|d| d.to_string_lossy().into_owned()),
            burst_no: start.as_ref().map_or(0, |r| r.burst_no),
            bursts_total: total,
            started_unix: start.as_ref().and_then(|r| r.started_unix).unwrap_or(now),
            last_burst_unix: now,
            alive_unix: now,
            resumes: start.map(|r| r.resumes).unwrap_or_default(),
        };
        if let Err(e) = crate::seqplan::save(&self.plan_file(), &plan) {
            log::warn!("{e}");
            self.notice_key("warning", "notice.this_sequence_cannot_be_resumed_by", &[("e", e.to_string())]);
        }
        self.plan_saved = Instant::now();
        self.plan = Some(plan);
    }

    /// A burst started: the counter on file moves on.
    fn plan_burst_started(&mut self, burst_no: u32) {
        let file = self.plan_file();
        let Some(p) = self.plan.as_mut() else { return };
        let now = unix_now();
        p.burst_no = burst_no;
        p.last_burst_unix = now;
        p.alive_unix = now;
        let _ = crate::seqplan::save(&file, p);
        self.plan_saved = Instant::now();
    }

    /// While a plan is recording, says every 30 s that the app is alive (a restart much later does not resume it); `force` writes now.
    fn touch_plan(&mut self, force: bool) {
        if !matches!(self.job, Job::Capture(_)) || (!force && self.plan_saved.elapsed() < Duration::from_secs(30)) { return; }
        let file = self.plan_file();
        let Some(p) = self.plan.as_mut() else { return };
        p.alive_unix = unix_now();
        let _ = crate::seqplan::save(&file, p);
        self.plan_saved = Instant::now();
    }

    /// The plan ends: a stop by the user, the end of the sequence, a cancelled resume. The file goes.
    fn clear_plan(&mut self) {
        self.plan = None;
        crate::seqplan::clear(&self.plan_file());
    }

    /// What the running recording is, and where its numbering carries on, for a pause: the burst that is cut off stays as it is and the next one
    /// is numbered after it. The name does not change. (`gap_s` holds the unix second of the pause until it is resumed.)
    fn continuation(&self) -> Option<(ResumeSpec, ResumeStart)> {
        let Job::Capture(j) = &self.job else { return None };
        let mut spec = self.last_capture.clone()?;
        let single = matches!(&spec, ResumeSpec::Bursts { interval_s: None, .. });
        let burst_no = if single { 0 } else { j.burst_no };
        if !single && j.total_bursts.is_some_and(|t| j.burst_no >= t) {
            // the burst that was cut off was the last one: one more is added, so that something is left to take
            match &mut spec {
                ResumeSpec::Bursts { bursts, .. } => *bursts = Some(j.burst_no + 1),
                ResumeSpec::Lanes { lanes, cycles, .. } => *cycles = Some(j.burst_no / lanes.len().max(1) as u32 + 1),
            }
        }
        let start = ResumeStart { burst_no, lanes_dir: j.lanes.as_ref().map(|l| l.dir.clone()), after: "pause", gap_s: unix_now() as f64, resumes: vec![], started_unix: self.plan.as_ref().map(|p| p.started_unix) };
        Some((spec, start))
    }

    /// The camera dropped while a plan was recording: it waits for the camera to come back and starts again by itself (called before the job is aborted).
    fn seq_after_drop(&mut self) {
        if !matches!(self.job, Job::Capture(_)) { return; }
        let Some(mut plan) = self.plan.clone() else { return };
        if !self.seq_on {
            self.event("sequence_resume_skipped", json!({ "why": "switched off" }));
            self.clear_plan();
            return;
        }
        plan.alive_unix = unix_now(); // the gap is counted from the drop
        let _ = crate::seqplan::save(&self.plan_file(), &plan);
        self.drop_resume_failed = false;
        self.event("sequence_interrupted", json!({ "after": "camera_drop", "burst": plan.burst_no, "of": plan.bursts_total }));
        self.seq_pending = Some(SeqPending { plan, after: "camera_drop", due: None, attempts: 0, waiting: Some("the camera".into()) });
    }

    /// At the first tick after a start: a plan on file was running when the app ended.
    fn load_plan_at_start(&mut self) {
        // settings still given under their old names (before SkyCtl): they work until 0.27, the log says so once at the start, and so does the status bar
        let old_names = skyctl_core::env::legacy_names_used();
        if !old_names.is_empty() {
            self.notice_key("info", "notice.old_environment_names_are_still_used", &[("names", old_names.join(", "))]);
        }
        match crate::seqplan::load(&self.plan_file()) {
            crate::seqplan::Loaded::None => {}
            crate::seqplan::Loaded::Ignored(why) => self.notice_key("warning", "notice.it_was_ignored_no_sequence_was", &[("why", why.to_string())]),
            crate::seqplan::Loaded::Plan(plan) => {
                let what = Self::plan_what(&plan);
                if !self.seq_on {
                    crate::seqplan::clear(&self.plan_file());
                    self.notice_key("info", "notice.was_running_when_the_app_ended", &[("what", what.to_string())]);
                } else if let Some(why) = plan.refusal(unix_now(), self.seq_window_min as u64 * 60) {
                    crate::seqplan::clear(&self.plan_file());
                    self.notice_key("warning", "notice.was_running_when_the_app_ended_2", &[("what", what.to_string()), ("why", why.to_string())]);
                } else {
                    self.event("sequence_interrupted", json!({ "after": "restart", "burst": plan.burst_no, "of": plan.bursts_total }));
                    self.drop_resume_failed = false;
                    self.seq_pending = Some(SeqPending { plan: *plan, after: "restart", due: None, attempts: 0, waiting: Some("the camera".into()) });
                }
            }
        }
    }

    fn plan_what(plan: &crate::seqplan::Plan) -> String {
        let name = match &plan.spec { ResumeSpec::Bursts { name, .. } | ResumeSpec::Lanes { name, .. } => name.clone() };
        match name.filter(|n| !n.is_empty()) {
            Some(n) => format!("The sequence \"{n}\" (burst {})", plan.burst_no),
            None => format!("A sequence (burst {})", plan.burst_no),
        }
    }

    /// A pending resume is dropped for a reason: the plan is cleared and the reason said.
    fn seq_give_up(&mut self, level: &'static str, why: String) {
        let Some(p) = self.seq_pending.take() else { return };
        self.clear_plan();
        crate::seqplan::clear(&self.plan_file());
        self.event("sequence_resume_refused", json!({ "why": why, "after": p.after }));
        self.notice(level, format!("{} was not started again: {why}.", Self::plan_what(&p.plan)));
        self.publish();
    }

    /// The pending resume: waits for the camera (and tracking, by the path it already has), the drive, then a short countdown with a Cancel,
    /// then starts the next burst of the same plan. Nothing here moves the mount.
    fn step_seq_resume(&mut self) {
        if !self.plan_checked {
            self.plan_checked = true;
            self.load_plan_at_start();
        }
        let Some(pending) = self.seq_pending.as_ref() else { return };
        let now_unix = unix_now();
        if !self.seq_on {
            self.seq_pending = None;
            self.clear_plan();
            return;
        }
        if !matches!(self.job, Job::Idle) {
            self.seq_pending = None; // something else was started (a new recording replaces the plan)
            return;
        }
        if let Some(why) = pending.plan.refusal(now_unix, self.seq_window_min as u64 * 60) {
            let level = if pending.plan.resumes_in_hour(now_unix) >= crate::seqplan::MAX_RESUMES_PER_HOUR { "error" } else { "warning" };
            return self.seq_give_up(level, why);
        }
        if self.drop_resume_failed {
            return self.seq_give_up("warning", "tracking did not come back by itself, so the recording was not started on an unheld Sun; start tracking, then the recording".into());
        }
        let waiting: Option<String> = if self.flip.is_some() { Some("the meridian flip".into()) }
            else if self.camera.is_none() || self.last_frame.is_none() || self.status.camera.as_ref().map_or(true, |c| c.width == 0) { Some("the camera".into()) }
            else if self.resume_after_drop.is_some() { Some("tracking".into()) }
            else if self.require_idle().is_err() { Some("the buffer to be written".into()) }
            else { self.storage.ensure_ready().err().map(|e| format!("the drive ({e})")) };
        let pending = self.seq_pending.as_mut().unwrap();
        pending.waiting = waiting.clone();
        if waiting.is_some() {
            pending.due = None;
            if self.last_publish.elapsed() >= Duration::from_millis(500) { self.publish(); }
            return;
        }
        // back-off after a failed try: 0, 5, 20, 65 s on top of the wait
        let extra = Duration::from_secs(if pending.attempts == 0 { 0 } else { 5 * (3u64.pow(pending.attempts) - 1) / 2 });
        let due = *pending.due.get_or_insert_with(|| Instant::now() + self.seq_delay + extra);
        if Instant::now() < due {
            if self.last_publish.elapsed() >= Duration::from_millis(500) { self.publish(); }
            return;
        }
        let (plan, after, attempts) = (pending.plan.clone(), pending.after, pending.attempts);
        let first = plan.next_burst().unwrap_or(1);
        let gap = now_unix.saturating_sub(plan.alive_unix) as f64;
        let mut resumes: Vec<u64> = plan.resumes.iter().copied().filter(|t| now_unix.saturating_sub(*t) < 3600).collect();
        resumes.push(now_unix);
        self.resume_start = Some(ResumeStart {
            burst_no: if plan.is_single() { 0 } else { plan.burst_no },
            lanes_dir: plan.lanes_dir.as_ref().map(PathBuf::from),
            after, gap_s: gap, resumes: resumes.clone(), started_unix: Some(plan.started_unix),
        });
        match self.handle(Command::from_spec(plan.spec.clone())) {
            Ok(_) => {
                self.seq_pending = None;
                self.last_resume = Some(LastResumeStatus { at: now_unix, after, gap_s: gap, burst: first });
                self.event("sequence_resumed", json!({ "after": after, "gap_s": gap, "burst": first, "of": plan.bursts_total, "resumes_in_hour": resumes.len() }));
                self.notice("info", format!("{} was started again after {}: burst {first}{}.", Self::plan_what(&plan), if after == "camera_drop" { "the camera dropped" } else { "the app restarted" }, plan.bursts_total.map(|t| format!(" of {t}")).unwrap_or_default()));
            }
            Err(e) => {
                self.resume_start = None;
                self.event("sequence_resume_failed", json!({ "why": e, "attempt": attempts + 1 }));
                if attempts + 1 >= 4 {
                    self.seq_give_up("error", format!("it could not be started after {} tries ({e})", attempts + 1));
                } else if let Some(p) = self.seq_pending.as_mut() {
                    p.attempts += 1;
                    p.due = None;
                }
            }
        }
        self.publish();
    }

    fn publish_plan_status(&mut self) {
        let now = unix_now();
        let now_i = Instant::now();
        let plan = self.plan.as_ref().or(self.seq_pending.as_ref().map(|p| &p.plan));
        let status_plan = plan.map(|p| PlanStatus {
            kind: match &p.spec { ResumeSpec::Bursts { .. } => "bursts", ResumeSpec::Lanes { .. } => "lanes" },
            name: match &p.spec { ResumeSpec::Bursts { name, .. } | ResumeSpec::Lanes { name, .. } => name.clone() },
            burst: p.burst_no,
            bursts_total: p.bursts_total,
        });
        let resumes = plan.map_or(0, |p| p.resumes_in_hour(now)) as u32;
        let pending = self.seq_pending.as_ref().map(|p| ResumePendingStatus {
            after: p.after,
            in_s: p.due.filter(|_| p.waiting.is_none()).map(|d| d.saturating_duration_since(now_i).as_secs_f64()),
            waiting_for: p.waiting.clone(),
            burst: p.plan.next_burst().unwrap_or(1),
            bursts_total: p.plan.bursts_total,
            attempts: p.attempts,
        });
        // a dark or flat run's own progress, structured (the `phase` string stays English text for the log)
        let calibration = match &self.job {
            Job::Flats(f) => Some(CalibrationProgress { kind: "flat", done: self.status.capture.done, total: f.frames, state: if matches!(f.phase, FlatPhase::Adjust { .. }) { "finding_exposure" } else { "taking" } }),
            Job::Darks(d) => Some(CalibrationProgress { kind: if d.flat_for.is_some() { "flat_dark" } else { "dark" }, done: d.acc.count(), total: d.frames, state: "taking" }),
            _ => None,
        };
        let c = &mut self.status.capture;
        c.calibration = calibration;
        c.plan = status_plan;
        c.resumes = resumes;
        c.resume_pending = pending;
        c.last_resume = self.last_resume.clone();
        c.auto_resume = AutoResumeStatus { enabled: self.seq_on, window_min: self.seq_window_min };
    }

    /// Starts the paused recording again once the automatic flip is done.
    fn step_resume(&mut self) {
        let Some(at) = self.resume_at else { return };
        if Instant::now() < at || self.flip.is_some() || self.require_idle().is_err() {
            return;
        }
        self.resume_at = None;
        let Some((spec, start)) = self.resume_after_flip.take() else { return };
        self.resume_start = Some(ResumeStart { burst_no: start.burst_no, lanes_dir: start.lanes_dir.clone(), after: "flip", gap_s: (unix_now() as f64 - start.gap_s).max(0.0), resumes: vec![], started_unix: None });
        let cmd = Self::spec_command(spec, "");
        match self.handle(cmd) {
            Ok(_) => self.event("capture_resumed", json!({ "after": "meridian flip" })),
            Err(e) => {
                self.resume_start = None;
                self.status.error = Some(crate::msg::keyed("error.could_not_resume_the_recording_after", &[("e", e.to_string())]));
            }
        }
        self.publish();
    }

    /// Unattended flip: shortly before the meridian record the pointing and the Sun's place, after it (or as soon as the
    /// mount stops tracking by itself) stop the capture, send the mount to the recorded position and re-centre.
    fn step_auto_flip(&mut self) {
        if !self.auto_flip.enabled || self.last_auto_check.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.last_auto_check = Instant::now();
        // The MOUNT's own hour angle decides (a Sun larger than the frame is framed by its limb, so the mount can point minutes away from the Sun's
        // centre, and it is the mount that stops tracking and flips at its meridian); the Sun's, when the mount does not say where it points.
        // (a mount that has not been read yet is waited for: the position cannot be recorded without it either)
        if self.mount_pointing.is_none() { return; }
        let Some(mins) = self.mount_meridian().map(|v| v.1).or_else(|| self.status.flip_target.as_ref().map(|k| k.minutes_to_meridian)) else { return };
        if self.flip.is_some() {
            self.flip_started_at = Some(self.flip_started_at.unwrap_or_else(Instant::now));
        }
        // while the mount turns over and for 10 minutes after, its hour angle is not trusted to say that a new crossing is coming or that the
        // flip is late (the retries of a flip that did not turn the mount over are not affected)
        let just_flipped = self.flip.is_some() || self.flip_started_at.is_some_and(|t| t.elapsed() < Duration::from_secs(600));
        if mins > self.auto_flip.record_min + 30.0 && !just_flipped {
            self.auto_done = false; // a new crossing is coming
            self.auto_late = false;
            self.auto_pre = None;
            self.auto_attempts = 0;
            self.auto_not_before = None;
            return;
        }
        if self.auto_not_before.is_some_and(|t| Instant::now() < t) {
            return; // waiting to try again after a flip that did not turn the mount over
        }
        // Switched on after the moment to flip, with no position recorded before it: the mount cannot be told which side of the pier it is on
        // (the same sky position reads the same either way), so a flip now could turn a mount that is already flipped back again.
        if self.auto_pre.is_none() && mins < -self.auto_flip.flip_min && !self.auto_late && !self.auto_done && !just_flipped {
            self.auto_late = true;
            self.event("auto_flip_late", json!({ "minutes_to_meridian": mins, "flip_min": self.auto_flip.flip_min }));
            log::info!("auto flip: switched on {:.0} min after the meridian with nothing recorded: no flip this crossing", -mins);
        }
        if self.auto_late || self.auto_done || self.mount.is_none() || self.flip.is_some() || self.goto.is_some() || mins < -90.0 {
            return;
        }
        let now_unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        if self.auto_pre.is_none() && mins <= self.auto_flip.record_min && self.mount_tracking && self.status.sun.is_some() {
            match self.snapshot_pre(now_unix) {
                Ok(pre) => {
                    log::info!("auto flip: recorded the position {mins:.1} min before the meridian");
                    self.event("auto_flip_recorded", json!({ "minutes_to_meridian": mins, "pre": pre }));
                    self.auto_pre = Some(pre);
                }
                Err(e) => {
                    // say so (once in a while): this failing silently is what left the first real flip without a recorded position
                    if self.last_auto_warn.map_or(true, |t| t.elapsed() > Duration::from_secs(30)) {
                        self.last_auto_warn = Some(Instant::now());
                        log::warn!("auto flip: cannot record the position: {e}");
                        self.event("auto_flip_record_failed", json!({ "why": e, "minutes_to_meridian": mins }));
                        self.status.error = Some(crate::msg::keyed("error.automatic_meridian_flip_cannot_record_the", &[("e", e.to_string())]));
                    }
                }
            }
        }
        let stopped_by_mount = mins <= 0.0 && !self.mount_tracking && self.auto_pre.is_some();
        if !(mins <= -self.auto_flip.flip_min || stopped_by_mount) {
            return;
        }
        if !matches!(self.job, Job::Idle) {
            // pause the recording: it starts again by itself once the flip is done
            if matches!(self.job, Job::Capture(_)) && self.resume_after_flip.is_none() {
                // the burst that is cut off stays as it is, the numbering carries on after it and the name does not change (no "-after-flip")
                if let Some((spec, mut start)) = self.continuation() {
                    start.after = "flip";
                    self.resume_after_flip = Some((spec, start));
                }
            }
            self.abort_job("paused for the automatic meridian flip");
        }
        if self.require_idle().is_err() {
            return; // still writing the buffered frames: try again next second
        }
        let restore = self.auto_pre.is_some();
        if let Some(pre) = self.auto_pre.clone() {
            self.last_flip = Some(json!({ "pre": pre }));
        }
        self.flip_auto = true;
        self.flip_started_at = Some(Instant::now());
        self.auto_attempts += 1;
        let attempt = self.auto_attempts;
        match self.handle(Command::StartFlip { record_only: false, restore }) {
            Ok(_) => {
                log::info!("auto flip: started {mins:.1} min past the mount's meridian (try {attempt})");
                self.event("auto_flip_started", json!({ "mount_minutes_to_meridian": mins, "attempt": attempt }));
            }
            Err(e) => self.status.error = Some(crate::msg::keyed("error.automatic_meridian_flip", &[("e", e.to_string())])),
        }
        self.flip_auto = false;
        self.auto_done = true;
        self.publish();
    }

    /// The mount's own hour angle (hours) and minutes to its meridian from its last reading of where it points, when that is recent.
    fn mount_meridian(&self) -> Option<(f64, f64)> {
        let ((ra, _), at) = self.mount_pointing?;
        let st = self.site?;
        if at.elapsed() > Duration::from_secs(60) { return None; }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        Some(skyctl_tracking::flip::meridian_timing(ra, skyctl_tracking::solar::local_sidereal_hours(now, st.longitude)))
    }

    /// The target is measured in the picture right now (not predicted from an old measurement, not lost, not a dark frame).
    fn target_in_view(&self) -> bool {
        self.status.sun.is_some() && !self.sun_held && !self.lost && !self.dark_now
    }

    fn cancel_flip(&mut self, why: &str) {
        self.resume_after_flip = None;
        self.resume_at = None;
        if self.flip.take().is_some() {
            self.status.flip = None;
            if let Some(l) = self.last_flip.as_mut() {
                l["result"] = json!(format!("cancelled: {why}"));
            }
        }
    }

    /// The flip whose turn-over a recording made now should undo (issue #81), while its option is on.
    fn recording_flip_rotation(&self) -> Option<FlipRotation> {
        if self.flip_rotate_recordings { self.flip_rotation } else { None }
    }

    /// A turned burst that dropped frames (issue #81, ADR 0048): say so. Turning every frame costs processing time
    /// on top of saving it, so on a big sensor it can lower the frame rate; whether it caused these drops cannot be
    /// told from the drop count alone, and the notice does not claim it did — it says the drops happened while the
    /// turning was on, which is what the user needs to decide whether to switch it off.
    fn note_turned_drops(&mut self, rotate180: bool, dropped: u64, burst_no: u32) {
        if rotate180 && dropped > 0 {
            self.event("flip_rotation_dropped_frames", json!({ "burst": burst_no, "dropped_frames": dropped }));
            self.notice_key("warning", "notice.burst_was_turned_over_after_the", &[("burst_no", burst_no.to_string()), ("dropped", dropped.to_string())]);
        }
    }

    fn finish_flip(&mut self, result: String, post_error_px: Option<f64>) {
        let mut retry = false;
        let mut gave_up = false;
        let dec_pier = self.mount.as_ref().is_some_and(|m| m.dec_guide_follows_pier());
        if let Some(f) = self.flip.take() {
            let total = f.started.elapsed().as_secs_f64();
            let turned = f.turned.or(f.centre.map(|c| (c.1, "the picture")));
            // The image turned with the mount: so did the long-term drift, the mask and the guiding calibration. The guider of this flip held a turned
            // copy; the stored one is turned here unless a recalibration during the flip replaced it.
            let mut cal_txt = "the guiding calibration is unchanged".to_string();
            if turned.is_some_and(|t| t.0) {
                self.sun_model.flipped();
                self.occluder.flipped();
                if self.cal_generation != f.cal_gen0 {
                    cal_txt = "the guiding calibration was measured again".into();
                } else if let Some(c) = self.calibration.and_then(|c| skyctl_tracking::flip::flipped_calibration(&c, dec_pier)) {
                    self.calibration = Some(c);
                    self.cal_restored_from = None;
                    self.cal_side = Some(if f.mount_ha_h.unwrap_or(0.0) > 0.0 { crate::calstore::Side::West } else { crate::calstore::Side::East });
                    cal_txt = if dec_pier { "the guiding calibration was turned over (the right ascension direction reversed; this mount's declination command already follows the pier)" } else { "the guiding calibration was turned over (both directions reversed)" }.into();
                    // saved over the file with the side the mount is on now: the flip is only ever started past the meridian to turn over, so after
                    // it the mount is on the west side (before it, east); a restart then finds this one and not the pre-flip one (issue #304)
                    if let Some(ctx) = self.cal_context() {
                        let side = if f.mount_ha_h.unwrap_or(0.0) > 0.0 { crate::calstore::Side::West } else { crate::calstore::Side::East };
                        if let Err(e) = crate::calstore::save(self.storage.config_file(), &ctx, &c, chrono::Utc::now().timestamp(), Some(side)) { log::warn!("the turned-over guiding calibration was not saved: {e}"); }
                        self.cal_restore_tried = Some(ctx);
                    }
                } else {
                    cal_txt = "there is no guiding calibration: calibrate before guiding".into();
                }
            }
            let turned_txt = match turned {
                Some((true, "the picture")) => "the mount turned over (the picture rotated 180 degrees)",
                Some((true, _)) => "the mount turned over (assumed: it was past its meridian, and the picture could not be checked)",
                Some((false, _)) => "the mount did NOT turn over",
                None => "whether the mount turned over is not known",
            };
            let summary = format!("{turned_txt}; {cal_txt}");
            let flags_after = self.mount.as_ref().and_then(|m| m.raw_flags());
            let attempt = if f.auto { self.auto_attempts.max(1) } else { 1 };
            let finished_unix = chrono::Utc::now().timestamp();
            // Issue #81: a flip that turned the mount over toggles whether what is recorded next is turned back
            // 180 degrees, so a session keeps one orientation. The options gate the turning, not the toggle: a
            // second turned-over flip puts the raw picture back as it was, rotation or not.
            if turned.is_some_and(|t| t.0) {
                self.flip_rotation = match self.flip_rotation {
                    Some(_) => None,
                    None => Some(FlipRotation { flip_unix: finished_unix, turned_over_from: turned.unwrap().1 }),
                };
            }
            // Where the object was framed before the flip, in picture coordinates: the mirror of the recorded place when the mount turned over
            // (the picture turned half a turn), else the same place. The page draws a ring there when the flip gave up.
            let framing = {
                let g = |k: &str| f.pre.get(k).and_then(|v| v.as_f64());
                match (g("sun_x"), g("sun_y"), g("frame_w"), g("frame_h")) {
                    (Some(x), Some(y), Some(w), Some(h)) => {
                        let over = turned.is_some_and(|t| t.0);
                        let (fx, fy) = match f.centre { Some((c, _)) => c, None if over => { let p = skyctl_tracking::flip::flipped_position(Vec2::new(x, y), w, h); (p.x, p.y) } None => (x, y) };
                        json!({ "x": fx, "y": fy, "frame_w": w, "frame_h": h, "turned_over": over })
                    }
                    _ => Value::Null,
                }
            };
            let rec = json!({ "finished_unix": finished_unix, "pre": f.pre, "slew_s": f.slew_s, "total_s": total, "image_turned_over": f.centre.map(|c| c.1), "turned_over": turned.map(|t| t.0), "turned_over_from": turned.map(|t| t.1),
                "flip_rotation": self.flip_rotation.map(|r| r.sidecar()),
                "calibration": cal_txt, "summary": summary, "target_px": f.centre.map(|c| c.0), "post_error_px": post_error_px, "result": result,
                "ended_in": f.phase, "framing": framing, "mount_flags_before": f.flags_before, "mount_flags_after": flags_after, "mount_hour_angle_h": f.mount_ha_h, "attempt": attempt, "search": f.searched });
            let _ = crate::config::set(self.storage.config_file(), "last_flip", rec.clone());
            self.event("flip_done", rec.clone());
            // the chip that asks the owner to centre the object is the LAST resort: a flip that centred it by itself ("done") is learned from
            // automatically within seconds, so the chip is only for a flip that did not
            if !result.starts_with("done") { self.arm_pointing_prompt(); }
            self.last_flip = Some(rec);
            self.flip_summary = Some(summary.clone());
            if f.auto && turned.is_some_and(|t| !t.0) {
                if self.auto_attempts < FLIP_ATTEMPTS {
                    retry = true;
                    self.auto_done = false;
                    self.auto_not_before = Some(Instant::now() + Duration::from_secs(FLIP_RETRY_S));
                    self.notice_key("warning", "notice.meridian_flip_retry", &[("try", self.auto_attempts.to_string()), ("tries", FLIP_ATTEMPTS.to_string()), ("minutes", (FLIP_RETRY_S / 60).to_string())]);
                } else {
                    gave_up = true;
                    self.notice_key("error", "notice.the_meridian_flip_did_not_turn", &[("FLIP_ATTEMPTS", FLIP_ATTEMPTS.to_string())]);
                }
            } else if result.starts_with("done") {
                self.notice_key("info", "notice.meridian_flip_done", &[("summary", summary.to_string())]);
            } else {
                self.notice_key("warning", "notice.meridian_flip_afterwards", &[("result", result.to_string()), ("summary", summary.to_string())]);
            }
        }
        self.status.flip = None;
        if retry { return; } // the recording stays paused until the flip works
        if self.resume_after_flip.is_some() {
            if !gave_up && self.last_flip.as_ref().and_then(|l| l.get("result")).and_then(|r| r.as_str()).is_some_and(|r| r.starts_with("done")) {
                self.resume_at = Some(Instant::now() + Duration::from_secs(5)); // let the mount and guiding settle first
            } else {
                self.resume_after_flip = None;
                self.status.error = Some(crate::msg::keyed("error.the_meridian_flip_did_not_finish", &[("noun", self.noun_term())]));
            }
        }
    }

    /// Follows a flip assist: slew, solar tracking back on, then centre the Sun at its pre-flip place.
    fn step_flip(&mut self) {
        let dec_pier = self.mount.as_ref().is_some_and(|m| m.dec_guide_follows_pier());
        let noun = self.noun();
        let gp = self.effective_guide_params();
        let in_view = self.target_in_view();
        let region = self.region_geometry();
        let Some(f) = self.flip.as_mut() else { return };
        if f.last_check.elapsed() < Duration::from_secs(1) {
            return;
        }
        f.last_check = Instant::now();
        let elapsed = f.started.elapsed();
        let detail = f.search.as_ref().map(|q| format!("step {} of {}", q.i.map_or(0, |i| i + 1), q.steps.len())).unwrap_or_default();
        let search = f.search.as_ref().map(|q| {
            let r = |v: f64| (v * 1000.0).round() / 1000.0;
            FlipSearchStatus {
                look: q.i.map_or(0, |i| i as u32 + 1), of: q.steps.len() as u32,
                step_deg: crate::pointing::SEARCH_STEP_DEG, radius_deg: crate::pointing::SEARCH_RADIUS_DEG,
                radius_deg_now: q.i.and_then(|i| q.steps.get(i)).map(|p| r((p.0 * p.0 + p.1 * p.1).sqrt())),
                offsets: q.steps.iter().map(|p| [r(p.0), r(p.1)]).collect(),
            }
        });
        self.status.flip = Some(FlipStatus { phase: f.phase, elapsed_s: elapsed.as_secs_f64(), detail, auto: f.auto, guiding_was_on: f.was_guiding, search });
        if elapsed > Duration::from_secs(1500) {
            self.finish_flip("gave up after 25 minutes".into(), None);
            self.status.error = Some(crate::msg::keyed("error.meridian_flip_assist_timed_out", &[]));
            return;
        }
        match f.phase {
            "slewing" => {
                let Some(m) = self.mount.as_mut() else { return self.finish_flip("the mount disconnected".into(), None) };
                let Ok(st) = m.state() else { return };
                f.moved = f.moved || st.slewing == Some(true);
                if st.slewing == Some(false) && (f.moved || elapsed > Duration::from_secs(8)) {
                    f.slew_s = Some(elapsed.as_secs_f64());
                    f.slew_done_at = Some(Instant::now());
                    let rate = f.rate;
                    let r = m.set_tracking_rate(rate).and_then(|_| m.set_tracking(true));
                    match r {
                        Ok(()) => {
                            self.mount_tracking = true;
                            self.mount_rate = rate;
                            self.rate_persisted = None; // the record gets the time of now, the same rate or not (#437)
                        }
                        Err(e) => self.status.error = Some(format!("flip: arrived, but {} tracking could not be switched on: {e}", rate_word(rate))),
                    }
                    f.phase = "settling";
                }
            }
            "settling" => {
                // let the mount and the image settle, then look for the Sun
                if f.slew_done_at.is_some_and(|t| t.elapsed() >= Duration::from_secs(6)) {
                    let (w, h) = (self.status.camera.as_ref().map(|c| c.width as f64).unwrap_or(0.0), self.status.camera.as_ref().map(|c| c.height as f64).unwrap_or(0.0));
                    let g = |k: &str| f.pre.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let before = Vec2::new(g("sun_x"), g("sun_y"));
                    if !in_view {
                        // Never act on the model's position from before the slew: it is frozen where the Sun was. If the picture shows nothing
                        // (the pointing is off by more than the field, a dark frame, cloud), stop waiting and say so.
                        let since = *f.not_in_view_since.get_or_insert_with(Instant::now);
                        if f.searched.is_none() && since.elapsed() >= Duration::from_secs(FLIP_SEARCH_AFTER_S) {
                            let steps = crate::pointing::search_offsets(crate::pointing::SEARCH_STEP_DEG, crate::pointing::SEARCH_RADIUS_DEG);
                            let n = steps.len();
                            f.searched = Some(json!({ "looks": 0, "of": n, "found": null }));
                            f.search = Some(FlipSearch { steps, i: None, slewing: false, moved: false, since: Instant::now(), seen_since: None, state_errors: 0, started: Instant::now(), dark_since: None, giving_up: None });
                            f.phase = "searching";
                            let sent = f.sent;
                            self.event("flip_search_started", json!({ "looks": n, "sent": sent }));
                        } else if since.elapsed() >= Duration::from_secs(FLIP_NOT_IN_VIEW_S) && (f.searched.is_some() || self.dark_now) {
                            f.turned = Some((skyctl_tracking::flip::expect_turn_over(f.mount_ha_h.unwrap_or(0.0)), "assumed"));
                            self.finish_flip(format!("the {} is not in view after the flip: put it back in its framing by hand, then press Hold position (the recording was not resumed)", noun), None);
                        }
                    } else if let Some(sun) = self.status.sun.as_ref() {
                        f.not_in_view_since = None;
                        if (w - g("frame_w")).abs() > 1.0 || (h - g("frame_h")).abs() > 1.0 {
                            self.finish_flip("the frame size changed since the position was recorded".into(), None);
                        } else {
                            // the optics turn the picture about the middle of the SENSOR: with a region of interest that is not centred the Sun lands
                            // elsewhere than the region's mirror, and that is what it is judged against
                            let region = region.unwrap_or_else(|| skyctl_tracking::flip::RegionGeometry::whole_frame(w, h));
                            let (target, rotated) = skyctl_tracking::flip::choose_target_in_region(before, sun.pos, w, h, &region);
                            let cal = self.calibration.and_then(|c| if rotated { skyctl_tracking::flip::flipped_calibration(&c, dec_pier) } else { Some(c) });
                            f.centre = Some(((target.x, target.y), rotated));
                            f.turned = Some((rotated, "the picture"));
                            match cal {
                                None => self.finish_flip(format!("the mount {} but there is no guiding calibration: frame the {} by hand and calibrate", if rotated { "turned over" } else { "did not turn over" }, noun), None),
                                Some(cal) => {
                                    self.status.guiding.target = Some((target.x, target.y));
                                    self.guide = GuideState::Guiding(Guider::new(target, cal, gp));
                                    self.drift_model.clear();
                                    self.dead = None;
                                    f.phase = "centring";
                                }
                            }
                        }
                    }
                }
            }
            "searching" => {
                // ADR 0047, point 6: the target is not where the flip sent the mount. Look round that place, nearest first, a short slew and a few seconds
                // at each step, until the tracker finds it. STOP ends it (it ends the flip), and so does a mount that stops answering, a limit (the whole search, or
                // the picture dark for too long: `FLIP_SEARCH_TOTAL_S`, `FLIP_SEARCH_DARK_S`) or the radius being used up. A dark picture alone does not stop it.
                let Some(mut fs) = f.search.take() else { return self.finish_flip("the search lost its state".into(), None) };
                let sent = f.sent;
                let rate = f.rate;
                let n = fs.steps.len();
                // A dark picture does not stop the search (it is the usual picture when the target is out of the frame); only a limit does: the whole
                // search past `flip_search_limits.0`, or the picture dark without a break past `.1` (cloud). Then the mount goes back to the aim and stays there.
                if self.dark_now { fs.dark_since.get_or_insert_with(Instant::now); } else { fs.dark_since = None; }
                let (total_limit, dark_limit) = self.flip_search_limits;
                let span = |d: Duration| if d.as_secs() >= 120 { format!("{} minutes", d.as_secs() / 60) } else { format!("{} seconds", d.as_secs()) };
                let why = if fs.giving_up.is_some() { None } else if fs.started.elapsed() >= total_limit { Some(("total", format!("the search for the {noun} took longer than {}", span(total_limit)))) }
                    else if fs.dark_since.is_some_and(|t| t.elapsed() >= dark_limit) { Some(("dark", format!("the picture stayed dark for {} during the search for the {noun} (cloud?)", span(dark_limit)))) }
                    else { None };
                if let Some((kind, txt)) = why {
                    f.turned = Some((skyctl_tracking::flip::expect_turn_over(f.mount_ha_h.unwrap_or(0.0)), "assumed"));
                    let looks = fs.i.map_or(0, |i| i + 1);
                    let elapsed_s = fs.started.elapsed().as_secs_f64();
                    fs.giving_up = Some(format!("{txt}: the search stopped and the mount was sent back to where the flip aimed it ({looks} of {n} looks made); put it back in its framing by hand, then press Hold position (the recording was not resumed)"));
                    let Some(m) = self.mount.as_mut() else { return self.finish_flip("the mount disconnected during the search".into(), None) };
                    if let Err(e) = m.goto_equatorial(sent.0, sent.1) { log::warn!("the flip's search could not send the mount back to the aim: {e}"); }
                    self.mount_tracking = false;
                    fs.moved = false;
                    fs.since = Instant::now();
                    fs.state_errors = 0;
                    f.search = Some(fs);
                    self.event("flip_search_gave_up", json!({ "why": kind, "looks": looks, "of": n, "elapsed_s": elapsed_s }));
                    return;
                }
                if let Some(res) = fs.giving_up.clone() {
                    // back to the aim: wait for the slew to end (the mount holds there), switch tracking on again, then finish
                    let Some(m) = self.mount.as_mut() else { return self.finish_flip(res, None) };
                    match m.state() {
                        Err(_) => {
                            fs.state_errors += 1;
                            if fs.state_errors > 10 { return self.finish_flip(res, None); }
                        }
                        Ok(st) => {
                            fs.state_errors = 0;
                            fs.moved = fs.moved || st.slewing == Some(true);
                            if st.slewing == Some(false) && (fs.moved || fs.since.elapsed() > Duration::from_secs(8)) {
                                if m.set_tracking_rate(rate).and_then(|_| m.set_tracking(true)).is_ok() { self.mount_tracking = true; self.mount_rate = rate; self.rate_persisted = None; }
                                return self.finish_flip(res, None);
                            }
                        }
                    }
                    f.search = Some(fs);
                    return;
                }
                let Some(m) = self.mount.as_mut() else { return self.finish_flip("the mount disconnected during the search".into(), None) };
                let at = |i: usize| crate::pointing::apply(sent, fs.steps[i].0, fs.steps[i].1);
                match fs.i {
                    None => {
                        // the first look
                        let (ra, dec) = at(0);
                        if let Err(e) = m.goto_equatorial(ra, dec) {
                            f.turned = Some((skyctl_tracking::flip::expect_turn_over(f.mount_ha_h.unwrap_or(0.0)), "assumed"));
                            return self.finish_flip(format!("the search for the {noun} could not move the mount: {e}; put it back in its framing by hand, then press Hold position (the recording was not resumed)"), None);
                        }
                        self.mount_tracking = false;
                        fs.i = Some(0);
                        fs.slewing = true;
                        fs.moved = false;
                        fs.since = Instant::now();
                    }
                    Some(i) if fs.slewing => match m.state() {
                        Err(_) => {
                            fs.state_errors += 1;
                            if fs.state_errors > 10 {
                                f.turned = Some((skyctl_tracking::flip::expect_turn_over(f.mount_ha_h.unwrap_or(0.0)), "assumed"));
                                return self.finish_flip(format!("the mount stopped answering during the search for the {noun}; put it back in its framing by hand, then press Hold position"), None);
                            }
                        }
                        Ok(st) => {
                            fs.state_errors = 0;
                            fs.moved = fs.moved || st.slewing == Some(true);
                            if st.slewing == Some(false) && (fs.moved || fs.since.elapsed() > Duration::from_secs(8)) {
                                let r = m.set_tracking_rate(rate).and_then(|_| m.set_tracking(true));
                                if r.is_ok() { self.mount_tracking = true; self.mount_rate = rate; self.rate_persisted = None; }
                                fs.slewing = false;
                                fs.since = Instant::now();
                                fs.seen_since = None;
                                let _ = i;
                            }
                        }
                    },
                    Some(i) => {
                        // waiting at a step: found when the tracker holds the target for a moment, else on to the next step
                        if in_view {
                            let t = *fs.seen_since.get_or_insert_with(Instant::now);
                            if t.elapsed() >= Duration::from_secs(FLIP_SEARCH_CONFIRM_S) {
                                let (dra, ddec) = fs.steps[i];
                                f.searched = Some(json!({ "looks": i + 1, "of": n, "found": { "dra_deg": dra, "ddec_deg": ddec } }));
                                f.not_in_view_since = None;
                                f.phase = "settling";
                                f.slew_done_at = Some(Instant::now() - Duration::from_secs(6)); // already settled
                                self.event("flip_search_found", json!({ "look": i + 1, "of": n, "dra_deg": dra, "ddec_deg": ddec }));
                                return;
                            }
                        } else {
                            fs.seen_since = None;
                            if fs.since.elapsed() >= Duration::from_secs(FLIP_SEARCH_WAIT_S) {
                                if i + 1 >= n {
                                    f.searched = Some(json!({ "looks": n, "of": n, "found": null }));
                                    f.turned = Some((skyctl_tracking::flip::expect_turn_over(f.mount_ha_h.unwrap_or(0.0)), "assumed"));
                                    let _ = m.goto_equatorial(sent.0, sent.1);
                                    self.event("flip_search_exhausted", json!({ "looks": n, "radius_deg": crate::pointing::SEARCH_RADIUS_DEG }));
                                    return self.finish_flip(format!("the {noun} was not found within {:.1} degrees of where the flip aimed ({n} looks); the mount was sent back to the aim: put it back in its framing by hand, then press Hold position (the recording was not resumed)", crate::pointing::SEARCH_RADIUS_DEG), None);
                                }
                                let (ra, dec) = at(i + 1);
                                if let Err(e) = m.goto_equatorial(ra, dec) {
                                    f.turned = Some((skyctl_tracking::flip::expect_turn_over(f.mount_ha_h.unwrap_or(0.0)), "assumed"));
                                    return self.finish_flip(format!("the search for the {noun} could not move the mount: {e}; put it back in its framing by hand, then press Hold position (the recording was not resumed)"), None);
                                }
                                self.mount_tracking = false;
                                fs.i = Some(i + 1);
                                fs.slewing = true;
                                fs.moved = false;
                                fs.since = Instant::now();
                            }
                        }
                    }
                }
                if let Some(i) = fs.i { f.searched = Some(json!({ "looks": i + 1, "of": n, "found": null })); }
                f.search = Some(fs);
            }
            "recalibrating" => {
                // the flip may have swapped the axes: measure them again, then go back to the target
                match &self.guide {
                    GuideState::Calibrating(_) => {}
                    _ if self.cal_generation != f.cal_gen => {
                        let (Some(cal), Some((t, _))) = (self.calibration, f.centre) else { return self.finish_flip("recalibrated, but the target is unknown".into(), None) };
                        let target = Vec2::new(t.0, t.1);
                        self.status.guiding.target = Some(t);
                        self.guide = GuideState::Guiding(Guider::new(target, cal, gp));
                        self.drift_model.clear();
                        self.dead = None;
                        f.good_since = None;
                        f.phase = "re-centring";
                    }
                    _ => {
                        self.status.error = Some(crate::msg::keyed("error.flip_recalibration_failed_guiding_is_off", &[]));
                        self.finish_flip(format!("the {} is back at its place but the recalibration failed, so guiding is off", self.noun()), None);
                    }
                }
            }
            phase => {
                // centring / re-centring: done when the averaged error stays small for a few seconds
                let small = self.status.guiding.error_px.is_some_and(|e| e < (self.guide_params.deadband_px * 2.0).max(4.0));
                if !matches!(self.guide, GuideState::Guiding(_)) {
                    return self.finish_flip("guiding stopped during centring".into(), self.status.guiding.error_px);
                }
                if in_view {
                    f.not_in_view_since = None;
                } else if f.not_in_view_since.get_or_insert_with(Instant::now).elapsed() >= Duration::from_secs(FLIP_NOT_IN_VIEW_S) {
                    // the Sun was seen after the slew and has gone (cloud, a dark frame): do not guide on the model's memory of it
                    self.stop_guiding_quietly();
                    return self.finish_flip(format!("the {} is not in view any more: put it back in its framing by hand, then press Hold position (the recording was not resumed)", noun), None);
                }
                if small {
                    let t = *f.good_since.get_or_insert_with(Instant::now);
                    if t.elapsed() >= Duration::from_secs(4) {
                        let turned = f.centre.map(|c| c.1).unwrap_or(false);
                        let err = self.status.guiding.error_px;
                        if phase == "centring" && f.was_guiding {
                            f.cal_gen = self.cal_generation;
                            f.phase = "recalibrating";
                            self.status.guiding.error_px = None;
                            self.begin_calibration();
                            return;
                        }
                        let tail = if f.was_guiding { ", recalibrated and guiding" } else { " and held" };
                        self.finish_flip(format!("done: the image {}, the {} is back at its place{tail}", if turned { "turned over (rotated 180 degrees)" } else { "did not turn over" }, noun), err);
                    }
                } else {
                    f.good_since = None;
                    if elapsed > Duration::from_secs(900) {
                        let e = self.status.guiding.error_px;
                        self.finish_flip(format!("could not bring the {} back within the time limit: check the calibration", noun), e);
                    }
                }
            }
        }
    }

    fn publish(&mut self) {
        self.beat();
        // the key of the error shown (a string made by `msg::keyed` is remembered with its key)
        let k = self.status.error.as_deref().and_then(crate::msg::lookup);
        if let Some(s) = self.status.solve.as_mut() {
            (s.message_key, s.message_params) = match crate::msg::lookup(&s.message) { Some((k, p)) => (Some(k), Some(p)), None => (None, None) };
        }
        (self.status.error_key, self.status.error_params) = match k { Some((k, p)) => (Some(k), Some(p)), None => (None, None) };
        self.refresh_focuser_status(); // the active optical setup (and where it was in focus) may have changed
        self.refresh_optics();
        self.refresh_solver_status(false);
        self.refresh_ntp(false);
        let (manual, exposing, ready) = (self.manual_exposure, self.expose_pending, self.last_frame.is_some());
        if let Some(c) = self.status.camera.as_mut() { c.manual_exposure = manual; c.exposing = exposing; c.picture_ready = ready; }
        {
            let (dark_name, flat_name) = { let s = self.flat.lock().unwrap(); (s.dark_name.clone(), s.name.clone()) };
            let now = self.cal_key();
            let dark_taken = dark_name.as_deref().and_then(|n| self.master_key(n));
            let flat_taken = flat_name.as_deref().and_then(|n| self.master_key(n));
            let s = self.flat.lock().unwrap();
            let cur_exp = self.status.camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == CTRL_EXPOSURE_US)).map(|c| c.value);
            let cur_gain = self.status.camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == "gain")).map(|c| c.value);
            let close = |a: Option<f64>, b: Option<f64>| match (a, b) { (Some(a), Some(b)) => (a - b).abs() <= 0.01 * a.abs().max(b.abs()).max(1.0), _ => false };
            // a master taken after the key was introduced says what differs; an older one is judged by exposure and gain, as before
            let dark_differs: Vec<&'static str> = match (&dark_taken, &now) {
                (Some(t), Some(n)) => crate::calkey::differences(t, n, crate::calkey::Kind::Dark),
                _ => { let mut d = Vec::new(); if !close(s.dark_exposure_us, cur_exp) { d.push("exposure") } if !close(s.dark_gain, cur_gain) { d.push("gain") } d }
            };
            let flat_differs: Vec<&'static str> = match (&flat_taken, &now) {
                (Some(t), Some(n)) => crate::calkey::differences(t, n, crate::calkey::Kind::Flat),
                _ => Vec::new(),
            };
            self.status.darks = DarksStatus { available: s.dark.is_some(), applied: s.dark_enabled && s.dark.is_some(), name: s.dark_name.clone(), exposure_us: s.dark_exposure_us, gain: s.dark_gain, matches_camera: dark_differs.is_empty(), differs: dark_differs, load_error: self.pending_cal.iter().find(|p| p.kind == "dark").map(|p| p.why.clone()), not_on_drive: self.pending_cal.iter().any(|p| p.kind == "dark" && p.absent) };
            self.status.flats = FlatsStatus { available: s.field.is_some(), applied: s.enabled && s.field.is_some(), name: s.name.clone(), differs: flat_differs, flat_dark: s.flat_dark_name.clone(), load_error: self.pending_cal.iter().find(|p| p.kind == "flat").map(|p| p.why.clone()), not_on_drive: self.pending_cal.iter().any(|p| p.kind == "flat" && p.absent) };
        }
        let gp = self.guide_params;
        self.status.guide_params = GuideParamsStatus { window_s: gp.window.as_secs_f64(), deadband_px: gp.deadband_px, gain: gp.gain, speed: gp.speed, fast_speed: gp.fast_speed, fast_above_px: gp.fast_above_px, pause_while_recording: self.pause_guide_while_recording };
        {
            let c = self.corona.lock().unwrap();
            self.status.coronagraph = CoronagraphStatus { enabled: c.enabled, scale: c.scale };
            self.status.capture.direct_io.wanted = self.direct_io;
            let col = self.colour.lock().unwrap();
            self.status.colour = ColourStatus { mode: col.mode, r: col.r, b: col.b, applied: col.applied };
        }
        self.status.guiding.held = self.guide_hold.is_some();
        self.status.guiding.dead_reckoning = self.dead.is_some();
        self.status.guiding.calibration_from = if self.calibration.is_some() { self.cal_restored_from.clone() } else { None };
        self.status.guiding.calibration_refused = if self.calibration.is_none() { self.cal_refused_from.clone() } else { None };
        self.status.session_log = SessionLogStatus { lost_frames: self.save_lost, lost_saved: self.lost_saved, enabled: self.slog.enabled(), lines: self.slog.lines, frames: self.slog.frames, bytes: self.slog.bytes, file: self.slog.file_name() };
        self.status.capture.eta_s = self.capture_eta();
        self.status.capture.home_when_done = matches!(&self.job, Job::Capture(j) if j.home_when_done);
        self.publish_plan_status();
        self.status.capture.paused = self.paused.is_some() || self.resume_after_flip.is_some();
        self.status.capture.paused_reason = if self.paused.is_some() { Some("paused by you".into()) } else if self.resume_after_flip.is_some() { Some("paused for the meridian flip".into()) } else { None };
        self.status.last_flip = self.last_flip.clone();
        let flip_stage = if !self.auto_flip.enabled { "off" } else if self.flip.is_some() { "flipping" } else if self.auto_late { "late" } else if self.auto_done { "done" } else if self.auto_pre.is_some() { "recorded" } else { "waiting" };
        let mins = self.status.flip_target.as_ref().map(|k| k.minutes_to_meridian);
        let resume = self.resume_after_flip.is_some();
        let message = match (flip_stage, mins) {
            ("flipping", _) => {
                let (phase, secs) = self.flip.as_ref().map(|f| (f.phase, f.started.elapsed().as_secs())).unwrap_or(("", 0));
                let what = match phase {
                    "slewing" => "the mount is turning over".to_string(),
                    "settling" => format!("settling, looking for the {}", self.noun()),
                    "searching" => {
                        let (i, n) = self.flip.as_ref().and_then(|f| f.search.as_ref()).map(|s| (s.i.map_or(0, |i| i + 1), s.steps.len())).unwrap_or((0, 0));
                        format!("the {} is not where the mount was sent: looking around it, step {i} of {n}", self.noun())
                    }
                    "centring" => format!("centring the {} where it was", self.noun()),
                    "recalibrating" => "recalibrating the guider".to_string(),
                    "re-centring" => format!("bringing the {} back to its place", self.noun()),
                    _ => "working".to_string(),
                };
                format!("Meridian flip, {secs} s: {what}.{}", if resume { " The recording is paused and resumes afterwards." } else { "" })
            }
            ("late", Some(m)) => format!("Switched on {:.0} min after the meridian with no position recorded before it, so there is no flip this time: the mount may already be flipped, and flipping it back would lose the {}. It acts at the next crossing.", -m, self.noun()),
            ("done", _) if resume && self.resume_at.is_some() => format!("Meridian flip done: {}. Resuming the recording in a moment.", self.flip_summary.clone().unwrap_or_default()),
            ("done", _) if self.flip_summary.is_some() => format!("Meridian flip done: {}.", self.flip_summary.clone().unwrap_or_default()),
            ("recorded" | "waiting", _) if self.auto_not_before.is_some_and(|t| Instant::now() < t) => format!("The mount did not turn over at the flip (try {} of {FLIP_ATTEMPTS}): trying again in {:.0} s.", self.auto_attempts, self.auto_not_before.map_or(0.0, |t| t.saturating_duration_since(Instant::now()).as_secs_f64())),
            ("recorded", Some(m)) => {
                let when = if m + self.auto_flip.flip_min > 0.5 { format!("in {:.0} min", m + self.auto_flip.flip_min) } else { "any moment".to_string() };
                format!("Meridian flip {when}: position recorded{}.", if resume || matches!(self.job, Job::Capture(_)) { "; the recording pauses and resumes by itself" } else { "" })
            }
            ("waiting", Some(m)) if m <= 15.0 && m > 0.0 => format!("Meridian flip in {m:.0} min (automatic; the position is recorded {:.0} min before).", self.auto_flip.record_min),
            _ => String::new(),
        };
        self.status.auto_flip = AutoFlipStatus {
            enabled: self.auto_flip.enabled, record_min: self.auto_flip.record_min, flip_min: self.auto_flip.flip_min,
            stage: flip_stage, message, resume_pending: resume,
        };
        self.status.flip_rotation = FlipRotationStatus {
            rotate_recordings: self.flip_rotate_recordings, rotate_live: self.flip_rotate_live,
            active: self.flip_rotation.is_some(), flip_unix: self.flip_rotation.map(|r| r.flip_unix),
            turned_over_from: self.flip_rotation.map(|r| r.turned_over_from),
        };
        self.status.clock = ClockStatus { ntp_synchronized: self.ntp_sync };
        self.status.site = self.site.map(|s| SiteStatus { latitude: s.latitude, longitude: s.longitude });
        self.status.sky_sun = self.site.map(|s| {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            let (ra, dec) = skyctl_tracking::solar::sun_equatorial(now);
            let (alt, az) = skyctl_tracking::solar::alt_az(ra, dec, now, s.latitude, s.longitude);
            let (ha, mins) = skyctl_tracking::flip::meridian_timing(ra, skyctl_tracking::solar::local_sidereal_hours(now, s.longitude));
            SkySun { altitude_deg: alt, azimuth_deg: az, ra_hours: ra, dec_deg: dec, hour_angle_h: ha, minutes_to_meridian: mins }
        });
        let target = self.target_body();
        self.status.target = target.map(|t| match t { None => TargetStatus { id: "sun", name: "Sun" }, Some(b) => TargetStatus { id: b.id(), name: b.name() } });
        self.status.flip_target = self.site.zip(target).map(|(st, t)| {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            let (ra, dec) = self.target_equatorial(Some(t), now).unwrap_or((0.0, 0.0));
            let lst = skyctl_tracking::solar::local_sidereal_hours(now, st.longitude);
            match t {
                // the Sun: exactly the numbers of status.sky_sun
                None => { let (ha, mins) = skyctl_tracking::flip::meridian_timing(ra, lst); FlipTargetStatus { id: "sun", name: "Sun", ra_hours: ra, dec_deg: dec, hour_angle_h: ha, minutes_to_meridian: mins, rate: TrackingRate::Solar } }
                Some(b) => {
                    let (ha, mins) = skyctl_tracking::flip::meridian_timing_at_rate(ra, lst, skyctl_tracking::bodies::hour_angle_rate(b, now, st.latitude, st.longitude));
                    FlipTargetStatus { id: b.id(), name: b.name(), ra_hours: ra, dec_deg: dec, hour_angle_h: ha, minutes_to_meridian: mins, rate: rate_of_body(Some(b)) }
                }
            }
        });
        self.status.sky_targets = self.site.map(|st| {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            skyctl_tracking::bodies::Body::ALL.iter().map(|&b| {
                let (ra, dec, alt, az) = skyctl_tracking::bodies::altitude_azimuth(b, now, st.latitude, st.longitude);
                SkyTarget { id: b.id(), name: b.name(), altitude_deg: alt, azimuth_deg: az, ra_hours: ra, dec_deg: dec }
            }).collect()
        }).unwrap_or_default();
        self.status.goto = self.goto.as_ref().map(|g| GotoStatus {
            target: g.target,
            phase: if g.moved { "slewing" } else { "starting" },
            ra_hours: g.to.0,
            dec_deg: g.to.1,
            from_ra_hours: g.from.map(|f| f.0),
            from_dec_deg: g.from.map(|f| f.1),
            distance_deg: self.mount_pointing.map(|((ra, dec), _)| skyctl_tracking::solar::angular_separation_deg(ra, dec, g.to.0, g.to.1)),
            attempt: g.attempt,
        });
        self.status.startup = StartupStatus {
            enabled: self.startup.enabled,
            camera: self.startup.camera.as_ref().map(|(d, id)| format!("{d} {id}")),
            mount: self.startup.mount.as_ref().map(|(d, dev)| format!("{d} {}", dev.clone().unwrap_or_default())),
            retrying: self.auto_until.is_some() && self.startup.enabled && ((self.camera.is_none() && self.startup.camera.is_some()) || (self.mount.is_none() && self.startup.mount.is_some())),
        };
        let (queued, rate) = match (&self.job, &self.draining) {
            (Job::Capture(j), _) => (j.sink.queued(), j.sink.rate_bytes_per_s()),
            (_, Some(d)) => (d.queued(), d.rate_bytes_per_s()),
            _ => (0, 0.0),
        };
        let dropped_now = match (&self.job, &self.draining) {
            (Job::Capture(j), _) => Some(j.sink.dropped()),
            (_, Some(d)) => Some(d.dropped()),
            _ => None,
        };
        self.watch_memory();
        let c = &mut self.status.capture;
        if let Some(d) = dropped_now {
            c.dropped = d;
        }
        c.buffer_queued = queued;
        c.buffer_capacity = self.buffer_cap;
        c.buffer_mb = self.buffer_mb;
        if self.drive_link.map_or(true, |(t, _)| t.elapsed() > Duration::from_secs(30)) {
            self.drive_link = Some((Instant::now(), self.storage.info().link_mbps));
        }
        let link = self.drive_link.and_then(|(_, l)| l);
        c.drive_link_mbps = link;
        c.drive_mb_s = crate::storage::write_estimate_mb_s(link);
        c.ram_available_mb = mem_available_mb();
        c.disk_mb_s = if rate > 0.0 { rate / 1e6 } else { self.last_disk_mb_s };
        if matches!(self.job, Job::Idle) && self.draining.is_some() {
            c.state = "flushing";
            c.phase = if queued > 0 { format!("writing {queued} buffered frames to disk") } else { "flushing to the storage medium (safe to unplug when done)".into() };
        }
        self.status.after_burst = AfterBurstStatus {
            mode: self.after.mode.id().into(),
            stack_keep_percent: self.after.stack_keep_percent,
            raw_keep_percent: self.after.raw_keep_percent,
            margin: self.after.margin,
            stacker_connected: self.bridge.connected(),
            stacking: self.stack_jobs.len(),
            stacked: self.stacked_count,
            last: self.last_stack_note.clone(),
            stack_s_per_frame: self.stack_s_per_frame,
            stack_left_s: self.stack_left_s(),
            stack_frames: if self.stack_jobs.is_empty() { None } else { Some(self.stack_jobs.values().map(|j| j.count).sum()) },
        };
        if matches!(self.job, Job::Idle) && self.draining.is_some() && self.close_when_stacked {
            self.status.capture.phase = format!("stacking {} burst(s) from memory", self.stack_jobs.len());
        }
        self.status.seq += 1;
        self.last_publish = Instant::now();
        let ms = self.mount_state;
        self.status.mount = self.mount.as_ref().map(|m| MountStatus { auto_sync_site_time: self.auto_sync_pref, info: m.info(), tracking: self.mount_tracking, slewing: ms.slewing, at_home: ms.at_home, park: ms.park, alt_az: ms.alt_az, link: m.link().map(|l| l.kind), link_up: m.link().map_or(true, |l| l.up), rate: self.mount_rate, rate_record_unix: self.rate_record.map(|(_, at)| at), pointing_offset: self.pointing_status(), pointing_prompt: self.pointing_prompt(), slew_speeds: m.slew_speeds(), can_search_home: m.can_search_home(), can_sync: m.can_sync(), can_set_site_time: m.can_set_site_time(), site_time_sent_unix: self.site_time_sent, site_time: self.mount_site_time.map(|(mst, pi_unix, read_at)| crate::sitetime::compare(mst, self.site.map(|s| (s.latitude, s.longitude)), pi_unix, local_offset_minutes(), read_at)), pointing: self.mount_pointing.map(|((ra, dec), at)| {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            let sky = self.site.map(|s| {
                let (alt, az) = skyctl_tracking::solar::alt_az(ra, dec, now, s.latitude, s.longitude);
                let (ha, mins) = skyctl_tracking::flip::meridian_timing(ra, skyctl_tracking::solar::local_sidereal_hours(now, s.longitude));
                (alt, az, ha, mins)
            });
            crate::status::PointingStatus { ra_hours: ra, dec_deg: dec, altitude_deg: sky.map(|v| v.0), azimuth_deg: sky.map(|v| v.1), hour_angle_h: sky.map(|v| v.2), minutes_to_meridian: sky.map(|v| v.3), age_s: at.elapsed().as_secs_f64() }
        }) });
        self.status.guiding.state = match self.guide {
            GuideState::Off => "off",
            GuideState::Calibrating(_) => "calibrating",
            GuideState::Guiding(_) => "guiding",
        };
        self.status.guiding.calibration = self.calibration;
        self.status_tx.send_replace(self.status.clone());
    }

    // ---------------------------------------------------------------- commands

    fn handle(&mut self, cmd: Command) -> Reply {
        match cmd {
            Command::ListCameras => {
                let mut list = vec![];
                for d in &self.drivers {
                    match d.enumerate() {
                        Ok(c) => list.extend(c),
                        Err(e) => log::warn!("driver {}: {e}", d.name()),
                    }
                }
                Ok(json!(list))
            }
            Command::ListFilterWheels => self.cmd_list_filter_wheels(),
            Command::OpenFilterWheel { driver, id } => self.cmd_open_filter_wheel(driver, id),
            Command::CloseFilterWheel => self.cmd_close_filter_wheel(),
            Command::FilterWheelSelect { slot, name } => self.cmd_filter_wheel_select(slot, name),
            Command::FilterWheelSettings { names, slots } => self.cmd_filter_wheel_settings(names, slots),
            Command::ListRotators => self.cmd_list_rotators(),
            Command::OpenRotator { driver, id } => self.cmd_open_rotator(driver, id),
            Command::CloseRotator => self.cmd_close_rotator(),
            Command::RotatorMove { to, by, sky } => self.cmd_rotator_move(to, by, sky),
            Command::RotatorHalt => self.cmd_rotator_halt(),
            Command::RotatorSettings { reverse, label } => self.cmd_rotator_settings(reverse, label),
            Command::RotatorSync { sky_deg } => self.cmd_rotator_sync(sky_deg),
            Command::ListFlatCovers => self.cmd_list_flat_covers(),
            Command::OpenFlatCover { driver, id } => self.cmd_open_flat_cover(driver, id),
            Command::CloseFlatCover => self.cmd_close_flat_cover(),
            Command::FlatCoverCap { open } => self.cmd_flat_cover_cap(open),
            Command::FlatCoverLight { on, brightness } => self.cmd_flat_cover_light(on, brightness),
            Command::ListFocusers => {
                let mut list = vec![];
                for d in &self.focuser_drivers {
                    match d.enumerate() {
                        Ok(f) => list.extend(f),
                        Err(e) => log::debug!("focuser driver {}: {e}", d.name()),
                    }
                }
                Ok(json!(list))
            }
            Command::OpenFocuser { driver, id } => {
                self.close_focuser();
                self.open_focuser(&driver, &id)?;
                if driver != "simulator" {
                    self.startup.focuser = Some((driver, id));
                    self.save_startup();
                }
                Ok(json!({}))
            }
            Command::CloseFocuser => {
                self.close_focuser();
                self.startup.focuser = None; // closing on purpose: do not reopen it by itself
                self.save_startup();
                Ok(json!({}))
            }
            Command::FocuserSavePosition => {
                let name = self.setups.active.clone().ok_or("no optical setup is active: choose or save one first (More, Optical setup)")?;
                let f = self.focuser.as_mut().ok_or("no focuser open")?;
                let pos = f.dev.state().map_err(s)?.position;
                let mut next = self.setups.clone();
                next.set_focuser_position(&name, pos)?;
                next.persist(self.storage.config_file())?;
                self.setups = next;
                self.event("focuser_position_saved", json!({ "setup": name, "position": pos }));
                self.refresh_focuser_status();
                self.publish();
                Ok(json!({ "setup": name, "position": pos }))
            }
            Command::AutofocusStart { span, points, bursts } => {
                self.require_no_recording("autofocus does not start")?;
                if self.autofocus.is_some() { return Err(crate::msg::keyed("error.autofocus_is_already_running", &[])); }
                if self.camera.is_none() { return Err(crate::msg::keyed("error.no_camera_open_autofocus_judges_the", &[])); }
                let f = self.focuser.as_mut().ok_or("no focuser open")?;
                if f.state.hand_control { return Err(crate::msg::keyed("error.the_focuser_is_being_turned_by", &[])); }
                let span = span.unwrap_or(400).clamp(20, 5000);
                let n = points.unwrap_or(9).clamp(5, 21) as usize;
                let pos = f.dev.state().map_err(s)?.position;
                let lo = pos.saturating_sub(span);
                let hi = (pos + span).min(f.settings.max_step);
                if hi <= lo { return Err(crate::msg::keyed("error.there_is_no_room_to_sweep", &[])); }
                let mut plan: Vec<u32> = (0..n).map(|i| lo + ((hi - lo) as f64 * i as f64 / (n - 1) as f64).round() as u32).collect();
                plan.dedup();
                let margin = f.settings.backlash.max(100);
                let mut moves = std::collections::VecDeque::new();
                if lo > 0 { moves.push_back(lo.saturating_sub(margin)); }
                moves.push_back(plan[0]);
                if self.focus.is_none() {
                    let now = Instant::now();
                    self.focus = Some(FocusState { started: now, last_scored: now - Duration::from_secs(1), burst_started: now, burst: vec![], live: None, history: vec![], window: None });
                    self.status.focus = FocusStatus { enabled: true, ..Default::default() };
                }
                self.event("autofocus_start", json!({ "from": pos, "lo": plan[0], "hi": plan[plan.len() - 1], "points": plan.len() }));
                self.autofocus = Some(AutoFocus { start: pos, plan, idx: 0, phase: AfPhase::Moving, moves, points: vec![], t0: 0.0, phase_since: Instant::now(), best: None, message: "Moving to the start of the sweep".into(), bursts: bursts.map_or(AF_BURSTS, |b| (b as usize).clamp(1, 12)) });
                self.autofocus_result = None;
                self.refresh_focuser_status();
                self.publish();
                Ok(json!({}))
            }
            Command::SetEclipse { mode, trace } => {
                if let Some(m) = mode {
                    self.eclipse_mode = match m.as_str() { "auto" => "auto", "off" => "off", "force" => "force", _ => return Err(crate::msg::keyed("error.the_eclipse_mode_is_auto_off", &[])) };
                    self.occluder.reset();
                    self.occluder.set_force(self.eclipse_mode == "force");
                    self.status.occluder = None;
                    self.status.eclipse = None;
                }
                if let Some(t) = trace { self.eclipse_trace = t; }
                crate::config::set(self.storage.config_file(), "eclipse", json!({ "mode": self.eclipse_mode, "trace": self.eclipse_trace }))?;
                self.event("eclipse_settings", json!({ "mode": self.eclipse_mode, "trace": self.eclipse_trace }));
                self.refresh_eclipse_settings();
                self.publish();
                Ok(json!({ "mode": self.eclipse_mode, "trace": self.eclipse_trace }))
            }
            Command::EclipseRehearsal { action, mode, totality_s, depth_pct, speed } => {
                match action.as_str() {
                    "stop" => {
                        if self.rehearsal.is_none() { return Err(crate::msg::keyed("error.no_rehearsal_is_running", &[])); }
                        self.end_rehearsal("stopped");
                        Ok(json!({}))
                    }
                    "start" => {
                        if self.rehearsal.is_some() { return Err(crate::msg::keyed("error.a_rehearsal_is_already_running_stop", &[])); }
                        if !self.status.camera.as_ref().is_some_and(|c| c.driver == "simulator") {
                            return Err(crate::msg::keyed("error.a_rehearsal_drives_the_simulated_camera", &[]));
                        }
                        let mode: &'static str = match mode.as_deref() { None | Some("total") => "total", Some("partial") => "partial", Some("annular") => "annular", _ => return Err(crate::msg::keyed("error.the_mode_is_total_annular_or", &[])) };
                        let speed = speed.unwrap_or(10.0).clamp(1.0, 60.0);
                        // the Moon is the larger of the two in a total eclipse, the smaller in an annular one (a ring is left)
                        let ratio = if mode == "annular" { REH_ANNULAR_RATIO } else { skyctl_camera::simulator::MOON_RADIUS_RATIO };
                        // the share of the first to last contact the Moon spends covering the whole Sun (or, annular, wholly inside it), in the simulator's geometry
                        let span = (ratio - 1.0).abs() / (ratio + 1.0);
                        let (scenario_s, miss, totality_s, depth_pct) = if mode != "partial" {
                            let t = totality_s.unwrap_or(240.0).clamp(30.0, 420.0);
                            (t / span, 0.0, Some(t), None)
                        } else {
                            let d = depth_pct.unwrap_or(40.0).clamp(5.0, 95.0);
                            // the path's distance from the centre that gives that cover (bisection: the cover falls as the miss grows)
                            let (mut lo, mut hi) = (span, 1.0);
                            for _ in 0..50 {
                                let m = 0.5 * (lo + hi);
                                if skyctl_tracking::eclipse::overlap_fraction(m * (1.0 + ratio), 1.0, ratio) * 100.0 > d { lo = m } else { hi = m }
                            }
                            (REH_PARTIAL_S, 0.5 * (lo + hi), None, Some(d))
                        };
                        let cam = self.camera.as_mut().ok_or("no camera open")?;
                        cam.set_control("sim_eclipse_miss", miss).map_err(s)?;
                        cam.set_control("sim_moon_ratio", ratio).map_err(s)?;
                        cam.set_control("sim_eclipse", 0.0).map_err(s)?;
                        self.remember_sim_control("sim_moon_ratio", ratio);
                        self.event("rehearsal_start", json!({ "mode": mode, "speed": speed, "totality_s": totality_s, "depth_pct": depth_pct, "scenario_s": scenario_s }));
                        self.rehearsal = Some(Rehearsal { started: Instant::now(), mode, speed, totality_s, depth_pct, scenario_s, last_progress: 0.0, last_status: Instant::now() - Duration::from_secs(5) });
                        self.step_rehearsal();
                        Ok(json!({ "wall_total_s": REH_LEAD_S + scenario_s / speed + REH_TAIL_S }))
                    }
                    _ => Err(crate::msg::keyed("error.the_action_is_start_or_stop", &[])),
                }
            }
            Command::SetPowerOff { enabled } => {
                if enabled {
                    if !power_off_available() {
                        return Err(crate::msg::keyed("error.powering_the_pi_off_needs_the", &[]));
                    }
                    let now = Instant::now();
                    self.power_off = Some(PowerOff { armed_at: now, phase: PowerOffPhase::Armed, since: now, countdown_until: None });
                    self.event("power_off_armed", json!({}));
                    self.step_power_off();
                    self.publish();
                } else {
                    self.power_off_disarm(None);
                }
                Ok(json!({ "armed": self.power_off.is_some() }))
            }
            Command::SetCoolerOffWhenDone { enabled } => {
                if enabled {
                    if !self.status.camera.as_ref().is_some_and(|c| c.cooler.available) {
                        return Err(crate::msg::keyed("error.the_open_camera_has_no_cooler", &[]));
                    }
                    self.cooler_off_armed = Some(Instant::now());
                    self.event("cooler_off_armed", json!({}));
                } else if self.cooler_off_armed.take().is_some() {
                    self.event("cooler_off_cancelled", json!({}));
                }
                self.step_power_off();
                self.publish();
                Ok(json!({ "armed": self.cooler_off_armed.is_some() }))
            }
            Command::EclipseNext { days } => {
                let st = self.site.ok_or("the site is not set (Settings, Site and clock): the eclipse times need to know where you are")?;
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
                let days = days.clamp(1.0, 3700.0);
                Ok(match skyctl_tracking::eclipse::next_eclipse(now, days, st.latitude, st.longitude) {
                    Some(c) => json!({ "found": true, "kind": c.kind, "c1": c.c1, "c2": c.c2, "max": c.max, "c3": c.c3, "c4": c.c4, "totality_s": c.totality_s(), "magnitude": c.max_magnitude, "obscuration": c.max_obscuration, "sun_altitude_deg": c.sun_altitude_deg, "accuracy_s": skyctl_tracking::eclipse::CONTACT_ACCURACY_S, "now": now }),
                    None => json!({ "found": false, "searched_days": days, "now": now }),
                })
            }
            Command::AutofocusStop => {
                if self.autofocus.is_none() { return Err(crate::msg::keyed("error.autofocus_is_not_running", &[])); }
                self.finish_autofocus("stopped", "Stopped; the focuser stays where it is.");
                if let Some(f) = self.focuser.as_mut() { let _ = f.dev.halt(); f.target = None; }
                Ok(json!({}))
            }
            Command::FocuserMove { to, by } => {
                self.require_no_recording("the focuser does not move")?;
                if self.autofocus.is_some() { return Err(crate::msg::keyed("error.autofocus_is_running_stop_it_first", &[])); }
                let f = self.focuser.as_mut().ok_or("no focuser open")?;
                if f.state.hand_control { return Err(crate::msg::keyed("error.the_focuser_is_being_turned_by", &[])); }
                let from = f.dev.state().map_err(s)?.position;
                let target = match (to, by) {
                    (Some(t), None) => t,
                    (None, Some(b)) => (from as i64 + b as i64).clamp(0, f.settings.max_step as i64) as u32,
                    _ => return Err(crate::msg::keyed("error.say_where_to_to_or_how", &[])),
                };
                f.dev.move_to(target).map_err(s)?;
                f.target = Some(target);
                f.state.moving = true;
                self.event("focuser_move", json!({ "from": from, "to": target }));
                self.last_focuser_poll = Instant::now() - Duration::from_secs(10);
                self.refresh_focuser_status();
                Ok(json!({ "from": from, "target": target }))
            }
            Command::FocuserHalt => {
                if self.autofocus.is_some() { self.finish_autofocus("stopped", "Stopped; the focuser stays where it is."); }
                let f = self.focuser.as_mut().ok_or("no focuser open")?;
                f.dev.halt().map_err(s)?;
                let (target, near) = (f.target.take(), f.state.position);
                self.event("focuser_halt", json!({ "target": target, "position": near }));
                self.last_focuser_poll = Instant::now() - Duration::from_secs(10);
                Ok(json!({}))
            }
            Command::FocuserSettings { max_step, backlash, reverse, beep, position } => {
                if position.is_some() { self.require_no_recording("a new zero is not set")?; }
                let f = self.focuser.as_mut().ok_or("no focuser open")?;
                let mut want = f.settings;
                if let Some(v) = max_step { want.max_step = v; }
                if let Some(v) = backlash { want.backlash = v; }
                if let Some(v) = reverse { want.reverse = v; }
                if let Some(v) = beep { want.beep = v; }
                if want != f.settings {
                    f.dev.set_settings(&want).map_err(s)?;
                    f.settings = f.dev.settings().map_err(s)?;
                }
                if let Some(p) = position {
                    f.dev.set_position(p).map_err(s)?;
                    self.event("focuser_zero", json!({ "position": p }));
                }
                self.last_focuser_poll = Instant::now() - Duration::from_secs(10);
                self.poll_focuser();
                self.refresh_focuser_status(); // the settings changed even when the position did not
                self.publish();
                Ok(json!({}))
            }
            Command::OpenCamera { driver, id } => {
                self.require_idle()?;
                self.open_camera(&driver, &id)?;
                // opened by hand: the count of empty openings starts again, and reconnecting by itself is allowed again
                self.empty_opens = 0;
                self.camera_gave_up = false;
                self.status.camera_gave_up = None;
                if driver != "simulator" {
                    self.startup.camera = Some((driver, id));
                    self.save_startup();
                }
                Ok(json!({}))
            }
            Command::CloseCamera => {
                self.require_idle()?;
                self.close_camera();
                self.startup.camera = None; // closing on purpose: do not reopen it by itself
                self.save_startup();
                Ok(json!({}))
            }
            Command::SetControl { id, value } => {
                // a dark or flat run holds what its master is taken with: another client could otherwise mix two settings into one master
                if matches!(id.as_str(), CTRL_EXPOSURE_US | "gain" | "offset" | "high_bit_depth") {
                    self.require_not_calibrating()?;
                }
                let cam = self.camera.as_mut().ok_or("no camera open")?;
                cam.set_control(&id, value).map_err(s)?;
                if id == CTRL_EXPOSURE_US || id == "gain" {
                    // The darkness tests keep their references across a change: they are held per unit of sensitivity (exposure times gain) and
                    // what light to expect is worked out for the setting in force (see `light_expected`). Starting them again here made a picture
                    // that is dark because the Moon covers the Sun look normal at the lower exposure that is set a few seconds before third contact,
                    // and the tracker then took the corona for the Sun (found by the exposure-change eclipse test, issue #134).
                    self.last_exposure_change = Instant::now();
                }
                if let Some(c) = self.status.camera.as_mut().and_then(|c| c.controls.iter_mut().find(|c| c.id == id)) {
                    c.value = value.clamp(c.min, c.max);
                }
                if !id.starts_with("sim_") {
                    if let Some(cs) = self.status.camera.as_ref() {
                        let key = format!("{}/{}", cs.driver, cs.id);
                        let entry = self.camera_controls.entry(key).or_insert_with(|| json!({}));
                        if let Some(o) = entry.as_object_mut() {
                            o.insert(id.clone(), json!(value.clamp(cs.controls.iter().find(|c| c.id == id).map_or(f64::MIN, |c| c.min), cs.controls.iter().find(|c| c.id == id).map_or(f64::MAX, |c| c.max))));
                        }
                        self.controls_dirty = Some(Instant::now()); // written to disk a moment later, not per slider tick
                    }
                }
                Ok(json!({}))
            }
            Command::SetCooler { req } => {
                let cam = self.camera.as_mut().ok_or("no camera open")?;
                cam.cooler().ok_or("this camera has no cooler")?;
                let temp = cam.temperature_c();
                cam.set_cooler(&req).map_err(s)?;
                if let Some(c) = self.status.camera.as_mut() { c.temperature_c = temp.or(c.temperature_c); }
                self.refresh_cooler();
                Ok(json!({}))
            }
            Command::ConnectMount { driver, device } => {
                self.connect_mount(&driver, device.as_deref())?;
                if driver != "simulator" {
                    self.startup.mount = Some((driver, device));
                    self.save_startup();
                }
                Ok(json!({}))
            }
            Command::DisconnectMount => {
                self.disconnect_mount();
                self.startup.mount = None;
                self.save_startup();
                Ok(json!({}))
            }
            Command::SetStartup { enabled } => {
                self.startup.enabled = enabled;
                self.auto_until = None;
                self.save_startup();
                Ok(json!({}))
            }
            Command::MountTracking { enabled: None, rate } => {
                // only the rate: a mount that is not tracking stays that way
                let Some(want) = rate else { return Err(crate::msg::keyed("error.say_whether_tracking_is_on_or", &[])) };
                let was_on = self.mount_tracking;
                let m = self.mount.as_mut().ok_or("no mount connected")?;
                m.set_tracking_rate(want).map_err(s)?;
                self.mount_rate = want;
                self.rate_persisted = None; // the record gets the time of now, the same rate or not (#437)
                // some mounts start tracking when given a rate: put it back
                if !was_on && m.state().ok().and_then(|st| st.tracking) == Some(true) {
                    m.set_tracking(false).map_err(s)?;
                }
                Ok(json!({}))
            }
            Command::MountTracking { enabled: Some(enabled), rate } => {
                if enabled {
                    self.require_not_parked()?;
                }
                // switching tracking on keeps the rate the mount was last given (a Go to Saturn leaves it sidereal), unless one is asked for
                let want = rate.unwrap_or(self.mount_rate);
                let m = self.mount.as_mut().ok_or("no mount connected")?;
                if enabled {
                    m.set_tracking_rate(want).map_err(s)?;
                    self.mount_rate = want;
                }
                m.set_tracking(enabled).map_err(s)?;
                self.mount_tracking = enabled;
                if enabled { self.rate_persisted = None; }
                if !enabled {
                    self.stop_guiding_quietly();
                }
                Ok(json!({}))
            }
            Command::MountSlew { axis, speed, lease_ms, renew } => {
                let lease_ms = if speed != 0.0 { lease_ms } else { None }; // a release needs no lease
                if let Some(l) = lease_ms {
                    if !(PAD_LEASE_MIN_MS..=PAD_LEASE_MAX_MS).contains(&l) {
                        return Err(crate::msg::keyed("error.lease_ms_must_be_between_min_and_max", &[("min", PAD_LEASE_MIN_MS.to_string()), ("max", PAD_LEASE_MAX_MS.to_string())]));
                    }
                }
                let axis_no = if axis == Axis::Primary { 0 } else { 1 };
                // A renewal (the same speed on an axis that holds a lease) only moves the deadline: it does not restart the move or touch the stop watch.
                // With `renew` it must never START a move: a stale renewal after a release, a STOP or an expiry, or with another speed, sends nothing.
                if let Some(l) = lease_ms {
                    let running = self.pad_axes[axis_no] && self.pad_lease[axis_no].is_some() && self.pad_speed[axis_no] == speed;
                    if running {
                        self.pad_lease[axis_no] = Some((Instant::now() + Duration::from_millis(l), l));
                        return Ok(if renew { json!({ "renewed": true }) } else { json!({}) });
                    }
                    if renew {
                        return Ok(json!({ "renewed": false }));
                    }
                }
                self.manual_slew_until = Instant::now() + Duration::from_secs(if speed != 0.0 { 3600 } else { 3 });
                if speed != 0.0 && self.goto.is_some() {
                    return Err(crate::msg::keyed("error.a_goto_is_running_press_stop", &[]));
                }
                if speed != 0.0 {
                    self.require_not_parked()?;
                }
                if !matches!(self.guide, GuideState::Off) {
                    return Err(crate::msg::keyed("error.stop_guiding_before_slewing_manually", &[]));
                }
                let m = self.mount.as_mut().ok_or("no mount connected")?;
                if speed == 0.0 {
                    let sent = Instant::now();
                    self.pad_lease[axis_no] = None;
                    m.slew(axis, SlewSpeed::zero()).map_err(s)?;
                    self.pad_axes[axis_no] = false;
                    // Confirm the release (stopwatch.rs), but only when the pad moves nothing else: a resent `:Q#` would stop the other axis too.
                    if !self.pad_axes.iter().any(|a| *a) {
                        self.stop_watch.arm(sent, Instant::now());
                    }
                } else {
                    self.pad_axes[axis_no] = true;
                    self.stop_watch.disarm();
                    let rate = RadPerSec(speed * SIDEREAL_RATE.0);
                    if !m.slewing_speed_supported(RadPerSec(rate.0.abs())) {
                        return Err(crate::msg::keyed("error.slew_speed_x_sidereal_not_supported", &[("abs", speed.abs().to_string())]));
                    }
                    m.slew(axis, SlewSpeed::Specific(rate)).map_err(s)?;
                    self.pad_speed[axis_no] = speed;
                    self.pad_lease[axis_no] = lease_ms.map(|l| (Instant::now() + Duration::from_millis(l), l));
                }
                Ok(json!({}))
            }
            Command::MountStop => {
                self.goto = None; // STOP also cancels a GoTo
                self.cancel_flip("stopped");
                self.stop_guiding_quietly();
                let sent = Instant::now();
                self.mount.as_mut().ok_or("no mount connected")?.stop().map_err(s)?;
                self.own_stop_until = Some(Instant::now() + Duration::from_secs(10)); // a mount whose stop also ends its tracking is not "stopped by itself"
                self.pad_axes = [false; 2];
                self.pad_lease = [None; 2];
                self.stop_watch.arm(sent, Instant::now()); // read the slewing flag shortly after and resend if the stop did not take (stopwatch.rs)
                Ok(json!({}))
            }
            Command::MountHome => {
                self.goto = None;
                self.require_idle()?;
                self.require_not_parked()?;
                self.stop_guiding_quietly();
                self.stop_watch.disarm();
                self.mount.as_mut().ok_or("no mount connected")?.go_home().map_err(s)?;
                self.mount_tracking = false; // the mount stops tracking to go home; the next poll confirms
                self.manual_slew_until = Instant::now() + Duration::from_secs(60); // going home takes about 30 s and the mount reports "not tracking" meanwhile
                Ok(json!({}))
            }
            Command::MountSearchHome => {
                self.goto = None;
                self.require_idle()?;
                self.require_not_parked()?;
                self.stop_guiding_quietly();
                self.stop_watch.disarm();
                let m = self.mount.as_mut().ok_or("no mount connected")?;
                if !m.can_search_home() {
                    return Err(crate::msg::keyed("error.this_mount_cannot_search_for_its", &[]));
                }
                m.search_home().map_err(s)?;
                self.mount_tracking = false;
                self.manual_slew_until = Instant::now() + Duration::from_secs(120); // the search moves both axes to their sensors and takes a while
                self.event("search_home", json!({}));
                Ok(json!({}))
            }
            Command::SetFlatApplied { enabled } => {
                {
                    let mut s = self.flat.lock().unwrap();
                    if enabled && s.field.is_none() {
                        return Err(crate::msg::keyed("error.no_master_flat_yet_capture_flats", &[]));
                    }
                    s.enabled = enabled;
                }
                self.save_flat_choice();
                Ok(json!({}))
            }
            Command::SetGuideParams { window_s, deadband_px, gain, speed, fast_speed, fast_above_px, pause_while_recording } => {
                let ok = (2.0..=60.0).contains(&window_s) && (0.0..=30.0).contains(&deadband_px) && (0.05..=1.0).contains(&gain) && (0.1..=0.9).contains(&speed) && (0.1..=0.9).contains(&fast_speed) && (2.0..=200.0).contains(&fast_above_px);
                if !ok {
                    return Err(crate::msg::keyed("error.out_of_range_window_2_60", &[]));
                }
                self.guide_params = GuideParams { window: Duration::from_secs_f64(window_s), deadband_px, gain, speed, fast_speed, fast_above_px, ..self.guide_params };
                if let Some(p) = pause_while_recording { self.pause_guide_while_recording = p; }
                self.event("guide_params_set", json!({ "pause_while_recording": self.pause_guide_while_recording }));
                crate::config::set(self.storage.config_file(), "guide", json!({ "window_s": window_s, "deadband_px": deadband_px, "gain": gain, "speed": speed, "fast_speed": fast_speed, "fast_above_px": fast_above_px, "pause_while_recording": self.pause_guide_while_recording }))?;
                Ok(json!({}))
            }
            Command::RefreshCatalog { path } => {
                let root = self.data_dir();
                let start = match path.as_deref().filter(|p| !p.is_empty()) {
                    Some(p) => crate::files::resolve(&root, p)?,
                    None => root.clone(),
                };
                let mut n = 0;
                let mut stack = vec![start];
                while let Some(d) = stack.pop() {
                    let Ok(rd) = std::fs::read_dir(&d) else { continue };
                    let mut has_ser = false;
                    for e in rd.flatten() {
                        let p = e.path();
                        let name = e.file_name().to_string_lossy().to_string();
                        if p.is_dir() {
                            if name != "stacks" && name != "logs" && name != "calibration" && !name.starts_with('.') {
                                stack.push(p);
                            }
                        } else if name.ends_with(".ser") {
                            has_ser = true;
                        }
                    }
                    if has_ser && self.refresh_catalog(&d, true) {
                        n += 1;
                    }
                }
                Ok(json!({ "folders": n }))
            }
            Command::GetTags => {
                // the open camera and every saved setup have a tag from now on (it is given the first time a name is seen)
                if let Some(c) = self.status.camera.as_ref().map(|c| c.name.clone()) {
                    self.tag("camera", &c, &crate::layout::camera_tag_base(&c));
                }
                for name in self.setups.list.iter().map(|x| x.name.clone()).collect::<Vec<_>>() {
                    self.tag("setup", &name, &crate::layout::slug(&name, 24));
                }
                let tags = crate::config::read(self.storage.config_file()).get("tags").cloned().unwrap_or(json!({}));
                let list = |scope: &str| tags.get(scope).and_then(|b| b.as_object()).map(|b| b.iter().map(|(full, tag)| json!({ "full": full, "tag": tag })).collect::<Vec<_>>()).unwrap_or_default();
                Ok(json!({ "camera": list("camera"), "setup": list("setup") }))
            }
            Command::SetTag { scope, full, tag } => {
                if scope != "camera" && scope != "setup" {
                    return Err(crate::msg::keyed("error.the_scope_is_camera_or_setup", &[]));
                }
                let tag = tag.trim().to_string();
                if tag.is_empty() || crate::layout::slug(&tag, 24) != tag {
                    return Err(crate::msg::keyed("error.a_tag_is_1_to_24", &[]));
                }
                let file = self.storage.config_file();
                let mut tags = crate::config::read(file).get("tags").and_then(|v| v.as_object().cloned()).unwrap_or_default();
                let mut book = tags.get(&scope).and_then(|v| v.as_object().cloned()).unwrap_or_default();
                if !book.contains_key(&full) {
                    return Err(crate::msg::keyed("error.no_named_has_a_tag_yet", &[("scope", crate::msg::term(&scope)), ("full", full.to_string())]));
                }
                if book.iter().any(|(k, v)| k != &full && v.as_str() == Some(tag.as_str())) {
                    return Err(crate::msg::keyed("error.another_already_uses_the_tag", &[("scope", crate::msg::term(&scope)), ("tag", tag.to_string())]));
                }
                book.insert(full.clone(), Value::String(tag.clone()));
                tags.insert(scope.clone(), Value::Object(book));
                crate::config::set(file, "tags", Value::Object(tags))?;
                self.event("tag_set", json!({ "scope": scope, "full": full, "tag": tag }));
                Ok(json!({ "tag": tag }))
            }
            Command::ExportCatalog { path } => {
                let root = self.data_dir();
                let dir = crate::files::resolve(&root, &path)?;
                let cat_path = dir.join("catalog.json");
                let mut cat: Value = std::fs::read(&cat_path).ok().and_then(|b| serde_json::from_slice(&b).ok()).ok_or("this folder has no catalog.json: record something here or refresh the catalog first")?;
                let target = dir.join("calibration");
                std::fs::create_dir_all(&target).map_err(s)?;
                let (mut copied, mut bytes, mut missing) = (0u32, 0u64, Vec::<String>::new());
                let mut done: std::collections::HashMap<String, String> = Default::default();
                if let Some(recs) = cat.get_mut("recordings").and_then(|r| r.as_array_mut()) {
                    for rec in recs {
                        for kind in ["dark", "flat", "flat_dark"] {
                            let Some(entry) = rec.get_mut(kind) else { continue };
                            let Some(file) = entry.get("file").and_then(|f| f.as_str()).map(String::from) else { continue };
                            if file.starts_with("calibration/") && !file.starts_with("../") {
                                continue; // already a copy next to the recordings
                            }
                            let new = match done.get(&file) {
                                Some(n) => n.clone(),
                                None => {
                                    // a raw recording that was deleted after its master was saved is copied as its master
                                    let named = dir.join(&file);
                                    let src = skyctl_stack::master::resolve(&named).unwrap_or(named);
                                    let Some(name) = src.file_name().map(|n| n.to_string_lossy().to_string()) else { continue };
                                    if !src.is_file() {
                                        missing.push(file.clone());
                                        continue;
                                    }
                                    let dst = target.join(&name);
                                    if !dst.exists() {
                                        bytes += std::fs::copy(&src, &dst).map_err(|e| format!("copying {name}: {e}"))?;
                                        let _ = std::fs::copy(skyctl_stack::master::note_path(&src), skyctl_stack::master::note_path(&dst));
                                        copied += 1;
                                    }
                                    let n = format!("calibration/{name}");
                                    done.insert(file.clone(), n.clone());
                                    n
                                }
                            };
                            entry["file"] = Value::String(new);
                        }
                    }
                }
                cat["exported"] = Value::Bool(true);
                let tmp = dir.join("catalog.json.tmp");
                std::fs::write(&tmp, serde_json::to_vec_pretty(&cat).unwrap_or_default()).and_then(|_| std::fs::rename(&tmp, &cat_path)).map_err(s)?;
                Ok(json!({ "copied": copied, "bytes": bytes, "missing": missing }))
            }
            Command::SetFocus { enabled, reset } => {
                if enabled {
                    if self.camera.is_none() {
                        return Err(crate::msg::keyed("error.no_camera_open", &[]));
                    }
                    if reset || self.focus.is_none() {
                        let now = Instant::now();
                        self.focus = Some(FocusState { started: now, last_scored: now - Duration::from_secs(1), burst_started: now, burst: vec![], live: None, history: vec![], window: None });
                    }
                    self.status.focus = FocusStatus { enabled: true, ..Default::default() };
                    self.publish();
                } else {
                    self.focus = None;
                    self.status.focus = FocusStatus::default();
                    self.publish();
                }
                Ok(json!({}))
            }
            Command::SetProfile { id } => {
                let Some(p) = crate::status::PROFILES.iter().find(|p| **p == id).copied() else { return Err(format!("unknown profile {id} (use {})", crate::status::PROFILES.join(", "))) };
                let sun = |q: &str| q == "sun_white" || q == "sun_ha";
                if p != self.status.profile && !(sun(p) && sun(self.status.profile)) {
                    // another target: the radius learned for the last one does not apply
                    self.radius_samples.clear();
                    self.measured_radius = None;
                    if self.tracker.is_none() {
                        // and so does the model's estimate: it would refuse a target of another size (the gates are fractions of the radius)
                        self.sun_model.reset();
        self.occluder.reset();
        self.status.occluder = None;
        self.bright_ref = 0.0;
        self.good_level = None;
                        self.status.sun = None;
                        self.corona.lock().unwrap().sun = None;
                    }
                }
                if p == "other" && self.tracker.is_none() {
                    // nothing is assumed about the target: the Sun's outline, mask and chips go away with the detector
                    self.sun_model.reset();
        self.occluder.reset();
        self.status.occluder = None;
                    self.status.sun = None;
                    self.corona.lock().unwrap().sun = None;
                }
                self.status.profile = p;
                self.sun_model.set_gate_floor(model_gate_floor(p));
                self.peak_stretch.store(p == "planet", std::sync::atomic::Ordering::Relaxed);
                crate::config::set(self.storage.config_file(), "profile", json!(p))?;
                self.event("profile", json!({ "profile": p }));
                Ok(json!({}))
            }
            Command::SetColour { mode, r, b } => {
                let mode: &'static str = match mode.as_str() { "off" => "off", "auto" => "auto", "manual" => "manual", o => return Err(crate::msg::keyed("error.unknown_white_balance_mode_use_off", &[("o", o.to_string())])) };
                if !(0.25..=4.0).contains(&r) || !(0.25..=4.0).contains(&b) {
                    return Err(crate::msg::keyed("error.gains_must_be_between_0_25", &[]));
                }
                {
                    let mut c = self.colour.lock().unwrap();
                    c.mode = mode;
                    c.r = r;
                    c.b = b;
                    c.applied = [1.0; 3];
                }
                crate::config::set(self.storage.config_file(), "colour", json!({ "mode": mode, "r": r, "b": b }))?;
                Ok(json!({}))
            }
            Command::SetCoronagraph { enabled, scale } => {
                if !(0.8..=1.2).contains(&scale) {
                    return Err(crate::msg::keyed("error.mask_scale_must_be_0_8", &[]));
                }
                {
                    let mut c = self.corona.lock().unwrap();
                    c.enabled = enabled;
                    c.scale = scale;
                }
                crate::config::set(self.storage.config_file(), "coronagraph", json!({ "enabled": enabled, "scale": scale }))?;
                Ok(json!({}))
            }
            Command::SetSessionLog { enabled, frame_every_s } => {
                if enabled {
                    let dir = self.storage.dir().join("logs");
                    self.slog.start(&dir, frame_every_s)?;
                } else {
                    self.slog.stop();
                }
                self.trace_by_us = false; // the owner's choice from here on
                Ok(json!({}))
            }
            Command::DebugState => Ok(self.debug_state()),
            #[cfg(test)]
            Command::TestFlipSearch { total_s, dark_s, settle_light_reference } => {
                if let Some(t) = total_s { self.flip_search_limits.0 = Duration::from_secs_f64(t); }
                if let Some(d) = dark_s { self.flip_search_limits.1 = Duration::from_secs_f64(d); }
                if settle_light_reference { self.bright_ref = self.last_mean / self.sensitivity(); }
                Ok(json!({ "bright_ref": self.bright_ref, "dark": self.dark_now }))
            }
            Command::CalibrationLibrary => Ok(self.calibration_library()),
            Command::DebugSnapshot => {
                let frame = self.last_frame.clone().ok_or("no frame received yet")?;
                let path = self.save_frame_note(&frame, "debug", "snapshot requested").ok_or("could not write the snapshot (storage?)")?;
                Ok(json!({ "png": format!("/files/{path}.png"), "note": format!("/files/{path}.json") }))
            }
            Command::SetKeepCalibrationFrames { enabled } => {
                crate::config::set(self.storage.config_file(), "calibration_frames", json!({ "keep": enabled }))?;
                self.keep_cal_frames = enabled;
                Ok(json!({ "keep_frames": enabled }))
            }
            Command::SetLostFrames { enabled } => {
                self.save_lost = enabled;
                crate::config::set(self.storage.config_file(), "debug", json!({ "lost_frames": enabled }))?;
                Ok(json!({}))
            }
            Command::SetRoi { fraction, region } => {
                self.require_idle()?;
                self.require_not_flats()?;
                let cam = self.camera.as_mut().ok_or("no camera open")?;
                let sensor = cam.sensor_size().ok_or("this camera cannot report its sensor size, so a region of interest is not available")?;
                let want = match (fraction, region) {
                    (_, Some(r)) => r,
                    (Some(f), None) => {
                        if !(0.1..=1.0).contains(&f) {
                            return Err(crate::msg::keyed("error.region_must_be_10_to_100", &[]));
                        }
                        skyctl_core::centred_roi(sensor, f)
                    }
                    (None, None) => return Err(crate::msg::keyed("error.give_a_fraction_or_a_region", &[])),
                };
                let roi = skyctl_core::fit_roi(want, sensor, &cam.roi_limits())?;
                cam.set_roi(roi).map_err(s)?;
                // The frame geometry changed: positions, flats and darks no longer line up, so tracking starts over.
                self.stop_guiding_quietly();
                self.tracker = None;
                self.sun_model.reset();
        self.occluder.reset();
        self.status.occluder = None;
                self.status.tracking = None;
                self.status.sun = None;
                self.last_frame = None;
                self.refresh_roi();
                Ok(json!({ "width": roi.width, "height": roi.height, "x": roi.x, "y": roi.y }))
            }
            Command::SetManualExposure { enabled } => {
                let cam_open = self.camera.is_some();
                if enabled && cam_open && (self.tracker.is_some() || !matches!(self.guide, GuideState::Off)) {
                    return Err(crate::msg::keyed("error.tracking_and_guiding_need_the_live", &[]));
                }
                self.manual_exposure = enabled && cam_open;
                self.expose_pending = false;
                self.last_frame = None; // the picture of the last exposure is what a plate solve and Save use: not one from the live view before
                if let Some(c) = self.camera.as_mut() { c.halt_stream(); }
                self.frame_wait = Instant::now();
                Ok(json!({ "manual_exposure": self.manual_exposure }))
            }
            Command::SaveLastExposure { format } => {
                if !self.manual_exposure { return Err(crate::msg::keyed("error.this_saves_the_picture_of_the", &[])); }
                let fits = match format.as_deref() {
                    None | Some("fits") => true,
                    Some("png") => false,
                    Some(o) => return Err(crate::msg::keyed("error.unknown_format_use_fits_or_png", &[("o", o.to_string())])),
                };
                let frame = self.last_frame.clone().ok_or("no picture yet: press Expose first")?;
                self.require_capture_ready()?;
                self.job = Job::Single { stem: self.new_stem("exposure", None), fits };
                self.set_capture("single", "saving the last exposure", None);
                let mean = frame.mean_fraction();
                self.step_job(frame, mean);
                Ok(json!({}))
            }
            Command::Expose => {
                if self.camera.is_none() { return Err(crate::msg::keyed("error.no_camera_open", &[])); }
                if !self.manual_exposure { return Err(crate::msg::keyed("error.long_exposure_mode_is_off_the", &[])); }
                if !matches!(self.job, Job::Idle) { return Err(crate::msg::keyed("error.a_recording_is_running", &[])); }
                if self.expose_pending { return Ok(json!({ "exposing": true })); }
                if let Some(c) = self.camera.as_mut() { c.halt_stream(); } // a fresh exposure, started now
                self.expose_pending = true;
                self.frame_wait = Instant::now();
                Ok(json!({ "exposing": true }))
            }
            Command::SetBinning { bin } => {
                self.require_idle()?;
                self.require_not_flats()?;
                let cam = self.camera.as_mut().ok_or("no camera open")?;
                if cam.binning() == bin { return Ok(json!({ "binning": bin })); }
                cam.set_binning(bin).map_err(s)?;
                let (modes, bayer) = (cam.binning_modes(), cam.bayer().map(|b| b.name()));
                // The frame geometry and the scale changed: positions, flats and darks no longer line up, so tracking starts over.
                self.stop_guiding_quietly();
                self.tracker = None;
                self.sun_model.reset();
                self.occluder.reset();
                self.status.occluder = None;
                self.status.tracking = None;
                self.status.sun = None;
                self.last_frame = None;
                if let Some(c) = self.status.camera.as_mut() { c.binning = bin; c.binning_modes = modes; c.bayer = bayer; c.width = 0; c.height = 0; }
                self.refresh_roi();
                self.event("binning", json!({ "binning": bin }));
                self.load_calibration_for_camera();
                self.publish();
                Ok(json!({ "binning": bin }))
            }
            Command::SetReadMode { index } => {
                self.require_idle()?;
                self.require_not_flats()?;
                let cam = self.camera.as_mut().ok_or("no camera open")?;
                if cam.read_modes().len() < 2 {
                    return Err(crate::msg::keyed("error.this_camera_has_no_read_mode_to", &[]));
                }
                if cam.read_mode() == index { return Ok(json!({ "read_mode": index })); }
                cam.set_read_mode(index).map_err(s)?;
                let (controls, choices) = (cam.controls().map_err(s)?, choices_of(cam.as_ref()));
                let (modes, bayer) = (cam.binning_modes(), cam.bayer().map(|b| b.name()));
                let name = cam.read_modes().get(index).map(|m| m.name.clone()).unwrap_or_default();
                // The frame size may have changed: positions, flats and darks no longer line up, so tracking starts over (as for the binning).
                self.stop_guiding_quietly();
                self.tracker = None;
                self.sun_model.reset();
                self.occluder.reset();
                self.status.occluder = None;
                self.status.tracking = None;
                self.status.sun = None;
                self.last_frame = None;
                if let Some(c) = self.status.camera.as_mut() { c.controls = controls; c.choices = choices; c.binning = 1; c.binning_modes = modes; c.bayer = bayer; c.width = 0; c.height = 0; }
                if let Some(cs) = self.status.camera.as_ref() {
                    let key = format!("{}/{}", cs.driver, cs.id);
                    if let Some(o) = self.camera_controls.entry(key).or_insert_with(|| json!({})).as_object_mut() {
                        o.insert(READ_MODE_KEY.into(), json!(index));
                    }
                    self.controls_dirty = Some(Instant::now());
                }
                self.refresh_roi();
                self.event("read_mode", json!({ "read_mode": index, "name": name }));
                self.load_calibration_for_camera();
                self.publish();
                Ok(json!({ "read_mode": index }))
            }
            Command::StartFlip { record_only, restore } => {
                self.require_idle()?;
                self.require_not_parked()?;
                if self.flip.is_some() || self.goto.is_some() {
                    return Err(crate::msg::keyed("error.a_goto_or_flip_is_already", &[]));
                }
                let now_unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
                let pre = if restore {
                    self.last_flip.as_ref().and_then(|v| v.get("pre")).cloned().ok_or("no recorded position: record one before the flip")?
                } else {
                    self.snapshot_pre(now_unix)?
                };
                if record_only {
                    self.last_flip = Some(json!({ "pre": pre }));
                    let _ = crate::config::set(self.storage.config_file(), "last_flip", self.last_flip.clone().unwrap_or_default());
                    return Ok(json!({ "recorded": true }));
                }
                let f = |k: &str| pre.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
                // the position was recorded for a target (the Sun unless it says otherwise): carry the pointing by that target's own motion
                let pre_body = pre.get("target").and_then(|v| v.as_str()).and_then(skyctl_tracking::bodies::Body::from_id);
                let rate = rate_of_body(pre_body);
                let target_now = self.target_equatorial(Some(pre_body), now_unix).unwrap_or_else(|| skyctl_tracking::solar::sun_equatorial(now_unix));
                let base = skyctl_tracking::flip::carried_target((f("ra_hours"), f("dec_deg")), (f("sun_ra_hours"), f("sun_dec_deg")), target_now);
                let mount_ha_h = self.mount_meridian().map(|v| v.0);
                let (target, flip_offset) = self.flip_target_with_offset(base, target_now, now_unix);
                self.sync_ha_ref = self.site.map(|st| hour_angle_wrapped(skyctl_tracking::solar::local_sidereal_hours(now_unix, st.longitude), target.0)); // the side the mount takes now
                if let Some(u) = flip_offset { self.event("flip_pointing_offset", json!({ "offset": u })); }
                let flags_before = self.mount.as_ref().and_then(|m| m.raw_flags());
                let auto = std::mem::take(&mut self.flip_auto);
                let was_guiding = matches!(self.guide, GuideState::Guiding(_));
                self.stop_guiding_quietly();
                if let Some(st) = self.site {
                    let st = SiteTime { latitude_deg: st.latitude, longitude_east_deg: st.longitude, unix_secs: now_unix as i64, utc_offset_minutes: chrono::Local::now().offset().local_minus_utc() / 60 };
                    if self.mount.as_mut().ok_or("no mount connected")?.set_site_time(&st).is_ok() {
                        self.site_time_sent = Some(st.unix_secs);
                    }
                }
                self.mount.as_mut().ok_or("no mount connected")?.goto_equatorial(target.0, target.1).map_err(s)?;
                self.mount_tracking = false;
                self.last_flip = Some(json!({ "pre": pre, "started_unix": now_unix, "mount_hour_angle_h": mount_ha_h}));
                self.flip = Some(FlipState { started: Instant::now(), pre, moved: false, last_check: Instant::now(), slew_done_at: None, slew_s: None, phase: "slewing", centre: None, good_since: None, was_guiding, cal_gen: 0, rate,
                    mount_ha_h, turned: None, cal_gen0: self.cal_generation, not_in_view_since: None, flags_before, auto, sent: target, search: None, searched: None });
                Ok(json!({ "target_ra_hours": target.0, "target_dec_deg": target.1 }))
            }
            Command::SetFlipRotation { rotate_recordings, rotate_live } => {
                if let Some(on) = rotate_recordings { self.flip_rotate_recordings = on; }
                if let Some(on) = rotate_live { self.flip_rotate_live = on; }
                crate::config::set(self.storage.config_file(), "flip_rotation", json!({ "rotate_recordings": self.flip_rotate_recordings, "rotate_live": self.flip_rotate_live }))?;
                self.event("flip_rotation_settings", json!({ "rotate_recordings": self.flip_rotate_recordings, "rotate_live": self.flip_rotate_live, "active": self.flip_rotation.is_some() }));
                self.publish();
                Ok(json!({ "rotate_recordings": self.flip_rotate_recordings, "rotate_live": self.flip_rotate_live, "active": self.flip_rotation.is_some() }))
            }
            Command::SetAutoFlip { enabled, record_min, flip_min } => {
                if !(1.0..=60.0).contains(&record_min) || !(0.0..=60.0).contains(&flip_min) {
                    return Err(crate::msg::keyed("error.record_1_to_60_minutes_before", &[]));
                }
                self.auto_flip = AutoFlip { enabled, record_min, flip_min };
                if !enabled { self.auto_pre = None; }
                self.auto_done = false;
                self.auto_late = false;
                crate::config::set(self.storage.config_file(), "auto_flip", json!(self.auto_flip))?;
                Ok(json!({}))
            }
            Command::SetSite { latitude, longitude } => {
                if !(-90.0..=90.0).contains(&latitude) || !(-180.0..=180.0).contains(&longitude) {
                    return Err(crate::msg::keyed("error.latitude_must_be_90_90_and", &[]));
                }
                self.site = Some(Site { latitude, longitude });
                crate::config::set(self.storage.config_file(), "site", json!({ "latitude": latitude, "longitude": longitude }))?;
                Ok(json!({}))
            }
            Command::SyncSiteTime => {
                self.sync_site_time_now(false)?;
                self.publish();
                Ok(json!({ "site_time": self.status.mount.as_ref().and_then(|m| m.site_time.clone()) }))
            }
            Command::SetAutoSiteSync { enabled } => {
                crate::config::set(self.storage.config_file(), "auto_sync_site_time", json!(enabled))?;
                self.auto_sync_pref = enabled;
                if enabled {
                    self.auto_sync_done = false; // the next read may send them
                }
                self.event("auto_sync_site_time", json!({ "enabled": enabled }));
                self.publish();
                Ok(json!({}))
            }
            Command::SimPower { battery_percent, charging, on_ac, undervoltage, input_v, can_sleep, has_lid, clear } => {
                if self.status.camera.as_ref().map(|c| c.driver.as_str()) != Some("simulator") {
                    return Err(crate::msg::keyed("error.this_hook_is_for_the_simulated", &[]));
                }
                self.power_override = if clear { None } else {
                    Some(crate::power::Snapshot {
                        is_pi: false,
                        pi: (undervoltage || input_v.is_some()).then(|| crate::power::PiPower { input_v, undervoltage_now: undervoltage, ..Default::default() }),
                        battery: battery_percent.map(|p| crate::power::Battery { percent: p, charging, on_ac, minutes_left: None }),
                        can_sleep,
                        has_lid,
                    })
                };
                // a new simulated machine starts from nothing held and no back-off: a real D-Bus attempt that failed while the hook was off (a CI machine
                // has no logind) must not keep the simulated hold waiting for 30 seconds, and a fake hold must not outlive the hook
                self.awake = None;
                self.awake_error = None;
                self.awake_retry = Instant::now();
                self.step_power(true);
                self.publish();
                Ok(json!({}))
            }
            Command::SetPowerSettings { patch } => {
                // the fields sent are merged into the settings in force; anything else is refused
                let mut cur = serde_json::to_value(&self.power_settings).unwrap_or_default();
                let Some(p) = patch.as_object() else { return Err(crate::msg::keyed("error.send_a_json_object", &[])) };
                for (k, v) in p {
                    if cur.get(k).is_none() { return Err(crate::msg::keyed("error.is_not_a_power_setting_keep", &[("k", k.to_string())])); }
                    cur[k] = v.clone();
                }
                let settings: crate::power::PowerSettings = serde_json::from_value(cur).map_err(|e| format!("a power setting has the wrong type: {e}"))?;
                settings.validate()?;
                self.power_settings = settings.clone();
                let _ = crate::config::set(self.storage.config_file(), "power", serde_json::to_value(&settings).unwrap_or_default());
                self.step_power(true);
                self.publish();
                Ok(json!({}))
            }
            Command::SetSequenceResume { enabled, window_min } => {
                if let Some(w) = window_min {
                    if !crate::seqplan::WINDOW_RANGE_MIN.contains(&w) {
                        return Err(format!("window_min must be between {} and {} minutes", crate::seqplan::WINDOW_RANGE_MIN.start(), crate::seqplan::WINDOW_RANGE_MIN.end()));
                    }
                    self.seq_window_min = w;
                }
                if let Some(e) = enabled { self.seq_on = e; }
                let mut v = crate::config::read(self.storage.config_file()).get("sequence_resume").cloned().unwrap_or_else(|| json!({}));
                v["enabled"] = json!(self.seq_on);
                v["window_min"] = json!(self.seq_window_min);
                crate::config::set(self.storage.config_file(), "sequence_resume", v)?;
                if !self.seq_on {
                    self.seq_pending = None;
                    if !matches!(self.job, Job::Capture(_)) { self.clear_plan(); }
                }
                Ok(json!({ "enabled": self.seq_on, "window_min": self.seq_window_min }))
            }
            Command::CancelSequenceResume => {
                if self.seq_pending.take().is_none() {
                    return Err(crate::msg::keyed("error.no_sequence_is_waiting_to_be", &[]));
                }
                self.clear_plan();
                self.event("sequence_resume_cancelled", json!({ "by": "user" }));
                self.notice_key("info", "notice.the_sequence_will_not_be_started", &[]);
                Ok(json!({}))
            }
            Command::SimCameraDrop => {
                if self.status.camera.as_ref().map(|c| c.driver.as_str()) != Some("simulator") {
                    return Err(crate::msg::keyed("error.this_hook_is_for_the_simulated", &[]));
                }
                self.camera_failed(Error::Camera("simulated drop".into()));
                Ok(json!({}))
            }
            Command::SimCameraSilent { on } => {
                self.sim_silent = on;
                Ok(json!({}))
            }
            Command::SimMountClock { time_offset_s, latitude_deg, longitude_east_deg } => {
                if self.mount.as_ref().map(|m| m.info()).as_deref() != Some("Simulated mount") {
                    return Err(crate::msg::keyed("error.this_hook_is_for_the_simulated_2", &[]));
                }
                skyctl_mount::simulator::set_sim_clock(skyctl_mount::simulator::SimClock { time_offset_s, latitude_deg, longitude_east_deg });
                self.read_mount_site_time();
                self.publish();
                Ok(json!({}))
            }
            Command::MountGoto { target, allow_unsynced_clock, allow_below_horizon } => {
                self.require_idle()?;
                self.require_not_parked()?;
                if self.mount.is_none() {
                    return Err(crate::msg::keyed("error.no_mount_connected", &[]));
                }
                let body = if target == "sun" { None } else { Some(skyctl_tracking::bodies::Body::from_id(&target).ok_or(format!("unknown target {target}"))?) };
                let (_, id, rate) = match body {
                    None => ("the Sun", "sun", TrackingRate::Solar),
                    Some(b) => (b.name(), b.id(), if b == skyctl_tracking::bodies::Body::Moon { TrackingRate::Lunar } else { TrackingRate::Sidereal }),
                };
                let site = self.site.ok_or("set your site first: Settings > Site and clock (latitude and longitude)")?;
                self.refresh_ntp(true);
                if self.ntp_sync == Some(false) && !allow_unsynced_clock {
                    return Err(crate::msg::keyed("error.the_pi_s_clock_is_not_2", &[("name", crate::msg::term(id))]));
                }
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
                let (ra, dec) = match body {
                    None => skyctl_tracking::solar::sun_equatorial(now),
                    Some(b) => skyctl_tracking::bodies::equatorial(b, now, site.latitude, site.longitude),
                };
                let (alt, _az) = skyctl_tracking::solar::alt_az(ra, dec, now, site.latitude, site.longitude);
                if alt < -1.0 && (body.is_none() || !allow_below_horizon) {
                    return Err(crate::msg::keyed("error.is_below_the_horizon_altitude_degrees", &[("name", crate::msg::term(id)), ("alt", format!("{:.0}", alt))]));
                }
                self.stop_guiding_quietly();
                // the mount's own coordinates are off the sky's by what was learned for the side it will take (ADR 0047)
                let ((ra, dec), pointing_used) = self.with_pointing_offset((ra, dec), now);
                let st = SiteTime { latitude_deg: site.latitude, longitude_east_deg: site.longitude, unix_secs: now as i64, utc_offset_minutes: chrono::Local::now().offset().local_minus_utc() / 60 };
                let m = self.mount.as_mut().ok_or("no mount connected")?;
                let from = match self.mount_pointing {
                    Some((p, at)) if at.elapsed() < Duration::from_secs(10) => Some(p),
                    _ => m.equatorial().ok().flatten(),
                };
                m.set_site_time(&st).map_err(s)?;
                self.site_time_sent = Some(st.unix_secs);
                let m = self.mount.as_mut().ok_or("no mount connected")?;
                m.goto_equatorial(ra, dec).map_err(s)?;
                self.mount_tracking = false; // the mount stops for the slew; tracking is switched on at arrival
                if let Some(b) = body.filter(|b| *b != skyctl_tracking::bodies::Body::Moon) {
                    self.planet_target = Some(b); // the planet profile's flip follows this one
                    let _ = crate::config::set(self.storage.config_file(), "planet_target", json!(b.id()));
                }
                self.goto = Some(GotoState { started: Instant::now(), moved: false, last_check: Instant::now(), target: id, rate, body, attempt: 0, from, to: (ra, dec) });
                self.sync_ha_ref = Some(hour_angle_wrapped(skyctl_tracking::solar::local_sidereal_hours(now, site.longitude), ra)); // the side the mount takes for this target
                self.event("goto", json!({ "target": id, "ra_hours": ra, "dec_deg": dec, "altitude_deg": alt, "pointing_offset": pointing_used }));
                Ok(json!({ "target": id, "ra_hours": ra, "dec_deg": dec, "altitude_deg": alt }))
            }
            Command::PointingOffset { learn, clear } => {
                if clear {
                    self.pointing_prompt_after = None;
                    self.pointing.clear();
                    self.save_pointing();
                    self.pointing_used = None;
                    self.event("pointing_offset_cleared", json!({}));
                    self.publish();
                    return Ok(json!({ "cleared": true }));
                }
                if learn {
                    let l = self.learn_pointing(true, Instant::now())?;
                    self.publish();
                    let mut r = json!({ "learned": true, "offset": l.used });
                    if let (Some(o), Some((px, (e, n)))) = (r.as_object_mut(), l.off_centre) {
                        let deg = (e * e + n * n).sqrt();
                        o.insert("off_centre_px".into(), json!(px));
                        o.insert("corrected_deg".into(), json!(deg));
                        o.insert("message".into(), json!(format!("The object was {px:.0} px from the middle of the sensor: the offset was corrected for that by {deg:.2} degrees ({:.2} east, {:.2} north) using the guiding calibration.", e, n)));
                    }
                    return Ok(r);
                }
                Err(crate::msg::keyed("error.say_learn_or_clear", &[]))
            }
            Command::MountSync { target, allow_unsynced_clock } => {
                self.require_not_parked()?;
                let can = self.mount.as_ref().ok_or("no mount connected")?.can_sync();
                if !can { return Err(crate::msg::keyed("error.this_mount_s_driver_cannot_sync", &[])); }
                if self.goto.is_some() || self.flip.is_some() || self.mount_state.slewing == Some(true) || Instant::now() < self.manual_slew_until {
                    return Err(crate::msg::keyed("error.the_mount_is_moving_sync_when", &[]));
                }
                let body = if target == "sun" { None } else { Some(skyctl_tracking::bodies::Body::from_id(&target).ok_or(format!("unknown target {target}"))?) };
                let name = match body { None => "the Sun", Some(skyctl_tracking::bodies::Body::Moon) => "the Moon", Some(b) => b.name() };
                let site = self.site.ok_or("set your site first: Settings > Site and clock (latitude and longitude)")?;
                self.refresh_ntp(true);
                if self.ntp_sync == Some(false) && !allow_unsynced_clock {
                    return Err(crate::msg::keyed("error.the_pi_s_clock_is_not_3", &[("name", crate::msg::term(if body.is_none() { "sun" } else { target.as_str() }))]));
                }
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
                let (ra, dec) = match body {
                    None => skyctl_tracking::solar::sun_equatorial(now),
                    Some(b) => skyctl_tracking::bodies::equatorial(b, now, site.latitude, site.longitude),
                };
                let (alt, _) = skyctl_tracking::solar::alt_az(ra, dec, now, site.latitude, site.longitude);
                if alt < 0.0 { return Err(crate::msg::keyed("error.is_below_the_horizon_altitude_degrees_2", &[("name", crate::msg::term(if body.is_none() { "sun" } else { target.as_str() })), ("alt", format!("{:.0}", alt))])); }
                // the object has to be in the picture, and on the optical axis (the middle of the sensor: a region of interest is not the axis)
                let loc = self.status.sun.ok_or("no object is found in the picture: open the camera, choose the profile and centre the object first")?;
                let g = self.region_geometry().ok_or("no camera open")?;
                let (sw, sh) = (g.sensor_w, g.sensor_h);
                let p = g.to_sensor(loc.pos);
                let off_px = ((p.x - sw / 2.0).powi(2) + (p.y - sh / 2.0).powi(2)).sqrt();
                let off_arcmin = self.status.optics.scale_arcsec_per_px.map(|a| off_px * a / 60.0);
                let (mut ra, mut dec) = (ra, dec);
                let mut off_centre: Option<f64> = None; // degrees the sync was corrected by for an object off the axis
                if off_px > 0.08 * sw.min(sh) {
                    let refuse = format!("{name} is {:.0} px{} from the middle of the sensor (the optical axis): centre it first with the pad or Hold position, then sync", off_px, off_arcmin.map_or(String::new(), |a| format!(" ({a:.1}')")));
                    // a mount that reports its guide directions, with a calibration for THIS side of the pier (ADR 0047): the optical axis points at the object's
                    // true position minus where the object is from the axis, and that is what the mount is told
                    let can_correct = self.mount.as_ref().is_some_and(|m| m.guide_sky_signs().is_some()) && self.calibration.is_some();
                    let side = self.pointing_side().filter(|side| can_correct && self.cal_side == Some(*side)).ok_or(refuse)?;
                    let d_frame = Vec2::new((p.x - sw / 2.0) / g.scale, (p.y - sh / 2.0) / g.scale);
                    let (e, n) = self.off_centre_correction(d_frame, off_px, side, "centre it first with the pad or Hold position, then sync")?;
                    (ra, dec) = crate::pointing::apply((ra, dec), -e, -n);
                    off_centre = Some((e * e + n * n).sqrt());
                }
                // the meridian rule of the mount's own protocol: not after it has tracked across the meridian since it was positioned
                let lst = skyctl_tracking::solar::local_sidereal_hours(now, site.longitude);
                let ha_now = hour_angle_wrapped(lst, ra);
                if let Some(r) = self.sync_ha_ref {
                    if crossed_meridian(r, ha_now) {
                        return Err(format!("the mount has tracked across the meridian since it was positioned (hour angle {r:+.2} h then, {ha_now:+.2} h now): its pier side may not fit {name}. Do a Go to again first (it chooses the side), then sync"));
                    }
                }
                let unknown_side = self.sync_ha_ref.is_none();
                // how far the mount's own idea of where it points is from the object, before and after
                let m = self.mount.as_mut().ok_or("no mount connected")?;
                let before = m.equatorial().ok().flatten().map(|(r, d)| skyctl_tracking::solar::angular_separation_deg(r, d, ra, dec) * 60.0);
                // no limit on how far off the mount was: the owner centres the object by eye and the sync is the answer to "the mount is wrong" (a mount far off after a bad Go to, a wrong clock or epoch); the distance is reported instead
                let st = SiteTime { latitude_deg: site.latitude, longitude_east_deg: site.longitude, unix_secs: now as i64, utc_offset_minutes: chrono::Local::now().offset().local_minus_utc() / 60 };
                m.set_site_time(&st).map_err(s)?;
                self.site_time_sent = Some(st.unix_secs);
                let m = self.mount.as_mut().ok_or("no mount connected")?;
                m.sync_equatorial(ra, dec).map_err(s)?;
                self.sync_ha_ref = Some(ha_now);
                // a sync changes the mount's own model: what was learned about its offsets no longer holds
                if !self.pointing.is_empty() {
                    self.pointing.clear();
                    self.save_pointing();
                    self.pointing_used = None;
                }
                std::thread::sleep(Duration::from_millis(400));
                let after = self.mount.as_mut().and_then(|m| m.equatorial().ok().flatten()).map(|(r, d)| skyctl_tracking::solar::angular_separation_deg(r, d, ra, dec) * 60.0);
                self.event("mount_sync", json!({ "target": target, "before_arcmin": before, "after_arcmin": after, "centre_offset_px": off_px, "off_centre_px": off_centre.map(|_| off_px), "corrected_deg": off_centre, "ra_hours": ra, "dec_deg": dec, "side_known": !unknown_side }));
                let framed = off_centre.map_or(String::new(), |d| format!(", which was {off_px:.0} px off the centre (the sync was corrected by {d:.2} degrees for that)"));
                self.notice("info", format!("The mount is synced to {name}{framed}{}.", before.map_or(String::new(), |b| if b >= 120.0 { format!(" (its model was {:.1} degrees off)", b / 60.0) } else { format!(" (its model was {b:.1}' off)") })));
                self.publish();
                Ok(json!({ "target": target, "before_arcmin": before, "after_arcmin": after, "centre_offset_px": off_px, "off_centre_px": off_centre.map(|_| off_px), "corrected_deg": off_centre, "side_known": !unknown_side }))
            }
            Command::PlateSolve { blind } => self.cmd_plate_solve(blind),
            Command::SolveCancel => self.cmd_solve_cancel(),
            Command::SimSolveDelay { seconds } => {
                if !self.simulated_camera() && self.camera.is_some() { return Err(crate::msg::keyed("error.this_hook_is_for_the_simulated", &[])); }
                crate::platesolve::set_sim_delay_ms((seconds.clamp(0.0, 120.0) * 1000.0) as u64);
                Ok(json!({}))
            }
            Command::SimSolveScale { scale } => {
                if !self.simulated_camera() && self.camera.is_some() { return Err(crate::msg::keyed("error.this_hook_is_for_the_simulated", &[])); }
                crate::platesolve::set_sim_scale(scale);
                Ok(json!({}))
            }
            Command::SolveSync { goto, allow_unsynced_clock } => self.cmd_solve_sync(goto, allow_unsynced_clock),
            Command::SolverSettings { settings } => self.cmd_solver_settings(settings),
            Command::SolverDownload { action } => self.cmd_solver_download(&action),
            Command::StartTracking { mode, x, y, radius } => {
                self.require_not_flats()?;
                let f = self.last_frame.as_ref().ok_or("no frame received yet")?;
                let t = match mode.as_str() {
                    "sun_disc" => Tracker::sun_disc(f),
                    "limb" => Tracker::limb(f, radius.or(self.radius_hint())),
                    "planet" => Tracker::planet(f),
                    "anchor" => Tracker::anchor(f, Vec2::new(x.ok_or("anchor needs x,y")?, y.ok_or("anchor needs x,y")?)),
                    other => return Err(crate::msg::keyed("error.unknown_tracking_mode", &[("other", other.to_string())])),
                }
                .map_err(s)?;
                self.stop_guiding_quietly();
                let p = t.position();
                self.tracker = Some(t);
                self.sun_model.reset();
        self.occluder.reset();
        self.status.occluder = None; // the tracker's circle starts the model afresh
                self.lost = false;
                Ok(json!({}))
            }
            Command::StopTracking => {
                self.clear_resume();
                self.stop_guiding_quietly();
                self.tracker = None;
                self.status.tracking = None;
                Ok(json!({}))
            }
            Command::Calibrate => {
                self.require_ready_to_guide(false)?;
                self.gdiag.cal_take(); // a fresh trace for this calibration
                self.begin_calibration();
                Ok(json!({}))
            }
            Command::StartGuiding { center } => {
                self.require_ready_to_guide(true)?;
                let pos = if center {
                    let f = self.last_frame.as_ref().ok_or("no frame received yet")?;
                    Vec2::new(f.width as f64 / 2.0, f.height as f64 / 2.0)
                } else {
                    self.tracker.as_ref().unwrap().position().pos
                };
                self.status.guiding.target = Some((pos.x, pos.y));
                self.gdiag.clear();
                let (q, ctx) = (self.guide_quality(), self.guide_mount_context());
                self.event("guiding_start", json!({ "target": [pos.x, pos.y], "centred": center, "quality": q, "mount": ctx,
                    "calibration": self.calibration.map(|c| json!({ "primary_dir": [c.primary_dir.x, c.primary_dir.y], "secondary_dir": [c.secondary_dir.x, c.secondary_dir.y], "rate": c.rate })) }));
                self.guide = GuideState::Guiding(Guider::new(pos, self.calibration.unwrap(), self.effective_guide_params()));
                self.guide_centring = center;
                self.guide_held_since = None;
                self.guide_forced = false;
                self.drift_model.clear();
                self.dead = None;
                Ok(json!({}))
            }
            Command::StopGuiding => {
                self.resume_after_drop = None;
                self.last_resume_save = Instant::now() - Duration::from_secs(3600); // the record says "not guiding" at the next tick
                self.stop_guiding_quietly();
                Ok(json!({}))
            }
            Command::CaptureDarks { name, frames } => {
                self.require_capture_ready()?;
                if !(1..=500).contains(&frames) {
                    return Err(crate::msg::keyed("error.dark_frame_count_must_be_1", &[]));
                }
                let cam = self.status.camera.as_ref().ok_or("no camera open")?;
                if cam.width == 0 {
                    return Err(crate::msg::keyed("error.no_frame_received_yet", &[]));
                }
                let fmt = if cam.bits > 8 { skyctl_core::PixelFormat::Mono16 } else { skyctl_core::PixelFormat::Mono8 };
                let gain = cam.controls.iter().find(|c| c.id == "gain").map(|c| c.value).unwrap_or(0.0);
                let (w, h) = (cam.width, cam.height);
                let exposure_us = self.exposure();
                self.stop_guiding_quietly();
                self.job = Job::Darks(Box::new(Darks { stem: self.new_stem("dark", name.as_deref()), frames, acc: FlatAccumulator::new(w, h, fmt), exposure_us, gain, skip: 2, raw: None, flat_for: None, restore_exposure: None }));
                self.set_capture("flats", "dark frames: keep the cap on", Some(frames));
                Ok(json!({}))
            }
            Command::CaptureFlatDarks { flat, frames } => {
                self.require_capture_ready()?;
                if !(1..=500).contains(&frames) {
                    return Err(crate::msg::keyed("error.flat_dark_frame_count_must_be", &[]));
                }
                let cam = self.status.camera.as_ref().ok_or("no camera open")?;
                if cam.width == 0 {
                    return Err(crate::msg::keyed("error.no_frame_received_yet", &[]));
                }
                let fmt = if cam.bits > 8 { skyctl_core::PixelFormat::Mono16 } else { skyctl_core::PixelFormat::Mono8 };
                let (w, h) = (cam.width, cam.height);
                let now = self.cal_key().ok_or("no camera open")?;
                let want = flat.or_else(|| self.flat.lock().unwrap().name.clone()).ok_or("no flat to take flat darks for: take flats first, or name one")?;
                // a flat is named by its raw recording (.ser) or by its master picture
                let want_stem = crate::calmaster::lib_stem(&want).to_string();
                let lib = self.scan_library();
                let f = lib.iter().find(|f| f.kind == crate::calkey::Kind::Flat && crate::calmaster::lib_stem(&f.rel) == want_stem && f.key.camera == now.camera).ok_or_else(|| format!("{want} is not a flat of this camera's library"))?;
                let used = f.flat_exposure_us.ok_or("that flat's note does not say the exposure it was taken at (flats from before the notes carried it): take the flat again")?;
                let mut taken = f.key.clone();
                taken.exposure_us = Some(used);
                // the flat dark must share everything the flat's own dark current depends on except the exposure, which is set here
                let differs: Vec<&str> = crate::calkey::differences(&taken, &now, crate::calkey::Kind::Dark).into_iter().filter(|d| !matches!(*d, "exposure" | "temperature")).collect();
                if !differs.is_empty() {
                    return Err(format!("the camera's {} differ from the flat's: set them back to what the flat was taken with (gain {:?}, offset {:?})", differs.join(", "), taken.gain.map(|g| g.round()), taken.offset.map(|o| o.round())));
                }
                let (gain, original) = (now.gain.unwrap_or(0.0), self.exposure());
                let flat_rel = f.rel.clone();
                self.stop_guiding_quietly();
                self.set_exposure(used);
                let exposure_us = self.exposure();
                self.job = Job::Darks(Box::new(Darks { stem: self.new_stem("dark", Some("flatdark")), frames, acc: FlatAccumulator::new(w, h, fmt), exposure_us, gain, skip: 2, raw: None, flat_for: Some(flat_rel), restore_exposure: Some(original) }));
                self.set_capture("flats", "flat dark frames: keep the cap on", Some(frames));
                Ok(json!({ "exposure_us": exposure_us }))
            }
            Command::SetDarkApplied { enabled } => {
                {
                    let mut s = self.flat.lock().unwrap();
                    if enabled && s.dark.is_none() {
                        return Err(crate::msg::keyed("error.no_master_dark_yet_capture_darks", &[]));
                    }
                    s.dark_enabled = enabled;
                }
                self.save_flat_choice();
                Ok(json!({}))
            }
            Command::CaptureProminence { name, factor } => {
                self.require_capture_ready()?;
                if !(2.0..=64.0).contains(&factor) {
                    return Err(crate::msg::keyed("error.exposure_factor_must_be_2_to", &[]));
                }
                if self.status.sun.is_none() {
                    return Err(crate::msg::keyed("error.no_sun_found_in_the_frame", &[]));
                }
                let exp = self.exposure();
                self.job = Job::Prominence(Box::new(Prominence { stem: self.new_stem("prom", name.as_deref()), factor, original_exposure: exp, long_exposure: exp, disc: None, skip: 0 }));
                self.set_capture("single", "disc exposure", None);
                Ok(json!({}))
            }
            Command::CaptureSingle { name, format } => {
                self.require_capture_ready()?;
                let fits = match format.as_deref() {
                    None | Some("png") => false,
                    Some("fits") => true,
                    Some(o) => return Err(crate::msg::keyed("error.unknown_format_use_png_or_fits", &[("o", o.to_string())])),
                };
                self.job = Job::Single { stem: self.new_stem("frame", name.as_deref()), fits };
                self.set_capture("single", "waiting for frame", None);
                Ok(json!({}))
            }
            Command::CaptureBursts { name, frames, seconds, interval_s, bursts, format, on_full, home_when_done, filter } => {
                let start = self.resume_start.take();
                let filter = filter.map(|f| self.canonical_filter(&f)).filter(|f| !f.is_empty());
                let rs = ResumeSpec::Bursts { name: name.clone(), frames, seconds, interval_s, bursts, format: format.clone(), on_full: on_full.clone(), home_when_done, filter: filter.clone() };
                self.require_capture_ready()?;
                self.require_after_burst_ready()?;
                self.check_filters(&[filter.as_deref()], start.is_some())?;
                if frames.is_none() && seconds.is_none() {
                    return Err(crate::msg::keyed("error.give_a_frame_count_and_or", &[]));
                }
                if frames == Some(0) || seconds.is_some_and(|s| s <= 0.0) {
                    return Err(crate::msg::keyed("error.frame_count_and_duration_must_be", &[]));
                }
                let interval = match interval_s {
                    Some(i) if i >= 0.5 => Some(Duration::from_secs_f64(i)),
                    Some(_) => return Err(crate::msg::keyed("error.interval_must_be_at_least_0", &[])),
                    None => None,
                };
                let total_bursts = if interval.is_some() { bursts } else { Some(1) };
                if total_bursts == Some(0) {
                    return Err(crate::msg::keyed("error.number_of_bursts_must_be_positive", &[]));
                }
                let format = match format.as_deref() {
                    None | Some("ser") => Format::Ser,
                    Some("png") => Format::Png,
                    Some("fits") => Format::Fits,
                    Some(o) => return Err(crate::msg::keyed("error.unknown_format_use_ser_png_or", &[("o", o.to_string())])),
                };
                let drop_when_full = match on_full.as_deref() {
                    None | Some("wait") => false,
                    Some("drop") => true,
                    Some(o) => return Err(crate::msg::keyed("error.unknown_buffer_policy_use_wait_or", &[("o", o.to_string())])),
                };
                let cam = self.status.camera.as_ref().ok_or("no camera open")?;
                if cam.width == 0 {
                    return Err(crate::msg::keyed("error.no_frame_received_yet", &[]));
                }
                let frame_bytes = cam.width as u64 * cam.height as u64 * (cam.bits as u64 / 8).max(1);
                let burst_hint = frames.map(|f| f as f64).or(seconds.map(|sec| sec * cam.fps.max(1.0)));
                let cap = self.size_buffer(frame_bytes, burst_hint);
                let kind = if interval.is_some() { "burst" } else { "seq" };
                self.status.capture.stopped_early = None;
                self.status.capture.frames_lost = None;
                self.event("capture_start", json!({ "kind": "sequence" }));
                self.last_capture = Some(rs.clone());
                self.job = Job::Capture(Box::new(CaptureJob {
                    lanes: None,
                    name: name.filter(|n| !n.trim().is_empty()).or_else(|| self.default_file_name()).unwrap_or_default(),
                    kind,
                    format,
                    burst_frames: frames,
                    burst_seconds: seconds,
                    interval,
                    total_bursts,
                    burst_no: start.as_ref().map_or(0, |r| r.burst_no),
                    phase: CapPhase::Waiting { next_at: Instant::now() },
                    max_file: self.storage.info().max_file_bytes,
                    last_check: Instant::now(),
                    sink: FrameSink::with_policy(cap, drop_when_full),
                    drop_when_full,
                    sink_no: self.next_sink_no(),
                    cur: None,
                    warned_no_stacker: false,
                    disc_track: Vec::new(),
                    home_when_done,
                    bursts_done: 0,
                    burst_time_sum: 0.0,
                    resumed: start.as_ref().map(|r| (r.after, r.gap_s)),
                    filter: filter.clone(),
                    rotate180: false,
                    flip_rotation: None,
                    turn_began: None,
                    turn_s: None,
                    wheel_wait: None,
                    turn_skip: 0,
                }));
                self.status.capture.dropped = 0;
                self.reset_pulse_counts();
                self.set_capture(if interval.is_some() { "bursts" } else { "sequence" }, "starting", frames);
                self.status.capture.bursts_total = total_bursts;
                self.begin_plan(rs, total_bursts, None, start);
                Ok(json!({ "buffer_frames": cap, "fits_in_buffer": frames.map_or(true, |f| f as usize <= cap) }))
            }
            Command::CaptureLanes { name, kind, cycle_interval_s, lanes, cycles, format, on_full, home_when_done } => {
                let start = self.resume_start.take();
                let mut lanes = lanes;
                for l in lanes.iter_mut() {
                    l.filter = l.filter.take().map(|f| self.canonical_filter(&f)).filter(|f| !f.is_empty());
                }
                let rs = ResumeSpec::Lanes { name: name.clone(), kind: kind.clone(), cycle_interval_s, lanes: lanes.clone(), cycles, format: format.clone(), on_full: on_full.clone(), home_when_done };
                if cycle_interval_s.is_some_and(|i| i < 1.0) {
                    return Err(crate::msg::keyed("error.the_time_between_cycles_must_be", &[]));
                }
                let kind_label: &'static str = match kind.as_deref() {
                    None | Some("hdr") => "hdr",
                    Some("prominence") => "prominence",
                    Some(o) => return Err(crate::msg::keyed("error.unknown_lane_kind_use_hdr_or", &[("o", o.to_string())])),
                };
                self.require_capture_ready()?;
                self.require_after_burst_ready()?;
                if !(2..=6).contains(&lanes.len()) {
                    return Err(crate::msg::keyed("error.give_2_to_6_lanes", &[]));
                }
                let wanted: Vec<Option<&str>> = lanes.iter().map(|l| l.filter.as_deref()).collect();
                self.check_filters(&wanted, start.is_some())?;
                let mut seen = std::collections::HashSet::new();
                for l in &lanes {
                    if sanitize(&l.name).is_empty() || !seen.insert(sanitize(&l.name)) {
                        return Err(crate::msg::keyed("error.every_lane_needs_its_own_name", &[]));
                    }
                    if l.exposure_us <= 0.0 || (l.frames.is_none() && l.seconds.is_none()) || l.frames == Some(0) || l.seconds.is_some_and(|s| s <= 0.0) {
                        return Err(crate::msg::keyed("error.lane_give_a_positive_exposure_and", &[("name", l.name.to_string())]));
                    }
                }
                if cycles == Some(0) {
                    return Err(crate::msg::keyed("error.number_of_cycles_must_be_positive", &[]));
                }
                let format = match format.as_deref() {
                    None | Some("ser") => Format::Ser,
                    Some("png") => Format::Png,
                    Some("fits") => Format::Fits,
                    Some(o) => return Err(crate::msg::keyed("error.unknown_format_use_ser_png_or", &[("o", o.to_string())])),
                };
                let drop_when_full = match on_full.as_deref() {
                    None | Some("wait") => false,
                    Some("drop") => true,
                    Some(o) => return Err(crate::msg::keyed("error.unknown_buffer_policy_use_wait_or", &[("o", o.to_string())])),
                };
                let cam = self.status.camera.as_ref().ok_or("no camera open")?;
                if cam.width == 0 {
                    return Err(crate::msg::keyed("error.no_frame_received_yet", &[]));
                }
                let frame_bytes = cam.width as u64 * cam.height as u64 * (cam.bits as u64 / 8).max(1);
                let fps = cam.fps.max(1.0);
                let gain = cam.controls.iter().find(|c| c.id == "gain").map(|c| c.value);
                let burst_hint = lanes.iter().map(|l| l.frames.map(|f| f as f64).or(l.seconds.map(|sec| sec * fps)).unwrap_or(0.0)).fold(0.0, f64::max);
                let cap = self.size_buffer(frame_bytes, Some(burst_hint).filter(|h| *h > 0.0));
                let original = (self.exposure(), gain);
                // a resumed run writes into the folder it was writing into (when that is still there), and keeps its manifest
                let dir = start.as_ref().and_then(|r| r.lanes_dir.clone()).filter(|d| d.is_dir()).unwrap_or_else(|| self.new_stem(kind_label, name.as_deref()));
                let _ = std::fs::create_dir_all(&dir);
                let manifest = self.sidecar("lane-session", json!({ "kind": kind_label, "cycles": cycles, "lanes": lanes.iter().map(|l| json!({ "name": l.name, "exposure_us": l.exposure_us, "gain": l.gain, "frames": l.frames, "seconds": l.seconds, "mask_disc": l.mask_disc, "filter": l.filter })).collect::<Vec<_>>() }));
                if !dir.join("session.json").exists() {
                    let _ = std::fs::write(dir.join("session.json"), serde_json::to_vec_pretty(&manifest).unwrap_or_default());
                }
                let lanes_dir = dir.clone();
                let total = cycles.map(|c| c * lanes.len() as u32);
                let n_lanes = lanes.len();
                self.status.capture.stopped_early = None;
                self.status.capture.frames_lost = None;
                self.event("capture_start", json!({ "kind": "lanes" }));
                self.last_capture = Some(rs.clone());
                self.job = Job::Capture(Box::new(CaptureJob {
                    lanes: Some(Lanes { specs: lanes, dir, original, cycle_interval: cycle_interval_s.map(Duration::from_secs_f64), cycle_started: Instant::now(), current: 0, skip: 0 }),
                    name: name.filter(|n| !n.trim().is_empty()).or_else(|| self.default_file_name()).unwrap_or_default(),
                    kind: kind_label,
                    format,
                    burst_frames: None,
                    burst_seconds: None,
                    interval: Some(Duration::ZERO),
                    total_bursts: total,
                    burst_no: start.as_ref().map_or(0, |r| r.burst_no),
                    phase: CapPhase::Waiting { next_at: Instant::now() },
                    max_file: self.storage.info().max_file_bytes,
                    last_check: Instant::now(),
                    sink: FrameSink::with_policy(cap, drop_when_full),
                    drop_when_full,
                    sink_no: self.next_sink_no(),
                    cur: None,
                    warned_no_stacker: false,
                    disc_track: Vec::new(),
                    home_when_done,
                    bursts_done: 0,
                    burst_time_sum: 0.0,
                    resumed: start.as_ref().map(|r| (r.after, r.gap_s)),
                    filter: None,
                    rotate180: false,
                    flip_rotation: None,
                    turn_began: None,
                    turn_s: None,
                    wheel_wait: None,
                    turn_skip: 0,
                }));
                self.status.capture.dropped = 0;
                self.reset_pulse_counts();
                self.set_capture("bursts", "starting", None);
                self.status.capture.bursts_total = total;
                self.begin_plan(rs, total, Some(lanes_dir), start);
                Ok(json!({ "lanes": n_lanes, "buffer_frames": cap }))
            }
            Command::MountQuery { what } => {
                let m = self.mount.as_mut().ok_or("no mount connected")?;
                let reply = m.query(&what).map_err(s)?;
                Ok(json!({ "what": what, "reply": reply }))
            }
            Command::SetDirectIo { enabled } => {
                if enabled {
                    let dir = self.storage.dir();
                    skyctl_capture::direct_io_supported(&dir).map_err(|e| format!("this drive does not allow direct writes: {e}"))?;
                }
                self.direct_io = enabled;
                crate::config::set(self.storage.config_file(), "direct_io", json!(enabled))?;
                self.status.capture.direct_io = self.direct_io_state(None);
                Ok(json!({ "direct_io": self.status.capture.direct_io }))
            }
            Command::SetAfterBurst { patch } => {
                let mut a = self.after.clone();
                if let Some(m) = patch["mode"].as_str() {
                    a.mode = AfterMode::from_id(m).ok_or("mode must be video, video_stack, stack_only or best_frames")?;
                }
                for (key, field, lo, hi) in [("stack_keep_percent", &mut a.stack_keep_percent, 1.0, 100.0), ("raw_keep_percent", &mut a.raw_keep_percent, 1.0, 100.0), ("margin", &mut a.margin, 1.0, 5.0)] {
                    if let Some(x) = patch[key].as_f64() {
                        if !(lo..=hi).contains(&x) {
                            return Err(crate::msg::keyed("error.must_be_between_and", &[("key", key.to_string()), ("lo", lo.to_string()), ("hi", hi.to_string())]));
                        }
                        *field = x;
                    }
                }
                if matches!(a.mode, AfterMode::StackOnly | AfterMode::BestFrames) && !self.bridge.connected() {
                    return Err(crate::msg::keyed("error.no_stacker", &[]));
                }
                crate::config::set(self.storage.config_file(), "after_burst", a.to_json())?;
                self.after = a;
                self.event("after_burst_set", self.after.to_json());
                Ok(self.after.to_json())
            }
            Command::AckNotices { id } => {
                for n in self.status.notices.iter_mut().filter(|n| id.map_or(true, |i| i == n.id)) {
                    n.acked = true;
                }
                Ok(json!({}))
            }
            Command::SetBuffer { mb } => {
                if !(64..=8192).contains(&mb) {
                    return Err(crate::msg::keyed("error.buffer_must_be_between_64_and", &[]));
                }
                self.buffer_mb = mb;
                crate::config::set(self.storage.config_file(), "capture", json!({ "buffer_mb": mb }))?;
                Ok(json!({}))
            }
            Command::CaptureFlats { name, frames, level } => {
                self.require_capture_ready()?;
                if frames == 0 {
                    return Err(crate::msg::keyed("error.frame_count_must_be_positive", &[]));
                }
                let ctrl = self.status.camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == CTRL_EXPOSURE_US)).ok_or("camera has no exposure control")?;
                // the API stays tolerant: a level outside the range is moved into it, and the answer says so (issue #435)
                let requested = level.unwrap_or(0.5);
                let effective = requested.clamp(FLAT_LEVEL_MIN, FLAT_LEVEL_MAX);
                let target = FlatTarget {
                    level: effective,
                    min_exposure_us: ctrl.min,
                    max_exposure_us: ctrl.max,
                    ..Default::default()
                };
                let exp = ctrl.value;
                // Flats are taken with a diffuser / defocused: sun tracking is meaningless.
                self.stop_guiding_quietly();
                self.tracker = None;
                self.status.tracking = None;
                let stem = self.new_stem("flat", name.as_deref());
                self.job = Job::Flats(Box::new(Flats { stem, target, frames, phase: FlatPhase::Adjust { iter: 0, skip: 1 }, original_exposure: exp, exposure_used: exp }));
                self.set_capture("flats", "finding exposure", Some(frames));
                let adjusted = (effective - requested).abs() > 1e-9;
                if adjusted {
                    self.event("flat_level_adjusted", json!({ "requested": requested, "used": effective }));
                }
                Ok(json!({ "level": effective, "requested_level": requested, "level_adjusted": adjusted, "level_min": FLAT_LEVEL_MIN, "level_max": FLAT_LEVEL_MAX }))
            }
            Command::SetOptics { focal_length_mm, focal_multiplier, pixel_size_um, binning } => {
                self.set_optics(OpticsSettings { focal_length_mm, focal_multiplier, pixel_size_um, binning })?;
                Ok(json!({}))
            }
            Command::ListSetups => Ok(self.setups.to_json(&self.current_use())),
            Command::OpticsSampling { seeing } => {
                let o = &self.status.optics;
                let cam = self.status.camera.as_ref();
                let input = crate::sampling::Input {
                    focal_mm: o.effective_focal_mm,
                    pixel_um: o.pixel_size_um,
                    binning: o.binning.max(1),
                    aperture_mm: self.setups.active_setup().and_then(|s| s.aperture_mm),
                    profile: self.status.profile.to_string(),
                    frame: cam.map(|c| (c.width, c.height)),
                    target: o.target_radius_arcsec.map(|r| (match self.status.profile { "moon" => "Moon", "planet" => "planet", _ => "Sun" }.to_string(), 2.0 * r)),
                    seeing,
                    cameras: crate::sampling::catalogue_cameras(),
                    camera_name: cam.map(|c| c.name.clone()),
                };
                Ok(crate::sampling::report(&input))
            }
            Command::SaveSetup { name, body } => {
                let cur = self.current_use();
                let mut next = self.setups.clone();
                let saved = next.save(&name, &body, &cur)?;
                next.persist(self.storage.config_file())?;
                self.setups = next;
                self.event("optics_setup_saved", json!({ "name": saved.name }));
                Ok(json!({ "saved": saved, "active": self.setups.active, "modified": self.setups.modified(&cur) }))
            }
            Command::DeleteSetup { name } => {
                let mut next = self.setups.clone();
                let gone = next.delete(&name)?;
                next.persist(self.storage.config_file())?;
                self.setups = next;
                self.event("optics_setup_deleted", json!({ "name": gone.name }));
                Ok(json!({ "deleted": gone.name, "active": self.setups.active }))
            }
            Command::ApplySetup { name } => self.apply_setup(&name),
            Command::CapturePause => {
                if !matches!(self.job, Job::Capture(_)) {
                    return Err(crate::msg::keyed("error.only_a_running_sequence_or_lane", &[]));
                }
                // the burst that is cut off stays as it is; the numbering carries on after it and the name does not change (issue #299)
                let (spec, start) = self.continuation().ok_or("nothing to resume from this recording")?;
                self.paused = Some(spec);
                self.paused_start = Some(start);
                self.clear_plan();
                self.abort_job("paused by user");
                Ok(json!({}))
            }
            Command::CaptureResume => {
                let spec = self.paused.take().ok_or("nothing is paused")?;
                let start = self.paused_start.take();
                let cmd = Self::spec_command(spec.clone(), "");
                self.resume_start = start.as_ref().map(|r| ResumeStart { burst_no: r.burst_no, lanes_dir: r.lanes_dir.clone(), after: r.after, gap_s: (unix_now() as f64 - r.gap_s).max(0.0), resumes: vec![], started_unix: None });
                match self.handle(cmd) {
                    Ok(v) => { self.event("capture_resumed", json!({ "after": "pause" })); Ok(v) }
                    Err(e) => { self.resume_start = None; self.paused = Some(spec); self.paused_start = start; Err(e) }
                }
            }
            Command::CaptureStop => {
                self.paused = None;
                self.paused_start = None;
                // a stop by the user is final: nothing of the plan is kept or resumed, a pending resume included
                let was_pending = self.seq_pending.take().is_some();
                self.clear_plan();
                if was_pending && matches!(self.job, Job::Idle) && self.draining.is_none() && self.stack_jobs.is_empty() {
                    self.event("sequence_resume_cancelled", json!({ "by": "stop" }));
                    return Ok(json!({ "resume_cancelled": true }));
                }
                self.resume_after_flip = None;
                self.resume_at = None;
                if matches!(self.job, Job::Idle) {
                    // nothing is capturing, but the buffer may still be written or stacks running: Stop then means "no new bursts" (cancelled
                    // above) and the engine reports what it waits for; nothing is discarded
                    if self.draining.is_none() && self.stack_jobs.is_empty() {
                        return Err(crate::msg::keyed("error.nothing_is_being_captured", &[]));
                    }
                    let first = self.stopping_since.is_none();
                    self.begin_stopping();
                    return Ok(json!({ "already_stopped": !first, "waiting": true, "writing_frames": self.draining.as_ref().map(|d| d.queued()), "stacks_pending": self.stack_jobs.len() }));
                }
                self.last_capture = None;
                self.resume_after_flip = None;
                self.abort_job("stopped by user");
                self.begin_stopping();
                Ok(json!({}))
            }
        }
    }

    /// Stop was pressed (or a recording was stopped) with frames still queued for the disk or stacks still running: start reporting `capture.stopping`.
    fn begin_stopping(&mut self) {
        let queued = self.draining.as_ref().map(|d| d.queued());
        if queued.unwrap_or(0) == 0 && self.stack_jobs.is_empty() {
            return;
        }
        if self.stopping_since.is_none() {
            self.stopping_since = Some(Instant::now());
            self.event("capture_stop_waiting", json!({ "writing_frames": queued, "stacks_pending": self.stack_jobs.len() }));
        }
        self.step_stopping();
    }

    /// Keeps `capture.stopping` up to date and ends it when the buffer is written and the stacks are done (or when something new has started).
    fn step_stopping(&mut self) {
        let Some(since) = self.stopping_since else { return };
        let queued = self.draining.as_ref().map(|d| d.queued());
        let stacks = self.stack_jobs.len();
        let done = self.draining.is_none() && stacks == 0;
        if done || !matches!(self.job, Job::Idle) {
            self.stopping_since = None;
            self.status.capture.stopping = None;
            if done {
                self.event("capture_stopped_after_drain", json!({ "waited_s": since.elapsed().as_secs_f64() }));
            }
            self.publish();
            return;
        }
        self.status.capture.stopping = Some(crate::status::StoppingStatus { writing_frames: queued, stacks_pending: stacks, since_s: since.elapsed().as_secs_f64() });
        if self.last_publish.elapsed() >= Duration::from_millis(200) {
            self.publish();
        }
    }

    fn require_not_parked(&self) -> Result<(), String> {
        match self.mount_state.park {
            Some(ParkState::Parked) | Some(ParkState::Parking) => Err(crate::msg::keyed("error.the_mount_is_parked_unpark_it", &[])),
            _ => Ok(()),
        }
    }

    /// Reads the mount's real state every couple of seconds: it can be changed from outside (its own park
    /// button, another app), so the app must not assume it is still doing what we last told it.
    /// Asks the mount where it points: every 5 s (2 s while it slews). An iOptron's stop and tracking commands take 300 to 600 ms, but its position
    /// read (`:GEP#`) answered in 14 to 30 ms on a real HAE69C (2026-12-10): it is asked every second while the pad moves it (and for 3 s after
    /// the stop), every 5 s while it slews and every 10 s at rest, and every 30 s only if a read takes longer than 150 ms, because the engine
    /// thread waits for the reply. (Every 30 s it showed a stale position: a 1 degree pad move looked like no move at all.)
    fn pointing_every_ms(&self) -> u64 {
        let ioptron = self.mount.as_ref().is_some_and(|m| m.info().to_lowercase().contains("ioptron"));
        let pad = self.pad_axes.iter().any(|a| *a) || Instant::now() < self.manual_slew_until;
        let slewing = self.mount_state.slewing == Some(true);
        let slow_reply = self.pointing_read_ms.is_some_and(|ms| ms > 150);
        pointing_every_ms(ioptron, pad, slewing, slow_reply)
    }

    fn read_mount_pointing(&mut self) {
        let pad = self.pad_axes.iter().any(|a| *a) || Instant::now() < self.manual_slew_until;
        let slewing = self.mount_state.slewing == Some(true);
        let every_ms = self.pointing_every_ms();
        if self.last_pointing_read.is_some_and(|t| t.elapsed() < Duration::from_millis(every_ms)) {
            return;
        }
        self.last_pointing_read = Some(Instant::now());
        // one failed read (a slow mount that answered late) keeps the last position, whose age grows; a driver that has none reports nothing
        let t = Instant::now();
        let moving_now = slewing || pad || self.goto.is_some() || self.flip.is_some() || self.pulsing || t < self.pulse_settle_until || self.stop_watch.is_armed();
        match self.mount.as_mut().map(|m| m.equatorial()) {
            Some(Ok(p)) => { self.mount_pointing = p.map(|p| (p, Instant::now())); self.pointing_read_moving = moving_now; }
            Some(Err(_)) => {}
            None => self.mount_pointing = None,
        }
        self.pointing_read_ms = Some(t.elapsed().as_millis());
        // with no camera, or in Still mode, nothing else publishes between commands: the new reading (and its age) would not reach the status
        if self.camera.is_none() || self.manual_exposure { self.publish(); }
    }

    /// The camera, optics and mount a guiding calibration belongs to (None until there is a camera and a mount).
    fn cal_context(&self) -> Option<crate::calstore::Context> {
        let cam = self.status.camera.as_ref()?;
        // a simulated camera is the same one every time and means nothing on the sky: nothing is saved for it or restored to it
        if cam.driver == "simulator" { return None; }
        let m = self.mount.as_ref()?;
        let o = &self.status.optics;
        Some(crate::calstore::Context::new(&cam.name, o.effective_focal_mm, o.pixel_size_um, o.binning, &m.info()))
    }

    /// A guiding calibration saved for this camera, optics and mount comes back when none is in use (after a restart, or a mount that
    /// came back on USB), tried once for each such set-up. It cannot know whether the camera was turned in its holder since.
    fn maybe_restore_calibration(&mut self) {
        if self.calibration.is_some() || !matches!(self.guide, GuideState::Off) { return; }
        let Some(ctx) = self.cal_context() else { return };
        if self.cal_restore_tried.as_ref() == Some(&ctx) { return; }
        // a mount at home or parked points at nothing: its hour angle says nothing about the side of the pier the picture was made on (a mount
        // sent home after a flip read "east" and refused the calibration of the west side); wait until it points somewhere, then judge once
        if self.status.mount.as_ref().is_some_and(|m| !crate::calstore::side_can_be_judged(m.at_home, matches!(m.park, Some(ParkState::Parked)))) { return; }
        // the mount's side comes from its hour angle (issue #304): wait a little for its first position (the site is needed too)
        let waited = *self.cal_restore_since.get_or_insert_with(Instant::now);
        let ha = self.mount_meridian().map(|v| v.0);
        let slewing = self.status.mount.as_ref().is_some_and(|m| m.slewing == Some(true));
        // the side the mount was SENT to by a Go to or a flip, else (at rest) its hour angle: a slewing mount's hour angle is on the way (judge_side)
        let side_now = match crate::calstore::judge_side(self.sync_ha_ref, ha, slewing) {
            crate::calstore::Judged::Wait => return,
            crate::calstore::Judged::Side(s) => s,
        };
        if side_now.is_none() && ha.is_none() && self.site.is_some() && waited.elapsed() < Duration::from_secs(20) { return; }
        self.cal_restore_tried = Some(ctx.clone());
        self.cal_restore_since = None;
        let now = chrono::Utc::now().timestamp();
        let flip_turned = crate::config::read(self.storage.config_file()).get("last_flip")
            .filter(|f| f.get("turned_over").and_then(Value::as_bool) == Some(true)).and_then(|f| f.get("finished_unix")?.as_i64());
        let dec_pier = self.mount.as_ref().is_some_and(|m| m.dec_guide_follows_pier());
        let Some(r) = crate::calstore::restore(self.storage.config_file(), &ctx, now, side_now, flip_turned, dec_pier) else { return };
        let when = chrono::DateTime::from_timestamp(r.at, 0).map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default();
        match (r.cal, r.plan) {
            (Some(cal), plan) => {
                self.calibration = Some(cal);
                self.cal_side = side_now;
                let turned = plan == crate::calstore::Restore::TurnedOver;
                self.event("calibration_restored", json!({ "at": r.at, "turned_over": turned }));
                self.cal_restored_from = Some(when.clone());
                let extra = if turned { " It was turned over because the mount is on the other side of the pier than when it was made (a meridian flip since)." } else { "" };
                self.notice_key("info", "notice.the_guiding_calibration_from_is_in", &[("when", when.to_string()), ("extra", extra.to_string())]);
            }
            (None, plan) => {
                let why = match plan { crate::calstore::Restore::Refuse(w) => w, _ => "it could not be used".into() };
                self.event("calibration_not_restored", json!({ "at": r.at, "why": why }));
                // a refusal at a new session is normal (ADR 0037): the journal has it and the guiding card says it; no warning
                self.cal_refused_from = Some(when);
            }
        }
    }

    fn poll_mount(&mut self) {
        self.check_link();
        self.persist_mount_rate();
        self.maybe_learn_pointing();
        self.maybe_restore_calibration();
        // while a stop of ours is being confirmed the mount is read at the shortest gap the HAE69C can take (stopwatch::MIN_GAP), not every 2 s
        let every = if self.stop_watch.is_armed() { crate::stopwatch::MIN_GAP } else { Duration::from_secs(2) };
        if self.mount.is_none() || self.last_mount_poll.elapsed() < every {
            return;
        }
        self.last_mount_poll = Instant::now();
        if self.last_site_time_read.is_none_or(|t| t.elapsed() >= crate::sitetime::READ_INTERVAL) {
            self.read_mount_site_time();
            self.maybe_auto_sync_site_time();
        }
        self.read_mount_pointing();
        match self.mount.as_mut().map(|m| m.state()) {
            Some(Ok(st)) => {
                self.mount_poll_failures = 0;
                if let Some(t) = st.tracking {
                    // A move we made ourselves (the slew pad, a Go to, a flip, going home, guiding pulses, calibration) makes the AM3 report
                    // "not tracking" for as long as it lasts, and it tracks again by itself afterwards. That is not "the mount stopped":
                    // follow it silently. A stop with no move of ours behind it is reported after a few seconds, with the mount's reason.
                    let now = Instant::now();
                    let own_stop = self.own_stop_until.is_some_and(|u| now < u);
                    let moving = now < self.manual_slew_until || self.goto.is_some() || self.flip.is_some() || self.pulsing || now < self.pulse_settle_until
                        || matches!(self.guide, GuideState::Calibrating(_)) || own_stop;
                    if t == self.mount_tracking || t || moving {
                        if t != self.mount_tracking {
                            log::info!("mount tracking is now {}{}", if t { "on" } else { "off" }, if own_stop { " (after our own stop)" } else if moving { " (it is moving)" } else { " (changed outside SkyCtl)" });
                        }
                        self.mount_tracking = t;
                        self.tracking_off_since = None;
                        self.tracking_off_noticed = false;
                    } else {
                        let since = *self.tracking_off_since.get_or_insert(now);
                        if now.duration_since(since) >= Duration::from_secs(6) && !self.tracking_off_noticed {
                            self.tracking_off_noticed = true;
                            let why = self.mount.as_mut().and_then(|m| m.why_not_tracking());
                            if why.as_deref() == Some("it is tracking") {
                                self.tracking_off_since = None; // the flag was a blip: the mount says it tracks
                            } else {
                                log::info!("mount tracking is now off (changed outside SkyCtl): {}", why.as_deref().unwrap_or("no reason given"));
                                self.event("mount_stopped_tracking", json!({ "why": why }));
                                if !matches!(self.guide, GuideState::Off) {
                                    self.stop_guiding_quietly();
                                    self.status.error = Some(crate::msg::keyed("error.the_mount_stopped_tracking_changed_on", &[]));
                                }
                                self.notice_key("warning", "notice.mount_stopped_tracking", &[("reason", why.unwrap_or_else(|| "it gave no reason".into()))]);
                                self.mount_tracking = false;
                            }
                        }
                    }
                }
                let changed = st != self.mount_state;
                if changed {
                    self.journal_mount_changes(&st);
                }
                self.mount_state = st;
                self.verify_our_stop(st.slewing);
                if changed {
                    self.publish(); // the state can change under us; show it now, not at the next command
                }
            }
            Some(Err(e)) => {
                self.mount_poll_failures += 1;
                if self.mount_poll_failures == 3 {
                    // A dead link (e.g. the mount re-enumerated on USB and our handle is stale): drop it and keep
                    // retrying the remembered device, instead of showing a mount that no longer answers.
                    log::warn!("lost contact with the mount: {e}");
                    self.event("mount_link_lost", json!({ "link": "usb_or_serial" }));
                    self.stop_guiding_quietly();
                    self.mount = None;
                    self.mount_tracking = false;
                    self.mount_state = MountState::default();
                    self.mount_poll_failures = 0;
                    self.status.error = Some(crate::msg::keyed("error.lost_contact_with_the_mount_reconnecting", &[("e", e.to_string())]));
                    if self.startup.enabled && self.startup.mount.is_some() {
                        self.auto_until = Some(Instant::now() + Duration::from_secs(600));
                    }
                }
            }
            None => {}
        }
    }

    /// Confirms a stop WE sent (MountStop, the slew pad's release): see stopwatch.rs for the observations, the hypothesis and the two rules.
    /// Observed on the HAE69C: a stop is not always obeyed while the mount moves, and every command takes 300 to 600 ms. HYPOTHESIS: a
    /// command that arrives while the firmware is busy is dropped. So: inside a 5 s window after our own stop, while the mount still says
    /// "slewing", send `:Q#` again (3 times at most, 700 ms apart), and log every step. Outside that window, and for a motion we did not start
    /// (a hand controller, ASIAIR, the iOptron app on the same mount), NOTHING is sent: stopping someone else's move would be a worse bug
    /// than the one fixed here. Keep the window and the "not ours" rule when changing this. Pulses (guiding, calibration) are not part of it.
    fn verify_our_stop(&mut self, slewing: Option<bool>) {
        use crate::stopwatch::Verdict;
        let now = Instant::now();
        // anything of ours that moves the mount now: a stop to confirm is then void (we started a new move), and "not ours" does not apply
        let new_motion = self.goto.is_some() || self.flip.is_some() || self.pulsing || now < self.pulse_settle_until || matches!(self.guide, GuideState::Calibrating(_));
        if new_motion {
            self.stop_watch.disarm();
        }
        let ours = new_motion || now < self.manual_slew_until || self.pad_axes.iter().any(|a| *a);
        match self.stop_watch.observe(now, slewing, ours) {
            Verdict::Nothing => {}
            Verdict::Confirmed { latency_ms, retries } => self.event("mount_stop_confirmed", json!({ "latency_ms": latency_ms, "retries": retries })),
            Verdict::Retry { attempt, since_ms } => {
                let reply = self.mount.as_mut().map(|m| m.stop_again().map_err(|e| e.to_string()));
                let (reply, error) = match reply { Some(Ok(r)) => (Some(r), None), Some(Err(e)) => (None, Some(e)), None => (None, None) };
                self.event("mount_stop_retry", json!({ "attempt": attempt, "since_stop_ms": since_ms, "reply": reply, "error": error }));
            }
            Verdict::Unconfirmed { retries, since_ms } => {
                self.event("mount_stop_unconfirmed", json!({ "retries": retries, "since_stop_ms": since_ms }));
                self.notice_key("warning", "notice.the_mount_still_reports_moving_after", &[]);
                self.publish();
            }
            Verdict::NotOurs => self.event("mount_moving_not_ours", json!({ "note": "the mount reports slewing and nothing of ours is moving it: nothing is sent" })),
        }
    }

    /// The mount is back: the "lost contact, reconnecting" message was true a moment ago and is not any more.
    fn clear_lost_mount_message(&mut self) {
        if self.status.error.as_deref().is_some_and(|e| e.starts_with("lost contact with the mount")) {
            self.status.error = None;
        }
    }

    /// A Bluetooth link that dropped: stop guiding, drop the driver (which sends a stop where the link still allows
    /// it) and let the auto-reconnect retry. The mount is never left believed-connected while the link is gone.
    /// What the mount's own state changed since the last read, said once each (the journal, ADR 0054): a client that was away learns it.
    fn journal_mount_changes(&self, st: &MountState) {
        let old = &self.mount_state;
        if old.slewing == Some(true) && st.slewing == Some(false) {
            self.event("mount_slew_finished", json!({}));
        }
        if old.tracking.is_some() && st.tracking.is_some() && old.tracking != st.tracking {
            self.event("mount_tracking_changed", json!({ "tracking": st.tracking, "ours": self.goto.is_some() || self.flip.is_some() || self.pulsing }));
        }
        if old.at_home.is_some() && st.at_home.is_some() && old.at_home != st.at_home {
            self.event("mount_home_changed", json!({ "at_home": st.at_home }));
        }
    }

    fn check_link(&mut self) {
        let lost = self.mount.as_ref().and_then(|m| m.link()).is_some_and(|l| l.kind == "ble" && !l.up);
        if !lost {
            return;
        }
        log::warn!("Bluetooth link to the mount lost");
        self.event("mount_link_lost", json!({ "link": "ble" }));
        self.stop_guiding_quietly();
        if let Some(m) = self.mount.as_mut() {
            let _ = m.stop();
        }
        self.disconnect_mount();
        self.status.error = Some(crate::msg::keyed("error.the_bluetooth_link_to_the_mount", &[]));
        if self.startup.enabled && self.startup.mount.is_some() {
            self.auto_until = Some(Instant::now() + Duration::from_secs(600));
            self.last_auto_try = Instant::now() - Duration::from_secs(5);
        }
        self.publish();
    }

    fn require_idle(&self) -> Result<(), String> {
        if !matches!(self.job, Job::Idle) {
            Err(crate::msg::keyed("error.a_capture_is_running", &[]))
        } else if let Some(d) = &self.draining {
            Err(crate::msg::keyed("error.still_writing_buffered_frames_to_disk", &[("queued", d.queued().to_string())]))
        } else {
            Ok(())
        }
    }

    /// The RAM buffer for the sequence that starts now, in frames: measured ONCE here and kept until the sequence ends (nothing shrinks it
    /// while it runs). `burst_hint` is the frames of the longest burst when known. If it cannot hold two bursts, says so now, with the numbers
    /// and what to change (ADR 0034).
    fn size_buffer(&mut self, frame_bytes: u64, burst_hint: Option<f64>) -> usize {
        self.refresh_memory();
        let m = self.status.memory.clone();
        let hint = if self.after.mode == AfterMode::Video { None } else { burst_hint };
        let plan = crate::memory::plan_buffer(frame_bytes, self.buffer_mb, m.available_mb, crate::memory::stacker_headroom_mb(&m), hint);
        self.buffer_cap = plan.frames;
        self.event("buffer_sized", json!({ "frames": plan.frames, "frame_mb": frame_bytes as f64 / 1048576.0, "configured_mb": self.buffer_mb, "available_mb": m.available_mb,
            "stacker_headroom_mb": crate::memory::stacker_headroom_mb(&m), "stacker_private_peak_mb": m.stacker_private_peak_mb, "stacker_peak_mb": m.stacker_peak_mb, "burst_frames": hint, "two_bursts_frames": plan.two_bursts, "holds_two_bursts": plan.holds_two, "limit": plan.limit }));
        if !plan.holds_two {
            let text = crate::memory::too_small_text(&plan, frame_bytes, hint.unwrap_or(0.0), m.available_mb);
            self.notice("warning", text);
        }
        plan.frames
    }

    /// Reads the machine's, the recorder's and the stacker's memory into the status (the ring of the recording that runs, too).
    fn refresh_memory(&mut self) {
        let mut m = crate::memory::sample(self.bridge.pid());
        let ring = match &self.job {
            Job::Capture(j) => j.sink.ring(),
            _ => self.draining.as_ref().and_then(|d| d.ring()),
        };
        if let Some(r) = ring {
            m.ring_frames = Some(r.n_slots());
            m.ring_mb = Some((r.n_slots() as u64 * r.slot_stride() as u64) / 1048576);
        }
        self.status.memory = m;
        self.mem_at = Some(Instant::now());
    }

    /// Every 5 s: the memory sample for the status and the session log, a line in the events once a minute while something records, and a
    /// notice (at most every 30 minutes) when the machine is running out: the recorder, the stacker and the free memory in one sentence.
    fn watch_memory(&mut self) {
        if self.mem_at.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) {
            return;
        }
        self.refresh_memory();
        let busy = !matches!(self.job, Job::Idle) || self.draining.is_some();
        let m = self.status.memory.clone();
        if busy && self.mem_event_at.map_or(true, |t| t.elapsed() >= Duration::from_secs(60)) {
            self.mem_event_at = Some(Instant::now());
            self.event("memory", json!(m));
        }
        let low = match (m.available_mb, m.total_mb) {
            (Some(a), Some(t)) => a < 300 || a * 20 < t,
            _ => false,
        };
        if busy && low && self.low_mem_noticed.map_or(true, |t| t.elapsed() >= Duration::from_secs(1800)) {
            self.low_mem_noticed = Some(Instant::now());
            let f = |v: Option<u64>| v.map_or("unknown".to_string(), |v| format!("{v} MB"));
            self.notice("warning", format!("Memory is running low: {} free; the recorder holds {}, the stacker {}, the frame buffer {}. The kernel may stop the stacker, or the recorder, to get memory back. Stop the recording and start it again to give memory back, or lower the RAM buffer in Settings, Advanced.", f(m.available_mb), f(m.app_rss_mb), f(m.stacker_rss_mb), f(m.ring_mb)));
        }
    }
    /// Re-reads the region of interest from the camera into the status.
    fn refresh_roi(&mut self) {
        self.status.roi = self.camera.as_ref().and_then(|c| {
            let (r, (sw, sh)) = (c.roi()?, c.sensor_size()?);
            Some(RoiStatus { x: r.x, y: r.y, width: r.width, height: r.height, sensor_width: sw, sensor_height: sh, limits: c.roi_limits() })
        });
    }

    /// A dark, flat or flat dark run is taking frames: what the master depends on (exposure, gain, offset, bit depth) is held until it ends.
    /// The region, binning and read mode are held by `require_idle` already.
    fn require_not_calibrating(&self) -> Result<(), String> {
        if matches!(self.job, Job::Flats(_) | Job::Darks(_)) { Err(crate::msg::keyed("error.not_while_a_dark_or_flat_is_being_taken", &[])) } else { Ok(()) }
    }
    fn require_not_flats(&self) -> Result<(), String> {
        if matches!(self.job, Job::Flats(_)) { Err(crate::msg::keyed("error.not_while_capturing_flats", &[])) } else { Ok(()) }
    }
    fn data_dir(&self) -> PathBuf {
        self.storage.dir()
    }
    fn require_capture_ready(&mut self) -> Result<(), String> {
        if self.camera.is_none() {
            return Err(crate::msg::keyed("error.no_camera_open", &[]));
        }
        self.require_idle()?;
        let dir = self.storage.ensure_ready()?;
        // direct writes, if wanted and if this drive allows them; if not, the normal way, said out loud
        let problem = if self.direct_io { skyctl_capture::direct_io_supported(&dir).err() } else { None };
        skyctl_capture::set_direct_io(self.direct_io && problem.is_none());
        if let Some(p) = &problem {
            self.event("direct_io_unavailable", json!({ "why": p }));
            self.notice_key("warning", "notice.direct_writes_are_switched_on_but", &[("p", p.to_string())]);
        }
        self.status.capture.direct_io = self.direct_io_state(problem);
        Ok(())
    }
    fn direct_io_state(&self, problem: Option<String>) -> DirectIoStatus {
        DirectIoStatus { wanted: self.direct_io, active: self.direct_io && problem.is_none(), problem }
    }
    fn require_ready_to_guide(&self, need_cal: bool) -> Result<(), String> {
        self.require_not_parked()?;
        if self.tracker.is_none() {
            return Err(crate::msg::keyed("error.start_tracking_first", &[]));
        }
        if self.lost {
            return Err(crate::msg::keyed("error.target_is_lost", &[]));
        }
        if self.mount.is_none() {
            return Err(crate::msg::keyed("error.no_mount_connected", &[]));
        }
        if !self.mount_tracking {
            return Err(crate::msg::keyed("error.enable_the_mount_s_sky_tracking", &[]));
        }
        if need_cal && self.calibration.is_none() {
            return Err(crate::msg::keyed("error.calibrate_first", &[]));
        }
        if !matches!(self.guide, GuideState::Off) {
            return Err(crate::msg::keyed("error.already_calibrating_guiding", &[]));
        }
        Ok(())
    }

    fn open_camera(&mut self, driver: &str, id: &str) -> Result<(), String> {
        self.close_camera();
        let d = self.drivers.iter().find(|d| d.name() == driver).ok_or(format!("unknown driver {driver}"))?;
        #[cfg(not(test))]
        let mut cam = d.open(id).map_err(s)?;
        #[cfg(test)]
        let mut cam = match scenarios::camera_hook(&self.storage.dir(), &self.sky, id) { Some(c) => c, None => d.open(id).map_err(s)? }; // the scenario harness: a ledger of what the camera was told
        let info = cam.info();
        // The read mode the user chose for this camera comes first: it changes the frame size and the ranges of the controls read next. A refusal is a log line, not a failure.
        if cam.read_modes().len() > 1 {
            if let Some(i) = self.camera_controls.get(&format!("{}/{}", info.driver, info.id)).and_then(|v| v.get(READ_MODE_KEY)).and_then(|v| v.as_u64()) {
                if let Err(e) = cam.set_read_mode(i as usize) {
                    log::warn!("camera {}: the saved read mode {i} was not applied: {e}", info.name);
                }
            }
        }
        let mut controls = cam.controls().map_err(s)?;
        // Re-apply what was last set on this camera (exposure, gain, ...), so a reboot comes back as it was.
        if let Some(saved) = self.camera_controls.get(&format!("{}/{}", info.driver, info.id)).and_then(|v| v.as_object()) {
            let mut ids: Vec<&String> = saved.keys().collect();
            ids.sort_by_key(|k| k.as_str() != "high_bit_depth"); // the output format first: it can change the others' limits
            for id in ids {
                if let (Some(v), Some(c)) = (saved[id].as_f64(), controls.iter_mut().find(|c| &c.id == id)) {
                    let v = v.clamp(c.min, c.max);
                    if cam.set_control(id, v).is_ok() {
                        c.value = v;
                    }
                }
            }
        }
        self.camera_pixel_um = cam.pixel_size_um();
        self.frame_wait = Instant::now();
        let bayer = cam.bayer().map(|b| b.name());
        let (binning, binning_modes) = (cam.binning(), cam.binning_modes());
        let choices = choices_of(cam.as_ref());
        self.status.camera = Some(CameraStatus { driver: info.driver, id: info.id, name: info.name, controls, choices, bayer, binning, binning_modes, ..Default::default() });
        self.load_calibration_for_camera();
        let usb = crate::storage::camera_usb_speed(&self.status.camera.as_ref().map(|c| c.name.clone()).unwrap_or_default());
        if let Some(c) = self.status.camera.as_mut() {
            c.usb = usb.map(|speed_mbps| crate::status::UsbLinkStatus { speed_mbps, slow: crate::storage::usb_link_is_slow(&c.name, speed_mbps) });
        }
        self.frame_since_open = false;
        self.manual_exposure = false;
        self.expose_pending = false;
        self.measured_scale = None; // another camera, another pixel: what a plate solve measured is not carried over
        self.camera = Some(cam);
        self.refresh_roi();
        self.refresh_cooler();
        Ok(())
    }

    /// Reads the cooler into the status (an uncooled camera gets `available: false`).
    fn refresh_cooler(&mut self) {
        let st = self.camera.as_mut().and_then(|c| c.cooler());
        let Some(c) = self.status.camera.as_mut() else { return };
        c.cooler = match st {
            Some(s) => CoolerView {
                available: true, on: s.on, target_c: s.target_c, target_min_c: s.target_min_c, target_max_c: s.target_max_c,
                power_pct: s.power_pct, temp_c: c.temperature_c, fan: s.fan, heater: s.heater,
            },
            None => CoolerView::default(),
        };
    }

    fn connect_mount(&mut self, driver: &str, device: Option<&str>) -> Result<(), String> {
        self.disconnect_mount();
        let opts = skyctl_mount::ConnectOptions { ble_token: crate::config::read(self.storage.config_file()).get("zwo_ble_token").and_then(|v| v.as_str()).map(String::from) };
        #[cfg(test)]
        if let Some(m) = crate::stopwatch::test_support::take(driver) {
            self.adopt_mount(m);
            return Ok(());
        }
        let m = skyctl_mount::connect_with(driver, device, &self.sky, &opts).map_err(s)?;
        self.adopt_mount(m);
        Ok(())
    }

    /// The key the rate record of the connected mount goes under: its model, as the guiding calibration is keyed.
    fn mount_rate_key(&self) -> Option<String> {
        self.mount.as_ref().map(|m| crate::calstore::mount_model(&m.info()))
    }

    /// The rate the app last set for this mount, and when, if the record is not older than a week.
    fn recorded_mount_rate(&self) -> Option<(TrackingRate, i64)> {
        let key = self.mount_rate_key()?;
        let rec = crate::config::read(self.storage.config_file()).get("mount_rates")?.get(&key)?.clone();
        let rate: TrackingRate = serde_json::from_value(rec.get("rate")?.clone()).ok()?;
        let at = rec.get("at")?.as_i64()?;
        ((0..=7 * 86400).contains(&(chrono::Utc::now().timestamp() - at))).then_some((rate, at))
    }

    /// Writes the rate the app has set to the record when it changed, so that a mount that cannot report it shows it after a restart. A change
    /// also ends the "this is the app's own record" note, since the owner or the app has just set it again.
    fn persist_mount_rate(&mut self) {
        let Some(key) = self.mount_rate_key() else { return };
        if self.rate_persisted == Some(self.mount_rate) { return; }
        self.rate_persisted = Some(self.mount_rate);
        self.rate_record = None;
        let mut all = crate::config::read(self.storage.config_file()).get("mount_rates").and_then(|v| v.as_object().cloned()).unwrap_or_default();
        all.insert(key, json!({ "rate": self.mount_rate, "at": chrono::Utc::now().timestamp() }));
        let _ = crate::config::set(self.storage.config_file(), "mount_rates", Value::Object(all));
    }

    // ---- the mount's pointing offset per pier side (ADR 0047, issue #280) ----

    fn load_pointing(&mut self) {
        let key = self.mount_rate_key();
        self.pointing = key
            .and_then(|k| crate::config::read(self.storage.config_file()).get("pointing_offsets")?.get(&k).cloned())
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        self.pointing_centred_since = None;
        self.pointing_used = None;
        self.pointing_prompt_after = None;
    }

    fn save_pointing(&self) {
        let Some(key) = self.mount_rate_key() else { return };
        let mut all = crate::config::read(self.storage.config_file()).get("pointing_offsets").and_then(|v| v.as_object().cloned()).unwrap_or_default();
        if self.pointing.is_empty() {
            all.remove(&key);
        } else {
            all.insert(key, serde_json::to_value(self.pointing).unwrap_or_default());
        }
        let _ = crate::config::set(self.storage.config_file(), "pointing_offsets", Value::Object(all));
    }

    /// The pier side the mount is on for an offset: the side it took when it was last sent somewhere (the hour angle's sign then), or, when that
    /// is not known (after a restart), the sign of its hour angle now, away from the meridian. A mount left unflipped past the meridian is still on
    /// its first side, which is why the current hour angle is not used first.
    fn pointing_side(&self) -> Option<crate::calstore::Side> {
        use crate::calstore::Side;
        crate::calstore::pointing_side_of(self.sync_ha_ref, self.mount_meridian().map(|v| v.0))
    }

    /// Adds the learned offset for the side the mount takes for a target at `pos` (RA hours, Dec degrees).
    fn with_pointing_offset(&mut self, pos: (f64, f64), now_unix: f64) -> ((f64, f64), Option<crate::pointing::Used>) {
        use crate::calstore::Side;
        let Some(site) = self.site else { return (pos, None) };
        let ha = hour_angle_wrapped(skyctl_tracking::solar::local_sidereal_hours(now_unix, site.longitude), pos.0);
        let Some(side) = Side::from_hour_angle_checked(ha) else { return (pos, None) };
        match self.pointing.offset_for(side, now_unix as i64) {
            Some(u) => {
                self.pointing_used = Some(u);
                (crate::pointing::apply(pos, u.dra_deg, u.ddec_deg), Some(u))
            }
            None => {
                self.pointing_used = None;
                (pos, None)
            }
        }
    }

    /// The target of a flip: the target's true position now plus the offset of the side the mount is going to (its own, or derived from the side it
    /// is on and the flip jump); `base` (the recorded pointing carried forward, as before) when no offset is known.
    fn flip_target_with_offset(&mut self, base: (f64, f64), truth_now: (f64, f64), now_unix: f64) -> ((f64, f64), Option<crate::pointing::Used>) {
        use crate::calstore::Side;
        let Some(cur) = self.pointing_side() else { return (base, None) };
        let new = match cur { Side::East => Side::West, Side::West => Side::East };
        match self.pointing.offset_for(new, now_unix as i64) {
            Some(u) => {
                self.pointing_used = Some(u);
                (crate::pointing::apply(truth_now, u.dra_deg, u.ddec_deg), Some(u))
            }
            None => (base, None),
        }
    }

    /// After a Go to or a flip: in a few seconds, if the object has not been learned from yet, the screen asks the owner to centre it and say so.
    fn arm_pointing_prompt(&mut self) {
        if self.target_body().is_some() {
            self.pointing_prompt_after = Some(Instant::now() + Duration::from_secs(POINTING_PROMPT_AFTER_S));
        }
    }

    fn pointing_prompt(&self) -> Option<String> {
        let t = self.pointing_prompt_after?;
        let now = Instant::now();
        if now < t || now > t + Duration::from_secs(600) || self.goto.is_some() || self.flip.is_some() {
            return None;
        }
        Some(match self.target_body()? { None => "sun".to_string(), Some(b) => b.id().to_string() })
    }

    fn pointing_status(&self) -> Option<crate::status::PointingOffsetStatus> {
        let side = self.pointing_side()?;
        let now = chrono::Utc::now().timestamp();
        let u = self.pointing.offset_for(side, now)?;
        let at = match side { crate::calstore::Side::East => self.pointing.east, crate::calstore::Side::West => self.pointing.west }.map_or(now, |o| o.at);
        Some(crate::status::PointingOffsetStatus { side: side.word().to_string(), dra_deg: u.dra_deg, ddec_deg: u.ddec_deg, age_s: (now - at).max(0), derived: u.derived, old: u.old })
    }

    /// Where the camera's frame sits on the sensor (the whole sensor, or the region of interest, binned or not).
    fn region_geometry(&self) -> Option<skyctl_tracking::flip::RegionGeometry> {
        let cam = self.status.camera.as_ref()?;
        Some(match &self.status.roi {
            Some(r) => skyctl_tracking::flip::RegionGeometry { sensor_w: r.sensor_width as f64, sensor_h: r.sensor_height as f64, origin_x: r.x as f64, origin_y: r.y as f64, scale: r.width as f64 / (cam.width.max(1) as f64) },
            None => skyctl_tracking::flip::RegionGeometry::whole_frame(cam.width as f64, cam.height as f64),
        })
    }

    /// Whether the offset can be learned from the object now, and why not when it cannot. `force`: the owner pressed the button. `Centred`: the
    /// object is on the optical axis well enough (5 percent of the sensor's short side by itself, 8 percent for the button). `OffCentre` (the button only):
    /// it is further out and `learn_pointing` has to correct for where it is; `d_frame` is its position minus the optical axis in picture pixels.
    fn pointing_ready(&self, force: bool, now: Instant) -> Result<Readiness, String> {
        if self.site.is_none() { return Err(crate::msg::keyed("error.set_your_site_first_more_site", &[])); }
        if self.mount.is_none() { return Err(crate::msg::keyed("error.no_mount_connected", &[])); }
        let moving = self.mount_state.slewing == Some(true) || self.goto.is_some() || self.flip.is_some() || self.pulsing
            || now < self.pulse_settle_until || now < self.manual_slew_until || matches!(self.guide, GuideState::Calibrating(_));
        if moving { return Err(crate::msg::keyed("error.the_mount_is_moving_learn_it", &[])); }
        if self.status.mount.as_ref().is_some_and(|ms| ms.at_home == Some(true) || matches!(ms.park, Some(ParkState::Parked) | Some(ParkState::Parking))) {
            return Err(crate::msg::keyed("error.the_mount_is_at_home_or", &[]));
        }
        if !force && !self.mount_tracking { return Err(crate::msg::keyed("error.the_mount_is_not_tracking", &[])); }
        if self.target_body().is_none() { return Err(crate::msg::keyed("error.choose_the_sun_moon_or_planet", &[])); }
        let loc = self.status.sun.as_ref().filter(|_| !self.sun_held).ok_or("the object is not found in the picture")?;
        if !force && self.status.tracking.as_ref().map_or(true, |t| t.lost) { return Err(crate::msg::keyed("error.the_target_is_lost", &[])); }
        let g = self.region_geometry().ok_or("no camera open")?;
        let (sw, sh) = (g.sensor_w, g.sensor_h);
        let p = g.to_sensor(loc.pos);
        let off_px = ((p.x - sw / 2.0).powi(2) + (p.y - sh / 2.0).powi(2)).sqrt();
        let limit = if force { 0.08 } else { 0.05 };
        let off_centre = off_px > limit * sw.min(sh);
        if off_centre && !force {
            return Err(crate::msg::keyed("error.the_object_is_px_from_the", &[("off_px", format!("{:.0}", off_px))]));
        }
        // a mount that is read every 5 s (a Sky-Watcher) or every 10 s at rest (an iOptron) has a position as old as that: the limit follows the
        // interval the engine reads at (twice it, never under 3 s), and the reading must not be one taken while the mount still moved
        match self.mount_pointing {
            Some((_, at)) if at.elapsed() <= pointing_max_age(self.pointing_every_ms()) => {}
            _ => return Err(crate::msg::keyed("error.the_mount_s_position_has_not", &[])),
        }
        if self.pointing_read_moving { return Err(crate::msg::keyed("error.the_mount_s_position_was_read", &[])); }
        // the picture's pixels (the sensor's, divided by the region's scale), not the sensor's: that is what the calibration and the scale are in
        let d_frame = Vec2::new((p.x - sw / 2.0) / g.scale, (p.y - sh / 2.0) / g.scale);
        Ok(if off_centre { Readiness::OffCentre { d_frame, off_px } } else { Readiness::Centred })
    }

    /// Why an object off the optical axis cannot be used for the offset, or what to correct it by: (east, north) in degrees on the sky, the object
    /// minus the axis. Only the owner's button gets here, and only with a calibration for this side of the pier (see `pointing::object_off_axis`).
    fn off_centre_correction(&self, d_frame: Vec2, off_px: f64, side: crate::calstore::Side, centre_it: &str) -> Result<(f64, f64), String> {
        let cal = self.calibration.ok_or_else(|| format!("the object is {off_px:.0} px from the middle of the sensor and there is no guiding calibration to say which way the picture is turned: calibrate guiding, or {centre_it}"))?;
        if self.cal_side != Some(side) {
            return Err(crate::msg::keyed("error.the_object_is_px_from_the_2", &[("off_px", format!("{:.0}", off_px)), ("word", crate::msg::term(side.word())), ("centre_it", centre_it.to_string())]));
        }
        let signs = self.mount.as_ref().and_then(|m| m.guide_sky_signs())
            .ok_or_else(|| format!("the object is {off_px:.0} px from the middle of the sensor and this mount's guide directions on the sky are not known: {centre_it}"))?;
        let scale = self.status.optics.measured_scale_arcsec_px.or(self.status.optics.scale_arcsec_per_px).filter(|s| *s > 0.0)
            .ok_or_else(|| format!("the object is {off_px:.0} px from the middle of the sensor and the picture's scale is not known (set the focal length and the pixel size, or plate solve): {centre_it}"))?;
        let dec_pier = self.mount.as_ref().is_some_and(|m| m.dec_guide_follows_pier());
        let (e, n) = crate::pointing::off_centre_correction(d_frame, &cal, scale, signs, dec_pier, side).ok_or("the guiding calibration could not be used")?;
        let deg = (e * e + n * n).sqrt();
        if deg > crate::pointing::OFF_CENTRE_MAX_DEG {
            return Err(format!("the object is {off_px:.0} px ({deg:.2} degrees) from the middle of the sensor: more than {} degrees is too far to correct for, {centre_it}", crate::pointing::OFF_CENTRE_MAX_DEG));
        }
        Ok((e, n))
    }

    /// Takes the object: `mount position - the object's true position`, for the side the mount is on. An object off the optical axis (the button only)
    /// is corrected for where it is in the picture.
    fn learn_pointing(&mut self, force: bool, now: Instant) -> Result<Learned, String> {
        let ready = self.pointing_ready(force, now)?;
        let target = self.target_body().ok_or("no target")?;
        let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        let truth = self.target_equatorial(Some(target), unix).ok_or("the target's position is not known")?;
        let ((ra, dec), _) = self.mount_pointing.ok_or("the mount's position is not known")?;
        let side = self.pointing_side().ok_or("which side of the pier the mount is on is not known yet (not within 3 minutes of the meridian, and send it somewhere first)")?;
        let (mut dra, mut ddec) = crate::pointing::measure((ra, dec), truth);
        let mut off_centre = None;
        if let Readiness::OffCentre { d_frame, off_px } = ready {
            let (e, n) = self.off_centre_correction(d_frame, off_px, side, "centre the object (within 8 percent of the sensor from its middle) and press it again")?;
            let (cra, cdec) = crate::pointing::corrected_offset((dra, ddec), (e, n));
            // the safety net against a wrong sign: a value learned with the object centred, on this side, in the last 12 hours must agree
            if let Some(r) = self.pointing.centred_reference(side, unix as i64) {
                if !crate::pointing::agree((cra, cdec), r, crate::pointing::REFERENCE_AGREE_DEG) {
                    return Err(format!("the object is {off_px:.0} px from the middle of the sensor; corrected for that the offset is {cra:+.2} and {cdec:+.2} degrees, but with the object centred it was {:+.2} and {:+.2} (more than {} degrees apart): not saved, the picture's orientation may not be what the guiding calibration says; centre the object and press it again", r.0, r.1, crate::pointing::REFERENCE_AGREE_DEG));
                }
            }
            off_centre = Some((off_px, (e, n)));
            dra = cra;
            ddec = cdec;
        }
        // a planet's centroid is rougher than the Sun's or the Moon's limb
        let weight = match target { Some(b) if b != skyctl_tracking::bodies::Body::Moon => 0.4, _ => 1.0 };
        if !self.pointing.learn_as(side, dra, ddec, weight, unix as i64, off_centre.is_none()) {
            return Err(format!("an offset of {dra:+.2} and {ddec:+.2} degrees is too large to be the mount's: the wrong thing is centred"));
        }
        self.save_pointing();
        self.pointing_last_learn = Some(now);
        self.pointing_prompt_after = None;
        let used = self.pointing.offset_for(side, unix as i64).ok_or("not stored")?;
        let (off_px, corrected) = off_centre.map(|(p, (e, n))| (Some(p), Some((e * e + n * n).sqrt()))).unwrap_or((None, None));
        self.event("pointing_offset_learned", json!({ "side": side.word(), "mount_minus_truth_dra_deg": dra, "mount_minus_truth_ddec_deg": ddec, "weight": weight, "smoothed": used, "n": match side { crate::calstore::Side::East => self.pointing.east, crate::calstore::Side::West => self.pointing.west }.map(|o| o.n),
            "off_centre_px": off_px, "corrected_deg": corrected, "correction_east_north_deg": off_centre.map(|(_, (e, n))| [e, n]) }));
        Ok(Learned { used, off_centre })
    }

    /// Learns by itself when the object has been centred for a while (the owner centred it, or the Go to did); quiet when it is not.
    fn maybe_learn_pointing(&mut self) {
        let now = Instant::now();
        if !matches!(self.pointing_ready(false, now), Ok(Readiness::Centred)) {
            self.pointing_centred_since = None;
            return;
        }
        let since = *self.pointing_centred_since.get_or_insert(now);
        if now.saturating_duration_since(since) >= Duration::from_secs(5) && self.pointing_last_learn.map_or(true, |t| now.saturating_duration_since(t) >= Duration::from_secs(30)) {
            let _ = self.learn_pointing(false, now);
            self.pointing_last_learn = Some(now);
        }
    }

    fn adopt_mount(&mut self, m: Box<dyn Mount>) {
        self.mount = Some(m);
        // Connecting never changes the mount's tracking; read back what it is actually doing.
        self.mount_tracking = false;
        self.mount_state = MountState::default();
        if let Some(Ok(st)) = self.mount.as_mut().map(|m| m.state()) {
            self.mount_tracking = st.tracking.unwrap_or(false);
            self.mount_state = st;
        }
        // the rate the mount holds, not the engine's default (a reconnect used to show Solar while the mount was on the lunar rate, #216)
        self.rate_record = None;
        if let Some(Ok(Some(r))) = self.mount.as_mut().map(|m| m.tracking_rate()) {
            self.mount_rate = r;
        } else if let Some((r, at)) = self.recorded_mount_rate() {
            // a mount that cannot report its rate (Sky-Watcher, OnStep): the last rate the app set for it, kept across a restart (#368)
            self.mount_rate = r;
            self.rate_record = Some((r, at));
            self.event("mount_rate_from_record", json!({ "rate": rate_word(r), "at": at }));
        }
        self.rate_persisted = Some(self.mount_rate); // only a change from here on is written
        self.load_pointing();
        self.mount_site_time = None;
        self.mount_reports_site_time = None;
        self.site_time_sent = None;
        self.last_site_time_read = None;
        self.auto_sync_done = false;
        self.read_mount_site_time();
        self.maybe_auto_sync_site_time();
    }

    /// Sends the Pi's saved site and clock to the mount and reads them back. Moves nothing. `auto`: the engine did it by itself on connecting.
    fn sync_site_time_now(&mut self, auto: bool) -> Result<(), String> {
        if self.mount.is_none() {
            return Err(crate::msg::keyed("error.no_mount_connected", &[]));
        }
        let site = self.site.ok_or("set your site first: Settings > Site and clock (latitude and longitude), or Use my location on the Aim tab")?;
        self.require_not_parked()?;
        if self.mount_state.slewing == Some(true) || self.goto.is_some() || self.flip.is_some() {
            return Err(crate::msg::keyed("error.the_mount_is_slewing_wait_until", &[]));
        }
        let now = unix_now_f64();
        let st = SiteTime { latitude_deg: site.latitude, longitude_east_deg: site.longitude, unix_secs: now as i64, utc_offset_minutes: local_offset_minutes() };
        let before = self.mount_site_time.map(|(m, ..)| m);
        self.mount.as_mut().ok_or("no mount connected")?.set_site_time(&st).map_err(|e| e.to_string())?;
        self.site_time_sent = Some(st.unix_secs);
        self.read_mount_site_time();
        self.event(if auto { "mount_site_time_auto_sync" } else { "mount_site_time_sync" }, json!({ "latitude": site.latitude, "longitude_east": site.longitude, "unix": st.unix_secs, "utc_offset_minutes": st.utc_offset_minutes,
            "mount_before": before.map(|m| json!({ "latitude": m.latitude_deg, "longitude_east": m.longitude_east_deg, "unix": m.unix_secs, "utc_offset_minutes": m.utc_offset_minutes })),
            "ntp_synchronized": self.ntp_sync }));
        Ok(())
    }

    /// Once per connection, when the mount's clock or place is off and the Pi's own clock is trustworthy, sends the Pi's site and time
    /// (setting `auto_sync_site_time`, on by default). A mount without a clock battery restarts from a default time at every power-up, so it needs this
    /// every session; nothing is sent when the Pi's clock is not synchronised to a time server (it could be the wrong one), when no site is saved,
    /// or while the mount moves. These are set commands that move nothing.
    fn maybe_auto_sync_site_time(&mut self) {
        if self.auto_sync_done || self.mount.is_none() {
            return;
        }
        if !self.auto_sync_pref {
            return;
        }
        let Some(site) = self.site else { return };
        let can_set = self.mount.as_ref().is_some_and(|m| m.can_set_site_time());
        if self.mount_reports_site_time.is_none() || (self.mount_site_time.is_none() && !can_set) {
            return; // nothing read yet (try again at the next read), or nothing that could be sent
        }
        if self.ntp_sync != Some(true) || self.mount_state.slewing == Some(true) || self.goto.is_some() || self.flip.is_some() {
            return; // try again at the next read
        }
        self.auto_sync_done = true;
        let compared = self.mount_site_time.map(|(mst, _, at)| crate::sitetime::compare(mst, Some((site.latitude, site.longitude)), unix_now_f64(), local_offset_minutes(), at));
        let Some(why) = auto_send_why(compared) else { return };
        match self.sync_site_time_now(true) {
            Ok(()) => log::info!("mount: sent the Pi's site and time ({why})"),
            Err(e) => self.status.error = Some(crate::msg::keyed("error.could_not_send_the_site_and", &[("e", e.to_string())])),
        }
    }

    /// Asks the mount for its own site and clock (read-only) and keeps the answer with the Pi's clock at that moment. A mount that cannot
    /// say leaves nothing; a failed read keeps the last answer and is tried again at the next interval.
    fn read_mount_site_time(&mut self) {
        self.last_site_time_read = Some(Instant::now());
        let before = unix_now_f64();
        match self.mount.as_mut().map(|m| m.read_site_time()) {
            Some(Ok(Some(mst))) => {
                let after = unix_now_f64();
                self.mount_site_time = Some((mst, (before + after) / 2.0, after as i64));
                self.mount_reports_site_time = Some(true);
            }
            Some(Ok(None)) => {
                self.mount_site_time = None;
                self.mount_reports_site_time = Some(false);
            }
            Some(Err(e)) => log::warn!("reading the mount's site and time: {e}"),
            None => {}
        }
    }

    /// Writes changed camera control values to the settings file once they have settled for a moment.
    fn flush_controls(&mut self) {
        if self.controls_dirty.is_some_and(|t| t.elapsed() >= Duration::from_millis(1500)) {
            self.controls_dirty = None;
            let _ = crate::config::set(self.storage.config_file(), "camera_controls", Value::Object(self.camera_controls.clone()));
        }
    }

    fn save_startup(&self) {
        let _ = crate::config::set(self.storage.config_file(), "startup", serde_json::to_value(&self.startup).unwrap_or_default());
    }

    /// Reconnects the remembered camera / mount (they may take a while to appear after boot or a USB hiccup).
    /// Never switches on mount tracking.
    fn auto_connect_tick(&mut self) {
        let Some(until) = self.auto_until else { return };
        if !self.startup.enabled {
            self.auto_until = None;
            return;
        }
        // Looking for the remembered camera and mount goes on after the first minutes, only more slowly: a device that lost its power or was plugged in
        // later (the camera ran out of battery on 2026-11-29) is picked up when it is back, without anyone opening the app and pressing Connect.
        let patient = Instant::now() > until;
        if self.last_auto_try.elapsed() < Duration::from_secs(if patient { 20 } else { 5 }) {
            return;
        }
        self.last_auto_try = Instant::now();
        let mut changed = false;
        if self.camera.is_none() && !self.camera_gave_up {
            if let Some((driver, id)) = self.startup.camera.clone() {
                match self.open_camera(&driver, &id) {
                    Ok(()) => { log::info!("reconnected camera {driver}/{id}"); changed = true; }
                    Err(e) => log::debug!("auto camera {driver}/{id}: {e}"),
                }
            }
        }
        if let Some(rx) = &self.pending_mount {
            match rx.try_recv() {
                Ok(Ok(m)) => {
                    self.pending_mount = None;
                    if self.mount.is_none() && self.startup.mount.is_some() {
                        self.adopt_mount(m);
                        log::info!("reconnected mount over Bluetooth (tracking stays off)");
                        self.event("mount_reconnected", json!({ "driver": "bluetooth" }));
                        self.clear_lost_mount_message();
                        changed = true;
                    }
                }
                Ok(Err(e)) => { self.pending_mount = None; log::debug!("auto mount (Bluetooth): {e}"); }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => self.pending_mount = None,
            }
        }
        if self.mount.is_none() && self.pending_mount.is_none() {
            if let Some((driver, device)) = self.startup.mount.clone() {
                if device.as_deref().is_some_and(|d| d.starts_with(skyctl_mount::BLE_PREFIX)) {
                    // Bluetooth may take many seconds (the mount might not be advertising): never on the engine thread.
                    let (tx, rx) = std::sync::mpsc::channel();
                    let (sky, dev) = (self.sky.clone(), device.clone());
                    let opts = skyctl_mount::ConnectOptions { ble_token: crate::config::read(self.storage.config_file()).get("zwo_ble_token").and_then(|v| v.as_str()).map(String::from) };
                    let spawned = std::thread::Builder::new().name("ble-connect".into()).spawn(move || {
                        let _ = tx.send(skyctl_mount::connect_with(&driver, dev.as_deref(), &sky, &opts).map_err(|e| e.to_string()));
                    });
                    if spawned.is_ok() { self.pending_mount = Some(rx); }
                } else {
                match self.connect_mount(&driver, device.as_deref()) {
                    Ok(()) => { log::info!("reconnected mount {driver} {device:?} (tracking stays off)"); self.event("mount_reconnected", json!({ "driver": driver })); self.clear_lost_mount_message(); changed = true; }
                    Err(e) => log::debug!("auto mount {driver}: {e}"),
                }
                }
            }
        }
        let done = (self.camera.is_some() || self.startup.camera.is_none() || self.camera_gave_up) && (self.mount.is_some() || self.startup.mount.is_none()) && self.pending_mount.is_none();
        if done {
            self.auto_until = None;
        }
        if changed {
            self.publish();
        }
    }

    /// The focuser must not turn while frames are being taken (the focus would change under them).
    fn require_no_recording(&self, what: &str) -> Result<(), String> {
        match &self.job {
            Job::Capture(_) | Job::Darks(_) | Job::Flats(_) | Job::Prominence(_) => Err(crate::msg::keyed("error.while_a_recording_runs_it_would", &[("what", what.to_string())])),
            _ => Ok(()),
        }
    }

    fn open_focuser(&mut self, driver: &str, id: &str) -> Result<(), String> {
        let d = self.focuser_drivers.iter().find(|d| d.name() == driver).ok_or_else(|| format!("no focuser driver {driver}"))?;
        let mut dev = d.open(id).map_err(s)?;
        let settings = dev.settings().map_err(s)?;
        let state = dev.state().map_err(s)?;
        log::info!("focuser {driver}/{id} open: {} at {}", dev.name(), state.position);
        self.event("focuser_open", json!({ "driver": driver, "id": id, "name": dev.name(), "position": state.position }));
        self.focuser = Some(OpenFocuser { driver: driver.into(), id: id.into(), dev, target: None, settings, state });
        self.refresh_focuser_status();
        Ok(())
    }

    fn close_focuser(&mut self) {
        self.focuser = None;
        self.status.focuser = None;
    }

    fn refresh_focuser_status(&mut self) {
        self.status.focuser = self.focuser.as_ref().map(|f| crate::status::FocuserStatus {
            driver: f.driver.clone(),
            id: f.id.clone(),
            name: f.dev.name(),
            firmware: f.dev.firmware(),
            position: f.state.position,
            target: f.target,
            moving: f.state.moving,
            hand_control: f.state.hand_control,
            temperature_c: f.state.temperature_c,
            max_step: f.settings.max_step,
            hardware_max_step: f.dev.hardware_max_step(),
            backlash: f.settings.backlash,
            reverse: f.settings.reverse,
            beep: f.settings.beep,
            setup: self.setups.active.clone(),
            setup_position: self.setups.active_setup().and_then(|s| s.focuser_position),
            autofocus: self.autofocus_status(),
        });
    }

    /// Stops waiting to power the Pi off (the owner switched it off, or something said not to), with a notice when there is a reason to give.
    fn power_off_disarm(&mut self, why: Option<&str>) {
        if self.power_off.take().is_some() {
            self.event("power_off_cancelled", json!({ "why": why }));
            if let Some(w) = why { self.notice("warning", w.to_string()); }
            self.status.power_off = None;
            self.publish();
        }
    }

    /// A recording finished by itself: if powering off is armed, the mount goes home (once, if the recording was not already asked to), and the Pi waits
    /// for it and for the stacking, then counts down. Not with the camera's cooler on.
    fn power_off_after_capture(&mut self, home_done: bool) {
        // the cooler: when either the power-off or the cooler switch is armed, a cooler that is on is switched off at once
        let cooler_on = self.status.camera.as_ref().is_some_and(|c| c.cooler.available && c.cooler.on);
        let cooler_only = self.cooler_off_armed.take().is_some();
        if (cooler_only || self.power_off.is_some()) && cooler_on {
            let r = self.handle(Command::SetCooler { req: skyctl_core::CoolerRequest { on: Some(false), target_c: None, fan: None, heater: None } });
            match r {
                Ok(_) => {
                    self.event("cooler_off_when_done", json!({}));
                    self.notice_key("info", "notice.the_recording_is_finished_the_camera", &[]);
                }
                Err(e) => {
                    self.notice_key("error", "notice.the_recording_is_finished_but_the", &[("e", e.to_string())]);
                    if self.power_off.is_some() { self.power_off_disarm(Some("The Pi was not powered off: the cooler is still on.")); }
                    return;
                }
            }
        }
        if self.power_off.is_none() { return; }
        let now = Instant::now();
        let phase = if self.mount.is_some() {
            if !home_done { self.home_after_capture(); }
            PowerOffPhase::WaitingMount
        } else {
            PowerOffPhase::WaitingStacker
        };
        if let Some(p) = self.power_off.as_mut() { p.phase = phase; p.since = now; }
        self.event("power_off_waiting", json!({ "phase": match phase { PowerOffPhase::WaitingMount => "mount", _ => "stacker" } }));
        self.step_power_off();
    }

    /// Moves the power-off along: the cooler off, the mount home, the stacking done, the countdown, then the power-off itself.
    fn step_power_off(&mut self) {
        if self.cooler_off_armed.is_some_and(|t| t.elapsed() > POWER_OFF_ARMED_FOR) {
            self.cooler_off_armed = None;
            self.notice_key("warning", "notice.switching_the_cooler_off_was_armed", &[]);
        }
        let cooler_armed = self.cooler_off_armed.is_some();
        if self.status.cooler_off_when_done != cooler_armed { self.status.cooler_off_when_done = cooler_armed; self.publish(); }
        let Some(po) = self.power_off.as_ref() else {
            if self.status.power_off.is_some() { self.status.power_off = None; }
            let available = power_off_available();
            if self.status.power_off_available != available { self.status.power_off_available = available; self.publish(); }
            return;
        };
        let now = Instant::now();
        let (phase, since, armed_at, until) = (po.phase, po.since, po.armed_at, po.countdown_until);
        if now.duration_since(armed_at) > POWER_OFF_ARMED_FOR {
            self.power_off_disarm(Some("Powering the Pi off was armed for 24 hours and no recording finished: it is switched off again."));
            return;
        }
        match phase {
            PowerOffPhase::Armed => {}
            PowerOffPhase::WaitingMount => {
                let home = self.mount.is_none() || self.status.mount.as_ref().is_some_and(|m| m.at_home == Some(true) || matches!(m.park, Some(ParkState::Parked)));
                if home {
                    if let Some(p) = self.power_off.as_mut() { p.phase = PowerOffPhase::WaitingStacker; p.since = now; }
                } else if now.duration_since(since) > POWER_OFF_MOUNT_WAIT {
                    self.power_off_disarm(Some("The mount did not reach home in 10 minutes, so the Pi was not powered off."));
                    return;
                }
            }
            PowerOffPhase::WaitingStacker => {
                let idle = matches!(self.job, Job::Idle) && self.draining.is_none() && self.stack_jobs.is_empty();
                if idle {
                    if let Some(p) = self.power_off.as_mut() { p.phase = PowerOffPhase::Countdown; p.countdown_until = Some(now + power_off_countdown()); }
                    self.notice_key("warning", "notice.pi_powers_off_countdown", &[("seconds", power_off_countdown().as_secs().to_string())]);
                } else if now.duration_since(since) > POWER_OFF_STACKER_WAIT {
                    self.power_off_disarm(Some("The stacking did not finish in 3 hours, so the Pi was not powered off."));
                    return;
                }
            }
            PowerOffPhase::Countdown => {
                if !matches!(self.job, Job::Idle) {
                    self.power_off_disarm(Some("A new recording started: the Pi will not be powered off."));
                    return;
                }
                if until.is_some_and(|u| now >= u) {
                    self.power_off_now();
                    return;
                }
            }
        }
        let po = self.power_off.as_ref().unwrap();
        let st = match po.phase {
            PowerOffPhase::Armed => PowerOffStatus { phase: "armed", seconds_left: None, message: "Armed: when a recording finishes by itself the mount goes home, the stacking finishes and the Pi powers off.".into() },
            PowerOffPhase::WaitingMount => PowerOffStatus { phase: "waiting_mount", seconds_left: None, message: "The recording finished: waiting for the mount to reach home.".into() },
            PowerOffPhase::WaitingStacker => PowerOffStatus { phase: "waiting_stacker", seconds_left: None, message: "Waiting for the stacking and the files to be written.".into() },
            PowerOffPhase::Countdown => {
                let left = po.countdown_until.map_or(0.0, |u| u.saturating_duration_since(now).as_secs_f64()).ceil() as u32;
                PowerOffStatus { phase: "countdown", seconds_left: Some(left), message: format!("The Pi powers off in {left} s.") }
            }
        };
        let available = power_off_available();
        if self.status.power_off.as_ref() != Some(&st) || self.status.power_off_available != available {
            self.status.power_off = Some(st);
            self.status.power_off_available = available;
            self.publish();
        }
    }

    fn power_off_now(&mut self) {
        self.event("power_off", json!({}));
        log::warn!("the recording finished by itself and powering off was armed: powering the Pi off");
        self.power_off = None;
        self.status.power_off = None;
        #[cfg(test)]
        { POWER_OFF_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst); }
        #[cfg(not(test))]
        if power_off_dry_run() {
            self.notice_key("warning", "notice.dry_run_the_pi_would_be", &[]);
        } else {
            match std::process::Command::new("systemctl").arg("poweroff").output() {
                Ok(o) if o.status.success() => {}
                Ok(o) => self.notice_key("error", "notice.pi_power_off_failed", &[("reason", String::from_utf8_lossy(&o.stderr).trim().to_string())]),
                Err(e) => self.notice_key("error", "notice.the_pi_could_not_be_powered", &[("e", e.to_string())]),
            }
        }
        self.publish();
    }

    /// Plays the rehearsed eclipse: sets the simulated Moon's place from the wall clock, and ends it when the Moon has gone.
    fn step_rehearsal(&mut self) {
        let Some(r) = self.rehearsal.as_ref() else { return };
        if !self.status.camera.as_ref().is_some_and(|c| c.driver == "simulator") || self.camera.is_none() {
            self.end_rehearsal("the simulated camera was closed");
            return;
        }
        let t = r.started.elapsed().as_secs_f64();
        let play = r.scenario_s / r.speed;
        let progress = if t < REH_LEAD_S { 0.0 }
            else if t < REH_LEAD_S + play { (t - REH_LEAD_S) * r.speed / r.scenario_s }
            else { 1.0 + 0.2 * ((t - REH_LEAD_S - play) / 10.0).min(1.0) };
        if t > REH_LEAD_S + play + REH_TAIL_S {
            self.end_rehearsal("finished");
            return;
        }
        let ratio = self.sim_moon_ratio();
        let half = 0.5 * (ratio - 1.0).abs() / (ratio + 1.0);
        let phase = if t < REH_LEAD_S { "lead" } else if progress >= 1.0 { "tail" }
            else if r.mode == "total" && (progress - 0.5).abs() < half { "totality" }
            else if r.mode == "annular" && (progress - 0.5).abs() < half { "annular" }
            else if progress < 0.5 { "partial" } else { "partial_out" };
        let (mode, speed, totality_s, depth_pct) = (r.mode, r.speed, r.totality_s, r.depth_pct);
        let changed = (progress - r.last_progress).abs() >= 0.0004;
        if changed {
            if let Some(cam) = self.camera.as_mut() { let _ = cam.set_control("sim_eclipse", progress); }
        }
        let want_status = self.rehearsal.as_ref().is_some_and(|r| r.last_status.elapsed() >= Duration::from_secs(1));
        if let Some(r) = self.rehearsal.as_mut() {
            if changed { r.last_progress = progress; }
            if want_status { r.last_status = Instant::now(); }
        }
        if want_status {
            self.status.rehearsal = Some(RehearsalStatus { mode, phase, progress: progress.min(1.2), wall_elapsed_s: t, wall_total_s: REH_LEAD_S + play + REH_TAIL_S, speed, totality_s, depth_pct });
            self.publish();
        }
    }

    fn end_rehearsal(&mut self, why: &str) {
        if self.rehearsal.take().is_some() {
            if let Some(cam) = self.camera.as_mut() {
                let _ = cam.set_control("sim_eclipse", 0.0);
                let _ = cam.set_control("sim_eclipse_miss", 0.0);
                let _ = cam.set_control("sim_moon_ratio", skyctl_camera::simulator::MOON_RADIUS_RATIO);
                self.remember_sim_control("sim_moon_ratio", skyctl_camera::simulator::MOON_RADIUS_RATIO);
            }
            self.status.rehearsal = None;
            self.event("rehearsal_end", json!({ "why": why }));
            self.publish();
        }
    }

    fn autofocus_status(&self) -> Option<AutofocusStatus> {
        match &self.autofocus {
            Some(a) => Some(AutofocusStatus { state: "running".into(), message: a.message.clone(), step: a.idx.min(a.plan.len()), of: a.plan.len(), points: a.points.clone(), best: a.best, start: a.start }),
            None => self.autofocus_result.clone(),
        }
    }

    /// Ends the sweep with a state and a message that stay on the screen until the next one.
    fn finish_autofocus(&mut self, state: &str, message: &str) {
        if let Some(a) = self.autofocus.take() {
            self.event("autofocus_end", json!({ "state": state, "message": message, "best": a.best, "points": a.points }));
            self.autofocus_result = Some(AutofocusStatus { state: state.into(), message: message.into(), step: a.points.len(), of: a.plan.len(), points: a.points, best: a.best, start: a.start });
            self.refresh_focuser_status();
            self.publish();
        }
    }

    /// Where the sweep goes next. Called from the loop; cheap when nothing is due.
    fn step_autofocus(&mut self) {
        let Some(mut a) = self.autofocus.take() else { return };
        let fail = if self.focuser.is_none() { Some("The focuser stopped answering.") }
            else if self.camera.is_none() || self.focus.is_none() { Some("Focus assist was switched off or the camera closed.") }
            else if self.require_no_recording("").is_err() { Some("A recording started: the focuser must not move under it.") }
            else if self.focuser.as_ref().map_or(false, |f| f.state.hand_control) { Some("The focuser is being turned with its hand controller.") }
            else if a.phase_since.elapsed() > AF_TIMEOUT { Some("Timed out waiting for the focuser or for a score (is the target in view, the cap off, the exposure right?).") }
            else { None };
        if let Some(m) = fail {
            self.autofocus = Some(a);
            self.finish_autofocus("failed", m);
            return;
        }
        let moving = self.focuser.as_ref().map_or(false, |f| f.target.is_some() || f.state.moving);
        let mut changed = false;
        match a.phase {
            AfPhase::Moving | AfPhase::Returning if !moving => {
                if let Some(t) = a.moves.pop_front() {
                    let f = self.focuser.as_mut().unwrap();
                    match f.dev.move_to(t) {
                        Ok(()) => { f.target = Some(t); f.state.moving = true; self.last_focuser_poll = Instant::now() - Duration::from_secs(10); }
                        Err(e) => { let m = format!("The focuser refused a move: {e}"); self.autofocus = Some(a); self.finish_autofocus("failed", &m); return; }
                    }
                } else if a.phase == AfPhase::Moving {
                    a.phase = AfPhase::Settling(Instant::now() + AF_SETTLE);
                    a.message = format!("Point {} of {}: letting the picture settle", a.idx + 1, a.plan.len());
                    changed = true;
                } else {
                    let m = a.message.clone();
                    let st = if a.best.is_some() { "done" } else { "failed" };
                    self.autofocus = Some(a);
                    self.finish_autofocus(st, &m);
                    return;
                }
            }
            AfPhase::Settling(until) if Instant::now() >= until => {
                let f = self.focus.as_mut().unwrap();
                let now = Instant::now();
                f.burst.clear();
                f.burst_started = now;
                a.t0 = now.duration_since(f.started).as_secs_f64();
                a.phase = AfPhase::Measuring;
                a.phase_since = now;
                a.message = format!("Point {} of {}: measuring", a.idx + 1, a.plan.len());
                changed = true;
            }
            AfPhase::Measuring => {
                let f = self.focus.as_ref().unwrap();
                let fresh: Vec<[f64; 3]> = f.history.iter().filter(|h| h[0] > a.t0).copied().collect();
                if fresh.len() >= a.bursts {
                    let k = fresh.len() as f64;
                    let score = fresh.iter().map(|h| h[1]).sum::<f64>() / k;
                    let err = fresh.iter().map(|h| h[2]).fold(0.0, f64::max) / k.sqrt();
                    let pos = self.focuser.as_ref().map_or(a.plan[a.idx], |f| f.state.position);
                    a.points.push([pos as f64, score, err]);
                    a.idx += 1;
                    a.phase_since = Instant::now();
                    if a.idx < a.plan.len() {
                        a.moves.push_back(a.plan[a.idx]);
                        a.phase = AfPhase::Moving;
                        a.message = format!("Moving to point {} of {}", a.idx + 1, a.plan.len());
                    } else {
                        // analysis: the sharpest point, refined by a parabola through it and its neighbours
                        let backlash = self.focuser.as_ref().map_or(0, |f| f.settings.backlash);
                        let (target, msg) = analyse_sweep(&a.points, a.start);
                        let margin = backlash.max(100);
                        let from = self.focuser.as_ref().map_or(0, |f| f.state.position);
                        match target {
                            Some(t) => {
                                a.best = Some(t);
                                if t < from { a.moves.push_back(t.saturating_sub(margin)); }
                                a.moves.push_back(t);
                            }
                            None => { if a.start < from { a.moves.push_back(a.start.saturating_sub(margin)); } a.moves.push_back(a.start); }
                        }
                        a.message = msg;
                        a.phase = AfPhase::Returning;
                    }
                    changed = true;
                }
            }
            _ => {}
        }
        self.autofocus = Some(a);
        if changed { self.refresh_focuser_status(); self.publish(); }
    }

    /// Reads the focuser (four times a second while it moves, every two seconds otherwise) and publishes what changed. A focuser that stops
    /// answering is dropped with a notice, and the remembered one is tried again every few seconds.
    fn poll_focuser(&mut self) {
        let Some(f) = self.focuser.as_mut() else {
            if self.startup.enabled && self.last_focuser_try.elapsed() >= Duration::from_secs(5) {
                self.last_focuser_try = Instant::now();
                if let Some((driver, id)) = self.startup.focuser.clone() {
                    if self.open_focuser(&driver, &id).is_ok() { self.publish(); }
                }
            }
            return;
        };
        let every = if f.state.moving || f.target.is_some() { Duration::from_millis(250) } else { Duration::from_secs(2) };
        if self.last_focuser_poll.elapsed() < every { return; }
        self.last_focuser_poll = Instant::now();
        match f.dev.state() {
            Ok(st) => {
                let changed = st.position != f.state.position || st.moving != f.state.moving || st.hand_control != f.state.hand_control || st.temperature_c.map(|t| (t * 10.0).round()) != f.state.temperature_c.map(|t| (t * 10.0).round());
                if f.target.is_some() && !st.moving {
                    f.target = None; // it is there
                }
                f.state = st;
                if changed {
                    self.refresh_focuser_status();
                    self.publish();
                }
            }
            Err(e) => {
                let name = f.dev.name();
                self.close_focuser();
                self.notice_key("error", "notice.the_focuser_stopped_answering_it_is", &[("name", name.to_string()), ("e", e.to_string())]);
                self.publish();
            }
        }
    }

    fn close_camera(&mut self) {
        self.rehearsal = None;
        self.status.rehearsal = None;
        self.sun_model.reset();
        self.occluder.reset();
        self.status.occluder = None;
        self.camera = None;
        self.focus = None;
        self.status.focus = FocusStatus::default();
        self.status.roi = None;
        self.camera_pixel_um = None;
        self.status.camera = None;
        self.last_frame = None;
        self.tracker = None;
        self.status.tracking = None;
        self.stop_guiding_quietly();
    }

    fn disconnect_mount(&mut self) {
        self.sync_ha_ref = None;
        self.pending_mount = None;
        self.stop_guiding_quietly();
        self.mount = None;
        self.mount_tracking = false;
        self.mount_state = MountState::default();
        self.calibration = None;
        self.cal_side = None;
    }

    fn stop_guiding_quietly(&mut self) {
        self.guide_hold = None;
        self.dead = None;
        let was_active = !matches!(self.guide, GuideState::Off);
        if was_active { self.event("guiding_stop", json!({})); }
        self.guide = GuideState::Off;
        self.status.guiding.target = None;
        self.status.guiding.error_px = None;
        if was_active {
            if let Some(m) = self.mount.as_mut() {
                let _ = m.guide(RadPerSec(0.0), RadPerSec(0.0));
            }
        }
    }

    /// The Moon's radius over the Sun's in the simulated camera's scene (what it draws): 1.1 unless a test or a rehearsal made it an annular one.
    fn sim_moon_ratio(&self) -> f64 {
        self.status.camera.as_ref().and_then(|c| c.controls.iter().find(|d| d.id == "sim_moon_ratio")).map_or(skyctl_camera::simulator::MOON_RADIUS_RATIO, |d| d.value)
    }

    /// While guiding: `Some(true)` when it holds the middle of the frame, `Some(false)` when it holds another place (what a resume puts back); `None` when not guiding.
    fn guide_was_centred(&self) -> Option<bool> {
        matches!(self.guide, GuideState::Guiding(_)).then(|| match (self.status.guiding.target, self.last_frame.as_ref()) {
            (Some((x, y)), Some(f)) => (x - f.width as f64 / 2.0).abs() < f.width as f64 * 0.08 && (y - f.height as f64 / 2.0).abs() < f.height as f64 * 0.08,
            _ => true,
        })
    }

    /// Writes what a restart of the service (an update, a crash) would need to put tracking and guiding back (`resume` in the config), every 20 seconds
    /// while a real camera tracks a target: never for the simulator, so a test or a demo is not resumed. Anything the user does to stop clears it.
    /// Every two seconds: the power readings become the status, and three rules run. A Raspberry Pi's under-voltage is said once per episode and counted;
    /// a falling battery is warned about (15 and 10 percent) and, at the chosen level while it discharges, the recording is stopped and flushed (and the
    /// computer powered off, if that is switched on); and the computer is kept awake when the settings and the machine call for it.
    fn step_power(&mut self, force: bool) {
        if !force && self.last_power_step.elapsed() < Duration::from_secs(2) { return; }
        self.last_power_step = Instant::now();
        let now = Instant::now();
        let snap = self.power_override.clone().unwrap_or_else(|| self.power_src.lock().map(|g| g.clone()).unwrap_or_default());
        let sdk = self.sdk_src.lock().map(|g| g.clone()).unwrap_or_default();
        if sdk != self.status.camera_sdk {
            if let Some(p) = sdk.first() { self.event("camera_sdk_problem", json!({ "driver": p.driver, "kind": p.kind, "product": p.product })); }
            self.status.camera_sdk = sdk;
        }
        let toup = crate::sdkcheck::toupcam_info();
        if toup != self.status.toupcam_sdk { self.status.toupcam_sdk = toup; }
        let qhy = crate::sdkcheck::qhy_info();
        if qhy != self.status.qhy_sdk { self.status.qhy_sdk = qhy; }
        let recording = !matches!(self.job, Job::Idle);

        // the supply
        let uv = snap.pi.as_ref().is_some_and(|p| p.undervoltage_now);
        if uv && !self.uv_prev {
            self.uv_events += 1;
            self.uv_since = Some(now);
            self.uv_stopped = false;
            self.event("undervoltage_start", json!({ "input_v": snap.pi.as_ref().and_then(|p| p.input_v), "recording": recording }));
            self.notice_key("warning", "notice.the_power_supply_is_too_weak", &[]);
        } else if !uv && self.uv_prev {
            self.event("undervoltage_end", json!({ "seconds": self.uv_since.map(|t| t.elapsed().as_secs()) }));
            self.uv_since = None;
        }
        self.uv_prev = uv;
        if let Some(v) = snap.pi.as_ref().and_then(|p| p.input_v) { self.lowest_v = Some(self.lowest_v.map_or(v, |l| l.min(v))); }
        let uv_stop_s = self.power_settings.undervoltage_stop_s;
        if uv && uv_stop_s > 0.0 && !self.uv_stopped && recording && self.uv_since.is_some_and(|t| t.elapsed().as_secs_f64() >= uv_stop_s) {
            self.uv_stopped = true;
            self.event("undervoltage_stop", json!({ "after_s": uv_stop_s }));
            self.abort_job("under-voltage");
            self.notice_key("error", "notice.the_power_supply_stayed_too_weak", &[("uv_stop_s", format!("{:.0}", uv_stop_s))]);
        }

        // the battery
        if let Some(level) = self.batt_warn.next(snap.battery.as_ref()) {
            let pct = snap.battery.as_ref().map_or(0.0, |b| b.percent);
            self.event("battery_low", json!({ "percent": pct, "warning": level }));
            self.notice(if level <= 10 { "error" } else { "warning" }, format!("The battery is at {pct:.0}% and not charging. Plug in the computer, or the recording will be stopped and saved when it is nearly empty{}.", if self.power_settings.low_battery_stop { format!(" ({:.0}%)", self.power_settings.low_battery_percent) } else { " (that is switched off in More, Power)".to_string() }));
        }
        let level = self.power_settings.low_battery_percent;
        if self.low_stop.is_none() && self.low_batt.stop_now(self.power_settings.low_battery_stop, level, snap.battery.as_ref()) {
            let pct = snap.battery.as_ref().map_or(0.0, |b| b.percent);
            let poweroff = self.power_settings.low_battery_poweroff;
            self.event("low_battery_stop", json!({ "percent": pct, "recording": recording, "power_off": poweroff }));
            if recording { self.abort_job("battery"); }
            self.notice("error", format!("The battery is at {pct:.0}%: {}{}", if recording { "the recording was stopped and flushed to the drive to protect it." } else { "nothing was recording." }, if poweroff { " The computer powers off in 20 seconds." } else { "" }));
            self.low_stop = Some(LowBatteryStop { at: now, poweroff_at: poweroff.then(|| now + Duration::from_secs(20)) });
        }
        let charged = snap.battery.as_ref().is_some_and(|b| b.charging || b.on_ac || b.percent > level + 5.0);
        if charged && self.low_stop.is_some() {
            // power is back: a power-off that was scheduled is cancelled, and a second fall can stop again
            if self.low_stop.as_ref().is_some_and(|l| l.poweroff_at.is_some()) {
                self.event("power_off_cancelled", json!({ "why": "power is back" }));
                self.notice_key("info", "notice.power_is_back_the_computer_will", &[]);
            }
            self.low_stop = None;
        }
        if let Some(at) = self.low_stop.as_ref().and_then(|l| l.poweroff_at) {
            let flushed = self.status.capture.buffer_queued == 0 && matches!(self.job, Job::Idle);
            if now >= at && (flushed || self.low_stop.as_ref().is_some_and(|l| l.at.elapsed() > Duration::from_secs(60))) {
                if let Some(l) = self.low_stop.as_mut() { l.poweroff_at = None; }
                self.low_battery_poweroff();
            }
        }

        // the computer is kept awake
        let busy = recording || self.tracker.is_some() || matches!(self.guide, GuideState::Guiding(_) | GuideState::Calibrating(_));
        let want = crate::power::want_awake(&self.power_settings.keep_awake, busy, snap.can_sleep, snap.has_lid);
        if want && self.awake.is_none() && now >= self.awake_retry {
            let taken = if self.power_override.is_some() { Ok(crate::power::AwakeLock::fake()) } else { crate::power::AwakeLock::take("SkyCtl is recording, tracking or guiding") };
            match taken {
                Ok(l) => { self.awake = Some(l); self.awake_error = None; self.event("awake_on", json!({ "mode": self.power_settings.keep_awake })); }
                Err(e) => { self.awake_error = Some(e); self.awake_retry = now + Duration::from_secs(30); }
            }
        } else if !want && self.awake.is_some() {
            self.awake = None;
            self.event("awake_off", json!({}));
        }
        if !want { self.awake_error = None; }

        // the status, published only when something in it changed
        let ps = PowerStatus {
            is_pi: snap.is_pi, pi: snap.pi.clone(), battery: snap.battery.clone(), can_sleep: snap.can_sleep, has_lid: snap.has_lid,
            settings: self.power_settings.clone(), awake_held: self.awake.is_some(), awake_error: self.awake_error.clone(),
            undervoltage_events: self.uv_events, lowest_input_v: self.lowest_v,
            low_battery_action: self.low_stop.as_ref().map(|l| if l.poweroff_at.is_some() { "poweroff" } else { "stopped" }),
        };
        let sig = serde_json::to_string(&ps).unwrap_or_default();
        if sig != self.power_sig {
            self.power_sig = sig;
            self.status.power = ps;
            self.publish();
        }
    }

    /// Powers the computer off after the low-battery stop has flushed what was recording (same permission and dry run as the power-off of a finished recording).
    fn low_battery_poweroff(&mut self) {
        self.event("power_off", json!({ "why": "battery" }));
        #[cfg(test)]
        { POWER_OFF_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst); }
        #[cfg(not(test))]
        if power_off_dry_run() {
            self.notice_key("warning", "notice.dry_run_the_computer_would_be", &[]);
        } else if !power_off_available() {
            self.notice_key("error", "notice.the_battery_is_nearly_empty_and", &[]);
        } else {
            match std::process::Command::new("systemctl").arg("poweroff").output() {
                Ok(o) if o.status.success() => {}
                Ok(o) => self.notice_key("error", "notice.computer_power_off_failed", &[("reason", String::from_utf8_lossy(&o.stderr).trim().to_string())]),
                Err(e) => self.notice_key("error", "notice.the_computer_could_not_be_powered", &[("e", e.to_string())]),
            }
        }
    }

    fn persist_resume(&mut self) {
        if self.last_resume_save.elapsed() < Duration::from_secs(20) { return; }
        self.last_resume_save = Instant::now();
        if self.status.camera.as_ref().map_or(true, |c| c.driver == "simulator") { return; }
        let Some(t) = self.status.tracking.as_ref().filter(|t| t.mode != "anchor") else { return };
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let _ = crate::config::set(self.storage.config_file(), "resume", resume_to_json(t.mode, t.radius, self.guide_was_centred(), at));
    }

    fn clear_resume(&mut self) {
        self.resume_after_drop = None;
        self.last_resume_save = Instant::now() - Duration::from_secs(3600);
        let _ = crate::config::set(self.storage.config_file(), "resume", serde_json::Value::Null);
    }

    /// A control set on the simulated camera by the engine itself (a rehearsal): the status copy of its value follows, as it does for `SetControl`.
    fn remember_sim_control(&mut self, id: &str, value: f64) {
        if let Some(c) = self.status.camera.as_mut().and_then(|c| c.controls.iter_mut().find(|c| c.id == id)) { c.value = value; }
    }

    /// Counts a USB problem that was SEEN (a camera that stopped answering, a capture drive that vanished or failed a write) and says so once
    /// with what is known: never a prediction from how the ports are used. `kind` is `camera` or `drive`.
    fn note_usb_trouble(&mut self, kind: &'static str, why: &str) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        self.usb_events.push((now, kind));
        let count = |k: &str, since: u64| self.usb_events.iter().filter(|(t, kk)| *kk == k && *t >= since).count() as u32;
        let hour = now.saturating_sub(3600);
        let drive_link = self.storage.info().link_mbps;
        let camera_link = self.status.camera.as_ref().and_then(|c| c.usb.as_ref()).map(|u| u.speed_mbps);
        let t = crate::status::UsbTroubleStatus {
            camera_drops: count("camera", 0), camera_drops_hour: count("camera", hour),
            drive_losses: count("drive", 0), drive_losses_hour: count("drive", hour),
            last_at: now, last_what: format!("{}: {why}", if kind == "camera" { "camera stopped answering" } else { "capture drive" }),
            drive_link_mbps: drive_link, camera_link_mbps: camera_link.or(self.status.usb_trouble.as_ref().and_then(|u| u.camera_link_mbps)),
        };
        self.event("usb_trouble", json!({ "kind": kind, "why": why, "camera_drops": t.camera_drops, "drive_losses": t.drive_losses, "drive_link_mbps": t.drive_link_mbps, "camera_link_mbps": t.camera_link_mbps }));
        self.status.usb_trouble = Some(t);
    }

    /// The camera opened and sent nothing `MAX_EMPTY_OPENS` times in a row (issue #329): it stays closed and ONE notice says why. A sequence that was
    /// waiting for the camera is given up with its own notice (nothing starts into a closed camera, and nothing loops); tracking is not resumed either.
    fn camera_given_up(&mut self, e: Error, stopped: &[&str]) {
        let tries = self.empty_opens;
        self.note_usb_trouble("camera", &format!("{e}"));
        self.seq_after_drop();
        self.abort_job("camera error");
        self.close_camera();
        self.resume_after_drop = None;
        self.camera_gave_up = true;
        self.auto_until = None;
        self.status.camera_gave_up = Some(crate::status::CameraGaveUpStatus { last_error: format!("{e}"), tries, at: unix_now() });
        self.event("camera_gave_up", json!({ "tries": tries, "last_error": format!("{e}") }));
        self.seq_give_up("error", "the camera opened but sent no picture, so it was not reconnected".into());
        self.status.error = Some(crate::msg::keyed("error.camera_error", &[("e", e.to_string())]));
        self.notice("error", format!(
            "The camera opened {tries} times in a row but sent no picture ({e}), so it is not reconnected any more.{} Check the USB cable, the port and any hub; on Linux a frame over 8 MiB also needs usbfs_memory_mb raised. The kernel log (dmesg) says what the USB link did. Open the camera again (Camera tab) to try again.",
            if stopped.is_empty() { String::new() } else { format!(" Stopped with it: {}.", stopped.join(", ")) },
        ));
        self.publish();
    }

    fn camera_failed(&mut self, e: Error) {
        log::error!("camera failed: {e}");
        // say what the drop took with it before it is gone: the recording, the tracker and the guiding all stop, and the Sun is no longer held
        let was = [
            match &self.job { Job::Capture(_) => Some("the recording"), Job::Darks(_) => Some("the darks"), Job::Flats(_) => Some("the flats"), Job::Prominence(_) => Some("the prominence pair"), _ => None },
            self.tracker.is_some().then_some("tracking"),
            matches!(self.guide, GuideState::Guiding(_) | GuideState::Calibrating(_)).then_some("guiding"),
        ];
        let stopped: Vec<&str> = was.into_iter().flatten().collect();
        // Issue #329: a camera that opens and never gives a picture is not reopened for ever. Openings in a row that failed without a frame are
        // counted (a frame resets the count, and so does opening the camera by hand); the third one stops the reconnecting.
        if !self.frame_since_open { self.empty_opens += 1; }
        let give_up = self.startup.enabled && self.startup.camera.is_some() && self.empty_opens >= MAX_EMPTY_OPENS;
        let reconnect = self.startup.enabled && self.startup.camera.is_some() && !give_up;
        // tracking (not an anchor, which needs a place) and guiding come back by themselves once the picture is back and the target is found
        let resume = self.status.tracking.as_ref().filter(|t| t.mode != "anchor").map(|t| {
            ResumeAfterDrop { since: Instant::now(), mode: t.mode, radius: t.radius, guide: self.guide_was_centred(), last_try: Instant::now() }
        });
        let seq_note = if matches!(self.job, Job::Capture(_)) && self.plan.is_some() && self.seq_on { " The sequence starts again by itself (the next burst, the numbering carried on) once the camera is back." } else { "" };
        if give_up { return self.camera_given_up(e, &stopped); }
        let text = format!(
            "The camera stopped answering ({e}).{}{seq_note} {}",
            if stopped.is_empty() { String::new() } else { format!(" Stopped with it: {}.", stopped.join(", ")) },
            if reconnect && resume.is_some() { "It is being reconnected; tracking and guiding start again by themselves once the picture is back and the target is found." } else if reconnect { "It is being reconnected; start what you need again once the picture is back." } else { "Connect it again (Camera tab); automatic reconnecting is off." },
        );
        self.note_usb_trouble("camera", &format!("{e}"));
        self.seq_after_drop();
        self.abort_job("camera error");
        self.close_camera();
        self.resume_after_drop = resume;
        if self.startup.enabled && self.startup.camera.is_some() {
            self.auto_until = Some(Instant::now() + Duration::from_secs(60));
        }
        self.status.error = Some(crate::msg::keyed("error.camera_error", &[("e", e.to_string())]));
        self.notice("error", text);
        self.publish();
    }

    // ----------------------------------------------------------------- frames

    /// Focus assist: score about 25 frames a second, summarise each burst of a few seconds as a lucky score with its error, and
    /// publish the history and the peak of its smoothed curve.
    fn step_focus(&mut self, frame: &Frame) {
        let noun = self.noun();
        let planet = self.status.profile == "planet";
        let Some(f) = self.focus.as_mut() else { return };
        let now = Instant::now();
        if now.duration_since(f.last_scored) < Duration::from_millis(40) {
            return;
        }
        f.last_scored = now;
        let sun = self.status.sun.as_ref().map(|s| (s.pos.x, s.pos.y, s.radius));
        // the window stays where the Sun was when the session began; it is placed again once, if the Sun was not known then
        if f.window.map_or(true, |(_, had_sun)| !had_sun && sun.is_some()) {
            f.window = Some((skyctl_tracking::focus::Window::new(sun, frame.width, frame.height), sun.is_some()));
            f.burst.clear();
        }
        let win = f.window.unwrap().0;
        let mut note = None;
        // a planet is a few tens of pixels across and has no surface texture to score: its own measure finds it in the frame and scores its edge and bands
        let scored = if planet { skyctl_tracking::focus::planet_sharpness(frame) } else { skyctl_tracking::focus::sharpness(frame, win, sun) };
        match scored {
            Some(sc) => {
                f.burst.push(sc);
                f.live = Some(f.live.map_or(sc, |l| 0.7 * l + 0.3 * sc));
            }
            None if planet => note = Some("No planet found in the frame: is it in view, the cap off, and the exposure short enough not to clip it?".into()),
            None if sun.is_some() => note = Some(format!("The {noun} has moved out of the scoring window (a Go to, or a long drift): press Reset history.")),
            None => note = Some(format!("Nothing bright to judge: is the {noun} in view and the cap off?")),
        }
        if sun.is_none() && note.is_none() && !planet {
            note = Some(format!("The {noun} is not detected, so the score includes its edge and moves with the {noun}."));
        }
        if now.duration_since(f.burst_started) >= FOCUS_BURST {
            if let Some((l, e)) = skyctl_tracking::focus::lucky_score(&f.burst) {
                let t = now.duration_since(f.started).as_secs_f64();
                // the error of one burst leaves out the seeing between bursts, which is several times larger: show the larger of the two
                let mut scores: Vec<f64> = f.history.iter().map(|h| h[1]).collect();
                scores.push(l);
                f.history.push([t, l, e.max(skyctl_tracking::focus::between_burst_noise(&scores))]);
                if f.history.len() > 400 {
                    f.history.remove(0);
                }
            }
            f.burst.clear();
            f.burst_started = now;
        }
        let last = f.history.last().copied();
        let peak = skyctl_tracking::focus::peak(&f.history);
        let t_now = now.duration_since(f.started).as_secs_f64();
        let skip = f.history.len().saturating_sub(90);
        self.status.focus = FocusStatus {
            enabled: true,
            live: f.live,
            lucky: last.map(|h| h[1]),
            lucky_err: last.map(|h| h[2]),
            best: peak.map(|p| p.1),
            best_err: peak.map(|p| p.2),
            best_age_s: peak.map(|p| t_now - f.history[p.0][0]),
            history: f.history[skip..].to_vec(),
            note,
        };
    }

    fn on_frame(&mut self, frame: Frame) {
        let t = Instant::now();
        self.on_frame_inner(frame);
        self.last_frame_work = t.elapsed();
    }

    fn on_frame_inner(&mut self, frame: Frame) {
        self.step_focus(&frame);
        let now = Instant::now();
        let t_frame = now;
        let ema = |old: f64, new: f64| if old == 0.0 { new } else { 0.95 * old + 0.05 * new };
        if let Some(prev) = self.last_frame_at.replace(now) {
            let gap = now.duration_since(prev).as_secs_f64();
            // a stall: far longer than the frames usually take. Logged with what the machine was doing, so a stall can be traced to
            // a cause (memory, the disk writer, another program) afterwards; at most once a second
            if self.fps_ema > 1.0 && gap > (8.0 / self.fps_ema).max(0.25) && self.last_gap_event.map_or(true, |t| t.elapsed() > Duration::from_secs(1)) {
                self.last_gap_event = Some(now);
                let load1 = std::fs::read_to_string("/proc/loadavg").ok().and_then(|t| t.split_whitespace().next().and_then(|v| v.parse::<f64>().ok()));
                let c = &self.status.capture;
                self.event("frame_gap", json!({ "gap_s": (gap * 1000.0).round() / 1000.0, "usual_s": (1000.0 / self.fps_ema).round() / 1000.0, "capture": c.state, "burst": c.burst,
                    "prev_frame_work_ms": (self.last_frame_work.as_secs_f64() * 1000.0).round(), "waiting_for_camera_ms": ((gap - self.last_frame_work.as_secs_f64()).max(0.0) * 1000.0).round(),
                    "buffer_queued": c.buffer_queued, "disk_mb_s": c.disk_mb_s, "ram_available_mb": mem_available_mb(), "memory": memory_state(), "load1": load1, "log_lines_dropped": self.alog.dropped() }));
            }
        }
        // frames counted over a window of time, not an average of 1 / gap (ratemeter.rs, issue 429)
        self.fps_ema = self.rate_meter.frame(now);
        // Analysis (statistics, histogram, Sun location, tracking) runs at ~10 Hz regardless of the camera's
        // frame rate: it is far more than guiding needs, and it keeps fast cameras free for recording.
        let mut mean = self.last_mean;
        if now.duration_since(self.last_analysis) >= analysis_gap(self.status.perf.analysis_ms, frame.width as u64 * frame.height as u64) {
            self.last_analysis = now;
            let t_an = Instant::now();
            let t_st = Instant::now();
            let fs = frame.stats(HIST_BINS);
            self.status.perf.stats_ms = ema(self.status.perf.stats_ms, t_st.elapsed().as_secs_f64() * 1000.0);
            mean = fs.mean;
            self.last_mean = mean;
            let refresh_temp = self.last_temp.elapsed() > Duration::from_secs(3);
            if refresh_temp {
                self.last_temp = now;
            }
            let temp = if refresh_temp { self.camera.as_mut().and_then(|c| c.temperature_c()) } else { None };
            if let Some(c) = self.status.camera.as_mut() {
                c.width = frame.width;
                c.height = frame.height;
                c.frames += 1;
                c.bits = (frame.format.bytes_per_pixel() * 8) as u32;
                c.mean = mean;
                c.saturated = fs.channels.as_ref().map_or(fs.saturated, |ch| ch.saturated.iter().cloned().fold(fs.saturated, f64::max));
                c.peak = fs.peak;
                c.histogram = fs.histogram;
                c.histogram_rgb = fs.channels.as_ref().map(|ch| ch.histogram.clone());
                c.saturated_rgb = fs.channels.as_ref().map(|ch| ch.saturated);
                if refresh_temp {
                    c.temperature_c = temp;
                }
            }
            if refresh_temp {
                self.refresh_cooler();
            }
            // In a lane recording only the reference lane (the shortest exposure that is not coronagraph-masked) shows the
            // disc properly. The long prominence frames are saturated: measuring the Sun on them gives a wrong circle, which
            // then drives the mask and a false "tracking lost". Other lanes keep the last measurement and are not analysed.
            let sparse = matches!(&self.job, Job::Capture(j) if j.lanes.is_some());
            let drift = self.drift_model.drift();
            if let GuideState::Guiding(g) = &mut self.guide { g.set_sparse(sparse); g.set_drift(drift); }
            let analyse = match &self.job {
                Job::Capture(j) => j.turn_began.is_none() && j.turn_skip == 0 && j.lanes.as_ref().map_or(true, |l| l.skip == 0 && l.current == reference_lane(&l.specs)),
                _ => true,
            };
            if !analyse {
                self.status.perf.analysis_ms = ema(self.status.perf.analysis_ms, t_an.elapsed().as_secs_f64() * 1000.0);
            }
            // The tracker measures the Sun on every analysis once it runs; the detector is then only needed when the tracker fails (it is
            // asked for then, see `step_tracking`) and now and then to keep the radius estimate current. Running both every time
            // doubled the work of the engine thread.
            let tracker_on = self.tracker.as_ref().is_some_and(|t| t.mode() != "anchor");
            self.analysis_n = self.analysis_n.wrapping_add(1);
            let need_detect = analyse && self.status.profile != "other" && (!tracker_on || self.analysis_n % 20 == 0);
            let hint = self.radius_hint();
            let t_loc = Instant::now();
            let sun = if need_detect { detect_target(self.status.profile, &frame, hint, if self.sun_held || self.analysis_n % 10 == 0 { None } else { self.status.sun.as_ref() }) } else { None };
            if let Some(l) = sun.as_ref() { self.last_detect = Some((Instant::now(), l.partial, l.radius, false)); }
            if need_detect {
                self.status.perf.locate_ms = ema(self.status.perf.locate_ms, t_loc.elapsed().as_secs_f64() * 1000.0);
            }
            // the detector's fit of a disc the frame does not cut (the Moon across the Sun, the Moon's phase) corrects a tracker that has been drawn
            // to the bite or the terminator instead (the tracker fits one circle to all the edge points and the bite's can win once it is deep)
            if let (true, Some(l)) = (tracker_on, sun.as_ref()) {
                let inside = l.pos.x - l.radius > 0.0 && l.pos.y - l.radius > 0.0 && l.pos.x + l.radius < frame.width as f64 && l.pos.y + l.radius < frame.height as f64;
                if l.partial && l.radius_from_optics == Some(true) && inside {
                    let off = self.tracker.as_ref().filter(|t| matches!(t.mode(), "limb" | "sun_disc")).map(|t| (t.position().pos - l.pos).len());
                    if off.is_some_and(|o| o > 0.04 * l.radius) {
                        if let Some(t) = self.tracker.as_mut() { t.reseed(l.pos, l.radius); }
                        self.event("tracker_reseeded", json!({ "off_px": off, "to": [l.pos.x, l.pos.y] }));
                    }
                }
            }
            // the Moon's disc across the Sun: fitted twice a second, whether or not the detector ran
            if analyse && self.last_occluder_fit.elapsed() >= Duration::from_millis(500) {
                self.last_occluder_fit = Instant::now();
                self.update_occluder(&frame, sun.as_ref(), now);
            }
            if analyse {
                if need_detect {
                    self.learn_radius(sun.as_ref());
                }
                // ONE model of where the Sun is: the tracker's measurement feeds it while tracking (known radius, robust fit),
                // the detector otherwise. The Sun outline, the tracking circle, the coronagraph mask and the guider all use it.
                if !tracker_on {
                    self.feed_sun_model(sun, now, (frame.width, frame.height));
                }
                // darkness: much less light than the last minute or so, with the exposure unchanged
                // (a few seconds after an exposure change are not judged: the frames in flight were taken with the old setting)
                let settled = self.last_exposure_change.elapsed() > Duration::from_secs(5);
                let sens = self.sensitivity();
                // A planet is a few tens of pixels in a dark sky: the mean of the frame is the sky, not the planet, and does not follow the exposure
                // (the black level and the noise do not scale with it), so the light-level test called a planet frame dark whenever the exposure
                // had changed (the 2026-12-06 Saturn session). The locator's own gate (8 sigma above the sky) is the judge there.
                let dark = self.status.profile != "planet"
                    && (picture_is_dark_at(settled, light_expected(self.bright_ref, sens), mean, self.dark_now, dark_shares(&self.status.profile)) || hold_dark(self.dark_now, sens, self.dark_sens));
                if dark && !self.dark_now { self.dark_sens = sens; }
                self.dark_now = dark;
                if settled && !dark {
                    // analysis runs at 10 Hz: 0.998 per analysis is about a minute; held per unit of sensitivity
                    let per = mean / sens;
                    self.bright_ref = if self.bright_ref == 0.0 { per } else { 0.998 * self.bright_ref + 0.002 * per };
                }
                let t_tr = Instant::now();
                self.step_tracking(&frame, now, if tracker_on { None } else { sun }, hint, dark);
                self.status.perf.track_ms = ema(self.status.perf.track_ms, t_tr.elapsed().as_secs_f64() * 1000.0);
                self.was_analysing = true;
                self.lane_prev = None;
            } else if sparse && matches!(&self.job, Job::Capture(j) if j.lanes.as_ref().is_some_and(|l| l.skip == 0)) && self.sun_model.current().is_some() {
                // A long-exposure lane frame: its disc is saturated, so its position is biased, but it moves with the Sun. Compare it
                // with the previous long-exposure frame and move the Sun model by the difference, so the outline and the coronagraph
                // mask stay on the image between the disc bursts (the scope can slide hundreds of pixels meanwhile).
                if let Some(m) = locate_sun(&frame, self.radius_hint()) {
                    if let Some((t0, p0)) = self.lane_prev {
                        let d = m.pos - p0;
                        if now.duration_since(t0) < Duration::from_millis(1500) && d.len() < 80.0 {
                            self.sun_model.shift(d);
                            if let Some(cur) = self.sun_model.current() {
                                self.corona.lock().unwrap().sun = Some((cur.pos.x, cur.pos.y, cur.radius));
                                self.status.sun = Some(cur);
                            }
                        }
                    }
                    self.lane_prev = Some((now, m.pos));
                } else {
                    self.lane_prev = None;
                }
                if matches!(self.guide, GuideState::Guiding(_)) {
                    if self.was_analysing { self.step_guide(now, GuideInput::Judge); } else { self.step_guide(now, GuideInput::Tick); }
                }
                self.was_analysing = false;
            } else if matches!(self.guide, GuideState::Guiding(_)) {
                // Lane recordings measure only the reference lane, in bursts with long gaps. Pulses must still end on time, and
                // the corrections are judged when a burst of measurements ends (their frames then carry the long exposures).
                if self.was_analysing { self.step_guide(now, GuideInput::Judge); } else { self.step_guide(now, GuideInput::Tick); }
                self.was_analysing = false;
            } else {
                self.was_analysing = false;
            }
            self.log_session(&frame, now);
            let t_cl = Instant::now();
            if self.last_frame.is_none() || self.manual_exposure || self.last_frame_saved.elapsed() >= Duration::from_millis(500) { // every exposure in Still mode: Save and Plate solve use the last one
                self.last_frame = Some(frame.clone());
                self.last_frame_saved = Instant::now();
            }
            self.status.perf.clone_ms = ema(self.status.perf.clone_ms, t_cl.elapsed().as_secs_f64() * 1000.0);
            self.status.perf.analysis_ms = ema(self.status.perf.analysis_ms, t_an.elapsed().as_secs_f64() * 1000.0);
        }
        if let Some(c) = self.status.camera.as_mut() {
            c.fps = self.fps_ema;
        }
        if self.last_preview.elapsed() >= Duration::from_millis(66) && self.demand.wanted() {
            self.last_preview = now;
            let _ = self.preview_tx.try_send(frame.clone());
        }
        // The frame is moved (not copied) into the recording path.
        let t_job = Instant::now();
        self.step_job(frame, mean);
        self.status.perf.job_ms = ema(self.status.perf.job_ms, t_job.elapsed().as_secs_f64() * 1000.0);
        if self.last_publish.elapsed() >= Duration::from_millis(150) {
            let t_pub = Instant::now();
            self.publish();
            self.status.perf.publish_ms = ema(self.status.perf.publish_ms, t_pub.elapsed().as_secs_f64() * 1000.0);
        }
        self.status.perf.frame_ms = ema(self.status.perf.frame_ms, t_frame.elapsed().as_secs_f64() * 1000.0);
    }

    /// Starts a calibration; with only a short arc of the Sun's edge in view it says the result will be poorer (a warning, not a refusal).
    fn begin_calibration(&mut self) {
        let short_arc = self.status.sun.as_ref().is_some_and(|s| s.partial && s.radius_from_optics == Some(true));
        let partial = self.status.sun.as_ref().is_some_and(|s| s.partial);
        self.event("calibration_started", json!({ "partial": partial, "short_arc": short_arc, "quality": self.guide_quality(), "mount": self.guide_mount_context() }));
        if short_arc {
            self.notice_key("warning", "notice.calibrating_with_only_part_of_the", &[]);
        }
        self.guide = GuideState::Calibrating(self.new_calibrator());
        self.cal_fed = Instant::now();
    }

    /// A calibration that has had no measurement for `CAL_LOST_LIMIT` ends here (#434): the mount is stopped (a pulse in progress too), the
    /// calibration in use is kept, and the message says whether the target may be displaced. The calibrator cannot bring the target back
    /// by itself: it works from measurements, and there are none.
    fn end_calibration_lost(&mut self, now: Instant) {
        let GuideState::Calibrating(c) = &self.guide else { return };
        let report = c.report();
        let moved = report.secs.iter().any(|s| *s > 0.0) || c.pulse_for().is_some();
        let kept = self.calibration.is_some();
        let blind = now.saturating_duration_since(self.cal_fed).as_secs();
        let key = match (moved, kept) {
            (false, false) => "notice.calibration_lost_blind",
            (false, true) => "notice.calibration_lost_blind_kept",
            (true, false) => "notice.calibration_lost_moved",
            (true, true) => "notice.calibration_lost_moved_kept",
        };
        let msg = crate::msg::keyed(key, &[("noun", self.noun_term()), ("blind", blind.to_string())]);
        let trace = self.gdiag.cal_take();
        self.event("calibration_failed", json!({ "why": msg, "lost_s": blind, "target_back": false, "moved_mount": moved, "moved_px": report.moved_px, "secs": report.secs, "returned": false,
            "kept_calibration": kept, "trace": trace, "quality": self.guide_quality(), "mount": self.guide_mount_context() }));
        self.stop_guiding_quietly(); // ends the pulse in progress too
        self.pulsing = false;
        self.pulse_settle_until = now + Duration::from_millis(1500);
        self.status.error = Some(crate::msg::keyed("error.calibration_failed", &[("msg", msg.to_string())]));
        self.notice("warning", msg);
    }

    /// A calibrator sized to the picture: the frame, the tracked radius and the optics' expected image speed (issue #246).
    fn new_calibrator(&self) -> Calibrator {
        let Some(f) = self.last_frame.as_ref() else { return Calibrator::new() };
        let (w, h) = (f.width as f64, f.height as f64);
        let radius = self.tracker.as_ref().and_then(|t| t.position().radius).filter(|r| *r > 0.0).or_else(|| self.radius_hint());
        // the sidereal rate is 15.04 arcsec/s; the plate scale says how many pixels that is
        let px_per_sec_1x = self.status.optics.scale_arcsec_per_px.filter(|s| *s > 0.0).map(|s| 15.041 / s);
        let min_dim = w.min(h);
        // a Sun (or Moon) disc is larger than the frame: the edge is not where the target is lost, and a partial disc has its centre only estimated
        let margin = if self.status.profile.starts_with("sun") { 0.0 } else if self.status.profile == "planet" { radius.map_or(0.08 * min_dim, |r| (r * 1.15).clamp(0.08 * min_dim, 0.3 * min_dim)) } else { 0.08 * min_dim };
        Calibrator::for_field(CalField { width: w, height: h, radius, px_per_sec_1x, edge_margin: margin })
    }

    /// Feeds the one Sun model with a measurement (or `None`) and publishes its estimate. A cloud, a shadow or an eclipse makes
    /// a measurement jump or vanish, and nothing downstream may follow that: it gets the model's prediction, corrected only by
    /// measurements that agree with it.
    /// The guide parameters in use. The dead band and the fast-correction threshold are set in pixels, which suited the Sun at about 1
    /// arcsecond a pixel; at 0.28 arcsec a pixel the same numbers are ordinary seeing (a wobble of 2 arcseconds is 7 px), and the
    /// guider chased it with fast pulses and went into a swing. Each has a floor in arcseconds, so a longer focal length does not
    /// need them set by hand (an optical setup with a known scale is needed; without one the pixel values stand).
    fn effective_guide_params(&self) -> GuideParams {
        let mut p = self.guide_params;
        if self.status.profile == "planet" { p = p.planet(); }
        if let Some(scale) = self.status.optics.scale_arcsec_per_px.filter(|s| *s > 0.0) {
            // a planet's centre is measured far more exactly than the Sun's edge, so its floor is lower (issue #154)
            let floor_arcsec = if self.status.profile == "planet" { PLANET_DEADBAND_ARCSEC } else { 2.5 };
            p.deadband_px = p.deadband_px.max(floor_arcsec / scale);
            p.fast_above_px = p.fast_above_px.max(12.0 / scale);
        }
        p
    }

    /// In an eclipse, fits the Moon's edge across the Sun's disc (the bite) from this frame and feeds the model of where the Moon is against the Sun.
    /// Only for the Sun's profiles, with the whole disc in the frame (a disc cut by the frame has no bite), and only when the Moon's size is
    /// known: its apparent radius over the Sun's from the ephemeris (the simulator says its own).
    fn update_occluder(&mut self, frame: &Frame, loc: Option<&SunLocation>, now: Instant) {
        if self.eclipse_mode == "off" { return; }
        if !matches!(self.status.profile, "sun_ha" | "sun_white") && !(self.eclipse_mode == "force" && self.status.profile != "planet") { return; }
        // The Sun's place and size for this: the model's (or the optics'), never the detector's own area radius, which for a thin crescent is
        // the radius of the crescent and puts the Moon at the wrong size. Without either there is nothing to compare the frame with.
        let sun = match (self.sun_model.current(), self.radius_hint()) {
            (Some(m), Some(r)) => Some((m.pos, r)),
            (None, Some(r)) => loc.map(|l| (l.pos, r)),
            _ => None,
        };
        let Some((pos, radius)) = sun else { return };
        let inside = pos.x - radius > 0.0 && pos.y - radius > 0.0 && pos.x + radius < frame.width as f64 && pos.y + radius < frame.height as f64;
        let meas = if !inside {
            None
        } else {
            let ratio = if self.status.camera.as_ref().is_some_and(|c| c.driver == "simulator") {
                self.sim_moon_ratio()
            } else {
                let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
                let day = chrono::Utc::now().format("%j").to_string().parse::<u32>().unwrap_or(1);
                // the Moon as the observer sees it (up to 1.7 percent larger than from the Earth's centre when it is high), when the site is known
                let moon = match self.site {
                    Some(st) => skyctl_tracking::bodies::moon_radius_arcsec_topocentric(unix, st.latitude, st.longitude),
                    None => skyctl_tracking::bodies::angular_radius_arcsec(skyctl_tracking::bodies::Body::Moon, unix),
                };
                moon / skyctl_tracking::solar::angular_radius_arcsec(day)
            };
            skyctl_tracking::tracker::fit_occluder(frame, pos, radius, Some(radius * ratio)).map(|(c, r, _)| (c - pos, r))
        };
        // The whole disc lit and nothing across it counts towards the end of the eclipse. The detector's area radius of a whole disc is a little under
        // the optics' (limb darkening, the threshold): a tenth under still counts; a crescent's (under 70 percent) does not
        // (each detection counts once, and only a recent one: the detector does not run on the frame of every Moon fit)
        if let Some(d) = self.last_detect.as_mut() {
            if !d.3 && d.0.elapsed() < Duration::from_secs(3) && meas.is_none() && !d.1 && d.2 >= 0.9 * radius { self.occluder.whole_sun_seen(); d.3 = true; }
        }
        self.occluder.update(now, meas);
        // The model's own prediction says the Moon has left: further from the Sun than the two discs could touch (with a margin for its error).
        // Independent of the detector seeing the whole Sun three times, which a slow machine or a noisy frame can delay.
        if let Some((p, r)) = self.occluder.predict(now) {
            if p.len() > 1.5 * (radius + r) { self.occluder.reset(); }
        }
    }

    /// The Moon's disc in picture coordinates: the Sun model's place plus the Moon's place against the Sun.
    fn refresh_occluder_status(&mut self, now: Instant) {
        self.status.occluder = match (self.status.sun, self.occluder.current(now)) {
            (Some(s), Some(o)) if self.eclipse_mode != "off" && (matches!(self.status.profile, "sun_ha" | "sun_white") || (self.eclipse_mode == "force" && self.status.profile != "planet")) => Some(crate::status::OccluderStatus { x: s.pos.x + o.offset.x, y: s.pos.y + o.offset.y, r: o.radius, predicted: o.predicted }),
            _ => None,
        };
    }

    /// What we believe about an eclipse, shown on the picture and written to the log when it changes: the ephemeris says whether one can be going
    /// on (when the site is known), the picture says whether the Moon is across the Sun. The ephemeris never switches the Moon model off (a wrong
    /// clock or site must not hide a real eclipse); it adds a warning when the two disagree.
    fn refresh_eclipse_status(&mut self, now: Instant) {
        if self.eclipse_mode == "off" {
            self.status.eclipse = None;
            self.eclipse_trace_tick(now, "none");
            return;
        }
        let sun_profile = matches!(self.status.profile, "sun_ha" | "sun_white");
        let fc = if sun_profile {
            let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            self.site.map(|s| skyctl_tracking::eclipse::forecast(unix, s.latitude, s.longitude))
        } else { None };
        let seen = self.status.occluder.zip(self.status.sun);
        let since = self.occluder.since_measured(now).map(|d| d.as_secs_f64());
        let measured = seen.map(|(o, s)| skyctl_tracking::eclipse::overlap_fraction((o.x - s.pos.x).hypot(o.y - s.pos.y), s.radius, o.r));
        let state = match (seen, fc) {
            (Some(_), _) if since.is_some_and(|t| t > 5.0) => "carried",
            // the Moon wholly inside the Sun's outline: a ring is left (an annular eclipse; the Moon is the smaller of the two)
            (Some((o, s)), _) if o.r < s.radius && (o.x - s.pos.x).hypot(o.y - s.pos.y) + o.r <= s.radius => "annular",
            (Some(_), _) => "partial",
            (None, Some(f)) if f.possible => "possible",
            _ => "none",
        };
        let warning = match (state, fc) {
            ("partial" | "annular" | "carried", Some(f)) if !f.possible => Some(format!("The picture shows the Moon across the Sun, but the ephemeris says no eclipse is possible now (the Moon is {:.1} degrees from the Sun). Is the Pi's clock and the site right? The Moon is drawn anyway.", f.separation_deg)),
            _ => None,
        };
        self.status.eclipse = if state == "none" { None } else {
            Some(EclipseStatus { state, separation_deg: fc.map(|f| f.separation_deg), expected_obscuration: fc.map(|f| f.obscuration), measured_obscuration: measured, carried_s: if state == "carried" { since } else { None }, warning: warning.clone() })
        };
        self.eclipse_trace_tick(now, state);
        let logged = (state, warning.is_some());
        if logged != self.eclipse_logged {
            let from = self.eclipse_logged.0;
            self.eclipse_logged = logged;
            if state != "none" { self.keyframe_due = Some(match (from, state) { ("none" | "possible", "partial") => "first contact seen", (_, "annular") => "the ring: the Moon is inside the Sun", (_, "carried") => "the Moon is carried on", ("carried", _) => "the Moon is measured again", _ => "the state changed" }); }
            self.event("eclipse_state", json!({ "from": from, "to": state, "separation_deg": fc.map(|f| f.separation_deg), "expected_obscuration": fc.map(|f| f.obscuration), "measured_obscuration": measured, "carried_s": since, "warning": warning, "site_known": self.site.is_some() }));
        }
    }

    /// Starts the eclipse trace (a session log with a picture every 5 s) when an eclipse is possible, and ends it a few minutes after the eclipse is
    /// over. A session log the owner started is left alone. The trace is a post-mortem for a unique event, so it is on unless switched off.
    fn eclipse_trace_tick(&mut self, now: Instant, state: &str) {
        if state != "none" {
            self.trace_idle_since = None;
            if self.eclipse_trace && !self.slog.enabled() && !self.trace_failed {
                let dir = self.storage.dir().join("logs");
                match self.slog.start(&dir, Some(5.0)) {
                    Ok(()) => {
                        self.trace_by_us = true;
                        self.event("eclipse_trace_started", json!({ "state": state, "file": self.slog.file_name() }));
                        self.notice_key("info", "notice.an_eclipse_is_possible_collecting_a", &[]);
                    }
                    Err(e) => {
                        self.trace_failed = true;
                        self.notice_key("warning", "notice.the_eclipse_trace_could_not_start", &[("e", e.to_string())]);
                    }
                }
            }
        } else {
            self.trace_failed = false;
            if self.trace_by_us {
                let since = *self.trace_idle_since.get_or_insert(now);
                if now.duration_since(since) > Duration::from_secs(300) {
                    self.slog.stop();
                    self.trace_by_us = false;
                    self.trace_idle_since = None;
                    self.event("eclipse_trace_stopped", json!({ "keyframes": self.eclipse_keyframes }));
                }
            }
        }
        self.refresh_eclipse_settings();
    }

    fn refresh_eclipse_settings(&mut self) {
        let s = EclipseSettings { mode: self.eclipse_mode, trace: self.eclipse_trace, trace_running: self.slog.enabled() && (self.trace_by_us || self.status.eclipse.is_some()), keyframes: self.eclipse_keyframes };
        if self.status.eclipse_settings != s { self.status.eclipse_settings = s; }
    }

    /// How sensitive the camera is as set now: the exposure times the gain's amplitude (gain is in tenths of a decibel). The mean light of a picture of the
    /// same scene is about proportional to it, until the picture saturates.
    fn sensitivity(&self) -> f64 {
        let v = |id: &str| self.status.camera.as_ref().and_then(|c| c.controls.iter().find(|d| d.id == id)).map(|d| d.value);
        (v(CTRL_EXPOSURE_US).unwrap_or(1000.0).max(1.0) * 10f64.powf(v("gain").unwrap_or(0.0) / 200.0)).max(1e-6)
    }

    fn feed_sun_model(&mut self, meas: Option<SunLocation>, now: Instant, dims: (u32, u32)) -> Option<crate::sunmodel::Estimate> {
        // the image moves on purpose while slewing, calibrating or pulsing: follow the measurements then
        let free = self.mount_state.slewing == Some(true) || self.goto.is_some() || self.flip.is_some() || now < self.manual_slew_until
            || matches!(self.guide, GuideState::Calibrating(_)) || self.pulsing || now < self.pulse_settle_until;
        // learn what good light looks like, and do not measure in the dark
        let level = self.status.camera.as_ref().map_or(0.0, |c| c.mean);
        let sens = self.sensitivity();
        if !self.sun_held && meas.is_some() && level > 0.05 {
            let per = level / sens;
            self.good_level = Some(self.good_level.map_or(per, |g| 0.995 * g + 0.005 * per));
        }
        let dark = self.status.profile != "planet" && crate::sunmodel::too_dark(self.good_level.map(|g| light_expected(g, sens)), level);
        let meas = if dark { None } else { meas };
        // dim light (not dark): a circle may confirm the model but never re-lock it (not for a planet, whose light does not follow the Sun's rules)
        self.sun_model.set_dim(self.status.profile != "planet" && crate::sunmodel::too_dim_to_relock(self.good_level.map(|g| light_expected(g, sens)), level));
        let est = self.sun_model.update(meas, now, dims, free, None);
        let was_held = self.sun_held;
        self.sun_held = est.is_some_and(|e| e.predicted && e.since_measured_s > 1.0);
        if self.sun_held != was_held && self.last_sun_event.elapsed() > Duration::from_secs(5) {
            self.last_sun_event = Instant::now();
            self.event(if self.sun_held { "sun_predicted" } else { "sun_measured_again" }, json!({ "estimate": est.map(|e| json!({ "x": e.sun.pos.x, "y": e.sun.pos.y, "r": e.sun.radius, "since_measured_s": e.since_measured_s })), "measurement": meas.map(|f| json!({ "x": f.pos.x, "y": f.pos.y, "r": f.radius })) }));
        }
        // The Moon's edge is often out of the frame (a long lens: the disc is bigger than the picture), and the scope is slewed over it:
        // a prediction from a measurement of long ago would draw a circle that is nowhere near the Moon. Show only what was measured lately.
        // (not while the picture is too dark to measure: the Moon in the Earth's shadow is dim, not gone, and the model goes on predicting)
        let stale = self.status.profile == "moon" && !dark && !self.dark_now && est.is_some_and(|e| e.predicted && e.since_measured_s > 10.0);
        let sun = if stale { None } else { est.map(|e| e.sun) };
        self.corona.lock().unwrap().sun = sun.as_ref().map(|s| (s.pos.x, s.pos.y, s.radius));
        self.status.sun = sun;
        self.refresh_occluder_status(now);
        self.refresh_eclipse_status(now);
        est
    }

    fn step_tracking(&mut self, frame: &Frame, now: Instant, detector: Option<SunLocation>, hint: Option<f64>, dark: bool) {
        // checked on every frame, whatever the tracker says: it used to be looked at once, when the loss began, and never again
        if matches!(self.guide, GuideState::Calibrating(_)) && calibration_blind(self.cal_fed, now) {
            self.end_calibration_lost(now);
        }
        let profile = self.status.profile;
        let prev = if self.sun_held || self.analysis_n % 10 == 0 { None } else { self.status.sun }; // now and then look in the whole frame
        let Some(t) = self.tracker.as_mut() else { return };
        // frames still in flight after an exposure change (or a lane switch) are over- or under-exposed: not a real loss
        let settling = self.last_exposure_change.elapsed() < Duration::from_secs(3);
        let mut res = if dark { Err(TrackError::Dark) } else { t.update(frame) };
        // "held": the fit jumped by more than half a radius and was ignored. A flash of it is a shadow; seconds of it is a tracker that has lost
        // the target (the picture turned over, the scope moved, it locked on to something else) and reported nothing wrong for ever
        match &res {
            Ok(p) if p.held => {
                let since = *self.held_since.get_or_insert(now);
                if now.duration_since(since) > Duration::from_secs(3) { res = Err(TrackError::NoLimb); }
            }
            _ => self.held_since = None,
        }
        let mode = t.mode();
        let anchor = mode == "anchor";
        let dims = (frame.width, frame.height);
        match res {
            Err(_) if settling && !self.lost => {
                if !anchor && !dark { let d = detector.or_else(|| detect_target(profile, frame, hint, prev.as_ref())); self.feed_sun_model(d, now, dims); }
                else if !anchor { self.feed_sun_model(None, now, dims); }
            }
            Ok(p) => {
                self.fail_since = None;
                self.fail_saved = false;
                // the tracker's circle IS the model's circle: one estimate, shown once
                let est = if anchor { None } else {
                    let meas = if p.held { None } else { Some(SunLocation { pos: p.pos, radius: p.radius.unwrap_or(1000.0), partial: true, radius_from_optics: None, fit_rms: None }) };
                    self.feed_sun_model(meas, now, dims)
                };
                let (sx, sy, sr) = est.map(|e| (e.sun.pos.x, e.sun.pos.y, Some(e.sun.radius))).unwrap_or((p.pos.x, p.pos.y, p.radius));
                self.status.tracking = Some(TrackingStatus { mode, x: sx, y: sy, radius: sr, lost: false });
                let was_lost = self.lost;
                self.lost = false;
                self.gdiag.tracking(now, true);
                if was_lost { self.event("tracking_found", json!({ "x": sx, "y": sy, "radius": sr, "resuming_guiding": self.guide_hold.is_some(), "dead_reckoned_s": self.dead.as_ref().map(|d| d.age(now).as_secs_f64()) })); }
                if was_lost && matches!(self.guide, GuideState::Off) && self.mount_tracking {
                    if let Some((target, cal)) = self.guide_hold.take() {
                        log::info!("tracking found again: guiding resumed");
                        self.event("guiding_resumed", json!({ "target": [target.x, target.y] }));
                        self.status.guiding.target = Some((target.x, target.y));
                        self.guide = GuideState::Guiding(Guider::new(target, cal, self.effective_guide_params()));
                        self.drift_model.clear();
                        self.dead = None;
                        self.status.error = None;
                    }
                }
                // What the guider sees must be a trustworthy position. When it is not, and the drift is known, the guider is
                // fed a dead-reckoned one so the framing holds.
                let trusted = if anchor { Some(p.pos) } else { est.filter(|e| !e.predicted).map(|e| e.sun.pos) };
                match trusted {
                    Some(gp) => {
                        if self.dead.take().is_some() {
                            if let GuideState::Guiding(g) = &mut self.guide { g.reset_samples(); }
                            self.gdiag.dead_reckoning(now, false);
                            self.event("dead_reckoning_end", json!({}));
                            self.status.error = None;
                        }
                        let applied = if let GuideState::Guiding(g) = &self.guide { g.applied() } else { Vec2::default() };
                        if matches!(self.guide, GuideState::Guiding(_)) { self.drift_model.observe(now, gp, applied); }
                        self.last_good = Some((now, gp, applied));
                        self.step_guide(now, GuideInput::Pos(gp));
                    }
                    None => self.dead_reckon(now),
                }
            }
            Err(e) => {
                if !anchor && !dark {
                    let d = detector.or_else(|| detect_target(profile, frame, hint, prev.as_ref()));
                    if let Some(est) = self.feed_sun_model(d, now, dims) {
                        if let Some(ts) = self.status.tracking.as_mut() { ts.x = est.sun.pos.x; ts.y = est.sun.pos.y; ts.radius = Some(est.sun.radius); }
                        // the model believes a fresh detection: the tracker, which has failed or been held, starts again from it (it used to try again
                        // from its stale place for ever, and a Sun that had moved by more than half a radius was never found)
                        if !est.predicted {
                            if let Some(t) = self.tracker.as_mut() { t.reseed(est.sun.pos, est.sun.radius); }
                        }
                    }
                } else if !anchor {
                    self.feed_sun_model(None, now, dims); // the model goes on predicting while the picture is too dark to measure
                }
                let since = *self.fail_since.get_or_insert(now);
                let why = e.describe(self.noun());
                if !self.fail_saved {
                    self.fail_saved = true;
                    self.save_lost_frame(frame, &why); // keep the first bad frame even if it turns out to be a blink
                }
                if !self.lost && now.duration_since(since) < Duration::from_secs(2) {
                    return;
                }
                let first = !self.lost;
                self.lost = true;
                if let Some(ts) = self.status.tracking.as_mut() {
                    ts.lost = true;
                }
                if first {
                    let held = match (&self.guide, self.calibration) { (GuideState::Guiding(g), Some(c)) => Some((g.target, c)), _ => None };
                    let drift = self.drift_model.drift();
                    log::warn!("tracking lost: {why}");
                    self.gdiag.tracking(now, false);
                    self.event("tracking_lost", json!({ "why": why, "was_guiding": held.is_some(), "drift_px_s": drift.map(|d| [d.x, d.y]), "seconds_since_exposure_change": self.last_exposure_change.elapsed().as_secs_f64() }));
                    match (&self.guide, drift, self.last_good) {
                        (GuideState::Guiding(_), Some(d), Some((t0, p0, a0))) => {
                            // keep guiding on the learned drift: the framing is what matters
                            self.dead = Some(DeadReckoning::new(t0, p0, a0, d));
                            self.gdiag.dead_reckoning(now, true);
                            self.event("dead_reckoning_start", json!({ "drift_px_s": [d.x, d.y] }));
                            self.status.error = Some(crate::msg::keyed("error.tracking_lost_guiding_goes_on_from", &[("why", why.to_string())]));
                        }
                        // a calibration rides out blinks of the tracker (it works from medians); only a long loss ends it
                        (GuideState::Calibrating(_), _, _) if now.duration_since(since) < Duration::from_secs(30) => {}
                        _ => {
                            self.status.error = Some(crate::msg::keyed("error.tracking_lost", &[("why", why.to_string())]));
                            self.stop_guiding_quietly();
                            self.guide_hold = held; // pulses stop while blind; the mount keeps tracking on its own
                        }
                    }
                }
                self.dead_reckon(now);
            }
        }
    }

    /// Guides on a dead-reckoned position while the Sun cannot be seen, and gives up (pausing guiding) if that goes on too long
    /// or the corrections add up to too much to trust.
    fn dead_reckon(&mut self, now: Instant) {
        let Some(dr) = self.dead.as_ref() else { return };
        let GuideState::Guiding(g) = &self.guide else { self.dead = None; return };
        let (applied, target) = (g.applied(), g.target);
        // How long a guess may go on: the guider hands over below a quarter of the light, which in a total solar eclipse is about 12 minutes before
        // totality, then up to 7.5 minutes of totality and about 12 of egress: 45 minutes with a margin (it was 15). A total solar eclipse hides the
        // Sun for up to 7.5 minutes, and the guider must carry it through. The learned
        // drift is steady for that long (it is the mount's), and how far the pulses may have moved the picture is a fraction of the Sun's size
        // (the drift may be a pixel a second or more at a fine scale), not a fixed number of pixels.
        let moved_limit = self.status.sun.map_or(300.0, |s| (2.0 * s.radius).max(300.0));
        if dr.age(now) > Duration::from_secs(45 * 60) || dr.moved_px(applied) > moved_limit || !self.mount_tracking {
            let held = self.calibration.map(|c| (target, c));
            self.event("dead_reckoning_gave_up", json!({ "age_s": dr.age(now).as_secs_f64(), "moved_px": dr.moved_px(applied) }));
            self.stop_guiding_quietly();
            self.guide_hold = held;
            self.status.error = Some(crate::msg::keyed("error.tracking_lost_for_too_long_guiding", &[("noun", self.noun_term())]));
            return;
        }
        let virt = dr.position(now, applied);
        // the outline follows the best guess too, not the place where the Sun was last seen
        self.sun_model.set_position(virt, now);
        if let Some(cur) = self.sun_model.current() {
            self.corona.lock().unwrap().sun = Some((cur.pos.x, cur.pos.y, cur.radius));
            self.status.sun = Some(cur);
            self.refresh_occluder_status(now);
        self.refresh_eclipse_status(now);
        }
        self.step_guide(now, GuideInput::Pos(virt));
    }

    /// The recording finished by itself and the owner asked for the mount to go home afterwards: stop guiding and send it.
    fn home_after_capture(&mut self) {
        if self.mount.is_none() {
            return;
        }
        if self.flip.is_some() || self.goto.is_some() {
            self.status.error = Some(crate::msg::keyed("error.the_recording_finished_but_a_flip", &[]));
            return;
        }
        if let Err(e) = self.require_not_parked() {
            self.event("home_when_done_skipped", json!({ "why": e }));
            return;
        }
        self.stop_guiding_quietly();
        match self.mount.as_mut().map(|m| m.go_home().map_err(s)) {
            Some(Ok(())) => {
                self.mount_tracking = false; // the mount stops tracking to go home; the next poll confirms
                // this slew is ours, like the one from the Home button: without it the stop watch took it for a motion of somebody else's
                // ("mount_moving_not_ours" in the log after every end-of-session home, 2026-12-13)
                self.stop_watch.disarm();
                self.manual_slew_until = Instant::now() + Duration::from_secs(60);
                self.event("home_when_done", json!({}));
                log::info!("recording finished: sending the mount home");
            }
            Some(Err(e)) => {
                self.event("home_when_done_failed", json!({ "why": e }));
                self.status.error = Some(crate::msg::keyed("error.the_recording_finished_but_the_mount", &[("e", e.to_string())]));
            }
            None => {}
        }
    }

    /// Seconds until the running recording ends, as far as can be told: `None` when it runs until stopped.
    fn capture_eta(&self) -> Option<f64> {
        let Job::Capture(job) = &self.job else { return None };
        let total = job.total_bursts?;
        let now = Instant::now();
        let fps = self.status.camera.as_ref().map_or(30.0, |c| c.fps.max(1.0));
        let spec_burst = || match (job.burst_seconds, job.burst_frames) {
            (Some(sec), Some(n)) => sec.min(n as f64 / fps),
            (Some(sec), None) => sec,
            (None, Some(n)) => n as f64 / fps,
            _ => 0.0,
        };
        let avg_burst = if job.bursts_done > 0 { job.burst_time_sum / job.bursts_done as f64 } else { spec_burst() };
        let (rem_current, started_at, next_wait) = match &job.phase {
            CapPhase::Capturing { started, taken, .. } => {
                let el = started.elapsed().as_secs_f64();
                let by_secs = job.burst_seconds.map(|sec| sec - el);
                let rate = if el > 0.5 && *taken > 0 { *taken as f64 / el } else { fps };
                let by_frames = job.burst_frames.map(|n| n.saturating_sub(*taken) as f64 / rate);
                let rem = match (by_secs, by_frames) { (Some(a), Some(b)) => a.min(b), (Some(a), None) => a, (None, Some(b)) => b, _ => 0.0 };
                (rem.max(0.0), Some(*started), None)
            }
            CapPhase::Waiting { next_at } => (0.0, None, Some(next_at.saturating_duration_since(now).as_secs_f64())),
        };
        let left = total.saturating_sub(job.burst_no) as f64; // bursts not yet started
        if let Some(l) = &job.lanes {
            let n = l.specs.len().max(1) as u32;
            let cycles_total = (total / n).max(1);
            let pos = (job.burst_no.saturating_sub(1)) % n; // index of the current (or just finished) burst in its cycle
            let in_cycle_after = (n - 1 - pos) as f64;
            let cycle_idx = (job.burst_no.saturating_sub(1)) / n;
            let full_after = cycles_total.saturating_sub(cycle_idx + 1) as f64;
            let one_cycle = avg_burst * n as f64;
            return Some(match (l.cycle_interval, next_wait) {
                (Some(c), _) if full_after > 0.0 => {
                    let to_next_cycle = (c.as_secs_f64() - l.cycle_started.elapsed().as_secs_f64()).max(0.0);
                    to_next_cycle + (full_after - 1.0) * c.as_secs_f64() + one_cycle
                }
                (None, Some(w)) => w + left * avg_burst,
                _ => rem_current + in_cycle_after * avg_burst + full_after * one_cycle,
            });
        }
        match (job.interval, started_at, next_wait) {
            (Some(i), Some(st), _) if left > 0.0 => Some((st + i).saturating_duration_since(now).as_secs_f64() + (left - 1.0) * i.as_secs_f64() + avg_burst),
            (Some(i), None, Some(w)) if left > 0.0 => Some(w + (left - 1.0) * i.as_secs_f64() + avg_burst),
            _ => Some(rem_current + left * avg_burst),
        }
    }

    /// Always-on event log (and the journal, ADR 0054): one JSON line per tracking, guiding, exposure or flip event in `<storage>/logs/<date>/events.jsonl`
    /// (small: events, not frames). Explains afterwards what the software did and when. Capped at 20 MB a day.
    fn event(&self, kind: &str, detail: Value) {
        let now = chrono::Utc::now();
        let path = self.storage.internal_log_dir().join(crate::layout::local_stamp_now().0).join("events.jsonl"); // the folder is the local day, `t` stays UTC
        let ctl = |id: &str| self.status.camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == id)).map(|c| c.value);
        let line = json!({ "t": now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true), "event": kind, "detail": detail,
            "exposure_us": ctl(CTRL_EXPOSURE_US), "gain": ctl("gain"), "capture": self.status.capture.state,
            "guide": match &self.guide { GuideState::Off => "off", GuideState::Calibrating(_) => "calibrating", GuideState::Guiding(_) => "guiding" },
            "mount_tracking": self.mount_tracking });
        let line = self.journal.append(line); // the one choke point: the journal gives the line its seq, the disk keeps the whole line
        self.alog.append(path, line.to_string(), Some(20 * 1024 * 1024)); // the writer thread does the disk work
    }

    /// Keeps the frame the tracker could not use, with what the software knew at that moment, in
    /// `<storage>/logs/<date>/lost/`. At most one per 10 s and 100 per run, so a flapping tracker cannot fill the drive.
    fn save_lost_frame(&mut self, frame: &Frame, why: &str) {
        if !self.save_lost || self.lost_saved >= 100 || self.last_lost_saved.is_some_and(|t| t.elapsed() < Duration::from_secs(10)) {
            return;
        }
        self.last_lost_saved = Some(Instant::now());
        if self.save_frame_note(frame, "lost", why).is_some() {
            self.lost_saved += 1;
        }
    }

    /// Writes the frame as PNG plus a JSON note of what the software knew into `logs/<date>/<kind>/`; returns the path (relative to storage).
    fn save_frame_note(&mut self, frame: &Frame, kind: &str, why: &str) -> Option<String> {
        let now = chrono::Utc::now();
        let (day, time) = crate::layout::local_stamp_ms_now();
        let dir = self.storage.dir().join("logs").join(&day).join(kind);
        std::fs::create_dir_all(&dir).ok()?;
        let name = format!("{kind}_{time}"); // no dot: with_extension would cut it
        let stem = dir.join(&name);
        let ctl = |id: &str| self.status.camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == id)).map(|c| c.value);
        let lane = match &self.job {
            Job::Capture(j) => j.lanes.as_ref().map(|l| json!({ "name": l.specs[l.current].name, "mask_disc": l.specs[l.current].mask_disc, "skip_frames_left": l.skip, "burst": j.burst_no })),
            _ => None,
        };
        let note = json!({
            "time_utc": now.to_rfc3339(), "why": why,
            "frame": { "w": frame.width, "h": frame.height, "mean": frame.mean_fraction(), "saturated": frame.saturated_fraction() },
            "exposure_us": ctl(CTRL_EXPOSURE_US), "gain": ctl("gain"),
            "seconds_since_exposure_change": self.last_exposure_change.elapsed().as_secs_f64(),
            "tracking": self.status.tracking.as_ref().map(|t| json!({ "mode": t.mode, "x": t.x, "y": t.y, "radius": t.radius })),
            "sun": self.status.sun.as_ref().map(|s| json!({ "x": s.pos.x, "y": s.pos.y, "r": s.radius, "partial": s.partial })),
            "eclipse": self.status.eclipse, "occluder": self.status.occluder,
            "coronagraph": { "enabled": self.status.coronagraph.enabled, "scale": self.status.coronagraph.scale },
            "capture": self.status.capture.state, "lane": lane,
            "guiding": match &self.guide { GuideState::Off => "off", GuideState::Calibrating(_) => "calibrating", GuideState::Guiding(_) => "guiding" },
            "engine": self.debug_state(),
        });
        if skyctl_capture::write_png(&stem.with_extension("png"), frame).is_ok() {
            let _ = std::fs::write(stem.with_extension("json"), serde_json::to_vec_pretty(&note).unwrap_or_default());
            log::info!("{kind}: frame saved to {}", stem.with_extension("png").display());
            return Some(format!("logs/{day}/{kind}/{name}"));
        }
        None
    }

    /// Engine internals that are not in the status, for debugging (`GET /api/debug/state`).
    fn debug_state(&self) -> Value {
        let lanes = match &self.job {
            Job::Capture(j) => j.lanes.as_ref().map(|l| json!({ "current": l.current, "reference": reference_lane(&l.specs), "skip_frames_left": l.skip, "burst": j.burst_no, "names": l.specs.iter().map(|x| x.name.clone()).collect::<Vec<_>>() })),
            _ => None,
        };
        json!({
            "job": match &self.job { Job::Idle => "idle", Job::Capture(_) => "capture", _ => "other" },
            "lanes": lanes, "lost": self.lost, "guide_hold": self.guide_hold.map(|(t, _)| [t.x, t.y]),
            "seconds_since_exposure_change": self.last_exposure_change.elapsed().as_secs_f64(),
            "tracker_position": self.tracker.as_ref().map(|t| { let p = t.position(); json!({ "x": p.pos.x, "y": p.pos.y, "radius": p.radius }) }),
            "dead_reckoning": self.dead.is_some(), "unguided_drift_px_s": self.drift_model.drift().map(|d| [d.x, d.y]), "sun_held": self.sun_held, "learned_drift_px_s": self.sun_model.learned_drift().map(|d| [d.x, d.y]), "sun_for_mask": self.corona.lock().ok().and_then(|c| c.sun),
            "mount_tracking": self.mount_tracking, "fps": self.fps_ema, "save_lost_frames": self.save_lost, "lost_saved": self.lost_saved,
            "auto_flip": { "enabled": self.auto_flip.enabled, "recorded": self.auto_pre.is_some(), "done": self.auto_done, "late": self.auto_late },
            "flip_rotation": { "rotate_recordings": self.flip_rotate_recordings, "rotate_live": self.flip_rotate_live, "active": self.flip_rotation.map(|r| r.sidecar()) },
            "flip_phase": self.flip.as_ref().map(|f| f.phase), "mount_flags": self.mount.as_ref().and_then(|m| m.raw_flags()), "auto_flip_attempts": self.auto_attempts, "calibration_generation": self.cal_generation,
        })
    }

    /// One line per second into the session log (when it is on). Only technical state: no site, no device names.
    fn log_session(&mut self, frame: &Frame, now: Instant) {
        if !self.slog.due(now) {
            return;
        }
        let ctl = |id: &str| self.status.camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == id)).map(|c| c.value);
        let rec = json!({
            "cam": { "fps": self.fps_ema, "mean": frame.mean_fraction(), "sat": frame.saturated_fraction(), "w": frame.width, "h": frame.height, "exposure_us": ctl(CTRL_EXPOSURE_US), "gain": ctl("gain") },
            "sun": self.status.sun.as_ref().map(|s| json!({ "x": s.pos.x, "y": s.pos.y, "r": s.radius, "partial": s.partial, "fit_rms": s.fit_rms })),
            "track": self.status.tracking.as_ref().map(|t| json!({ "mode": t.mode, "x": t.x, "y": t.y, "lost": t.lost })),
            // the tracker's own position and radius (what the guider is fed), and where the guider wants it: kept while a recording runs
            "tracker": self.tracker.as_ref().map(|t| { let p = t.position(); json!({ "x": p.pos.x, "y": p.pos.y, "r": p.radius }) }),
            "guide": { "state": match &self.guide { GuideState::Off => "off", GuideState::Calibrating(_) => "calibrating", GuideState::Guiding(_) => "guiding" }, "error_px": self.status.guiding.error_px, "target": self.status.guiding.target },
            "mount": self.status.mount.as_ref().map(|m| json!({ "tracking": m.tracking, "slewing": m.slewing })),
            "capture": self.status.capture.state,
            "mem": self.status.memory,
            // for the post-mortem of an eclipse: what we believed, the Moon model, the darkness rule and the mode
            "eclipse": self.status.eclipse, "occluder": self.status.occluder, "dark": self.dark_now, "eclipse_mode": self.eclipse_mode,
        });
        self.slog.write(now, rec, frame);
        // a full frame at the key moments of an eclipse and every 90 s (at most 24), with a note of what the software knew
        if self.status.eclipse.is_some() && self.eclipse_trace && self.slog.enabled() {
            let why = self.keyframe_due.take().or_else(|| if self.last_keyframe.map_or(true, |t| t.elapsed() >= Duration::from_secs(90)) { Some("every 90 s") } else { None });
            if let Some(why) = why {
                if self.eclipse_keyframes < 24 {
                    self.last_keyframe = Some(now);
                    if self.save_frame_note(frame, "eclipse", why).is_some() {
                        self.eclipse_keyframes += 1;
                        self.refresh_eclipse_settings();
                    }
                }
            }
        }
        if let Some(e) = self.slog.error.take() {
            self.event("session_log_stopped", json!({ "why": e }));
            self.status.error = Some(crate::msg::keyed("error.the_session_log_stopped_was_the", &[("e", e.to_string())]));
        }
        if self.slog.capped {
            self.slog.capped = false;
            self.status.error = Some(crate::msg::keyed("error.session_log_stopped_it_reached_its", &[]));
        }
    }

    /// Frames are being captured to a recording right now: a burst is in progress, or a continuous sequence runs. Between bursts, while
    /// the buffered frames are written out, and with no recording it is false.
    fn capturing_now(&self) -> bool {
        matches!(&self.job, Job::Capture(j) if matches!(j.phase, CapPhase::Capturing { .. }))
    }

    fn reset_pulse_counts(&mut self) {
        let g = &mut self.status.guiding;
        g.pulses_capturing = 0;
        g.pulses_between = 0;
        g.pulses_held = 0;
        g.pulses_forced = 0;
        g.correction_held = false;
        g.last_forced = None;
        self.guide_held_since = None;
        self.guide_forced = false;
    }

    /// "Pause corrections while recording": whether the routine guiding corrections wait now, and how long a correction started now
    /// may run (the time left before the next burst). Calibration, the meridian flip and the first centring are not recording corrections
    /// and never wait. The safety valve lets a correction through when the error is more than a fifth of the frame's short side or has
    /// been wanted for 10 minutes: `guiding_pulse_forced_during_capture`.
    fn guide_hold_plan(&mut self, now: Instant) -> (bool, Option<Duration>) {
        let capturing = self.capturing_now();
        let on = self.pause_guide_while_recording && self.status.profile != "planet" && self.flip.is_none();
        let centring_done = self.status.guiding.error_px.is_some_and(|e| e < (self.guide_params.deadband_px * 2.0).max(4.0));
        if self.guide_centring && centring_done { self.guide_centring = false; }
        if !on || self.guide_centring || !matches!(self.job, Job::Capture(_)) {
            self.guide_held_since = None;
            self.guide_forced = false;
            self.status.guiding.correction_held = false;
            return (false, None);
        }
        if !capturing {
            self.guide_held_since = None;
            self.guide_forced = false;
            self.status.guiding.correction_held = false;
            let gap = match &self.job {
                Job::Capture(j) => match j.phase { CapPhase::Waiting { next_at } => Some(next_at.saturating_duration_since(now).saturating_sub(Duration::from_millis(500))), _ => None },
                _ => None,
            };
            return (false, gap);
        }
        let err = self.status.guiding.error_px.unwrap_or(0.0);
        if err < self.effective_guide_params().deadband_px {
            self.guide_held_since = None;
            self.guide_forced = false;
            self.status.guiding.correction_held = false;
            return (true, None);
        }
        let newly = self.guide_held_since.is_none();
        let since = *self.guide_held_since.get_or_insert(now);
        let held_for = now.duration_since(since);
        let short = self.status.camera.as_ref().map_or(0.0, |c| c.width.min(c.height) as f64);
        let reason = if short > 0.0 && err > short / 5.0 {
            Some(format!("the error ({err:.0} px) is more than a fifth of the frame ({:.0} px)", short / 5.0))
        } else if held_for >= Duration::from_secs(600) {
            Some("a correction has been held back for 10 minutes".to_string())
        } else {
            None
        };
        if let Some(why) = reason {
            if !self.guide_forced {
                self.guide_forced = true;
                self.status.guiding.pulses_forced += 1;
                self.status.guiding.last_forced = Some(format!("{} UTC: {why}", chrono::Utc::now().format("%H:%M:%S")));
                let burst = match &self.job { Job::Capture(j) => Some(j.burst_no), _ => None };
                self.event("guiding_pulse_forced_during_capture", json!({ "reason": why, "error_px": err, "held_s": held_for.as_secs_f64(), "burst": burst }));
            }
            if held_for >= Duration::from_secs(600) { self.guide_held_since = None; }
            self.status.guiding.correction_held = false;
            return (false, None);
        }
        if newly { self.status.guiding.pulses_held += 1; }
        self.status.guiding.correction_held = true;
        (true, None)
    }

    /// How good the measurement the guider works from is right now, for the guiding events (a partial limb, a dim picture, a dead-reckoned position).
    fn guide_quality(&self) -> Value {
        let s = self.status.sun.as_ref();
        json!({ "partial": s.map(|s| s.partial), "fit_rms": s.and_then(|s| s.fit_rms), "radius": s.map(|s| s.radius), "dark": self.dark_now, "tracker_lost": self.lost,
            "radius_from_optics": s.and_then(|s| s.radius_from_optics), "dead_reckoning": self.dead.is_some(), "tracker_mode": self.status.tracking.as_ref().map(|t| t.mode) })
    }

    /// Where the mount is and which side of the pier it is judged to be on, for the events that start and stop guiding and calibrating.
    fn guide_mount_context(&self) -> Value {
        let ha = self.mount_meridian().map(|v| v.0);
        json!({ "hour_angle_h": ha, "side_judged": self.pointing_side().map(|s| s.word()), "sync_ha_ref_h": self.sync_ha_ref,
            "slewing": self.status.mount.as_ref().and_then(|m| m.slewing), "mount_tracking": self.mount_tracking, "rate": format!("{:?}", self.mount_rate),
            "calibration_from": self.cal_restored_from, "calibration_generation": self.cal_generation })
    }

    fn step_guide(&mut self, now: Instant, input: GuideInput) {
        let mut cmd = None;
        let mut failure = None;
        let mut diverged = false;
        let (hold, budget) = self.guide_hold_plan(now);
        if let GuideState::Guiding(g) = &mut self.guide { g.set_hold(hold, budget); }
        // the other ways dead reckoning ends (guiding resumed, given up) are caught here
        self.gdiag.dead_reckoning(now, self.dead.is_some());
        if let Some(ev) = self.gdiag.poll(now) { self.event("guide_response", ev); }
        match &mut self.guide {
            GuideState::Off => {}
            GuideState::Guiding(g) if g.diverged() => {
                // the error grew after three corrections in a row: the mount is not moving the way the calibration says (axes reversed by a flip, a
                // calibration that does not fit). Stop pulsing instead of pushing the Sun out of the frame.
                diverged = true;
            }
            GuideState::Guiding(g) => {
                match input {
                    GuideInput::Pos(pos) => {
                        self.gdiag.position(now, pos);
                        cmd = g.step(now, pos);
                        // show the averaged offset the guider acts on (the instantaneous one is mostly seeing)
                        self.status.guiding.error_px = Some(g.filtered_error().map_or((g.target - pos).len(), |e| e.len()));
                    }
                    GuideInput::Tick => cmd = g.tick(now),
                    GuideInput::Judge => {
                        cmd = g.judge_now(now);
                        if let Some(e) = g.filtered_error() { self.status.guiding.error_px = Some(e.len()); }
                    }
                }
            }
            GuideState::Calibrating(c) => {
                let action = if let GuideInput::Pos(pos) = input { self.cal_fed = now; self.gdiag.cal_sample(now, pos); c.step(now, pos) } else { CalAction::None };
                let (cal_events, report) = (c.take_events(), c.report());
                for ev in cal_events {
                    match ev {
                        CalEvent::Returning { moved_px, secs, speed } => self.event("calibration_returning", json!({ "moved_px": moved_px, "secs": secs, "speed": speed })),
                        CalEvent::CutShort { axis, moved_px, secs, planned_secs, margin_px } => {
                            self.event("calibration_cut_short", json!({ "axis": axis + 1, "moved_px": moved_px, "secs": secs, "planned_secs": planned_secs, "margin_px": margin_px }));
                            self.notice("warning", format!("The field is too tight for the default calibration move: the target came within {margin_px:.0} px of the edge after {moved_px:.0} px on axis {}, so the move was stopped after {secs:.1} s (planned {planned_secs:.1} s) and is being brought back. The calibration uses the shorter move; a wider field (lower binning, a shorter focal length) gives a better one.", axis + 1));
                        }
                    }
                }
                match action {
                    CalAction::None => {}
                    CalAction::Guide(g) => cmd = Some(g),
                    CalAction::Done(cal) => {
                        let mut ev = serde_json::to_value(cal).unwrap_or(json!({}));
                        if let (Some(o), Ok(Value::Object(r))) = (ev.as_object_mut(), serde_json::to_value(&report)) { o.extend(r); }
                        if let Some(o) = ev.as_object_mut() {
                            o.insert("trace".into(), json!(self.gdiag.cal_take()));
                            o.insert("quality".into(), self.guide_quality());
                            o.insert("mount".into(), self.guide_mount_context());
                        }
                        self.event("calibration_done", ev);
                        self.calibration = Some(cal);
                        self.cal_restored_from = None;
                        self.cal_side = self.mount_meridian().and_then(|v| crate::calstore::Side::from_hour_angle_checked(v.0));
                        self.cal_generation += 1;
                        if let Some(ctx) = self.cal_context() {
                            let now = chrono::Utc::now().timestamp();
                            let side = self.mount_meridian().map(|v| crate::calstore::Side::from_hour_angle(v.0));
                            if let Err(e) = crate::calstore::save(self.storage.config_file(), &ctx, &cal, now, side) { log::warn!("the guiding calibration was not saved: {e}"); }
                            self.cal_restore_tried = Some(ctx);
                        }
                        self.guide = GuideState::Off;
                        cmd = Some(GuideCommand::STOP);
                    }
                    CalAction::Failed(msg) => {
                        let trace = self.gdiag.cal_take();
                        self.event("calibration_failed", json!({ "why": msg.to_string(), "moved_px": report.moved_px, "secs": report.secs, "returned": report.returned, "residual_px": report.residual_px,
                            "residual_fraction": report.residual_fraction, "residual_limit": report.residual_limit, "kept_calibration": self.calibration.is_some(),
                            "trace": trace, "quality": self.guide_quality(), "mount": self.guide_mount_context() }));
                        failure = Some(format!("calibration failed: {msg}"));
                        self.guide = GuideState::Off;
                        cmd = Some(GuideCommand::STOP);
                    }
                }
            }
        }
        // the guider raised or lowered the speed of an axis by itself (its pulses were cut short by the longest allowed): say so in the log
        let boosts = if let GuideState::Guiding(g) = &mut self.guide { g.take_boosts() } else { vec![] };
        for b in boosts {
            let why = if b.to_speed > b.from_speed { "the pulses needed were longer than the longest allowed, twice in a row" } else { "the pulses fit again at the lower speed" };
            self.event("guide_boost", json!({ "axis": b.axis, "from_speed": b.from_speed, "to_speed": b.to_speed, "offset_px": b.offset_px, "why": why, "user_speed": self.guide_params.speed, "quality": self.guide_quality() }));
        }
        // the guider backed off after a divergence (it pauses, then resumes cautiously): a journal event, not a notice
        let backoffs = if let GuideState::Guiding(g) = &mut self.guide { g.take_backoffs() } else { vec![] };
        for b in backoffs {
            self.event("guiding_backoff", json!({ "count": b.count, "pause_s": b.pause_s, "growing_judgements": b.growing_judgements, "last_offset_px": b.last_offset_px, "offset_px": b.offset_px,
                "resume_strength": b.resume_strength, "corrections_at_reduced_strength": b.corrections_at_reduced_strength, "stop_after": skyctl_tracking::guiding::BACKOFF_STOP_AFTER, "quality": self.guide_quality(), "recent_responses": self.gdiag.recent() }));
        }
        if diverged {
            let (growing, last_len, trend) = if let GuideState::Guiding(g) = &self.guide { g.divergence_state() } else { (0, None, 0) };
            let (target, offset) = if let GuideState::Guiding(g) = &self.guide { (Some([g.target.x, g.target.y]), g.filtered_error().map(|e| [e.x, e.y])) } else { (None, None) };
            let cal = self.calibration.map(|c| json!({ "primary_dir": [c.primary_dir.x, c.primary_dir.y], "secondary_dir": [c.secondary_dir.x, c.secondary_dir.y], "rate": c.rate }));
            self.event("guiding_diverged", json!({ "growing_judgements": growing, "last_offset_px": last_len, "trend_corrections": trend, "target": target, "offset_px": offset,
                "last_position": self.status.tracking.as_ref().map(|t| [t.x, t.y]), "deadband_px": self.guide_params.deadband_px, "calibration": cal,
                "quality": self.guide_quality(), "mount": self.guide_mount_context(), "recent_responses": self.gdiag.recent() }));
            self.guide = GuideState::Off;
            self.guide_hold = None;
            self.status.guiding.target = None;
            self.status.guiding.error_px = None;
            cmd = Some(GuideCommand::STOP);
            self.notice_key("warning", "notice.guiding_stopped_after_repeated_divergences", &[("count", skyctl_tracking::guiding::BACKOFF_STOP_AFTER.to_string()), ("minutes", (skyctl_tracking::guiding::BACKOFF_WINDOW.as_secs() / 60).to_string())]);
        }
        if let Some(c) = cmd {
            self.pulsing = c != GuideCommand::STOP;
            if !self.pulsing { self.pulse_settle_until = now + Duration::from_millis(1500); }
            let capturing = self.capturing_now();
            let burst = match &self.job { Job::Capture(j) => Some(j.burst_no), _ => None };
            self.slog.note_pulse(c.primary, c.secondary, capturing, burst);
            if c != GuideCommand::STOP && matches!(self.guide, GuideState::Guiding(_)) {
                if capturing { self.status.guiding.pulses_capturing += 1 } else { self.status.guiding.pulses_between += 1 }
            }
            // a pulse the guider just started has a length: a mount that takes it in the command (the HAE69C) ends the pulse itself
            let pulse_for = if c != GuideCommand::STOP { match &self.guide { GuideState::Guiding(g) => g.pulse_remaining(now), GuideState::Calibrating(cal) => cal.pulse_for(), _ => None } } else { None };
            // the log of what this correction is expected to do (guidediag.rs): the calibration's own prediction, to be set against what the picture does
            if c != GuideCommand::STOP {
                if let (GuideState::Guiding(g), Some(cal), Some(d)) = (&self.guide, self.calibration, pulse_for) {
                    let secs = d.as_secs_f64();
                    let expected = cal.primary_dir * (cal.rate[0] * c.primary * secs) + cal.secondary_dir * (cal.rate[1] * c.secondary * secs);
                    let (offset, target) = (g.filtered_error(), g.target);
                    let q = self.guide_quality();
                    let ev = self.gdiag.correction(now, c.primary, c.secondary, d, expected, offset, target, q);
                    self.event("guide_correction", ev);
                }
            }
            let r = match self.mount.as_mut() {
                Some(m) => match pulse_for {
                    Some(d) if d > Duration::ZERO => m.guide_for(RadPerSec(c.primary * SIDEREAL_RATE.0), RadPerSec(c.secondary * SIDEREAL_RATE.0), d).map_err(s),
                    _ => m.guide(RadPerSec(c.primary * SIDEREAL_RATE.0), RadPerSec(c.secondary * SIDEREAL_RATE.0)).map_err(s),
                },
                None => Err(crate::msg::keyed("error.mount_disconnected", &[])),
            };
            if let Err(e) = r {
                failure = Some(format!("guiding stopped: {e}"));
                self.guide = GuideState::Off;
            }
        }
        if let Some(f) = failure {
            log::warn!("{f}");
            self.status.error = Some(f);
        }
    }

    // ------------------------------------------------------------------- jobs

    /// The raw darks and flats of the calibration library with the settings from their notes (those from before the key was written are left out).
    fn scan_library(&self) -> Vec<crate::catalog::LibFile> {
        let root = self.data_dir();
        let mut out = Vec::new();
        let Ok(cams) = std::fs::read_dir(root.join("calibration")) else { return out };
        for cam in cams.flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
            for (sub, kind) in [("darks", crate::calkey::Kind::Dark), ("flats", crate::calkey::Kind::Flat)] {
                let Ok(rd) = std::fs::read_dir(cam.join(sub)) else { continue };
                let mut done = std::collections::HashSet::new();
                for e in rd.flatten() {
                    let name = e.file_name().to_string_lossy().to_string();
                    if !(name.ends_with(".ser") || name.ends_with(skyctl_stack::master::SUFFIX)) || name.contains("_part") || name.starts_with("._") {
                        continue;
                    }
                    // an entry is its master (ADR 0033) or, in a library from before, its raw recording; with both, the master
                    let stem = skyctl_stack::master::stem_of(&e.path());
                    if !done.insert(stem.clone()) {
                        continue;
                    }
                    let master = skyctl_stack::master::master_path(&stem);
                    let p = if master.exists() { master } else { stem.with_file_name(format!("{}.ser", stem.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())) };
                    if !p.exists() {
                        continue;
                    }
                    let Some(note) = std::fs::read(skyctl_stack::master::note_path(&p)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { continue };
                    let Some(key) = crate::calkey::read_from_note(&note) else { continue };
                    // a flat's key holds the exposure RESTORED after it; the one it was taken at is in the details. A flat dark names its flat there.
                    let detail = |k: &str| note.get("details").and_then(|d| d.get(k)).cloned();
                    let flat_exposure_us = if kind == crate::calkey::Kind::Flat { detail("exposure_us").and_then(|v| v.as_f64()).or_else(|| note.get("exposure_us").and_then(|v| v.as_f64())) } else { None };
                    let flat_for = if kind == crate::calkey::Kind::Dark { detail("flat_for").and_then(|v| v.as_str().map(String::from)) } else { None };
                    out.push(crate::catalog::LibFile { rel: rel(&root, &p), kind, key, size: p.metadata().map_or(0, |m| m.len()), written: note.get("written_utc").and_then(|v| v.as_str()).unwrap_or("").to_string(), flat_exposure_us, flat_for });
                }
            }
        }
        // a flat dark names its flat by the file the flat had when the dark was taken (its raw recording, later perhaps only its master):
        // point it at the file the library has for that entry now, so the catalog's comparison of names still finds it
        let flats: std::collections::HashMap<String, String> = out.iter().filter(|f| f.kind == crate::calkey::Kind::Flat).map(|f| (crate::calmaster::lib_stem(&f.rel).to_string(), f.rel.clone())).collect();
        for f in out.iter_mut() {
            if let Some(now) = f.flat_for.as_deref().and_then(|ff| flats.get(crate::calmaster::lib_stem(ff))) {
                f.flat_for = Some(now.clone());
            }
        }
        out
    }

    /// Writes `catalog.json` into the recording folder `dir` (recordings in order, each with the library dark and flat that calibrate it).
    /// A finished burst rewrites it at most every 30 s unless `force`; the library and folders that hold calibration frames are left alone.
    /// Returns whether a catalog was written.
    fn refresh_catalog(&mut self, dir: &std::path::Path, force: bool) -> bool {
        let root = self.data_dir();
        let folder = rel(&root, dir);
        if folder.is_empty() || folder.starts_with("calibration") || folder.starts_with("stacks") || folder.starts_with("logs") {
            return false;
        }
        if !force && self.catalog_written.get(dir).map_or(false, |t| t.elapsed() < Duration::from_secs(30)) {
            self.catalog_pending.insert(dir.to_path_buf());
            return false;
        }
        let Ok(rd) = std::fs::read_dir(dir) else { return false };
        let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| {
            let n = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            n.ends_with(".ser") && !n.starts_with("dark_") && !n.starts_with("flat_") && !n.contains("_part") && !n.starts_with("._")
        }).collect();
        files.sort();
        let mut recordings: Vec<crate::catalog::Recording> = files.iter().map(|p| {
            let note = std::fs::read(p.with_extension("json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
            crate::catalog::Recording {
                file: p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
                start_utc: note.as_ref().and_then(|n| n.get("written_utc")).and_then(|v| v.as_str()).map(String::from),
                frames: skyctl_stack::ser::Ser::open(p).ok().map(|s| s.frames() as u32),
                key: note.as_ref().and_then(crate::calkey::read_from_note),
                profile: note.as_ref().and_then(|n| n.get("details")).and_then(|d| d.get("profile")).and_then(|v| v.as_str()).map(String::from),
            }
        }).collect();
        if recordings.is_empty() {
            return false;
        }
        // in order of when they were made (the UTC time in the notes), not of their names: old names are UTC and new ones local (ADR 0031)
        recordings.sort_by(|a, b| a.start_utc.cmp(&b.start_utc).then_with(|| a.file.cmp(&b.file)));
        let first = recordings.iter().find_map(|r| r.key.as_ref());
        let camera_tag = first.map(|k| self.tag("camera", &k.camera, &crate::layout::camera_tag_base(&k.camera)));
        let catalog = crate::catalog::build(&folder, first.map(|k| k.camera.as_str()), camera_tag.as_deref(), first.and_then(|k| k.setup.as_deref()), &recordings, &self.scan_library(), &self.calibration_plans(), self.status.profile);
        let path = dir.join("catalog.json");
        let tmp = dir.join("catalog.json.tmp");
        let ok = std::fs::write(&tmp, serde_json::to_vec_pretty(&catalog).unwrap_or_default()).and_then(|_| std::fs::rename(&tmp, &path)).is_ok();
        if ok {
            self.catalog_pending.remove(dir);
            self.catalog_written.insert(dir.to_path_buf(), Instant::now());
        } else {
            log::warn!("catalog: cannot write {}", path.display());
        }
        ok
    }

    /// The short tag of a camera or an optical setup (`scope` "camera" or "setup"), stable once given: kept in the settings file (key `tags`),
    /// with `-2`, `-3` when another name has the same one. Edit the file to rename a tag.
    fn tag(&self, scope: &str, full: &str, base: &str) -> String {
        let base = if base.is_empty() { scope } else { base };
        let file = self.storage.config_file();
        let mut tags = crate::config::read(file).get("tags").and_then(|v| v.as_object().cloned()).unwrap_or_default();
        let mut book = tags.get(scope).and_then(|v| v.as_object().cloned()).unwrap_or_default();
        let (tag, changed) = crate::layout::assign(&mut book, full, base);
        if changed {
            tags.insert(scope.into(), Value::Object(book));
            let _ = crate::config::set(file, "tags", Value::Object(tags));
        }
        tag
    }

    /// What the profile images, as a folder word: `sun_ha`, `sun_white`, `moon`, the planet last gone to (`saturn`) or `planet`, `other`.
    fn target_slug(&self) -> String {
        match self.status.profile {
            "planet" => self.planet_target.map_or("planet".to_string(), |b| crate::layout::slug(b.name(), 20).to_lowercase()),
            p => p.to_string(),
        }
    }

    /// Where a new recording or calibration frame goes (ADR 0024): a recording in `<date>/<target>_<camera>_<setup>/`, a dark or flat in the
    /// camera's library `calibration/<camera>/darks|flats/` with the settings in its name. The path is without extension.
    fn new_stem(&self, kind: &str, name: Option<&str>) -> PathBuf {
        self.new_stem_f(kind, name, None)
    }

    /// `new_stem` for a recording through a chosen filter: the filter is in the file name after the time (ADR 0042).
    fn new_stem_f(&self, kind: &str, name: Option<&str>, filter: Option<&str>) -> PathBuf {
        let (date, time) = crate::layout::local_stamp_now(); // local time, no Z (ADR 0031)
        let suffix = name.map(sanitize).filter(|n| !n.is_empty()).map(|n| format!("_{n}")).unwrap_or_default();
        let cam_tag = self.status.camera.as_ref().map(|c| self.tag("camera", &c.name, &crate::layout::camera_tag_base(&c.name)));
        let setup_tag = self.status.optics.setup.active.as_ref().map(|s| self.tag("setup", s, &crate::layout::slug(s, 24)));
        if let (Some(ct), Some(key)) = (&cam_tag, self.cal_key()) {
            let sensor = self.status.roi.as_ref().map(|r| (r.sensor_width, r.sensor_height));
            let lib = |sub: &str, file: &dyn Fn(&str) -> String| {
                let dir = self.data_dir().join("calibration").join(ct).join(sub);
                let t = crate::layout::free_time(&dir, &time, |t| format!("{}{suffix}", file(t)));
                dir.join(format!("{}{suffix}", file(&t)))
            };
            match kind {
                "dark" => return lib("darks", &|t| crate::layout::dark_name(&key, sensor, &date, t)),
                "flat" => return lib("flats", &|t| crate::layout::flat_name(&key, setup_tag.as_deref(), sensor, &date, t)),
                _ => {}
            }
        }
        let folder = crate::layout::session_folder(&self.target_slug(), cam_tag.as_deref().unwrap_or("camera"), setup_tag.as_deref());
        let dir = self.data_dir().join(date).join(folder);
        let time = crate::layout::free_time(&dir, &time, |t| crate::layout::recording_stem(kind, t, filter, &suffix));
        dir.join(crate::layout::recording_stem(kind, &time, filter, &suffix))
    }

    fn set_capture(&mut self, state: &'static str, phase: &str, total: Option<u32>) {
        self.status.capture.state = state;
        self.status.capture.phase = phase.into();
        self.status.capture.done = 0;
        self.status.capture.total = total;
        self.status.capture.file = None;
        self.status.capture.burst = None;
        self.status.capture.bursts_total = None;
        self.status.capture.next_in_s = None;
    }

    fn finish_capture(&mut self, file: Option<String>, note: &str) {
        self.event("capture_end", json!({ "note": note, "file": file }));
        let c = &mut self.status.capture;
        c.state = "idle";
        c.phase = note.into();
        c.file = None;
        c.next_in_s = None; // a stop during the wait between bursts left the countdown running in the state file: the stacker read "next burst in 1 s" for ever
        if file.is_some() {
            c.last_file = file;
        }
        self.job = Job::Idle;
        self.sweep_calibration_orphans();
        if let Some(dir) = self.status.capture.last_file.as_ref().and_then(|f| self.data_dir().join(f).parent().map(|p| p.to_path_buf())) {
            self.refresh_catalog(&dir, true);
        }
    }

    fn abort_job(&mut self, why: &str) {
        if matches!(self.job, Job::Capture(_)) {
            let cooler = self.cooler_off_armed.take().is_some();
            if self.power_off.is_some() {
                self.power_off_disarm(Some(if cooler { "The recording was stopped or failed before it finished by itself: the Pi will not be powered off, and the cooler is left as it is." } else { "The recording was stopped or failed before it finished by itself: the Pi will not be powered off." }));
            } else if cooler {
                self.notice_key("warning", "notice.the_recording_was_stopped_or_failed", &[]);
                self.event("cooler_off_cancelled", json!({ "why": "the recording did not finish by itself" }));
            }
        }
        if !matches!(why, "camera error" | "shutting down" | "paused for the automatic meridian flip") {
            self.clear_plan(); // stopped by the user or for the supply: the plan does not outlive it
        }
        self.event("capture_abort", json!({ "why": why, "job": match &self.job { Job::Idle => "idle", Job::Capture(_) => "capture", Job::Single { .. } => "single", Job::Prominence(_) => "prominence", Job::Darks(_) => "darks", Job::Flats(_) => "flats" } }));
        let job = std::mem::replace(&mut self.job, Job::Idle);
        match job {
            Job::Idle | Job::Single { .. } => {}
            Job::Prominence(p) => self.set_exposure(p.original_exposure), // never leave the long exposure on the camera
            Job::Darks(d) => {
                let d = *d;
                let written = d.raw.map(|w| w.finalize().unwrap_or(0));
                if let Some(e) = d.restore_exposure {
                    self.set_exposure(e);
                }
                let flat_stem = d.flat_for.as_deref().map(|f| crate::calmaster::lib_stem(f).rsplit('/').next().unwrap_or(f).to_string());
                let what = if d.flat_for.is_some() { "flat dark" } else { "dark" };
                let extra = json!({ "gain": d.gain, "flat_for": d.flat_for });
                self.settle_interrupted(&d.stem, written, &d.acc, crate::calkey::Kind::Dark, d.exposure_us, flat_stem.as_deref(), what, extra);
            }
            Job::Capture(job) => {
                self.restore_lanes(&job);
                let CaptureJob { sink, sink_no, phase, kind, name, burst_no, resumed, flip_rotation, .. } = *job;
                if let CapPhase::Capturing { stem, taken, started } = phase {
                    sink.end();
                    let sc = self.sidecar(if kind == "burst" { "burst" } else { "sequence" }, json!({ "name": name, "burst": burst_no, "frames": taken, "duration_s": started.elapsed().as_secs_f64(), "stopped_early": why, "resumed_after": resumed.map(|r| r.0), "gap_s": resumed.map(|r| r.1), "flip_rotation": flip_rotation.clone() }));
                    self.write_sidecar(&stem, &sc);
                    self.note_turned_drops(flip_rotation.is_some(), sink.dropped(), burst_no);
                }
                sink.close();
                self.draining_no = sink_no;
                self.draining = Some(sink);
            }
            Job::Flats(f) => {
                let Flats { stem, exposure_used, original_exposure, target, phase, .. } = *f;
                if let FlatPhase::Collect { writer, acc } = phase {
                    let written = writer.finalize().unwrap_or(0);
                    self.set_exposure(original_exposure);
                    let extra = json!({ "target_level": target.level, "restored_exposure_us": original_exposure });
                    self.settle_interrupted(&stem, Some(written), &acc, crate::calkey::Kind::Flat, exposure_used, None, "flat", extra);
                } else {
                    self.set_exposure(original_exposure);
                }
            }
        }
        self.finish_capture(None, why);
    }

    /// A flat or dark run was stopped (ADR 0033, addendum). With at least `MIN_INTERRUPTED_FRAMES` frames taken, they become a master (marked
    /// "interrupted, N frames" in its note) by the same save and read back as a finished run, and only then are the raw frames deleted. With fewer
    /// they are deleted (unless the setting keeps calibration frames), and a file with no frame in it always is. `written` is the frame count of
    /// the raw file, `None` when there is none. Never deletes a raw file whose master could not be saved.
    fn settle_interrupted(&mut self, stem: &std::path::Path, written: Option<u32>, acc: &FlatAccumulator, kind: crate::calkey::Kind, exposure_us: f64, flat_for: Option<&str>, what: &str, extra: Value) {
        let ser = stem.with_extension("ser");
        let n = acc.count();
        if n >= crate::calmaster::MIN_INTERRUPTED_FRAMES {
            let fits_res = self.save_master_fits(stem, kind, acc, exposure_us, flat_for);
            let mut details = extra;
            if let Some(o) = details.as_object_mut() {
                o.insert("frames".into(), json!(n));
                o.insert("exposure_us".into(), json!(exposure_us));
                o.insert("interrupted".into(), json!(true));
                o.insert("interrupted_note".into(), json!(format!("interrupted, {n} frames")));
                o.insert("master".into(), json!(fits_res.as_ref().ok().and_then(|m| m.file_name()).map(|f| f.to_string_lossy().to_string())));
            }
            let sc = self.sidecar(if kind == crate::calkey::Kind::Dark { "darks" } else { "flats" }, details);
            self.write_sidecar(stem, &sc);
            let gone = self.finish_calibration_frames(stem, &ser, &fits_res, what, n, true);
            if fits_res.is_ok() {
                self.notice("info", crate::msg::keyed(if gone { "notice.interrupted_run_master_frames_deleted" } else { "notice.interrupted_run_master" }, &[("what", crate::msg::term_word(&what)), ("n", n.to_string())]));
            }
            return;
        }
        self.event("calibration_discarded", json!({ "kind": what.replace(' ', "_"), "frames": n, "why": "stopped_too_early" }));
        if !ser.exists() {
            self.notice("info", crate::msg::keyed("notice.interrupted_run_too_few", &[("what", crate::msg::term_word(&what)), ("n", n.to_string()), ("min", crate::calmaster::MIN_INTERRUPTED_FRAMES.to_string())]));
            return;
        }
        let empty = written.unwrap_or(0) == 0 && n == 0;
        if self.keep_cal_frames && !empty {
            self.notice_key("info", "notice.the_run_was_stopped_after_frames", &[("what", crate::msg::term_word(&what)), ("n", n.to_string())]);
            return;
        }
        match crate::calmaster::discard_frames(&ser) {
            Ok(bytes) => {
                self.event("calibration_frames_discarded", json!({ "kind": what, "master": null, "interrupted_frames": n, "bytes": bytes }));
                self.notice("info", crate::msg::keyed("notice.interrupted_run_too_few_removed", &[("what", crate::msg::term_word(&what)), ("n", n.to_string()), ("min", crate::calmaster::MIN_INTERRUPTED_FRAMES.to_string())]));
            }
            Err(e) => self.notice_key("warning", "notice.the_run_was_stopped_after_frames_2", &[("what", crate::msg::term_word(&what)), ("n", n.to_string()), ("e", e.to_string())]),
        }
    }

    /// Removes the orphan raw calibration files (see `calmaster::orphans`), after logging an event that lists them. At start-up and after a run.
    fn sweep_calibration_orphans(&mut self) {
        let active = match &self.job { Job::Flats(f) => Some(f.stem.clone()), Job::Darks(d) => Some(d.stem.clone()), _ => None };
        let root = self.data_dir();
        let list = crate::calmaster::orphans(&root, crate::calmaster::ORPHAN_MIN_AGE, active.as_deref());
        if list.is_empty() {
            return;
        }
        let files: Vec<String> = list.iter().map(|p| rel(&root, p)).collect();
        self.event("calibration_orphans_removed", json!({ "files": files, "why": "raw calibration files older than a day with no master and no note (an interrupted run)" }));
        let gone = crate::calmaster::remove_orphans(&list);
        log::info!("removed {} orphan raw calibration file(s)", gone.len());
    }

    fn set_exposure(&mut self, us: f64) {
        self.last_exposure_change = Instant::now();
        self.event("exposure", json!({ "us": us }));
        if let Some(cam) = self.camera.as_mut() {
            if cam.set_control(CTRL_EXPOSURE_US, us).is_ok() {
                if let Some(c) = self.status.camera.as_mut().and_then(|c| c.controls.iter_mut().find(|c| c.id == CTRL_EXPOSURE_US)) {
                    c.value = us.clamp(c.min, c.max);
                }
            }
        }
    }

    fn exposure(&self) -> f64 {
        self.status.camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == CTRL_EXPOSURE_US)).map(|c| c.value).unwrap_or(0.0)
    }

    /// The sensor temperature now and the cooler's target (only while the cooler is on), for the FITS header and the notes file: darks must be matched to
    /// the temperature the lights were taken at.
    fn sensor_temps(&self) -> (Option<f64>, Option<f64>) {
        let Some(c) = self.status.camera.as_ref() else { return (None, None) };
        let temp = c.temperature_c.or(c.cooler.temp_c);
        let target = if c.cooler.available && c.cooler.on { c.cooler.target_c } else { None };
        (temp, target)
    }

    fn sidecar(&self, kind: &str, extra: Value) -> Value {
        let cam = self.status.camera.as_ref();
        let (sensor_temp_c, set_temp_c) = self.sensor_temps();
        json!({
            "sensor_temp_c": sensor_temp_c,
            "cooler_target_c": set_temp_c,
            "kind": kind,
            "written_utc": chrono::Utc::now().to_rfc3339(),
            "calibration_key": self.cal_key(),
            "filter": self.current_filter(),
            "filter_wheel": self.wheel.as_ref().map(|w| json!({ "name": w.dev.name(), "slot": w.position, "slots": w.dev.slots() })),
            "rotator": self.rotator_note(),
            "camera": cam.map(|c| &c.name),
            "controls": cam.map(|c| c.controls.iter().map(|c| (c.id.clone(), c.value)).collect::<std::collections::BTreeMap<_, _>>()),
            "mount": self.mount.as_ref().map(|m| m.info()),
            "mount_tracking": self.mount_tracking,
            "focuser": self.focuser.as_ref().map(|f| json!({ "name": f.dev.name(), "position": f.state.position, "temperature_c": f.state.temperature_c })),
            "tracking": self.status.tracking,
            // the supply when this was written: a recording damaged by a weak supply can be explained by it (the event log has the times)
            "power": json!({
                "undervoltage_now": self.status.power.pi.as_ref().map(|p| p.undervoltage_now),
                "undervoltage_episodes_since_start": self.status.power.undervoltage_events,
                "lowest_input_v_since_start": self.status.power.lowest_input_v,
                "battery_percent": self.status.power.battery.as_ref().map(|b| b.percent),
                "on_battery": self.status.power.battery.as_ref().map(|b| !b.on_ac && !b.charging),
            }),
            "details": extra,
        })
    }

    fn write_sidecar(&self, stem: &std::path::Path, v: &Value) {
        if let Some(dir) = stem.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(stem.with_extension("json"), serde_json::to_vec_pretty(v).unwrap_or_default());
    }

    fn step_job(&mut self, frame: Frame, mean: f64) {
        #[cfg(test)] scenarios::arrive(self, &frame); // the frame ledger (test-only)
        let job = std::mem::replace(&mut self.job, Job::Idle);
        self.job = match job {
            Job::Idle => Job::Idle,
            Job::Single { stem, fits } => {
                let path = stem.with_extension(if fits { "fits" } else { "png" });
                let ctl = |id: &str| self.status.camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == id)).map(|c| c.value);
                let meta = skyctl_capture::FitsMeta { instrument: self.status.camera.as_ref().map(|c| c.name.clone()), exposure_us: ctl(CTRL_EXPOSURE_US), gain: ctl("gain"), object: crate::status::profile_object(self.status.profile), filter: self.current_filter(), rotator_angle_deg: self.rotator_angles().map(|a| a.0), rotator_pa_deg: self.rotator_angles().map(|a| a.1), sensor_temp_c: self.sensor_temps().0, set_temp_c: self.sensor_temps().1, comments: self.astrometry_comments(&frame), wcs: self.astrometry_wcs(&frame) };
                let gains = { let c = self.colour.lock().unwrap(); match c.mode { "off" => [1.0; 3], "manual" => [c.r, 1.0, c.b], _ => frame.bayer.map(|p| skyctl_capture::debayer::auto_white_balance(&frame, p)).unwrap_or([1.0; 3]) } };
                let r = std::fs::create_dir_all(path.parent().unwrap()).map_err(s).and_then(|_| {
                    if fits {
                        skyctl_capture::write_fits(&path, &frame, &meta).map_err(s)
                    } else if let Some(p) = frame.bayer {
                        // a colour camera: the raw mosaic as <name>_raw.png and the debayered, white-balanced picture as <name>.png
                        write_png(&stem.with_file_name(format!("{}_raw", stem.file_name().unwrap().to_string_lossy())).with_extension("png"), &frame).map_err(s)?;
                        skyctl_capture::write_png_rgb(&path, &skyctl_capture::debayer::bilinear(&frame, p, gains)).map_err(s)
                    } else {
                        write_png(&path, &frame).map_err(s)
                    }
                });
                match r {
                    Ok(()) => {
                        let sc = self.sidecar("single", json!({ "width": frame.width, "height": frame.height }));
                        self.write_sidecar(&stem, &sc);
                        self.finish_capture(Some(rel(&self.data_dir(), &path)), "saved");
                    }
                    Err(e) => {
                        self.status.error = Some(crate::msg::keyed("error.saving_frame_failed", &[("e", e.to_string())]));
                        self.finish_capture(None, "failed");
                    }
                }
                Job::Idle
            }
            Job::Capture(job) => self.step_capture(job, frame),
            Job::Prominence(p) => self.step_prominence(p, frame),
            Job::Darks(d) => self.step_darks(d, frame),
            Job::Flats(f) => {
                let m = frame.mean_fraction(); // flats need a fresh level for every frame
                let _ = mean;
                self.step_flats(f, &frame, m)
            }
        };
    }

    fn step_capture(&mut self, mut job: Box<CaptureJob>, mut frame: Frame) -> Job {
        let now = Instant::now();
        let total_txt = job.total_bursts.map(|t| format!("/{t}")).unwrap_or_default();
        if let CapPhase::Waiting { next_at } = job.phase {
            if now < next_at {
                self.status.capture.next_in_s = Some((next_at - now).as_secs_f64());
                self.status.capture.phase = format!("waiting {:.0} s for burst {}{total_txt}", (next_at - now).as_secs_f64().ceil(), job.burst_no + 1);
                #[cfg(test)] scenarios::fate_capture("not recording: waiting", &job.lanes, job.burst_no + 1, 0);
                return Job::Capture(job);
            }
            // the filter first: the wheel turns while the burst waits (no frame is kept, nothing of the burst's timing runs), and is read back
            let want = match job.lanes.as_ref() {
                Some(l) => l.specs[(job.burst_no % l.specs.len() as u32) as usize].filter.clone(),
                None => job.filter.clone(),
            };
            if let Some(f) = want {
                match self.wheel_for_recording(&f, &mut job.wheel_wait) {
                    Ok(false) => {
                        let began = *job.turn_began.get_or_insert(now);
                        self.status.capture.next_in_s = None;
                        self.status.capture.phase = format!("turning the filter wheel to {f} ({:.0} s)", began.elapsed().as_secs_f64());
                        #[cfg(test)] scenarios::fate_capture("skipped: wheel turning", &job.lanes, job.burst_no + 1, 0);
                        return Job::Capture(job);
                    }
                    Ok(true) => {
                        job.turn_s = job.turn_began.take().map(|t| t.elapsed().as_secs_f64());
                        if job.turn_s.is_some() { job.turn_skip = 2; }
                    }
                    Err(why) => {
                        self.event("filter_wheel_recording_failed", json!({ "filter": f, "why": why }));
                        self.notice_key("error", "notice.the_recording_stopped_before_its_next", &[("why", why.to_string())]);
                        return self.fail_capture(job, why);
                    }
                }
            } else {
                job.turn_s = None;
            }
            job.burst_no += 1;
            let mut lane_label = None;
            let mut stem = if let Some(l) = job.lanes.as_mut() {
                let n = l.specs.len() as u32;
                let spec = l.specs[((job.burst_no - 1) % n) as usize].clone();
                let cycle = (job.burst_no - 1) / n + 1;
                if (job.burst_no - 1) % n == 0 {
                    l.cycle_started = Instant::now();
                }
                job.burst_frames = spec.frames;
                job.burst_seconds = spec.seconds;
                l.skip = 2;
                self.last_exposure_change = Instant::now();
                l.current = ((job.burst_no - 1) % n) as usize;
                self.set_exposure(spec.exposure_us);
                if let (Some(g), Some(cam)) = (spec.gain, self.camera.as_mut()) {
                    let _ = cam.set_control("gain", g);
                }
                self.event("lane", json!({ "name": spec.name, "exposure_us": spec.exposure_us, "gain": spec.gain, "cycle": cycle, "mask_disc": spec.mask_disc }));
                lane_label = Some(spec.name.clone());
                let l = job.lanes.as_ref().unwrap();
                let ftag = spec.filter.as_deref().and_then(crate::layout::filter_tag).map(|f| format!("_{f}")).unwrap_or_default();
                l.dir.join(format!("lane-{}", sanitize(&spec.name))).join(format!("{}{ftag}_c{cycle:03}", sanitize(&spec.name)))
            } else {
                self.new_stem_f(job.kind, Some(&job.name), job.filter.as_deref())
            };
            if job.kind == "burst" {
                stem = stem.with_file_name(format!("{}_b{:03}", stem.file_name().unwrap().to_string_lossy(), job.burst_no));
            }
            let instrument = self.status.camera.as_ref().map(|c| c.name.clone()).unwrap_or_default();
            let ctl = |id: &str| self.status.camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == id)).map(|c| c.value);
            // Issue #81: decided once, at the burst's start, whether its frames are turned back after the flip.
            let rotation = self.recording_flip_rotation();
            let mut fits_comments = vec![format!("flat applied to preview only: {}", if self.status.flats.applied { "yes" } else { "no" }), "frames are raw".into()];
            if let Some(r) = rotation {
                let when = chrono::DateTime::from_timestamp(r.flip_unix, 0).map(|t| t.format("%Y-%m-%dT%H:%M:%SZ").to_string()).unwrap_or_default();
                fits_comments.push(format!("rotated 180 degrees after a meridian flip at {when}"));
            }
            let fits_meta = skyctl_capture::FitsMeta {
                instrument: Some(instrument.clone()),
                exposure_us: ctl(CTRL_EXPOSURE_US),
                gain: ctl("gain"),
                object: crate::status::profile_object(self.status.profile),
                filter: self.current_filter(),
                rotator_angle_deg: self.rotator_angles().map(|a| a.0),
                rotator_pa_deg: self.rotator_angles().map(|a| a.1),
                sensor_temp_c: self.sensor_temps().0,
                set_temp_c: self.sensor_temps().1,
                comments: fits_comments,
                wcs: None,
            };
            let spec = BurstSpec { stem: stem.clone(), format: job.format, instrument, max_file_bytes: job.max_file, fits_meta };
            if self.plan_burst(&mut job) {
                job.sink.begin_deferred(spec);
            } else if job.cur.is_some() {
                job.sink.begin_kept(spec); // written as usual, but kept in the ring for the stacker
            } else {
                job.sink.begin(spec);
            }
            self.status.capture.burst = Some(job.burst_no);
            if let Some(n) = lane_label {
                self.status.capture.phase = format!("lane {n}");
            }
            self.status.capture.next_in_s = None;
            self.status.capture.done = 0;
            self.status.capture.file = Some(rel(&self.data_dir(), &stem));
            job.disc_track.clear();
            job.phase = CapPhase::Capturing { stem, started: now, taken: 0 };
            job.rotate180 = rotation.is_some();
            job.flip_rotation = rotation.map(|r| r.sidecar());
            if job.rotate180 {
                self.event("flip_rotation_applied", json!({ "burst": job.burst_no, "flip_rotation": job.flip_rotation }));
            }
            self.plan_burst_started(job.burst_no);
        }
        if let Some(l) = job.lanes.as_mut() {
            if l.skip > 0 {
                l.skip -= 1; // frames already in flight carry the previous lane's exposure
                #[cfg(test)] scenarios::fate_capture("skipped: lane change", &job.lanes, job.burst_no, 0);
                return Job::Capture(job);
            }
        }
        if job.turn_skip > 0 {
            job.turn_skip -= 1; // exposed while the wheel was still settling
            #[cfg(test)] scenarios::fate_capture("skipped: wheel settling", &job.lanes, job.burst_no, 0);
            return Job::Capture(job);
        }
        // coronagraph lane: the frame is saved raw; remember where the model puts the disc in it (blacked out after stacking)
        let frame_bytes = frame.data.len() as u64;
        // Issue #81: a turned frame's disc positions turn with it, so the stacker blacks out the right place.
        let (fw, fh) = (frame.width as f64, frame.height as f64);
        let disc_pos = job.lanes.as_ref().filter(|l| l.specs[l.current].mask_disc).map(|_| match self.status.sun.as_ref() {
            Some(s) => {
                let (x, y) = if job.rotate180 { (fw - 1.0 - s.pos.x, fh - 1.0 - s.pos.y) } else { (s.pos.x, s.pos.y) };
                [(x * 10.0).round() as f32 / 10.0, (y * 10.0).round() as f32 / 10.0, (s.radius * 10.0).round() as f32 / 10.0]
            }
            None => [0.0, 0.0, 0.0],
        });
        // Issue #81: turn the frame before it reaches the ring, so the file, the SER/FITS Bayer header and a stack
        // made from memory all see the same (turned) picture. Analysis and guiding above keep sensor coordinates.
        if job.rotate180 { frame.rotate180(); }
        let CapPhase::Capturing { stem, started, taken } = &mut job.phase else { unreachable!() };
        if job.drop_when_full {
            match job.sink.try_push(frame) {
                None => return self.fail_capture(job, "the disk writer stopped unexpectedly".into()),
                Some(false) => {
                    self.status.capture.dropped = job.sink.dropped();
                    #[cfg(test)] scenarios::fate_capture("dropped: buffer full", &job.lanes, job.burst_no, *taken);
                    return Job::Capture(job); // not counted: only frames that reach the disk count toward the goal
                }
                Some(true) => {}
            }
        } else if !job.sink.push(frame) {
            return self.fail_capture(job, "the disk writer stopped unexpectedly".into());
        }
        *taken += 1;
        #[cfg(test)] scenarios::fate_capture("pushed", &job.lanes, job.burst_no, *taken);
        if let Some(p) = disc_pos {
            job.disc_track.push(p);
        }
        self.status.capture.done = *taken;
        self.status.capture.phase = format!("burst {}{total_txt}: capturing", job.burst_no);

        let mut stop: Option<String> = job.sink.error().map(|e| format!("writing failed: {e}"));
        if stop.is_none() && job.last_check.elapsed() >= Duration::from_secs(2) {
            job.last_check = now;
            stop = self.storage.running_problem(job.sink.queued() as u64 * frame_bytes);
        }
        let burst_done = stop.is_some()
            || job.burst_frames.is_some_and(|n| *taken >= n)
            || job.burst_seconds.is_some_and(|sec| started.elapsed().as_secs_f64() >= sec);
        if !burst_done {
            return Job::Capture(job);
        }

        let (stem, taken, started) = (stem.clone(), *taken, *started);
        let unseen = job.disc_track.iter().filter(|p| p[2] <= 0.0).count();
        if unseen > 0 {
            self.event("disc_position_missing", json!({ "frames": unseen, "of": job.disc_track.len() }));
            log::warn!("coronagraph lane: the Sun was not in view in {unseen} of {} frames: those have no disc position", job.disc_track.len());
        }
        let in_ram = job.sink.queued(); // frames still waiting for the disk: gone if the drive is
        let (end_id, end_first, end_last) = job.sink.end();
        if let Some(cur) = job.cur.take() {
            if stop.is_some() || taken == 0 {
                // a burst that ended badly: its video is written, never held back for a stack
                if cur.deferred {
                    job.sink.resolve(end_id, Resolution::WriteAll);
                }
            } else {
                self.submit_stack(&job, end_id, end_first, end_last, &stem, cur);
            }
        }
        let dropped = job.sink.dropped();
        self.note_turned_drops(job.rotate180, dropped, job.burst_no);
        let sc = self.sidecar(
            if job.kind == "burst" { "burst" } else { "sequence" },
            json!({ "name": job.name, "burst": job.burst_no, "of": job.total_bursts, "frames": taken,
                    "format": match job.format { Format::Png => "png", Format::Fits => "fits", Format::Ser => "ser" },
                    "dropped_frames": dropped,
                    "duration_s": started.elapsed().as_secs_f64(), "stopped_early": stop,
                    "resumed_after": job.resumed.map(|r| r.0), "gap_s": job.resumed.map(|r| r.1),
                    "flip_rotation": job.flip_rotation,
                    "filter": self.current_filter(), "filter_turn_s": job.turn_s,
                    "lane": job.lanes.as_ref().map(|l| l.specs[l.current].name.clone()),
                    "disc_track": if job.disc_track.is_empty() { Value::Null } else { json!(job.disc_track) } }),
        );
        self.write_sidecar(&stem, &sc);
        if let Some(why) = stop {
            let note = format!("The recording stopped on its own: {why}. {taken} frames were captured, and about {in_ram} that were still in memory may not have reached the drive.");
            self.event("capture_stopped_early", json!({ "why": why, "frames": taken, "frames_in_ram": in_ram }));
            if why.starts_with("storage not available") || why.starts_with("writing failed") { self.note_usb_trouble("drive", &why); }
            self.notice("error", note.clone());
            self.status.capture.stopped_early = Some(note);
            self.status.error = Some(crate::msg::keyed("error.recording_stopped_frames_in_this_burst", &[("why", why.to_string()), ("taken", taken.to_string())]));
            return self.fail_capture_keep(job);
        }
        job.bursts_done += 1;
        job.burst_time_sum += started.elapsed().as_secs_f64();
        let last = (job.interval.is_none() && job.lanes.is_none()) || job.total_bursts.is_some_and(|t| job.burst_no >= t);
        if last {
            self.clear_plan(); // finished by itself: nothing is left to resume
            self.restore_lanes(&job);
            let home = job.home_when_done;
            let CaptureJob { sink, sink_no, .. } = *job;
            self.draining_no = sink_no;
            if self.stack_jobs.values().any(|j| j.sink_no == sink_no) {
                self.close_when_stacked = true; // bursts are still being stacked from memory: the sink stays open for them
            } else {
                sink.close();
            }
            self.draining = Some(sink);
            self.finish_capture(None, "captured; writing buffered frames to disk");
            if home {
                self.home_after_capture();
            }
            self.power_off_after_capture(home);
            return Job::Idle;
        }
        let next_at = if let Some(l) = &job.lanes {
            // time-lapse cadence: after the last lane of a cycle, wait for the next cycle slot
            match l.cycle_interval {
                Some(i) if job.burst_no % l.specs.len() as u32 == 0 => (l.cycle_started + i).max(Instant::now()),
                _ => Instant::now(),
            }
        } else { (started + job.interval.unwrap()).max(Instant::now()) };
        job.phase = CapPhase::Waiting { next_at };
        Job::Capture(job)
    }

    /// Puts the exposure and gain back to what they were before the lanes started.
    fn restore_lanes(&mut self, job: &CaptureJob) {
        if let Some(l) = &job.lanes {
            self.set_exposure(l.original.0);
            if let (Some(g), Some(cam)) = (l.original.1, self.camera.as_mut()) {
                let _ = cam.set_control("gain", g);
            }
        }
    }

    /// Ends a capture job after an error, keeping whatever was already written.
    fn fail_capture(&mut self, job: Box<CaptureJob>, why: String) -> Job {
        self.status.error = Some(why);
        self.fail_capture_keep(job)
    }

    fn fail_capture_keep(&mut self, job: Box<CaptureJob>) -> Job {
        self.clear_plan(); // it stopped on its own with an error (the drive): someone has to look, nothing starts it again
        self.restore_lanes(&job);
        let CaptureJob { sink, sink_no, .. } = *job;
        sink.close();
        self.draining_no = sink_no;
        self.draining = Some(sink);
        self.finish_capture(None, "stopped");
        Job::Idle
    }

    /// Collects finished files from the writer(s) and retires a drained sink.
    fn poll_sink(&mut self) {
        let mut finished = vec![];
        let mut err = None;
        if let Job::Capture(j) = &self.job {
            finished.extend(j.sink.take_finished());
        }
        let mut done = false;
        if let Some(d) = &self.draining {
            finished.extend(d.take_finished());
            err = d.error();
            done = d.queued() == 0 && d.is_finished();
            if done && d.rate_bytes_per_s() > 0.0 {
                self.last_disk_mb_s = d.rate_bytes_per_s() / 1e6;
            }
        }
        if done {
            self.draining = None;
            // the stacker maps the ring too: let go of it now, so that its shared memory is freed when the recording ends
            let no = self.draining_no;
            if self.ring_sent == Some(no) {
                self.bridge.release_ring(no);
                self.ring_sent = None;
            }
            self.refresh_memory();
            if matches!(self.job, Job::Idle) {
                self.status.capture.state = "idle";
                self.status.capture.phase = "saved".into();
                self.status.capture.next_in_s = None;
            }
        }
        for f in finished {
            if f.dropped > 0 {
                // never quiet: an event, a persistent note, an error line now, and the burst's sidecar says so
                let file = rel(&self.data_dir(), &f.path);
                let note = if f.frames == 0 {
                    format!("All {} frames of {file} were lost and no file was written: the drive could not keep up with the camera and the RAM buffer was full, so the oldest waiting frames were overwritten (\"drop frames\" mode).", f.dropped)
                } else {
                    format!("{} of the frames of {file} were lost: the drive could not keep up with the camera and the RAM buffer was full, so the oldest waiting frames were overwritten (\"drop frames\" mode). The file holds {} frames.", f.dropped, f.frames)
                };
                self.event("frames_dropped", json!({ "file": file, "dropped": f.dropped, "written": f.frames }));
                self.status.error = Some(note.clone());
                self.notice("error", note.clone());
                self.status.capture.frames_lost = Some(note);
                let side = f.path.with_extension("json");
                if let Some(mut v) = std::fs::read_to_string(&side).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
                    v["details"]["dropped_frames"] = json!(f.dropped);
                    v["details"]["frames_written"] = json!(f.frames);
                    self.alog.replace(side, serde_json::to_string_pretty(&v).unwrap_or_default());
                }
            }
            if f.frames > 0 {
                self.status.capture.last_file = Some(rel(&self.data_dir(), &f.path));
                if let Some(dir) = f.path.parent() {
                    self.refresh_catalog(dir, false);
                }
            }
            if f.parts > 1 {
                log::info!("{} was split into {} files (filesystem size limit)", f.path.display(), f.parts);
            }
        }
        // folders whose catalog waited: written once the drive has caught up, or when 30 s have passed since the last write
        let due: Vec<PathBuf> = self.catalog_pending.iter().filter(|d| done || self.catalog_written.get(*d).map_or(true, |t| t.elapsed() >= Duration::from_secs(30))).cloned().collect();
        for d in due {
            if !self.refresh_catalog(&d, true) {
                self.catalog_pending.remove(&d);
            }
        }
        if let Some(e) = err {
            if self.status.error.is_none() {
                self.status.error = Some(crate::msg::keyed("error.writing_to_disk_failed", &[("e", e.to_string())]));
            }
        }
    }

    fn step_flats(&mut self, mut f: Box<Flats>, frame: &Frame, mean: f64) -> Job {
        match &mut f.phase {
            FlatPhase::Adjust { iter, skip } => {
                if *skip > 0 {
                    *skip -= 1; // frames already in flight were exposed with the old setting
                    #[cfg(test)] scenarios::fate("skipped: exposure change", "flats", 0, None);
                    return Job::Flats(f);
                }
                let sat = frame.saturated_fraction();
                let exp = self.exposure();
                match f.target.decide(*iter, exp, mean, sat) {
                    FlatDecision::Accept => {
                        f.exposure_used = exp;
                        let path = f.stem.with_extension("ser");
                        let cam = self.status.camera.as_ref().map(|c| c.name.clone()).unwrap_or_default();
                        let r = std::fs::create_dir_all(path.parent().unwrap()).map_err(s).and_then(|_| SerWriter::create_color(&path, frame.width, frame.height, frame.format, frame.bayer, &cam, "SkyCtl flats").map_err(s));
                        match r {
                            Ok(writer) => {
                                f.phase = FlatPhase::Collect { writer, acc: FlatAccumulator::new(frame.width, frame.height, frame.format) };
                                self.status.capture.phase = format!("collecting at {exp:.0} µs ({:.0}%)", mean * 100.0);
                                self.status.capture.file = Some(rel(&self.data_dir(), &path));
                                // this frame is already at the right level: use it
                                return self.step_flats(f, frame, mean);
                            }
                            Err(e) => return self.fail_flats(f, format!("cannot start flats: {e}")),
                        }
                    }
                    FlatDecision::SetExposure(e) => {
                        *iter += 1;
                        *skip = 2;
                        self.status.capture.phase = format!("finding exposure ({iter}): {:.0}% → {:.0} µs", mean * 100.0, e);
                        self.set_exposure(e);
                        #[cfg(test)] scenarios::fate("measured: exposure set", "flats", 0, None);
                        Job::Flats(f)
                    }
                    FlatDecision::GiveUp(msg) => self.fail_flats(f, format!("flats: {msg}")),
                }
            }
            FlatPhase::Collect { writer, acc } => {
                let r = writer.write_frame(frame).and(acc.add(frame));
                if let Err(e) = r {
                    return self.fail_flats(f, format!("flats failed: {e}"));
                }
                self.status.capture.done = acc.count();
                #[cfg(test)] scenarios::fate("written", "flats", acc.count(), Some((f.exposure_used, None)));
                if acc.count() < f.frames {
                    return Job::Flats(f);
                }
                let Flats { stem, frames, exposure_used, original_exposure, target, phase } = *f;
                let FlatPhase::Collect { writer, acc } = phase else { unreachable!() };
                let n = writer.finalize().unwrap_or(frames);
                let master = stem.with_file_name(format!("{}_master", stem.file_name().unwrap().to_string_lossy())).with_extension("png");
                let master_frame = acc.master().map_err(s);
                // the picture is a preview (and what the live view falls back on); the float master is the product (ADR 0033)
                let master_res = master_frame.as_ref().map_err(|e| e.clone()).and_then(|m| write_png(&master, m).map_err(s));
                self.set_exposure(original_exposure);
                let fits_res = self.save_master_fits(&stem, crate::calkey::Kind::Flat, &acc, exposure_used, None);
                if let (Ok(m), true) = (&master_frame, master_res.is_ok() || fits_res.is_ok()) {
                    let rel_png = rel(&self.data_dir(), &master);
                    self.install_flat(m, rel_png);
                }
                if let (Err(e), Err(_)) = (&master_res, &fits_res) {
                    self.status.error = Some(crate::msg::keyed("error.master_flat_failed", &[("e", e.to_string())]));
                }
                let sc = self.sidecar("flats", json!({ "frames": n, "exposure_us": exposure_used, "target_level": target.level, "final_mean": mean, "master": master.file_name().map(|n| n.to_string_lossy().to_string()), "restored_exposure_us": original_exposure, "calibration_key": self.cal_key() }));
                self.write_sidecar(&stem, &sc);
                let ser = stem.with_extension("ser");
                let gone = self.finish_calibration_frames(&stem, &ser, &fits_res, "flat", n, false);
                let file = if gone { rel(&self.data_dir(), fits_res.as_ref().unwrap()) } else { rel(&self.data_dir(), &ser) };
                self.finish_capture(Some(file), "saved");
                Job::Idle
            }
        }
    }

    fn step_darks(&mut self, d: Box<Darks>, frame: Frame) -> Job {
        let restore = d.restore_exposure;
        let job = self.step_darks_inner(d, frame);
        if matches!(job, Job::Idle) {
            if let Some(e) = restore {
                self.set_exposure(e); // a flat dark was taken at the flat's exposure
            }
        }
        job
    }

    fn step_darks_inner(&mut self, mut d: Box<Darks>, frame: Frame) -> Job {
        if d.skip > 0 {
            d.skip -= 1;
            #[cfg(test)] scenarios::fate("skipped: start of run", "darks", 0, None);
            return Job::Darks(d);
        }
        if d.raw.is_none() {
            let path = d.stem.with_extension("ser");
            let cam = self.status.camera.as_ref().map(|c| c.name.clone()).unwrap_or_default();
            match std::fs::create_dir_all(path.parent().unwrap()).map_err(s).and_then(|_| SerWriter::create_color(&path, frame.width, frame.height, frame.format, frame.bayer, &cam, "SkyCtl darks").map_err(s)) {
                Ok(w) => d.raw = Some(w),
                Err(e) => log::warn!("the raw dark frames are not kept: {e}"), // the master is still made
            }
        }
        if let Some(w) = d.raw.as_mut() {
            if let Err(e) = w.write_frame(&frame) {
                log::warn!("writing a raw dark frame failed: {e}");
                d.raw = None;
            }
        }
        if let Err(e) = d.acc.add(&frame) {
            self.status.error = Some(crate::msg::keyed("error.darks", &[("e", e.to_string())]));
            self.finish_capture(None, "failed");
            return Job::Idle;
        }
        self.status.capture.done = d.acc.count();
        #[cfg(test)] scenarios::fate("written", "darks", d.acc.count(), Some((d.exposure_us, Some(d.gain))));
        self.status.capture.phase = "dark frames: keep the cap on".into();
        if d.acc.count() < d.frames {
            return Job::Darks(d);
        }
        if let Some(w) = d.raw.take() {
            let _ = w.finalize();
        }
        let master = d.stem.with_file_name(format!("{}_master", d.stem.file_name().unwrap().to_string_lossy())).with_extension("png");
        let frame_res = std::fs::create_dir_all(master.parent().unwrap()).map_err(s).and_then(|_| d.acc.master().map_err(s));
        // the picture is a preview; the float master is the product (ADR 0033)
        let png_res = frame_res.as_ref().map_err(|e| e.clone()).and_then(|m| write_png(&master, m).map_err(s));
        let flat_stem = d.flat_for.as_deref().map(|f| crate::calmaster::lib_stem(f).rsplit('/').next().unwrap_or(f).to_string());
        let fits_res = self.save_master_fits(&d.stem, crate::calkey::Kind::Dark, &d.acc, d.exposure_us, flat_stem.as_deref());
        let res = match (frame_res, png_res) {
            (Ok(m), Ok(())) => Ok(m),
            (Ok(m), Err(_)) if fits_res.is_ok() => Ok(m),
            (Ok(_), Err(e)) | (Err(e), _) => Err(e),
        };
        match res {
            Ok(m) => {
                let rel_png = rel(&self.data_dir(), &master);
                match skyctl_capture::DarkFrame::from_master(&m) {
                    Ok(df) => {
                        // a flat dark is at the flat's exposure: it would be wrong for the imaging frames, so it does not become the live dark
                        if d.flat_for.is_none() {
                            {
                                let mut st = self.flat.lock().unwrap();
                                st.dark = Some(std::sync::Arc::new(df));
                                st.dark_enabled = true;
                                st.dark_name = Some(rel_png.clone());
                                st.dark_exposure_us = Some(d.exposure_us);
                                st.dark_gain = Some(d.gain);
                            }
                            self.save_flat_choice();
                        }
                        let sc = self.sidecar("darks", json!({ "frames": d.frames, "exposure_us": d.exposure_us, "gain": d.gain, "master": rel_png, "calibration_key": self.cal_key(), "flat_for": d.flat_for }));
                        self.write_sidecar(&d.stem, &sc);
                        let ser = d.stem.with_extension("ser");
                        self.finish_calibration_frames(&d.stem, &ser, &fits_res, if d.flat_for.is_some() { "flat dark" } else { "dark" }, d.acc.count(), false);
                        self.refresh_flat_dark(); // the live flat uses it from now on
                        self.finish_capture(Some(rel_png), "saved");
                    }
                    Err(e) => {
                        self.status.error = Some(crate::msg::keyed("error.master_dark_unusable", &[("e", e.to_string())]));
                        self.finish_capture(None, "failed");
                    }
                }
            }
            Err(e) => {
                self.status.error = Some(crate::msg::keyed("error.saving_the_master_dark_failed", &[("e", e.to_string())]));
                self.finish_capture(None, "failed");
            }
        }
        Job::Idle
    }

    fn step_prominence(&mut self, mut p: Box<Prominence>, frame: Frame) -> Job {
        let dir_ok = std::fs::create_dir_all(p.stem.parent().unwrap());
        if let Err(e) = dir_ok {
            self.status.error = Some(crate::msg::keyed("error.prominence", &[("e", e.to_string())]));
            self.finish_capture(None, "failed");
            return Job::Idle;
        }
        match p.disc.take() {
            None => {
                let Some(sun) = self.status.sun.as_ref().map(|s| (s.pos.x, s.pos.y, s.radius)) else {
                    self.status.error = Some(crate::msg::keyed("error.prominence_the_sun_was_lost_from", &[]));
                    self.finish_capture(None, "failed");
                    return Job::Idle;
                };
                let max = self.status.camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == CTRL_EXPOSURE_US)).map(|c| c.max).unwrap_or(2_000_000.0);
                p.long_exposure = (p.original_exposure * p.factor).min(max);
                p.disc = Some((frame, sun));
                #[cfg(test)] scenarios::fate("kept: disc frame", format!("prominence pair, factor {}", p.factor), 1, Some((p.original_exposure, None)));
                p.skip = 4;
                self.set_exposure(p.long_exposure);
                self.set_capture("single", "long exposure", None);
                Job::Prominence(p)
            }
            Some(d) => {
                if p.skip > 0 {
                    p.skip -= 1;
                    p.disc = Some(d);
                    #[cfg(test)] scenarios::fate("skipped: exposure change", format!("prominence pair, factor {}", p.factor), 0, None);
                    return Job::Prominence(p);
                }
                #[cfg(test)] scenarios::fate("kept: long frame", format!("prominence pair, factor {}", p.factor), 2, Some((p.long_exposure, None)));
                self.set_exposure(p.original_exposure);
                let (short, (cx, cy, r)) = d;
                let factor = p.long_exposure / p.original_exposure.max(1.0);
                let stem = p.stem.clone();
                let res = (|| -> Result<(), String> {
                    write_png(&stem.with_file_name(format!("{}_disc", stem.file_name().unwrap().to_string_lossy())).with_extension("png"), &short).map_err(s)?;
                    write_png(&stem.with_file_name(format!("{}_long", stem.file_name().unwrap().to_string_lossy())).with_extension("png"), &frame).map_err(s)?;
                    let comp = skyctl_capture::prominence::composite(&short, &frame, cx, cy, r, factor).map_err(s)?;
                    write_png(&stem.with_file_name(format!("{}_composite", stem.file_name().unwrap().to_string_lossy())).with_extension("png"), &comp).map_err(s)
                })();
                match res {
                    Ok(()) => {
                        let sc = self.sidecar("prominence", json!({ "disc_exposure_us": p.original_exposure, "long_exposure_us": p.long_exposure, "factor": factor, "sun": { "x": cx, "y": cy, "radius": r } }));
                        self.write_sidecar(&stem, &sc);
                        let name = format!("{}_composite.png", stem.file_name().unwrap().to_string_lossy());
                        let rel_path = rel(&self.data_dir(), &stem.with_file_name(name));
                        self.finish_capture(Some(rel_path), "saved");
                    }
                    Err(e) => {
                        self.status.error = Some(crate::msg::keyed("error.prominence_capture_failed", &[("e", e.to_string())]));
                        self.finish_capture(None, "failed");
                    }
                }
                Job::Idle
            }
        }
    }

    /// What is in use now, as a setup would save it.
    fn current_use(&self) -> crate::setups::Current {
        let f = self.flat.lock().unwrap();
        crate::setups::Current { optics: self.optics.clone(), profile: self.status.profile.to_string(), flat: f.name.clone(), dark: f.dark_name.clone(), dark_exposure_us: f.dark_exposure_us, dark_gain: f.dark_gain }
    }

    /// Validates and installs the optics (the expected radius and the tracker follow), and saves them. `PUT /api/optics` and applying a setup both come here.
    fn set_optics(&mut self, o: OpticsSettings) -> Result<(), String> {
        crate::setups::check_optics(o.focal_length_mm, o.focal_multiplier, o.pixel_size_um, o.binning)?;
        self.optics = o;
        self.radius_samples.clear();
        self.measured_radius = None;
        crate::config::set(self.storage.config_file(), "optics", serde_json::to_value(&self.optics).unwrap_or_default())?;
        Ok(())
    }

    /// Applies a named optical setup: the optics, the profile it comes with, and its flat and dark when they are named and still there.
    /// What could not be restored is reported, never fatal. Nothing moves and nothing starts.
    fn apply_setup(&mut self, name: &str) -> Reply {
        // the optics and the profile end up in the headers of the frames being written: not while capturing
        if !matches!(self.job, Job::Idle) {
            return Err(crate::msg::keyed("error.stop_the_recording_first_applying_a", &[]));
        }
        let setup = self.setups.get(name)?.clone();
        let summary = |s: &Status| json!({ "profile": s.profile, "focal_length_mm": s.optics.focal_length_mm, "focal_multiplier": s.optics.focal_multiplier, "effective_focal_mm": s.optics.effective_focal_mm, "binning": s.optics.binning, "scale_arcsec_per_px": s.optics.scale_arcsec_per_px, "expected_radius_px": s.optics.expected_radius_px });
        self.refresh_optics();
        let before = summary(&self.status);
        self.set_optics(setup.optics())?;
        if let Some(p) = &setup.profile {
            if p != self.status.profile {
                self.handle(Command::SetProfile { id: p.clone() })?;
            }
        }
        let mut not_restored = vec![];
        if let Some(rel) = &setup.flat {
            let fd = self.flat_dark_png_for(rel);
            let blocked = if matches!(self.job, Job::Flats(_)) { Err(crate::msg::keyed("error.flats_are_being_captured", &[])) } else { load_flat(&self.storage, &self.flat, rel, true, fd.as_deref()) };
            if let Err(e) = blocked {
                not_restored.push(json!({ "what": "flat", "name": rel, "reason": e }));
            }
        }
        if let Some(rel) = &setup.dark {
            let keep = { let f = self.flat.lock().unwrap(); (f.dark_name.as_deref() == Some(rel.as_str())).then_some((f.dark_exposure_us, f.dark_gain)) };
            // the exposure and gain saved with the setup, else those of the dark already loaded
            let (exp, gain) = match (setup.dark_exposure_us, setup.dark_gain) { (None, None) => keep.unwrap_or((None, None)), saved => saved };
            let blocked = if matches!(self.job, Job::Darks(_)) { Err(crate::msg::keyed("error.darks_are_being_captured", &[])) } else { load_dark(&self.storage, &self.flat, rel, true, exp, gain) };
            if let Err(e) = blocked {
                not_restored.push(json!({ "what": "dark", "name": rel, "reason": e }));
            }
        }
        if setup.flat.is_some() || setup.dark.is_some() {
            self.save_flat_choice();
        }
        self.setups.active = Some(setup.name.clone());
        if let Err(e) = self.setups.persist(self.storage.config_file()) {
            not_restored.push(json!({ "what": "active setup", "name": setup.name, "reason": e }));
        }
        self.refresh_optics();
        self.event("optics_setup_applied", json!({ "name": setup.name, "profile": self.status.profile, "not_restored": not_restored }));
        Ok(json!({ "applied": setup.name, "before": before, "after": summary(&self.status), "not_restored": not_restored }))
    }

    /// Remembers the master flat and dark of the open camera (config key `calibration`, by camera): each camera has its own.
    fn save_flat_choice(&self) {
        let Some(cs) = self.status.camera.as_ref() else { return };
        let key = format!("{}/{}", cs.driver, cs.id);
        let s = self.flat.lock().unwrap();
        let mut cfg = crate::config::read(self.storage.config_file()).get("calibration").and_then(|v| v.as_object().cloned()).unwrap_or_default();
        let mut entry = cfg.get(&key).and_then(|v| v.as_object().cloned()).unwrap_or_default();
        if let Some(name) = &s.name {
            entry.insert("flat".into(), json!({ "master": name, "enabled": s.enabled }));
        }
        if let Some(name) = &s.dark_name {
            entry.insert("dark".into(), json!({ "master": name, "enabled": s.dark_enabled, "exposure_us": s.dark_exposure_us, "gain": s.dark_gain }));
        }
        cfg.insert(key, Value::Object(entry));
        let _ = crate::config::set(self.storage.config_file(), "calibration", Value::Object(cfg));
    }

    /// The calibration library of the open camera for the Camera tab's Flats and darks sheet: its masters with what differs from the camera
    /// now, and the dark and flat the recorder would choose (the same `catalog::choose` it uses for every burst).
    fn calibration_library(&self) -> Value {
        let root = self.data_dir();
        let Some(now) = self.cal_key() else { return json!({ "camera": null, "files": [], "dark": null, "flat": null, "keep_frames": self.keep_cal_frames }) };
        let lib: Vec<_> = self.scan_library().into_iter().filter(|f| f.key.camera == now.camera).collect();
        // the dark and flat the recorder applies, under the plan of this camera and profile (`catalog::choose_all`); `auto` is the plain best fit
        let plans = self.calibration_plans();
        let (d, f, fd) = crate::catalog::choose_all(&lib, &now, &plans, self.status.profile);
        let pick = |c: crate::catalog::Choice| json!({ "file": c.file, "match": c.quality, "differs": c.differs, "chosen": c.chosen });
        let (dark, flat, flat_dark) = (pick(d), pick(f), pick(fd));
        let live = { let s = self.flat.lock().unwrap(); (s.dark_name.clone(), s.name.clone()) };
        let mut files: Vec<Value> = lib
            .iter()
            .map(|f| {
                let differs = crate::calkey::differences(&f.key, &now, f.kind);
                // the entry is its saved master (ADR 0033) and, when they were kept or the library is older, its raw frames
                let stem = crate::calmaster::lib_stem(&f.rel);
                let picture = format!("{stem}_master.png");
                let in_live_view = live.0.as_ref() == Some(&picture) || live.1.as_ref() == Some(&picture);
                let master_file = root.join(format!("{stem}{}", skyctl_stack::master::SUFFIX));
                let ser_file = root.join(format!("{stem}.ser"));
                let has_master = master_file.exists();
                let frames = if has_master { skyctl_stack::master::frames_of(&master_file) } else { skyctl_stack::ser::Ser::open(&ser_file).map(|s| s.frames() as u32).ok() };
                let frames_kept = ser_file.exists();
                let frame_bytes = if frames_kept { crate::calmaster::frame_bytes(&ser_file) } else { 0 };
                // a flat: the dark that goes with it (taken at its own exposure); a dark: the flat it was taken for
                let flat_dark = (f.kind == crate::calkey::Kind::Flat).then(|| {
                    let c = crate::catalog::choose_flat_dark(&lib, f);
                    json!({ "file": c.file, "match": c.quality, "differs": c.differs })
                });
                json!({
                    "file": f.rel, "kind": if f.kind == crate::calkey::Kind::Dark { "dark" } else { "flat" }, "written_utc": f.written, "frames": frames,
                    "master": has_master.then(|| format!("{stem}{}", skyctl_stack::master::SUFFIX)), "master_bytes": has_master.then(|| master_file.metadata().map_or(0, |m| m.len())),
                    "frames_kept": frames_kept, "frame_bytes": frame_bytes,
                    "flat_exposure_us": f.flat_exposure_us, "flat_for": f.flat_for, "flat_dark": flat_dark,
                    "settings": f.key, "differs": differs, "matches": differs.is_empty(), "in_live_view": in_live_view,
                    "chosen": dark["file"] == json!(f.rel) || flat["file"] == json!(f.rel),
                })
            })
            .collect();
        files.sort_by(|a, b| b["written_utc"].as_str().cmp(&a["written_utc"].as_str()));
        json!({ "camera": now.camera, "settings": now, "dark": dark, "flat": flat, "flat_dark": flat_dark, "plan": plans.to_json(&now.camera, self.status.profile), "files": files, "keep_frames": self.keep_cal_frames })
    }

    /// What the person decided the recorder applies (`PUT /api/calibration/plan`, kept in the settings file): read fresh, the file is small and a burst ends rarely.
    fn calibration_plans(&self) -> crate::catalog::Plans {
        crate::catalog::Plans::from_config(&crate::config::read(self.storage.config_file()))
    }

    /// The settings the camera has now, as a calibration key; `None` without a camera.
    fn cal_key(&self) -> Option<crate::calkey::CalKey> {
        let cam = self.status.camera.as_ref()?;
        let ctl = |id: &str| cam.controls.iter().find(|c| c.id == id).map(|c| c.value);
        Some(crate::calkey::CalKey {
            camera: cam.name.clone(),
            roi: self.status.roi.as_ref().map(|r| [r.x, r.y, r.width, r.height]),
            exposure_us: ctl(CTRL_EXPOSURE_US),
            gain: ctl("gain"),
            offset: ctl("offset"),
            bit16: ctl("high_bit_depth").map(|v| v >= 0.5),
            temp_c: self.sensor_temps().0,
            setup: self.status.optics.setup.active.clone(),
            binning: self.camera.as_ref().map(|c| c.binning()),
            filter: self.current_filter(),
        })
    }

    /// The note beside a master (`<stem>_master.png` has `<stem>.json`).
    fn master_note(&self, rel: &str) -> Option<Value> {
        let stem = crate::calmaster::lib_stem(rel);
        let path = crate::files::resolve(&self.storage.dir(), &format!("{stem}.json")).ok()?;
        serde_json::from_slice(&std::fs::read(path).ok()?).ok()
    }

    /// The settings a master was taken with, from its note (cached; `None` for a master from before the key was written).
    fn master_key(&mut self, rel: &str) -> Option<crate::calkey::CalKey> {
        if let Some(k) = self.master_keys.get(rel) {
            return Some(k.clone());
        }
        let k = crate::calkey::read_from_note(&self.master_note(rel)?)?;
        self.master_keys.insert(rel.to_string(), k.clone());
        Some(k)
    }

    /// Loads the flat and dark remembered for the camera that was just opened, and none of another camera's. A master saved before there was
    /// one per camera is taken over only when its note says it was made with this camera. A live master is cleared only when the camera is a
    /// different one and is otherwise kept until a saved one has loaded in its place; a saved master that cannot be read (the drive is away) is
    /// remembered and tried again (`retry_calibration`).
    fn load_calibration_for_camera(&mut self) {
        let Some(cs) = self.status.camera.as_ref() else { return };
        let (key, name) = (format!("{}/{}", cs.driver, cs.id), cs.name.clone());
        // a different camera that takes over the same driver and id (a 2600MC after a 533MC, both "asi/0") is a different camera: its live masters go too
        let ident = format!("{key} ({name})");
        if self.cal_camera.as_deref() != Some(ident.as_str()) {
            let mut s = self.flat.lock().unwrap();
            s.field = None;
            s.name = None;
            s.flat_dark_name = None;
            s.dark = None;
            s.dark_name = None;
            s.dark_exposure_us = None;
            s.dark_gain = None;
            drop(s);
            self.pending_cal.clear();
            self.cal_camera = Some(ident);
        }
        let cfg = crate::config::read(self.storage.config_file());
        let saved = cfg.get("calibration").and_then(|c| c.get(&key)).cloned();
        let mut migrated = false;
        for kind in ["flat", "dark"] {
            let entry = match saved.as_ref().and_then(|e| e.get(kind)) {
                Some(e) => e.clone(),
                None => match cfg.get(kind) {
                    Some(old) if old.get("master").and_then(|v| v.as_str()).and_then(|m| self.master_note(m)).and_then(|n| n.get("camera").and_then(|c| c.as_str()).map(|c| c == name)) == Some(true) => { migrated = true; old.clone() }
                    _ => continue,
                },
            };
            let Some(rel) = entry.get("master").and_then(|v| v.as_str()) else { continue };
            // the choice is remembered under the driver and the id ("asi/0"), which a different camera of the same driver takes over (a 2600MC after a
            // 533MC): a master whose note names another camera is not this camera's and is not put on its live view (2026-12-10: the 533MC's dark made
            // the 2600MC's preview wrong and the sheet said "Dark applied, dark differs: camera, region, exposure, temperature")
            if let Some(other) = self.master_note(rel).and_then(|n| n.get("camera").and_then(|c| c.as_str()).map(str::to_string)) {
                if other != name {
                    log::info!("{kind}: {rel} was made with {other}, not {name}: not loaded for {key}");
                    continue;
                }
            }
            let p = PendingCal {
                kind: if kind == "flat" { "flat" } else { "dark" },
                rel: rel.to_string(),
                enabled: entry.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true),
                exposure_us: entry.get("exposure_us").and_then(|v| v.as_f64()),
                gain: entry.get("gain").and_then(|v| v.as_f64()),
                ..Default::default()
            };
            self.try_load_master(p, &key);
        }
        if migrated {
            self.save_flat_choice();
        }
    }

    /// Loads one saved master; on failure it is remembered for a retry and the owner is told (once per master and reason), on success any
    /// earlier failure is cleared and the owner told it loaded.
    fn try_load_master(&mut self, mut p: PendingCal, key: &str) {
        let res = if p.kind == "flat" {
            let fd = self.flat_dark_png_for(&p.rel);
            load_flat(&self.storage, &self.flat, &p.rel, p.enabled, fd.as_deref())
        } else {
            load_dark(&self.storage, &self.flat, &p.rel, p.enabled, p.exposure_us, p.gain)
        };
        let label = p.kind;
        let was = self.pending_cal.iter().position(|q| q.kind == p.kind);
        match res {
            Ok(()) => {
                log::info!("{label}: loaded {} for {key}", p.rel);
                if let Some(i) = was {
                    self.pending_cal.remove(i);
                    self.notice_key("info", "notice.your_was_loaded", &[("label", label.to_string()), ("rel", p.rel.to_string())]);
                    self.event("calibration_loaded", json!({ "kind": label, "master": p.rel, "camera": key }));
                }
            }
            Err(e) => {
                p.why = e;
                p.absent = crate::calstore::master_absent(&self.storage.dir(), &p.rel);
                // a live master of this kind that is the one named is not missing anything
                let live_same = { let s = self.flat.lock().unwrap(); if p.kind == "flat" { s.name.as_deref() == Some(p.rel.as_str()) } else { s.dark_name.as_deref() == Some(p.rel.as_str()) } };
                if live_same {
                    if let Some(i) = was { self.pending_cal.remove(i); }
                    return;
                }
                let told = was.map_or(false, |i| self.pending_cal[i].rel == p.rel && self.pending_cal[i].why == p.why);
                if let Some(i) = was { self.pending_cal.remove(i); }
                if !told {
                    log::warn!("{label}: cannot load {}: {}", p.rel, p.why);
                    // a file that is not there (a new drive) is a calm state on the darks and flats line; a file that is there and cannot be read warns
                    if !p.absent { self.notice_key("warning", "notice.your_could_not_be_loaded_it", &[("label", label.to_string()), ("why", p.why.to_string())]); }
                    self.event("calibration_load_failed", json!({ "kind": label, "master": p.rel, "camera": key, "why": p.why }));
                }
                self.pending_cal.push(p);
            }
        }
    }

    /// Tries the saved masters that could not be read again, every 5 seconds while any is pending (a stat of a missing file is cheap), so a drive
    /// that comes back is noticed within seconds.
    fn retry_calibration(&mut self) {
        if self.pending_cal.is_empty() || self.pending_cal_at.elapsed() < Duration::from_secs(5) {
            return;
        }
        self.pending_cal_at = Instant::now();
        let Some(key) = self.cal_camera.clone() else { return };
        let todo: Vec<PendingCal> = self.pending_cal.iter().map(|p| PendingCal { kind: p.kind, rel: p.rel.clone(), enabled: p.enabled, exposure_us: p.exposure_us, gain: p.gain, ..Default::default() }).collect();
        for p in todo {
            self.try_load_master(p, &key);
        }
        self.publish();
    }

    /// Saves the float master (`<stem>_master.fits`) of the frames in `acc`, written and read back (ADR 0033). `Err` says why it is not
    /// there; the frames must then stay.
    fn save_master_fits(&self, stem: &std::path::Path, kind: crate::calkey::Kind, acc: &FlatAccumulator, exposure_us: f64, flat_for: Option<&str>) -> Result<PathBuf, String> {
        let data = acc.master_f32().map_err(s)?;
        let (w, h) = acc.size();
        let key = self.cal_key();
        let cards = crate::calmaster::cards(&crate::calmaster::Source { kind, frames: acc.count(), exposure_us: Some(exposure_us), key: key.as_ref(), flat_for, origin: "capture" });
        crate::calmaster::store(stem, w as usize, h as usize, &data, &cards)
    }

    /// After the note is written: records the master in it and deletes the raw frames, unless the setting keeps them. The frames are the
    /// only copy until the master has been written and read back, so a master that failed leaves them and tells the owner. Returns whether
    /// the frames are gone.
    fn finish_calibration_frames(&mut self, stem: &std::path::Path, ser: &std::path::Path, saved: &Result<PathBuf, String>, what: &str, frames: u32, interrupted: bool) -> bool {
        match saved {
            Err(e) => {
                self.event("calibration_discarded", json!({ "kind": what.replace(' ', "_"), "frames": frames, "why": "master_not_saved", "frames_kept": ser.exists() }));
                if ser.exists() {
                    self.notice_key("warning", "notice.the_master_could_not_be_saved", &[("what", crate::msg::term_word(&what)), ("e", e.to_string())]);
                }
                false
            }
            Ok(m) => {
                // journal (ADR 0054): the master is saved and read back; the file's name and the settings it was taken with, never a path
                self.event("calibration_saved", json!({ "kind": what.replace(' ', "_"), "frames": frames, "interrupted": interrupted, "master": m.file_name().map(|n| n.to_string_lossy().to_string()), "settings": self.cal_key() }));
                let keep = self.keep_cal_frames;
                crate::calmaster::mark_note(stem, m, keep || !ser.exists());
                if keep {
                    return false;
                }
                match crate::calmaster::discard_frames(ser) {
                    Ok(0) => false,
                    Ok(bytes) => {
                        self.event("calibration_frames_discarded", json!({ "kind": what, "master": rel(&self.data_dir(), m), "bytes": bytes }));
                        true
                    }
                    Err(e) => {
                        self.notice_key("warning", "notice.the_master_is_saved_but_its", &[("what", crate::msg::term_word(&what)), ("e", e.to_string())]);
                        false
                    }
                }
            }
        }
    }

    /// Installs a freshly captured master flat and turns the correction on.
    fn install_flat(&mut self, master: &Frame, rel_png: String) {
        match skyctl_capture::FlatField::from_master(master) {
            Ok(ff) => {
                {
                    let mut s = self.flat.lock().unwrap();
                    s.field = Some(std::sync::Arc::new(ff));
                    s.enabled = true;
                    s.name = Some(rel_png);
                    s.flat_dark_name = None;
                }
                self.save_flat_choice();
                self.refresh_flat_dark(); // a flat dark of the same settings may already be in the library
            }
            Err(e) => self.status.error = Some(crate::msg::keyed("error.master_flat_unusable", &[("e", e.to_string())])),
        }
    }

    /// The master picture of the dark the library holds for the flat `flat_png` (a `..._master.png`): taken at the flat's own exposure, exact
    /// match only (the same rule the catalog gives the stacker). `None` when there is none or its master picture is not there.
    fn flat_dark_png_for(&self, flat_png: &str) -> Option<String> {
        let stem = flat_png.strip_suffix("_master.png")?;
        let lib = self.scan_library();
        let flat = lib.iter().find(|f| f.kind == crate::calkey::Kind::Flat && crate::calmaster::lib_stem(&f.rel) == stem)?;
        let c = crate::catalog::choose_flat_dark(&lib, flat);
        let png = format!("{}_master.png", crate::calmaster::lib_stem(&c.file.filter(|_| c.quality == "exact")?));
        let (picture, fits) = (self.data_dir().join(&png), self.data_dir().join(format!("{}{}", crate::calmaster::lib_stem(&png), skyctl_stack::master::SUFFIX)));
        (picture.exists() || fits.exists()).then_some(png)
    }

    /// Rebuilds the live view's flat with the flat dark the library has for it now (after a flat dark was taken or a flat installed).
    fn refresh_flat_dark(&mut self) {
        let (name, enabled) = { let s = self.flat.lock().unwrap(); (s.name.clone(), s.enabled) };
        let Some(name) = name else { return };
        let fd = self.flat_dark_png_for(&name);
        if fd == self.flat.lock().unwrap().flat_dark_name {
            return;
        }
        if let Err(e) = load_flat(&self.storage, &self.flat, &name, enabled, fd.as_deref()) {
            log::warn!("flat: cannot rebuild {name} with its flat dark: {e}");
        }
    }

    fn fail_flats(&mut self, f: Box<Flats>, msg: String) -> Job {
        let taken = self.status.capture.done;
        if let FlatPhase::Collect { writer, .. } = f.phase {
            let _ = writer.finalize();
        }
        self.event("calibration_discarded", json!({ "kind": "flat", "frames": taken, "why": "failed" }));
        self.set_exposure(f.original_exposure);
        self.status.error = Some(msg);
        self.finish_capture(None, "failed");
        Job::Idle
    }
}

/// Free memory in MB (Linux), for sizing the capture buffer.
fn mem_available_mb() -> Option<u64> {
    let t = std::fs::read_to_string("/proc/meminfo").ok()?;
    let kb: u64 = t.lines().find(|l| l.starts_with("MemAvailable:"))?.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb / 1024)
}

/// What the kernel's memory manager was doing, for a `frame_gap` event: pages waiting to be written (`dirty_mb`) and being written
/// (`writeback_mb`), how long tasks have waited for memory in the last 10 s (`psi_some_avg10`: some task stalled, `psi_full_avg10`:
/// all of them), and the count of times a task had to free memory itself instead of getting it (`allocstall`, rising during a gap
/// means direct reclaim, which is a stall inside whatever thread needed the memory). Issue #86.
/// Is the picture far darker than it has been for the last minute (a shadow over the telescope, thick cloud), with the exposure unchanged?
/// Then the limb fit would only find edges in noise, so nothing is measured and the Sun is reported lost at once.
/// The mean light a picture of the usual scene gives at sensitivity `sens`, from the reference held per unit of sensitivity: proportional to it, but
/// no more than half of full scale (a picture saturates, and a Sun that fills the frame at a long exposure is not "dark" for being under 40 times the light).
fn light_expected(per_sens: f64, sens: f64) -> f64 {
    (per_sens * sens).min(0.5)
}

/// The exposure raised to see the corona in totality (issue #134): the picture is then bright (the corona, 40 times the exposure) though the Sun is
/// still covered, and the light-level test cannot tell (it is capped, a saturating Sun is not dark). The picture stays dark while the sensitivity is
/// more than twice what it was when it turned dark; it is judged again when the exposure is brought back (then after the settling seconds). The
/// 2026-12-07 CI failures: the tracker fitted the corona (radius 316 for 298), and fitted noise the moment the exposure went down.
fn hold_dark(was_dark: bool, sens: f64, sens_when_dark: f64) -> bool {
    was_dark && sens_when_dark > 0.0 && sens > 2.0 * sens_when_dark
}

/// The share of the usual light a picture must fall under to be called dark, and the share it must come back to: (fall, resume). The Sun's are a
/// quarter and 30 percent. On the Moon at a long focal length the frame is full of lunar surface, and its mean swings with WHAT is in the frame
/// (a mare against the bright highlands, the terminator, a limb with sky) by a factor of three or more, with nothing over the telescope: a quarter
/// called such a frame dark and raised `tracking_lost` with the Moon still in the field (#217). A cloud or a shadow takes the light away much
/// further than that (the 2026-11-26 shadow fell to 5 percent), so the Moon waits for a tenth.
fn dark_shares(profile: &str) -> (f64, f64) {
    if profile == "moon" { (0.10, 0.15) } else { (0.25, 0.30) }
}

fn picture_is_dark(settled: bool, reference: f64, mean: f64, was_dark: bool) -> bool {
    picture_is_dark_at(settled, reference, mean, was_dark, dark_shares("sun_ha"))
}

fn picture_is_dark_at(settled: bool, reference: f64, mean: f64, was_dark: bool, shares: (f64, f64)) -> bool {
    // Under a quarter of the usual light the tracker is handed over to dead reckoning on the drift learned before; it takes a bit more (30 percent) to
    // come back. Cloud, a shadow, a tree and an eclipse all take light away, and below this the target is either gone or too thin to fit: in the end-to-end
    // simulation a tracker kept on a bright crescent was 36 px off at 8 percent lit and 66 px at 15 percent, and the guider followed it. (Letting a bright
    // crescent be tracked down to a tenth of the light, as the first review of the tracking page proposed, was tried and made it worse.) The crescent
    // that returns after totality is as thin as the one that left, hence the hysteresis.
    // Just after an exposure change the level says nothing about the light, so the last judgement stands: a picture that was dark (the Sun covered)
    // is still dark when the exposure is lowered again at the end of a corona exposure (before, it was called lit for five seconds, the tracker fitted
    // the faint corona and the Sun model took the fit: 17 to 35 px off the Sun, seen only on a loaded CI runner).
    if !settled { return was_dark; }
    let thr = if was_dark { shares.1 } else { shares.0 };
    reference > 0.01 && mean < thr * reference
}

#[cfg(test)]
mod dark_tests {
    use super::{dark_shares, hold_dark, picture_is_dark, picture_is_dark_at};
    #[test]
    fn a_picture_that_falls_to_a_quarter_of_its_usual_light_is_dark_but_not_while_the_exposure_just_changed() {
        assert!(picture_is_dark(true, 0.064, 0.003, false), "the 2026-11-26 shadow: 0.064 to 0.003");
        assert!(picture_is_dark(true, 0.4, 0.09, false));
        assert!(!picture_is_dark(true, 0.4, 0.2, false), "thin cloud halving the light is not darkness");
        assert!(!picture_is_dark(false, 0.4, 0.01, false), "just after an exposure change the level is meaningless");
        assert!(hold_dark(true, 40_000.0, 1_000.0), "the corona exposure (40 times) is not the Sun coming back");
        assert!(!hold_dark(true, 1_500.0, 1_000.0) && !hold_dark(false, 40_000.0, 1_000.0) && !hold_dark(true, 40_000.0, 0.0));
        assert!(picture_is_dark(false, 0.4, 0.4, true), "a dark picture stays dark through the seconds after an exposure change (corona exposure undone in totality)");
        assert!(!picture_is_dark(true, 0.005, 0.0001, false), "no reference yet, or a night sky: nothing to compare with");
        // the hysteresis: the crescent that returns after totality must be brighter than the one that went before it is trusted again
        assert!(!picture_is_dark(true, 0.4, 0.11, false));
        assert!(picture_is_dark(true, 0.4, 0.11, true), "27 percent of the light is not enough to resume after being dark");
        assert!(!picture_is_dark(true, 0.4, 0.13, true));
    }

    #[test]
    fn a_dim_part_of_the_moon_is_not_darkness_but_a_real_shadow_still_is() {
        let moon = dark_shares("moon");
        // a mare after the bright highlands: 20 percent of the usual light, the Moon is still in the field (#217)
        assert!(!picture_is_dark_at(true, 0.30, 0.06, false, moon));
        assert!(picture_is_dark(true, 0.30, 0.06, false), "the Sun's rule is unchanged");
        // cloud or a shadow over the Moon takes it much further
        assert!(picture_is_dark_at(true, 0.30, 0.01, false, moon));
        assert!(picture_is_dark_at(true, 0.064, 0.003, false, moon));
        // and it needs more than 10 percent to come back
        assert!(picture_is_dark_at(true, 0.30, 0.04, true, moon));
        assert!(!picture_is_dark_at(true, 0.30, 0.06, true, moon));
        assert_eq!(dark_shares("sun_ha"), (0.25, 0.30));
    }
}

fn memory_state() -> serde_json::Value {
    let kb = |t: &str, key: &str| t.lines().find(|l| l.starts_with(key)).and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok());
    let info = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let psi = std::fs::read_to_string("/proc/pressure/memory").unwrap_or_default();
    let avg10 = |kind: &str| psi.lines().find(|l| l.starts_with(kind)).and_then(|l| l.split_whitespace().find_map(|w| w.strip_prefix("avg10=")?.parse::<f64>().ok()));
    let vm = std::fs::read_to_string("/proc/vmstat").unwrap_or_default();
    let allocstall: u64 = vm.lines().filter(|l| l.starts_with("allocstall")).filter_map(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok()).sum();
    json!({ "dirty_mb": kb(&info, "Dirty:").map(|k| k / 1024), "writeback_mb": kb(&info, "Writeback:").map(|k| k / 1024),
            "psi_some_avg10": avg10("some"), "psi_full_avg10": avg10("full"), "allocstall": if vm.is_empty() { None } else { Some(allocstall) } })
}

fn rel(base: &std::path::Path, p: &std::path::Path) -> String {
    p.strip_prefix(base).unwrap_or(p).to_string_lossy().to_string()
}


// ---------------------------------------------------------------- after each burst: stacking from memory (ADR 0019)


/// What the recorder does with a burst once it is captured.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum AfterMode {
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
    fn id(self) -> &'static str {
        match self {
            AfterMode::Video => "video",
            AfterMode::VideoStack => "video_stack",
            AfterMode::StackOnly => "stack_only",
            AfterMode::BestFrames => "best_frames",
        }
    }
    fn from_id(s: &str) -> Option<AfterMode> {
        Some(match s {
            "video" => AfterMode::Video,
            "video_stack" => AfterMode::VideoStack,
            "stack_only" => AfterMode::StackOnly,
            "best_frames" => AfterMode::BestFrames,
            _ => return None,
        })
    }
    /// The burst's frames wait in the ring until the stack says what to write.
    fn defers(self) -> bool { matches!(self, AfterMode::StackOnly | AfterMode::BestFrames) }
}

#[derive(Clone, Debug)]
struct AfterBurst {
    mode: AfterMode,
    /// Percentage of the frames of a burst that go into its stack.
    stack_keep_percent: f64,
    /// Percentage of the frames written to disk in mode 4.
    raw_keep_percent: f64,
    /// A stack is planned to take this many times its measured time: the safety margin against the camera overwriting the burst.
    margin: f64,
}

impl AfterBurst {
    fn load(v: &Value) -> AfterBurst {
        let num = |k: &str, d: f64, lo: f64, hi: f64| v[k].as_f64().unwrap_or(d).clamp(lo, hi);
        AfterBurst {
            mode: v["mode"].as_str().and_then(AfterMode::from_id).unwrap_or(AfterMode::Video),
            stack_keep_percent: num("stack_keep_percent", 25.0, 1.0, 100.0),
            raw_keep_percent: num("raw_keep_percent", 25.0, 1.0, 100.0),
            margin: num("margin", 2.0, 1.0, 5.0),
        }
    }
    fn to_json(&self) -> Value {
        json!({ "mode": self.mode.id(), "stack_keep_percent": self.stack_keep_percent, "raw_keep_percent": self.raw_keep_percent, "margin": self.margin })
    }
}

/// The burst being captured has been planned for the stacker.
#[derive(Copy, Clone, Debug)]
struct CurStack {
    deferred: bool,
    mode: AfterMode,
}

/// A burst handed to the stacker that has not been answered yet.
#[derive(Default)]
struct PendingCal {
    kind: &'static str,
    rel: String,
    enabled: bool,
    exposure_us: Option<f64>,
    gain: Option<f64>,
    why: String,
    /// The file is not there (another drive, or the folder is gone): normal at a new session, shown on the line, not as a warning.
    absent: bool,
}

struct StackJob {
    /// Why this burst is stacked without a dark and/or flat although the library has masters for the camera (None: calibrated, or nothing to use).
    uncalibrated: Option<String>,
    sink_no: u64,
    burst_id: u64,
    first: u64,
    count: usize,
    stem: PathBuf,
    rel: String,
    mode: AfterMode,
    deferred: bool,
    sent: Instant,
    est_s: f64,
}

/// Seconds left for stacks handed to the stacker as `(when sent, estimated seconds)`: the estimates add up (the stacker takes one burst after
/// the other) less the time since the oldest was sent. None when there are none; 0 when it has run longer than expected.
fn stack_left(jobs: impl Iterator<Item = (Instant, f64)>) -> Option<f64> {
    let (mut oldest, mut total, mut n) = (None::<Instant>, 0.0, 0);
    for (sent, est) in jobs {
        oldest = Some(oldest.map_or(sent, |o| o.min(sent)));
        total += est;
        n += 1;
    }
    (n > 0).then(|| (total - oldest.unwrap().elapsed().as_secs_f64()).max(0.0))
}

#[cfg(test)]
mod stack_left_tests {
    use super::*;

    #[test]
    fn the_time_left_of_a_stack_from_memory() {
        assert_eq!(stack_left(std::iter::empty()), None);
        let now = Instant::now();
        // 1000 frames at 0.06 s: 60 s, just sent
        let left = stack_left([(now, 60.0)].into_iter()).unwrap();
        assert!((59.0..=60.0).contains(&left), "{left}");
        // two bursts add up, counted from the oldest
        let left = stack_left([(now, 60.0), (now, 30.0)].into_iter()).unwrap();
        assert!((89.0..=90.0).contains(&left), "{left}");
        // longer than expected: zero, never negative
        let old = Instant::now() - Duration::from_secs(100);
        assert_eq!(stack_left([(old, 60.0)].into_iter()), Some(0.0));
    }
}

/// Whether the camera will overwrite a burst before its stack is done. `budget` frames can still be captured before the burst's first
/// frame goes; the next burst will capture `next_frames`; the stack needs `remaining_s` more seconds, planned `margin` times over.
/// Safe if the next burst leaves the frames alone, or the stack is done before the camera gets there, with the margin.
fn wrap_unsafe(budget: f64, next_frames: f64, remaining_s: f64, margin: f64, fps: f64) -> bool {
    if next_frames <= budget {
        return false;
    }
    remaining_s * margin > budget / fps.max(1.0)
}

impl Engine {
    fn next_sink_no(&mut self) -> u64 {
        self.sink_counter += 1;
        self.sink_counter
    }

    /// Something the user must see, and that stays until they dismiss it. Also an event in the log.
    fn notice(&mut self, level: &'static str, text: String) {
        // a text made by `msg::keyed` (an `Err` or a message built earlier) brings its key along
        match crate::msg::lookup(&text) {
            Some((k, p)) => self.push_notice(level, text, Some(k), Some(p)),
            None => self.push_notice(level, text, None, None),
        }
    }

    /// A notice with a key and parameters (ADR 0053): the English text is made from the catalog (`data/messages.en.json`), the page translates by key.
    fn notice_key(&mut self, level: &'static str, key: &'static str, params: &[(&str, String)]) {
        let text = crate::msg::render(key, params);
        self.push_notice(level, text, Some(key.to_string()), Some(crate::msg::params_object(params)));
    }

    fn push_notice(&mut self, level: &'static str, text: String, key: Option<String>, params: Option<serde_json::Map<String, Value>>) {
        self.notice_id += 1;
        let mut detail = json!({ "level": level, "text": text });
        if let (Some(k), Some(p)) = (&key, &params) {
            detail["key"] = json!(k);
            detail["params"] = json!(p);
        }
        self.event("notice", detail);
        log::warn!("{text}");
        let at = chrono::Local::now().format("%H:%M:%S").to_string();
        self.status.notices.push(crate::status::Notice { id: self.notice_id, level, text, key, params, at, acked: false });
        let n = self.status.notices.len();
        if n > 50 {
            self.status.notices.drain(..n - 50);
        }
    }

    fn require_after_burst_ready(&self) -> Result<(), String> {
        if self.after.mode.defers() && !self.bridge.connected() {
            return Err(crate::msg::keyed("error.no_stacker", &[]));
        }
        Ok(())
    }

    fn sink_by_no(&self, no: u64) -> Option<&FrameSink> {
        match &self.job {
            Job::Capture(j) if j.sink_no == no => Some(&j.sink),
            _ => self.draining.as_ref().filter(|_| self.draining_no == no),
        }
    }

    /// Decides what happens to the burst that is about to start: handed to the stacker (and whether its video waits for the result) or
    /// plain video. Whenever it is not what was asked for, says so. Returns whether the burst's frames are deferred.
    fn plan_burst(&mut self, job: &mut CaptureJob) -> bool {
        job.cur = None;
        let mode = self.after.mode;
        if mode == AfterMode::Video {
            return false;
        }
        let fps = self.status.camera.as_ref().map_or(30.0, |c| c.fps.max(1.0));
        let expected = job.burst_frames.map(|f| f as f64).or(job.burst_seconds.map(|s| s * fps)).unwrap_or(0.0);
        let mut why: Option<String> = None;
        if !self.bridge.connected() {
            why = Some("the stacker is not connected".into());
        } else if expected + 8.0 > self.buffer_cap as f64 {
            why = Some(format!("a burst of about {expected:.0} frames does not fit in the RAM buffer ({} frames): raise the buffer in Settings, Advanced > RAM buffer", self.buffer_cap));
        }
        if why.is_none() {
            self.guard_outstanding(&job.sink, job.sink_no, expected, fps);
        }
        match why {
            None => {
                job.cur = Some(CurStack { deferred: mode.defers(), mode });
                mode.defers()
            }
            Some(w) => {
                if !job.warned_no_stacker {
                    job.warned_no_stacker = true;
                    self.notice_key("warning", "notice.bursts_are_being_recorded_as_video", &[("w", w.to_string())]);
                }
                false
            }
        }
    }

    /// Before a burst starts: any earlier burst still waiting for its stack that this one would overwrite before the stack is done is
    /// written as video instead (the stacker keeps going; the stack is still made if the frames survive).
    fn guard_outstanding(&mut self, sink: &FrameSink, sink_no: u64, next_frames: f64, fps: f64) {
        let Some(ring) = sink.ring() else { return };
        let margin = self.after.margin;
        let mut late: Vec<u64> = vec![];
        for (no, j) in self.stack_jobs.iter().filter(|(_, j)| j.sink_no == sink_no && j.deferred) {
            let remaining = (j.est_s - j.sent.elapsed().as_secs_f64()).max(0.25 * j.est_s);
            if wrap_unsafe(ring.frames_until_overwritten(j.first) as f64, next_frames, remaining, margin, fps) {
                late.push(*no);
            }
        }
        for no in late {
            self.fallback(no, "it would not be finished before the next burst overwrote it", Some(sink));
        }
    }

    /// A burst that was waiting for its stack is written as video instead.
    fn fallback(&mut self, no: u64, why: &str, sink: Option<&FrameSink>) {
        let Some(j) = self.stack_jobs.remove(&no) else { return };
        if j.deferred {
            match sink.or_else(|| self.sink_by_no(j.sink_no)) {
                Some(s) => s.resolve(j.burst_id, Resolution::WriteAll),
                None => {}
            }
        }
        let what = if j.deferred { "Its video is being written instead." } else { "Its video is safe." };
        self.notice_key("warning", "notice.the_stack_of_was_not_made", &[("rel", j.rel.to_string()), ("why", why.to_string()), ("what", what.to_string())]);
    }

    /// The burst has ended: hand it to the stacker.
    fn submit_stack(&mut self, job: &CaptureJob, id: u64, first: u64, last: u64, stem: &std::path::Path, cur: CurStack) {
        let count = (last + 1).saturating_sub(first) as usize;
        let rel_name = format!("{}.ser", rel(&self.data_dir(), stem));
        let ctl = |c: &str| self.status.camera.as_ref().and_then(|cam| cam.controls.iter().find(|x| x.id == c)).map(|x| x.value);
        let (exposure, gain) = (ctl(CTRL_EXPOSURE_US), ctl("gain"));
        // the library dark and flat that fit this burst, as the catalog of a recording on disk would name them: the stacker has no catalog entry
        // for a burst it stacks from memory and, with nothing configured in stack.json, used to stack it with no dark and no flat at all
        let mut uncalibrated: Option<String> = None;
        let calibration = self.cal_key().map(|k| {
            let lib = self.scan_library();
            let mut why: Vec<String> = vec![];
            // the person's plan decides (auto: the best fit, skip: none, a chosen file: that one while it fits); the dark taken at the flat's own
            // exposure for the flat (exact flats only) is subtracted from the flat
            let (dark, flat, fd) = crate::catalog::choose_all(&lib, &k, &self.calibration_plans(), self.status.profile);
            let mut one = |c: &crate::catalog::Choice, kind: crate::calkey::Kind, label: &str| {
                match c.quality {
                    "nearest" => why.push(format!("the {label} differs ({})", c.differs.join(", "))),
                    "none" if lib.iter().any(|f| f.kind == kind && f.key.camera == k.camera) => why.push(format!("no {label} in the library fits these settings")),
                    "pin_not_fitting" => why.push(format!("the {label} you chose differs ({})", c.differs.join(", "))),
                    "pin_missing" => why.push(format!("the {label} you chose is not in the library")),
                    _ => {}
                }
                match &c.file { Some(f) => json!({ "file": f, "match": c.quality, "differs": c.differs, "size": c.size }), None => json!({ "file": null, "match": c.quality, "differs": c.differs, "chosen": c.chosen }) }
            };
            let mut v = json!({ "dark": one(&dark, crate::calkey::Kind::Dark, "dark"), "flat": one(&flat, crate::calkey::Kind::Flat, "flat") });
            v["flat_dark"] = match &fd.file { Some(f) => json!({ "file": f, "match": fd.quality, "differs": fd.differs, "size": fd.size }), None => json!({ "file": null, "match": fd.quality, "differs": fd.differs, "chosen": fd.chosen }) };
            // only when the library holds masters for this camera at all: with none, nothing was expected
            if !why.is_empty() {
                uncalibrated = Some(why.join("; "));
            } else if !self.no_library_noted && !lib.iter().any(|f| f.key.camera == k.camera) {
                self.no_library_noted = true;
                self.notice_key("info", "notice.stacks_are_made_without_a_dark", &[]);
            }
            v
        });
        self.job_no += 1;
        let no = self.job_no;
        let est_s = count as f64 * self.stack_s_per_frame;
        self.stack_jobs.insert(no, StackJob { uncalibrated, sink_no: job.sink_no, burst_id: id, first, count, stem: stem.to_path_buf(), rel: rel_name.clone(), mode: cur.mode, deferred: cur.deferred, sent: Instant::now(), est_s });
        let sent = count >= 4
            && self.bridge.connected()
            && (self.ring_sent == Some(job.sink_no) || job.sink.ring_fd().is_some_and(|fd| {
                use std::os::fd::AsRawFd;
                let ok = self.bridge.send_ring(job.sink_no, fd.as_raw_fd());
                if ok {
                    self.ring_sent = Some(job.sink_no);
                }
                ok
            }))
            && self.bridge.send_burst(&json!({ "t": "burst", "ring": job.sink_no, "id": no, "first": first, "count": count, "stem": rel_name,
                "keep_percent": self.after.stack_keep_percent, "exposure_us": exposure, "gain": gain, "calibration": calibration,
                // issue #81 (ADR 0048): a turned burst, so the stacker turns its dark and flat with the frames
                "flip_rotation": job.flip_rotation,
                "disc": if job.disc_track.is_empty() { Value::Null } else { json!(job.disc_track) } }));
        if !sent {
            self.fallback(no, if count < 4 { "the burst has too few frames" } else { "the stacker could not be reached" }, Some(&job.sink));
        }
    }

    /// Answers from the stacker, a lost connection, and closing a recording that was waiting for its stacks.
    fn poll_stack(&mut self) {
        for ev in self.bridge.drain() {
            match ev {
                BridgeEvent::Connected => {
                    self.ring_sent = None;
                    self.event("stacker_connected", json!({}));
                }
                BridgeEvent::Disconnected => {
                    self.ring_sent = None;
                    self.event("stacker_disconnected", json!({ "waiting": self.stack_jobs.len() }));
                    let nos: Vec<u64> = self.stack_jobs.keys().copied().collect();
                    for no in nos {
                        self.fallback(no, "the stacker stopped or lost its connection", None);
                    }
                    if self.after.mode != AfterMode::Video && !matches!(self.job, Job::Idle) {
                        self.notice_key("warning", "notice.the_stacker_stopped_during_a_recording", &[]);
                    }
                }
                BridgeEvent::Done(v) => self.stack_done(v),
            }
        }
        if self.close_when_stacked && self.stack_jobs.values().all(|j| j.sink_no != self.draining_no) {
            self.close_when_stacked = false;
            if let Some(d) = &self.draining {
                d.close();
            }
        }
    }

    /// Seconds left for the bursts the stacker has been handed: the stacker takes them one after the other, so the estimates add up and the
    /// time since the oldest was sent has already been spent. None when nothing is being stacked.
    fn stack_left_s(&self) -> Option<f64> {
        stack_left(self.stack_jobs.values().map(|j| (j.sent, j.est_s)))
    }

    fn stack_done(&mut self, v: Value) {
        let Some(j) = v["id"].as_u64().and_then(|no| self.stack_jobs.remove(&no)) else { return };
        let ok = v["ok"].as_bool() == Some(true);
        let resolution = if !j.deferred {
            None
        } else if !ok {
            Some(Resolution::WriteAll)
        } else if j.mode == AfterMode::StackOnly {
            Some(Resolution::SkipRaw)
        } else {
            let scores: Vec<f64> = v["scores"].as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).collect()).unwrap_or_default();
            if scores.len() != j.count {
                Some(Resolution::WriteAll)
            } else {
                let keep = ((self.after.raw_keep_percent / 100.0 * j.count as f64).ceil() as usize).clamp(1, j.count);
                let mut order: Vec<usize> = (0..j.count).collect();
                order.sort_by(|&a, &b| scores[b].partial_cmp(&scores[a]).unwrap_or(std::cmp::Ordering::Equal));
                let mut best: Vec<u32> = order.into_iter().take(keep).map(|i| i as u32).collect();
                best.sort_unstable();
                Some(Resolution::WriteSelected(best))
            }
        };
        if let Some(r) = resolution {
            if let Some(s) = self.sink_by_no(j.sink_no) {
                s.resolve(j.burst_id, r);
            }
        }
        if ok {
            let secs = v["seconds"].as_f64().unwrap_or(0.0);
            if j.count > 0 && secs > 0.0 {
                self.stack_s_per_frame = (0.5 * self.stack_s_per_frame + 0.5 * secs / j.count as f64).clamp(0.005, 2.0);
            }
            self.stacked_count += 1;
            let output = v["output"].as_str().unwrap_or("").to_string();
            self.last_stack_note = Some(format!("{output} ({} of {} frames, {secs:.1} s)", v["kept"], v["frames"]));
            self.event("stack_done", json!({ "burst": j.rel, "output": output, "seconds": secs, "frames": j.count, "mode": j.mode.id(), "calibration": j.uncalibrated.as_deref().map_or("applied".to_string(), |w| format!("not applied: {w}")) }));
            if let Some(w) = &j.uncalibrated {
                if self.uncalibrated_warned.get(w).map_or(true, |t| t.elapsed() >= Duration::from_secs(600)) {
                    self.uncalibrated_warned.insert(w.clone(), Instant::now());
                    self.notice_key("warning", "notice.stacks_are_being_made_without_a", &[("w", w.to_string())]);
                }
            }
            let side = j.stem.with_extension("json");
            if let Some(mut sc) = std::fs::read_to_string(&side).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
                sc["details"]["stack"] = json!({ "output": output, "kept": v["kept"], "seconds": secs, "video": match j.mode { AfterMode::StackOnly => "not written", AfterMode::BestFrames => "best frames only", _ => "written" } });
                self.alog.replace(side, serde_json::to_string_pretty(&sc).unwrap_or_default());
            }
        } else {
            let err = v["error"].as_str().unwrap_or("unknown error").to_string();
            let what = if j.deferred { "Its video is being written instead." } else { "Its video is safe." };
            self.notice_key("warning", "notice.the_stack_of_was_not_made_2", &[("rel", j.rel.to_string()), ("err", err.to_string()), ("what", what.to_string())]);
        }
    }
}

#[cfg(test)]
mod wrap_tests {
    use super::wrap_unsafe;

    #[test]
    fn a_burst_is_only_given_up_on_when_the_camera_would_get_to_it_before_the_stack_is_done() {
        // the next burst fits in what is left: never a problem, however slow the stack
        assert!(!wrap_unsafe(200.0, 100.0, 60.0, 2.0, 57.0));
        // it does not fit, and the stack (5 s, margin 2 = 10 s) needs longer than the 50 frames at 57 fps (0.9 s) that are left
        assert!(wrap_unsafe(50.0, 100.0, 5.0, 2.0, 57.0));
        // the same stack has time when 600 frames (10.5 s) are left
        assert!(!wrap_unsafe(600.0, 700.0, 5.0, 2.0, 57.0));
        // the margin decides the borderline: 5 s x 2 = 10 s against 10.5 s is fine, against a margin of 3 it is not
        assert!(wrap_unsafe(600.0, 700.0, 5.0, 3.0, 57.0));
        // nothing left at all
        assert!(wrap_unsafe(0.0, 10.0, 0.1, 1.0, 57.0));
    }
}

/// Whether the automatic send after connecting sends the Pi's site and time, and why: a mount that reported its own (`compared`) gets them only
/// when they differ; one that takes them but cannot report them (`None`: a Sky-Watcher board, which has no clock) always gets them.
fn auto_send_why(compared: Option<crate::sitetime::SiteTimeStatus>) -> Option<String> {
    match compared {
        Some(c) if c.ok => None,
        Some(c) => Some(c.why),
        None => Some("this mount cannot report its own, so they are sent without comparing".into()),
    }
}

#[cfg(test)]
mod auto_send_tests {
    use super::*;
    use skyctl_core::MountSiteTime;

    #[test]
    fn a_mount_that_cannot_report_is_sent_the_site_and_time_and_one_that_reports_only_when_they_differ() {
        assert!(auto_send_why(None).unwrap().contains("cannot report"));
        let now = 1_800_000_000.0;
        let same = MountSiteTime { latitude_deg: Some(30.0), longitude_east_deg: Some(10.0), unix_secs: Some(now as i64), utc_offset_minutes: Some(0) };
        assert_eq!(auto_send_why(Some(crate::sitetime::compare(same, Some((30.0, 10.0)), now, 0, now as i64))), None);
        let late = MountSiteTime { unix_secs: Some(now as i64 - 3600), ..same };
        assert!(auto_send_why(Some(crate::sitetime::compare(late, Some((30.0, 10.0)), now, 0, now as i64))).is_some());
    }
}

fn unix_now_f64() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// The Pi's local time minus UTC in minutes: what the mount is told as its time zone.
fn local_offset_minutes() -> i32 {
    chrono::Local::now().offset().local_minus_utc() / 60
}

/// The tracking rate that follows a target: solar for the Sun, lunar for the Moon, sidereal for a planet.
fn rate_of_body(b: Option<skyctl_tracking::bodies::Body>) -> TrackingRate {
    match b { None => TrackingRate::Solar, Some(skyctl_tracking::bodies::Body::Moon) => TrackingRate::Lunar, Some(_) => TrackingRate::Sidereal }
}

fn rate_word(r: TrackingRate) -> &'static str {
    match r { TrackingRate::Solar => "solar", TrackingRate::Lunar => "lunar", TrackingRate::Sidereal => "sidereal" }
}

/// The smallest believable step of the one model of where the target is, in pixels: nothing for the Sun and the Moon (their gates
/// scale with a radius of hundreds of pixels), a floor for a planet a few tens of pixels across that the seeing moves by several.
fn model_gate_floor(profile: &str) -> f64 {
    if profile == "planet" { 8.0 } else { 0.0 }
}

/// Looks for the target in a frame, by profile: the disc and limb detector for the Sun and the Moon, the brightest small blob for a
/// planet (the Sun detector on a planet frame returns a confident phantom disc: see `target_tests`), nothing for an unknown target.
/// The time between two analyses of a frame (statistics, Sun location, tracking): 10 a second, as long as one analysis is short. The engine thread does the analysis
/// between frames, so it must not spend more than a quarter of its time on it: a frame of 61 MP (a QHY600) takes about 250 ms to analyse on a fast computer and about a
/// second on a Pi, and 4 times that is the gap then (never more than 5 s). Frames of the cameras of 12 MP and less take a few milliseconds and see no change. Audit of
/// 2026-12-14, ADR 0055.
fn analysis_gap(analysis_ms: f64, pixels: u64) -> Duration {
    // only frames above 16 MP (a debug build, a loaded computer or a slow Pi must not slow the analysis of a planetary camera's frames)
    let wanted = if pixels > 16_000_000 && analysis_ms.is_finite() && analysis_ms > 0.0 { analysis_ms * 4.0 } else { 0.0 };
    Duration::from_millis(100).max(Duration::from_secs_f64(wanted / 1000.0)).min(Duration::from_secs(5))
}

fn detect_target(profile: &str, frame: &Frame, hint: Option<f64>, prev: Option<&SunLocation>) -> Option<SunLocation> {
    match profile {
        "other" => None,
        "planet" => locate_planet(frame, prev.map(|p| (p.pos, p.radius))),
        "moon" => skyctl_tracking::tracker::locate_moon(frame, hint),
        _ => locate_sun(frame, hint),
    }
}

/// Timing rules for the engine's tests (docs/project/development.md, "Flaky tests: the rules"). A test waits for a CONDITION with a deadline that is only
/// there to end a hung test; the deadline is multiplied by `test_slack()` so that a loaded CI runner or a laptop with two builds running does not fail it
/// (`SKYCTL_TEST_SLACK`, default 4). The wait returns the moment the condition holds, so a generous deadline costs nothing when it passes.
#[cfg(test)]
pub(crate) fn test_slack() -> f64 {
    std::env::var("SKYCTL_TEST_SLACK").ok().and_then(|v| v.parse::<f64>().ok()).filter(|v| *v >= 1.0).unwrap_or(4.0)
}

/// The tests that play on the wall clock (a calibration, a flip, a recording, a rehearsal) take their turn: at most two at a time, whatever the
/// number of test threads, so that on a small runner each one gets the CPU its simulated camera needs (about 25 frames a second). Hold the permit
/// for the whole test: `let _turn = crate::engine::real_time_turn().await;`.
#[cfg(test)]
pub(crate) async fn real_time_turn() -> tokio::sync::SemaphorePermit<'static> {
    static TURNS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
    TURNS.acquire().await.expect("the semaphore is never closed")
}

#[cfg(test)]
mod roi_tests {
    use super::*;

    fn engine() -> (Handle, std::path::PathBuf) {
        // one folder per call: the tests run side by side and each removes its own at the end
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!("skyctl-roi-test-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
        std::fs::create_dir_all(&dir).unwrap();
        let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
        (h, dir)
    }

    async fn until<F: Fn(&Status) -> bool>(h: &Handle, secs: f64, what: &str, f: F) {
        let t0 = Instant::now();
        while t0.elapsed().as_secs_f64() < secs * test_slack() {
            if f(&h.status.borrow()) { return; }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("{what}: not within {secs} s");
    }

    async fn wait_size(h: &Handle, w: u32, ht: u32) -> bool {
        for _ in 0..(100.0 * test_slack()) as u32 {
            if h.status.borrow().camera.as_ref().map_or(false, |c| c.width == w && c.height == ht) { return true; }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        false
    }

    /// Binning through the real engine and the simulator: the picture follows, the scale follows, the sensor stays the same size, tracking starts over,
    /// and a binning the camera does not list is refused.
    #[tokio::test]
    async fn manual_exposure_takes_one_picture_per_trigger_and_not_continuously() {
        let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
        let (h, dir) = engine();
        assert!(h.call(Command::Expose).await.unwrap_err().contains("no camera"));
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        assert!(h.call(Command::Expose).await.unwrap_err().contains("exposing all the time"));
        let frames = |h: &Handle| h.status.borrow().camera.as_ref().map(|c| c.frames).unwrap_or(0);
        until(&h, 10.0, "a first picture (continuous by default)", |s| s.camera.as_ref().is_some_and(|c| c.frames > 0)).await;
        h.call(Command::SetManualExposure { enabled: true }).await.unwrap();
        // an exposure that was already running when the switch was made still lands: wait for the camera to be idle, then count
        until(&h, 10.0, "the running exposure is over", |s| s.camera.as_ref().is_some_and(|c| c.manual_exposure && !c.exposing)).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        let n = frames(&h);
        tokio::time::sleep(Duration::from_millis(800)).await;
        assert_eq!(frames(&h), n, "nothing is exposed until asked");
        assert!(h.status.borrow().camera.as_ref().unwrap().manual_exposure);
        h.call(Command::Expose).await.unwrap();
        let t0 = Instant::now();
        while frames(&h) == n && t0.elapsed() < Duration::from_secs(5) { tokio::time::sleep(Duration::from_millis(50)).await; }
        assert_eq!(frames(&h), n + 1, "one picture for one trigger");
        tokio::time::sleep(Duration::from_millis(800)).await;
        assert_eq!(frames(&h), n + 1, "and then it stops again");
        // the picture of the last exposure can be saved, without exposing again
        let n_before = frames(&h);
        h.call(Command::SaveLastExposure { format: None }).await.unwrap();
        assert_eq!(frames(&h), n_before, "saving does not expose");
        let mut found = false;
        fn walk(d: &std::path::Path, found: &mut bool) { if let Ok(rd) = std::fs::read_dir(d) { for e in rd.flatten() { let p = e.path(); if p.is_dir() { walk(&p, found) } else if p.extension().is_some_and(|x| x == "fits") && p.to_string_lossy().contains("exposure") { *found = true } } } }
        walk(&dir, &mut found);
        assert!(found, "a FITS file of the exposure is on disk");
        assert!(!h.status.borrow().camera.as_ref().unwrap().exposing);
        h.call(Command::SetManualExposure { enabled: false }).await.unwrap();
        until(&h, 10.0, "continuous again", |s| s.camera.as_ref().is_some_and(|c| c.frames > n + 1)).await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn binning_changes_the_picture_and_the_scale_and_is_refused_when_not_listed() {
        let (h, dir) = engine();
        assert!(h.call(Command::SetBinning { bin: 2 }).await.unwrap_err().contains("no camera"));
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        h.call(Command::SetOptics { focal_length_mm: Some(2800.0), focal_multiplier: 1.0, pixel_size_um: Some(3.76), binning: 1 }).await.unwrap();
        assert!(wait_size(&h, 1280, 960).await);
        let scale1 = h.status.borrow().optics.scale_arcsec_per_px.unwrap();
        assert_eq!(h.status.borrow().camera.as_ref().unwrap().binning_modes, vec![1, 2, 4]);
        assert!(h.call(Command::SetBinning { bin: 3 }).await.unwrap_err().contains("not available"));
        h.call(Command::SetBinning { bin: 2 }).await.unwrap();
        assert!(wait_size(&h, 640, 480).await, "the picture is half the size");
        {
            let s = h.status.borrow();
            assert_eq!(s.camera.as_ref().unwrap().binning, 2);
            assert!((s.optics.scale_arcsec_per_px.unwrap() / scale1 - 2.0).abs() < 1e-6, "twice the arcseconds per pixel");
            let roi = s.roi.as_ref().unwrap();
            assert_eq!((roi.width, roi.height, roi.sensor_width, roi.sensor_height), (1280, 960, 1280, 960), "regions stay in sensor pixels");
        }
        h.call(Command::SetBinning { bin: 1 }).await.unwrap();
        assert!(wait_size(&h, 1280, 960).await);
        assert!((h.status.borrow().optics.scale_arcsec_per_px.unwrap() - scale1).abs() < 1e-9);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_analysis_keeps_to_a_quarter_of_the_engines_time_on_huge_frames() {
        assert_eq!(analysis_gap(0.0, 61_000_000), Duration::from_millis(100), "no measurement yet");
        assert_eq!(analysis_gap(f64::NAN, 61_000_000), Duration::from_millis(100));
        assert_eq!(analysis_gap(8.0, 61_000_000), Duration::from_millis(100), "a planetary camera: 10 a second as before");
        assert_eq!(analysis_gap(900.0, 2_000_000), Duration::from_millis(100), "a frame of 12 MP or less is never slowed, however long the analysis took (a debug build)");
        assert_eq!(analysis_gap(250.0, 61_000_000), Duration::from_millis(1000), "61 MP on a fast computer");
        assert_eq!(analysis_gap(1000.0, 61_000_000), Duration::from_millis(4000), "61 MP on a Pi");
        assert_eq!(analysis_gap(60_000.0, 61_000_000), Duration::from_secs(5), "never more than 5 s");
    }

    /// Read modes through the real engine and the simulator: the select is in the status, a change is remembered per camera and applied when the camera opens again, a camera
    /// with one mode or none refuses, and a recording refuses it.
    #[tokio::test]
    async fn the_read_mode_is_listed_changed_remembered_and_refused_while_recording() {
        let (h, dir) = engine();
        assert!(h.call(Command::SetReadMode { index: 1 }).await.unwrap_err().contains("no camera"));
        // a camera with no read mode lists no choice
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        assert!(h.status.borrow().camera.as_ref().unwrap().choices.is_empty());
        assert!(h.call(Command::SetReadMode { index: 1 }).await.unwrap_err().contains("no other read mode"));
        // one mode: listed (the page greys it), nothing to choose
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_osc".into() }).await.unwrap();
        {
            let s = h.status.borrow();
            let c = &s.camera.as_ref().unwrap().choices;
            assert_eq!((c.len(), c[0].id.as_str(), c[0].options.len()), (1, "read_mode", 1));
        }
        assert!(h.call(Command::SetReadMode { index: 1 }).await.unwrap_err().contains("no other read mode"));
        // two modes
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await.unwrap();
        {
            let s = h.status.borrow();
            let c = &s.camera.as_ref().unwrap().choices[0];
            assert_eq!((c.options.clone(), c.value), (vec!["Standard".to_string(), "Low noise".to_string()], 0));
        }
        assert!(h.call(Command::SetReadMode { index: 5 }).await.is_err());
        h.call(Command::SetReadMode { index: 1 }).await.unwrap();
        assert_eq!(h.status.borrow().camera.as_ref().unwrap().choices[0].value, 1);
        // remembered for this camera and applied again at the next open
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await.unwrap();
        assert_eq!(h.status.borrow().camera.as_ref().unwrap().choices[0].value, 1);
        // not while a recording runs
        assert!(wait_size(&h, 1280, 960).await, "a recording starts only once a frame has arrived");
        // the start must be accepted (not swallowed) and the recording too long to end first; the refusal comes from the engine's own job state, the same call as for the binning
        h.call(Command::CaptureBursts { name: None, frames: Some(1_000_000), seconds: None, interval_s: None, bursts: Some(1), format: None, on_full: None, home_when_done: false, filter: None }).await.expect("the recording starts");
        let err = h.call(Command::SetReadMode { index: 0 }).await.unwrap_err();
        assert!(err.contains("capture is running"), "{err}");
        assert_eq!(h.status.borrow().camera.as_ref().unwrap().choices[0].value, 1);
        h.call(Command::CaptureStop).await.ok();
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A custom region through the real engine and the simulator: refusals with reasons, the effective (rounded) region in the answer and in
    /// `status.roi`, the picture size following it, and tracking starting over.
    #[tokio::test]
    async fn a_custom_region_is_rounded_applied_and_resets_tracking() {
        let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
        let (h, dir) = engine();
        assert!(h.call(Command::SetRoi { fraction: None, region: Some(skyctl_core::Roi { x: 0, y: 0, width: 640, height: 480 }) }).await.unwrap_err().contains("no camera"));
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        assert!(wait_size(&h, 1280, 960).await);
        let lim = h.status.borrow().roi.as_ref().expect("the simulator supports regions").limits;
        assert_eq!((lim.step_w, lim.min_w), (4, 64));
        let r = |x, y, width, height| Some(skyctl_core::Roi { x, y, width, height });
        h.call(Command::StartTracking { mode: "anchor".into(), x: Some(640.0), y: Some(480.0), radius: None }).await.unwrap();
        let mut tracked = false;
        for _ in 0..60 {
            if h.status.borrow().tracking.is_some() { tracked = true; break; }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(tracked, "tracking runs before the change");
        let e = h.call(Command::SetRoi { fraction: None, region: r(101, 51, 603, 401) }).await.unwrap();
        assert_eq!((e["x"].as_u64(), e["y"].as_u64(), e["width"].as_u64(), e["height"].as_u64()), (Some(102), Some(52), Some(600), Some(400)));
        assert!(wait_size(&h, 600, 400).await, "the picture is the region");
        {
            let st = h.status.borrow();
            let roi = st.roi.as_ref().unwrap();
            assert_eq!((roi.x, roi.y, roi.width, roi.height), (102, 52, 600, 400));
            assert!(st.tracking.is_none(), "tracking starts over");
        }
        for bad in [r(0, 0, 32, 32), r(1000, 0, 400, 400), r(0, 0, 2000, 400), r(0, 900, 400, 100)] {
            let err = h.call(Command::SetRoi { fraction: None, region: bad }).await.unwrap_err();
            assert!(err.contains("region"), "{err}");
        }
        assert!(h.call(Command::SetRoi { fraction: None, region: None }).await.is_err());
        // the centred presets still work, and full frame comes back
        h.call(Command::SetRoi { fraction: Some(0.5), region: None }).await.unwrap();
        assert!(wait_size(&h, 640, 480).await);
        h.call(Command::SetRoi { fraction: Some(1.0), region: None }).await.unwrap();
        assert!(wait_size(&h, 1280, 960).await);
        // not while a capture runs
        h.call(Command::CaptureBursts { name: None, frames: Some(2000), seconds: None, interval_s: None, bursts: Some(1), format: None, on_full: None, home_when_done: false, filter: None }).await.ok();
        let err = h.call(Command::SetRoi { fraction: None, region: r(0, 0, 640, 480) }).await.unwrap_err();
        assert!(err.contains("capture is running"), "{err}");
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Picks the focus from a sweep of (position, score, error): the sharpest point, refined by a parabola through it and its neighbours.
/// Returns where to go (None when the scores show no peak at all) and what to tell the owner.
fn analyse_sweep(points: &[[f64; 3]], start: u32) -> (Option<u32>, String) {
    let n = points.len();
    let (mut bi, mut hi, mut lo) = (0usize, f64::MIN, f64::MAX);
    for (i, p) in points.iter().enumerate() {
        if p[1] > hi { hi = p[1]; bi = i; }
        lo = lo.min(p[1]);
    }
    if n < 3 || !(hi > 0.0) || hi < 1.25 * lo.max(1e-9) {
        return (None, format!("No clear peak: the scores hardly changed across the sweep. Is the target in view, the cap off and the exposure right? The focuser went back to {start}."));
    }
    let noise = points[bi][2];
    let a = bi.saturating_sub(2);
    let b = (bi + 2).min(n - 1);
    let w = &points[a..=b];
    // least squares parabola y = c0 + c1 x + c2 x^2 on x centred on the best point
    let x0 = points[bi][0];
    let (mut s0, mut s1, mut s2, mut s3, mut s4, mut t0, mut t1, mut t2) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for p in w {
        let x = (p[0] - x0) / 100.0;
        s0 += 1.0; s1 += x; s2 += x * x; s3 += x * x * x; s4 += x * x * x * x;
        t0 += p[1]; t1 += x * p[1]; t2 += x * x * p[1];
    }
    // solve the 3x3 normal equations by Cramer's rule
    let det = |m: [[f64; 3]; 3]| m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    let m = [[s0, s1, s2], [s1, s2, s3], [s2, s3, s4]];
    let d = det(m);
    let mut best = x0;
    if w.len() >= 3 && d.abs() > 1e-9 {
        let c1 = det([[s0, t0, s2], [s1, t1, s3], [s2, t2, s4]]) / d;
        let c2 = det([[s0, s1, t0], [s1, s2, t1], [s2, s3, t2]]) / d;
        if c2 < 0.0 {
            let v = x0 + (-c1 / (2.0 * c2)) * 100.0;
            best = v.clamp(w[0][0], w[w.len() - 1][0]);
        }
    }
    let target = best.round().max(0.0) as u32;
    let edge = bi == 0 || bi == n - 1;
    let mut msg = format!("Focus at {target} (score {:.2} at the best point, {:.2} at the weakest; {n} points).", hi, lo);
    if edge { msg.push_str(" The sharpest point was at the end of the sweep, so the true focus may lie further that way: run it again from here, with a wider range."); }
    else if hi - lo < 2.0 * noise { msg.push_str(" The difference between the best and the weakest point is within the noise: treat the result with care."); }
    (Some(target), msg)
}

#[cfg(test)]
mod focuser_tests {
    use super::*;

    fn engine(name: &str) -> (Handle, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("skyctl-focuser-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
        (h, dir)
    }

    async fn status(h: &Handle) -> crate::status::FocuserStatus {
        h.status.borrow().focuser.clone().expect("a focuser is open")
    }

    async fn settled(h: &Handle) -> crate::status::FocuserStatus {
        for _ in 0..80 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let f = status(h).await;
            if !f.moving { return f; }
        }
        panic!("the focuser never stopped");
    }

    /// `status.mount.pointing` is the one position of the mount (there is no `ra_hours` beside it, issue #248): it appears after connecting and has an age.
    #[tokio::test]
    async fn the_mount_position_is_status_mount_pointing() {
        let (h, dir) = engine("pointing");
        h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
        let t0 = Instant::now();
        while h.status.borrow().mount.as_ref().and_then(|m| m.pointing.as_ref()).is_none() && t0.elapsed() < Duration::from_secs(5) { tokio::time::sleep(Duration::from_millis(50)).await; }
        let st = h.status.borrow().clone();
        let p = st.mount.as_ref().unwrap().pointing.as_ref().expect("pointing is filled");
        assert!(p.ra_hours.is_finite() && p.dec_deg.is_finite() && p.age_s >= 0.0 && p.age_s < 5.0);
        let j = serde_json::to_value(&st).unwrap();
        assert!(j["mount"]["pointing"]["ra_hours"].is_number());
        assert!(j["mount"].get("ra_hours").is_none(), "one position, in pointing");
        let _ = dir;
    }

    #[tokio::test]
    async fn autofocus_sweeps_finds_the_peak_goes_there_from_below_and_refuses_what_it_should() {
        let (h, dir) = engine("af");
        assert!(h.call(Command::AutofocusStart { span: None, points: None, bursts: None }).await.is_err());
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        // a tracking mount keeps the Sun in the scoring window (untracked, the simulated Sun drifts out of it in seconds)
        h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
        h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
        h.call(Command::OpenFocuser { driver: "simulator".into(), id: "sim_eaf".into() }).await.unwrap();
        // the simulated telescope is in focus at 4300; the focuser starts at 4000. On a loaded machine the simulated Sun can leave the scoring window
        // part way through a sweep (the scores then only fall, and the sharpest point is the first): that is the machine, not the sweep, so the sweep
        // gets three tries from 4000 and only fails when none of them finds the peak.
        let mut tries = vec![];
        let (a, best) = 'attempts: loop {
            h.call(Command::AutofocusStart { span: Some(500), points: Some(9), bursts: None }).await.unwrap();
            if tries.is_empty() {
                // while it runs, moving by hand is refused
                assert!(h.call(Command::FocuserMove { to: Some(4100), by: None }).await.unwrap_err().contains("autofocus is running"));
                assert!(h.call(Command::AutofocusStart { span: None, points: None, bursts: None }).await.unwrap_err().contains("already running"));
            }
            let mut last = None;
            for _ in 0..600 {
                tokio::time::sleep(Duration::from_millis(250)).await;
                let a = status(&h).await.autofocus.clone().unwrap();
                if a.state != "running" { last = Some(a); break; }
            }
            let a = last.expect("the sweep ended");
            let best = a.best.map(|b| b as i64);
            if a.state == "done" && best.is_some_and(|b| (b - 4300).abs() <= 60) { break 'attempts (a, best.unwrap()); }
            tries.push(format!("{}: found {best:?}: {} points {:?}", a.state, a.message, a.points));
            if tries.len() >= 3 { panic!("no sweep found the peak at 4300 in three tries: {tries:#?}"); }
            let _ = settled(&h).await;
            h.call(Command::FocuserMove { to: Some(4000), by: None }).await.unwrap();
            let _ = settled(&h).await;
        };
        assert_eq!(a.points.len(), 9);
        let f = settled(&h).await;
        assert!((f.position as i64 - best).abs() <= 2, "the focuser went to the peak: {} vs {best}", f.position);
        h.call(Command::CloseFocuser).await.unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_analysis_finds_a_peak_between_points_and_says_when_there_is_none() {
        // a parabola peaking at 4300, measured every 100 steps
        let pts: Vec<[f64; 3]> = (0..9).map(|i| { let x = 3900.0 + 100.0 * i as f64; [x, 10.0 - (x - 4310.0).powi(2) / 20_000.0, 0.1] }).collect();
        let (t, msg) = analyse_sweep(&pts, 4000);
        assert!((t.unwrap() as i64 - 4310).abs() <= 3, "{t:?} {msg}");
        // the peak at the end of the sweep says so
        let rising: Vec<[f64; 3]> = (0..9).map(|i| [3900.0 + 100.0 * i as f64, 1.0 + i as f64, 0.1]).collect();
        let (t, msg) = analyse_sweep(&rising, 4000);
        assert_eq!(t, Some(4700));
        assert!(msg.contains("end of the sweep"), "{msg}");
        // flat scores: no peak, back to the start
        let flat: Vec<[f64; 3]> = (0..9).map(|i| [3900.0 + 100.0 * i as f64, 5.0, 0.1]).collect();
        let (t, msg) = analyse_sweep(&flat, 4000);
        assert_eq!(t, None);
        assert!(msg.contains("No clear peak"), "{msg}");
    }

    #[tokio::test]
    async fn the_simulated_focuser_opens_moves_stops_and_keeps_its_settings() {
        let (h, dir) = engine("sim");
        let list = h.call(Command::ListFocusers).await.unwrap();
        // a real CH340 port on the machine running the tests is listed too (as the Gemini driver's candidate): look for the simulator
        assert!(list.as_array().unwrap().iter().any(|f| f["id"] == "sim_eaf"), "{list}");
        assert!(h.call(Command::FocuserMove { to: Some(100), by: None }).await.unwrap_err().contains("no focuser open"));
        h.call(Command::OpenFocuser { driver: "simulator".into(), id: "sim_eaf".into() }).await.unwrap();
        let f = status(&h).await;
        assert_eq!((f.position, f.max_step, f.hardware_max_step, f.moving), (4000, 8000, 65_000, false));

        // to a position, and the status follows the move to the end
        let r = h.call(Command::FocuserMove { to: Some(4200), by: None }).await.unwrap();
        assert_eq!(r["target"], 4200);
        assert!(status(&h).await.moving);
        let f = settled(&h).await;
        assert_eq!(f.position, 4200);

        // by a number of steps, inward; and clamped at the ends instead of refused
        h.call(Command::FocuserMove { to: None, by: Some(-150) }).await.unwrap();
        assert_eq!(settled(&h).await.position, 4050);
        let r = h.call(Command::FocuserMove { to: None, by: Some(20_000) }).await.unwrap();
        assert_eq!(r["target"], 8000, "by is clamped to the maximum");
        h.call(Command::FocuserHalt).await.unwrap();
        let held = settled(&h).await;
        assert!(held.position < 8000 && held.target.is_none());

        // beyond the maximum is refused; both or neither of to and by is refused
        assert!(h.call(Command::FocuserMove { to: Some(9000), by: None }).await.unwrap_err().contains("beyond the maximum"));
        assert!(h.call(Command::FocuserMove { to: None, by: None }).await.unwrap_err().contains("where to"));
        assert!(h.call(Command::FocuserMove { to: Some(1), by: Some(1) }).await.unwrap_err().contains("where to"));

        // settings: the maximum, backlash and direction are kept; a new zero is refused while moving and applied when still
        h.call(Command::FocuserSettings { max_step: Some(12_000), backlash: Some(40), reverse: Some(true), beep: None, position: None }).await.unwrap();
        let f = status(&h).await;
        assert_eq!((f.max_step, f.backlash, f.reverse), (12_000, 40, true));
        assert!(h.call(Command::FocuserSettings { max_step: Some(70_000), backlash: None, reverse: None, beep: None, position: None }).await.is_err());
        h.call(Command::FocuserSettings { max_step: None, backlash: None, reverse: None, beep: None, position: Some(0) }).await.unwrap();
        assert_eq!(status(&h).await.position, 0);

        // the position is remembered for the active optical setup, and only when there is one
        assert!(h.call(Command::FocuserSavePosition).await.unwrap_err().contains("no optical setup is active"));
        h.call(Command::SaveSetup { name: "Test train".into(), body: json!({}) }).await.unwrap();
        h.call(Command::FocuserMove { to: Some(1234), by: None }).await.unwrap();
        settled(&h).await;
        h.call(Command::FocuserSavePosition).await.unwrap();
        let f = status(&h).await;
        assert_eq!((f.setup.as_deref(), f.setup_position), (Some("Test train"), Some(1234)));
        // updating the setup keeps it
        h.call(Command::SaveSetup { name: "Test train".into(), body: json!({ "notes": "x" }) }).await.unwrap();
        assert_eq!(status(&h).await.setup_position, Some(1234));

        h.call(Command::CloseFocuser).await.unwrap();
        assert!(h.status.borrow().focuser.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn a_simulated_focuser_is_not_remembered_for_the_next_start() {
        let (h, dir) = engine("startup");
        h.call(Command::OpenFocuser { driver: "simulator".into(), id: "sim_eaf".into() }).await.unwrap();
        let cfg = std::fs::read_to_string(dir.join("cfg.json")).unwrap_or_default();
        assert!(!cfg.contains("sim_eaf"), "{cfg}");
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod poweroff_tests {
    use super::*;

    fn engine(name: &str) -> (Handle, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("skyctl-poweroff-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
        (h, dir)
    }

    fn calls() -> u32 { POWER_OFF_CALLS.load(std::sync::atomic::Ordering::SeqCst) }

    async fn until<F: Fn(&Status) -> bool>(h: &Handle, secs: f64, what: &str, f: F) {
        let t0 = Instant::now();
        while t0.elapsed().as_secs_f64() < secs * test_slack() {
            if f(&h.status.borrow()) { return; }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("{what}: not within {secs} s");
    }

    /// Starts the short recording, waiting for the simulated camera's first frame (a slow machine has none yet right after opening it).
    async fn record(h: &Handle) {
        let t0 = Instant::now();
        loop {
            match h.call(short_recording()).await {
                Ok(_) => return,
                Err(e) if e.contains("no frame received yet") && t0.elapsed().as_secs() < 15 => tokio::time::sleep(Duration::from_millis(200)).await,
                Err(e) => panic!("starting the recording: {e}"),
            }
        }
    }

    fn short_recording() -> Command {
        Command::CaptureBursts { name: Some("poweroff".into()), frames: Some(5), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: None, home_when_done: false, filter: None }
    }

    /// A recording stopped while it waits for its next burst leaves no countdown behind: the stacker reads it from the state file and, with the
    /// "between bursts" rule, stayed paused for good (the Pi, 2026-12-12: `next_in_s` 1.1 while idle, 275 recordings waiting for 107 minutes).
    #[tokio::test]
    async fn a_recording_stopped_between_bursts_leaves_no_countdown() {
        let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
        let (h, dir) = engine("countdown");
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        let t0 = Instant::now();
        loop {
            match h.call(Command::CaptureBursts { name: Some("gap".into()), frames: Some(5), seconds: None, interval_s: Some(30.0), bursts: None, format: Some("ser".into()), on_full: None, home_when_done: false, filter: None }).await {
                Ok(_) => break,
                Err(e) if e.contains("no frame received yet") && t0.elapsed().as_secs() < 15 => tokio::time::sleep(Duration::from_millis(200)).await,
                Err(e) => panic!("starting the recording: {e}"),
            }
        }
        until(&h, 30.0, "the wait for the next burst", |s| s.capture.next_in_s.is_some()).await;
        h.call(Command::CaptureStop).await.unwrap();
        until(&h, 20.0, "idle", |s| s.capture.state == "idle").await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(h.status.borrow().capture.next_in_s, None, "no countdown left after the stop");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A mount that cannot report its tracking rate (the simulated mount, like Sky-Watcher and OnStep) shows the rate the app last set for it after a
    /// restart, says that it is the app's own record, and stops saying so once the rate is set again (#368).
    #[tokio::test]
    async fn a_mount_that_cannot_report_its_rate_shows_the_apps_own_record_after_a_restart() {
        let dir = std::env::temp_dir().join(format!("skyctl-rate-record-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _jh) = spawn(storage.clone(), Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
        h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
        until(&h, 10.0, "the first mount", |s| s.mount.is_some()).await;
        assert_eq!(h.status.borrow().mount.as_ref().unwrap().rate_record_unix, None, "nothing recorded yet");
        h.call(Command::MountTracking { enabled: None, rate: Some(TrackingRate::Lunar) }).await.unwrap();
        until(&h, 10.0, "the rate is lunar", |s| s.mount.as_ref().is_some_and(|m| m.rate == TrackingRate::Lunar)).await;
        until(&h, 10.0, "the rate is recorded", |_| crate::config::read(storage.config_file()).contains_key("mount_rates")).await;
        drop(h);
        // a restart of the service: a new engine on the same storage and a new connection to the mount
        let (h2, _jh2) = spawn(storage.clone(), Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
        h2.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
        until(&h2, 10.0, "the mount again", |s| s.mount.is_some()).await;
        let m = h2.status.borrow().mount.clone().unwrap();
        assert_eq!(m.rate, TrackingRate::Lunar, "the screen shows the rate the app set, not the default");
        assert!(m.rate_record_unix.is_some(), "and says it is the app's own record");
        // set again: the note goes
        h2.call(Command::MountTracking { enabled: None, rate: Some(TrackingRate::Sidereal) }).await.unwrap();
        until(&h2, 10.0, "sidereal and no note", |s| s.mount.as_ref().is_some_and(|m| m.rate == TrackingRate::Sidereal && m.rate_record_unix.is_none())).await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ADR 0047: a Go to is sent to the Sun's true position plus the offset learned for the side the mount will take, and plain again once the offset
    /// is cleared. (The offset is seeded in the settings as if it had been learned earlier; the maths is in pointing.rs.)
    #[tokio::test]
    async fn a_go_to_adds_the_learned_pointing_offset_and_a_clear_removes_it() {
        let dir = std::env::temp_dir().join(format!("skyctl-pointing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = dir.join("cfg.json");
        let now = chrono::Utc::now().timestamp();
        let _ = crate::config::set(&cfg, "pointing_offsets", json!({ "Simulated mount": { "east": { "dra_deg": 0.2, "ddec_deg": -1.0, "at": now, "n": 3 }, "west": null, "jump": null } }));
        let storage = Arc::new(Storage::load(cfg, dir.join("data")));
        let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
        // a site where the Sun is two hours before the meridian now: the mount takes its east side
        let utc_h = (chrono::Utc::now().timestamp() % 86_400) as f64 / 3600.0;
        let lon = ((((11.0 - utc_h) * 15.0 + 180.0) % 360.0 + 360.0) % 360.0 - 180.0) - 30.0;
        h.call(Command::SetSite { latitude: 20.0, longitude: ((lon + 540.0) % 360.0) - 180.0 }).await.unwrap();
        h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
        until(&h, 10.0, "the mount", |s| s.mount.is_some()).await;
        let go = || Command::MountGoto { target: "sun".into(), allow_unsynced_clock: true, allow_below_horizon: false };
        let truth = || skyctl_tracking::solar::sun_equatorial(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64());
        h.call(go()).await.unwrap();
        until(&h, 10.0, "the Go to", |s| s.goto.is_some()).await;
        let g = h.status.borrow().goto.clone().unwrap();
        let (dra, ddec) = crate::pointing::measure((g.ra_hours, g.dec_deg), truth());
        assert!((dra - 0.2).abs() < 0.01 && (ddec + 1.0).abs() < 0.01, "sent {} h {} deg: offset {dra} {ddec}", g.ra_hours, g.dec_deg);
        assert!(h.status.borrow().mount.as_ref().unwrap().pointing_offset.is_some(), "the status says an offset is in use");
        h.call(Command::MountStop).await.unwrap();
        until(&h, 20.0, "the Go to stopped", |s| s.goto.is_none()).await;
        // forgotten: the next Go to is the plain position
        h.call(Command::PointingOffset { learn: false, clear: true }).await.unwrap();
        assert!(h.status.borrow().mount.as_ref().unwrap().pointing_offset.is_none());
        h.call(go()).await.unwrap();
        until(&h, 10.0, "the second Go to", |s| s.goto.is_some()).await;
        let g = h.status.borrow().goto.clone().unwrap();
        let (dra, ddec) = crate::pointing::measure((g.ra_hours, g.dec_deg), truth());
        assert!(dra.abs() < 0.01 && ddec.abs() < 0.01, "plain again: {dra} {ddec}");
        h.call(Command::MountStop).await.ok();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// One test, because the power-off is counted in one place: it happens after a recording that finishes by itself, and never after a stop, with the
    /// camera's cooler on, or when cancelled in the countdown.
    #[tokio::test]
    async fn the_pi_powers_off_only_after_a_recording_that_finishes_by_itself() {
        let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
        let (h, dir) = engine("all");
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await.unwrap();
        let start = calls();

        // armed, a recording that finishes by itself: the countdown, then the power-off, once
        h.call(Command::SetPowerOff { enabled: true }).await.unwrap();
        assert_eq!(h.status.borrow().power_off.as_ref().map(|p| p.phase), Some("armed"));
        record(&h).await;
        until(&h, 20.0, "the countdown", |s| s.power_off.as_ref().is_some_and(|p| p.phase == "countdown")).await;
        until(&h, 10.0, "the power-off", |s| s.power_off.is_none()).await;
        assert_eq!(calls(), start + 1, "powered off once");

        // stopped by the owner: not powered off, and not armed any more
        h.call(Command::SetPowerOff { enabled: true }).await.unwrap();
        h.call(Command::CaptureBursts { name: Some("stopme".into()), frames: Some(100_000), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, filter: None }).await.unwrap();
        tokio::time::sleep(Duration::from_secs(1)).await;
        h.call(Command::CaptureStop).await.unwrap();
        until(&h, 10.0, "the recording is stopped", |s| s.capture.state == "idle").await;
        assert!(h.status.borrow().power_off.is_none(), "stopping disarms it");
        assert!(h.status.borrow().notices.iter().any(|n| n.text.contains("stopped or failed before it finished by itself")));
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert_eq!(calls(), start + 1, "no power-off after a stop");

        // cancelled in the countdown
        h.call(Command::SetPowerOff { enabled: true }).await.unwrap();
        record(&h).await;
        until(&h, 20.0, "the countdown", |s| s.power_off.as_ref().is_some_and(|p| p.phase == "countdown")).await;
        h.call(Command::SetPowerOff { enabled: false }).await.unwrap();
        tokio::time::sleep(Duration::from_secs(4)).await;
        assert_eq!(calls(), start + 1, "cancelled in the countdown");
        assert!(h.status.borrow().power_off.is_none());

        let off = |target: f64| Command::SetCooler { req: skyctl_core::CoolerRequest { on: Some(true), target_c: Some(target), fan: None, heater: None } };
        let cooler_on = |h: &Handle| h.status.borrow().camera.as_ref().is_some_and(|c| c.cooler.on);

        // the cooler is on with the sensor warm: when the recording finishes by itself it is switched off, and then the Pi powers off
        h.call(off(18.0)).await.unwrap();
        until(&h, 10.0, "the cooler is on", |s| s.camera.as_ref().is_some_and(|c| c.cooler.on)).await;
        h.call(Command::SetPowerOff { enabled: true }).await.unwrap();
        record(&h).await;
        until(&h, 20.0, "the cooler is switched off", |s| s.camera.as_ref().is_some_and(|c| !c.cooler.on) && s.notices.iter().any(|n| n.text.contains("cooler is switched off"))).await;
        until(&h, 20.0, "the power-off", |s| s.power_off.is_none()).await;
        assert_eq!(calls(), start + 2, "powered off after the cooler was switched off");

        // the cooler switch alone: the cooler is switched off when the recording finishes by itself, and the Pi is left on
        h.call(off(18.0)).await.unwrap();
        until(&h, 10.0, "the cooler is on", |s| s.camera.as_ref().is_some_and(|c| c.cooler.on)).await;
        h.call(Command::SetCoolerOffWhenDone { enabled: true }).await.unwrap();
        assert!(h.status.borrow().cooler_off_when_done);
        record(&h).await;
        until(&h, 20.0, "the cooler is switched off", |s| s.camera.as_ref().is_some_and(|c| !c.cooler.on)).await;
        // the switch is armed for one recording: the status drops it on the engine's next step after the cooler went off, not in the same instant
        until(&h, 10.0, "the switch is disarmed (armed for one recording)", |s| !s.cooler_off_when_done).await;
        tokio::time::sleep(Duration::from_secs(4)).await;
        assert_eq!(calls(), start + 2, "the Pi is left on");

        // stopping the recording by hand leaves the cooler as it is
        h.call(off(18.0)).await.unwrap();
        until(&h, 10.0, "the cooler is on", |s| s.camera.as_ref().is_some_and(|c| c.cooler.on)).await;
        h.call(Command::SetCoolerOffWhenDone { enabled: true }).await.unwrap();
        h.call(Command::CaptureBursts { name: Some("stopcool".into()), frames: Some(100_000), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, filter: None }).await.unwrap();
        tokio::time::sleep(Duration::from_secs(1)).await;
        h.call(Command::CaptureStop).await.unwrap();
        until(&h, 10.0, "stopped", |s| s.capture.state == "idle").await;
        assert!(cooler_on(&h) && !h.status.borrow().cooler_off_when_done, "left as it is, and disarmed");
        let _ = std::fs::remove_dir_all(dir);
    }
}


#[cfg(test)]
mod camera_drop_tests {
    use super::*;

    async fn until(h: &Handle, secs: f64, what: &str, f: impl Fn(&Status) -> bool) {
        let t0 = Instant::now();
        while t0.elapsed().as_secs_f64() < secs * test_slack() {
            if f(&h.status.borrow()) { return; }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("{what}: not within {secs} s");
    }

    /// A camera that drops is USB trouble that was SEEN: counted per session and for the last hour, with an event. Nothing is reported before it happens.
    #[tokio::test]
    async fn a_camera_drop_is_counted_as_seen_usb_trouble() {
        let dir = std::env::temp_dir().join(format!("skyctl-usbtrouble-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await.unwrap();
        assert!(h.status.borrow().usb_trouble.is_none(), "nothing seen, nothing said");
        h.call(Command::SimCameraDrop).await.unwrap();
        let t = h.status.borrow().usb_trouble.clone().expect("the drop is counted");
        assert_eq!((t.camera_drops, t.camera_drops_hour, t.drive_losses), (1, 1, 0));
        assert!(t.last_at > 1_600_000_000 && t.last_what.contains("camera"), "{}", t.last_what);
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await.unwrap();
        h.call(Command::SimCameraDrop).await.unwrap();
        let t = h.status.borrow().usb_trouble.clone().unwrap();
        assert_eq!((t.camera_drops, t.camera_drops_hour), (2, 2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #95: a camera that drops takes tracking with it, says so, and the tracker starts again by itself once the camera is back.
    #[tokio::test]
    async fn tracking_comes_back_by_itself_after_a_camera_drop() {
        let dir = std::env::temp_dir().join(format!("skyctl-drop-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await.unwrap();
        let t0 = Instant::now();
        loop {
            match h.call(Command::StartTracking { mode: "sun_disc".into(), x: None, y: None, radius: None }).await {
                Ok(_) => break,
                Err(e) if e.contains("no frame received yet") && t0.elapsed().as_secs() < 15 => tokio::time::sleep(Duration::from_millis(200)).await,
                Err(e) => panic!("starting the tracker: {e}"),
            }
        }
        until(&h, 20.0, "tracking", |s| s.tracking.is_some()).await;
        h.call(Command::SimCameraDrop).await.unwrap();
        assert!(h.status.borrow().tracking.is_none(), "the drop stopped the tracker");
        assert!(h.status.borrow().camera.is_none());
        // the camera is connected again (by the reconnect loop on a real system): tracking follows without anyone asking
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await.unwrap();
        until(&h, 30.0, "tracking again", |s| s.tracking.is_some()).await;
        // a stop by the user is final
        h.call(Command::SimCameraDrop).await.unwrap();
        h.call(Command::StopTracking).await.unwrap();
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await.unwrap();
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert!(h.status.borrow().tracking.is_none(), "a stopped tracker stays stopped");
    }
}

/// Persistent sequences (issue #299): a sequence carries on after a camera drop or an app restart, the numbering continues, nothing is renamed.
#[cfg(test)]
mod sequence_resume_tests {
    use super::*;

    /// An engine in a fresh folder; `pre` writes files (settings, a plan) before it starts. A short wait before a resume, so a test is quick.
    fn engine_in(name: &str, pre: impl FnOnce(&std::path::Path)) -> (Handle, PathBuf) {
        let dir = std::env::temp_dir().join(format!("skyctl-seqresume-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        crate::config::set(&dir.join("cfg.json"), "sequence_resume", json!({ "enabled": true, "delay_s": 0.5 })).unwrap();
        pre(&dir);
        (spawn_at(&dir), dir)
    }

    fn spawn_at(dir: &std::path::Path) -> Handle {
        let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
        spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default())).0
    }

    async fn until(h: &Handle, secs: f64, what: &str, f: impl Fn(&Status) -> bool) {
        let t0 = Instant::now();
        while t0.elapsed().as_secs_f64() < secs * test_slack() {
            if f(&h.status.borrow()) { return; }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("{what}: not within {secs} s; capture {:?}", h.status.borrow().capture.resume_pending.as_ref().map(|p| (p.after, p.waiting_for.clone())));
    }

    async fn open(h: &Handle) {
        let t0 = Instant::now();
        loop {
            match h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await {
                Ok(_) => return,
                Err(e) if e.contains("still writing") && t0.elapsed().as_secs() < 20 => tokio::time::sleep(Duration::from_millis(100)).await,
                Err(e) => panic!("opening the camera: {e}"),
            }
        }
    }

    /// A burst of 1 s every 3 s, 100 of them, 40 frames at most.
    fn bursts(name: &str) -> Command {
        Command::CaptureBursts { name: Some(name.into()), frames: None, seconds: Some(1.0), interval_s: Some(3.0), bursts: Some(100), format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, filter: None }
    }

    async fn start(h: &Handle, cmd: impl Fn() -> Command) {
        let t0 = Instant::now();
        loop {
            match h.call(cmd()).await {
                Ok(_) => return,
                Err(e) if (e.contains("no frame received yet") || e.contains("still writing")) && t0.elapsed().as_secs() < 20 => tokio::time::sleep(Duration::from_millis(200)).await,
                Err(e) => panic!("starting the recording: {e}"),
            }
        }
    }

    fn notes(dir: &std::path::Path) -> Vec<(PathBuf, Value)> {
        fn walk(d: &std::path::Path, out: &mut Vec<(PathBuf, Value)>) {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() { walk(&p, out); }
                else if p.extension().is_some_and(|x| x == "json") {
                    if let Some(v) = std::fs::read(&p).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|v| v.get("details").cloned()).filter(|d| d.get("burst").is_some()) { out.push((p, v)); }
                }
            }
        }
        let mut v = vec![];
        walk(&dir.join("data"), &mut v);
        v.sort_by_key(|(_, v)| v["burst"].as_u64());
        v
    }

    fn plan_on_file(dir: &std::path::Path) -> Option<crate::seqplan::Plan> {
        match crate::seqplan::load(&crate::seqplan::path(&dir.join("cfg.json"))) { crate::seqplan::Loaded::Plan(p) => Some(*p), _ => None }
    }

    fn a_plan(burst_no: u32, alive_ago_s: u64, resumes: Vec<u64>) -> crate::seqplan::Plan {
        let now = unix_now();
        crate::seqplan::Plan {
            version: crate::seqplan::new_version(),
            spec: ResumeSpec::Bursts { name: Some("restartrun".into()), frames: None, seconds: Some(1.0), interval_s: Some(3.0), bursts: Some(100), format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, filter: None },
            lanes_dir: None, burst_no, bursts_total: Some(100), started_unix: now - 600, last_burst_unix: now - alive_ago_s, alive_unix: now - alive_ago_s, resumes,
        }
    }

    async fn open_wheel_named(h: &Handle) {
        h.call(Command::OpenFilterWheel { driver: "simulator".into(), id: "0".into() }).await.unwrap();
        h.call(Command::FilterWheelSettings { names: Some(vec!["L".into(), "Ha".into(), "OIII".into(), "SII".into(), "R".into()]), slots: None }).await.unwrap();
    }

    async fn wheel_status(h: &Handle) -> crate::status::FilterWheelStatus { h.status.borrow().filter_wheel.clone().unwrap() }

    fn saved_wheels(dir: &std::path::Path) -> Value { crate::config::read(&dir.join("cfg.json")).get("filter_wheel").cloned().unwrap() }

    #[tokio::test]
    async fn two_wheels_keep_their_own_names_and_slot_counts_and_a_wheel_gets_them_back() {
        let (h, dir) = engine_in("wheel-two", |_| {});
        let names = |v: &[&str]| Some(v.iter().map(|x| x.to_string()).collect::<Vec<_>>());
        h.call(Command::OpenFilterWheel { driver: "simulator".into(), id: "0".into() }).await.unwrap();
        assert_eq!(wheel_status(&h).await.identity.as_deref(), Some("simulator-0"));
        h.call(Command::FilterWheelSettings { names: names(&["L", "R", "G", "B", "Ha"]), slots: Some(7) }).await.unwrap();
        // a second wheel starts with nothing: not the first one's names, not its slot count
        h.call(Command::OpenFilterWheel { driver: "simulator".into(), id: "1".into() }).await.unwrap();
        let w = wheel_status(&h).await;
        assert_eq!((w.identity.as_deref(), w.slots, w.filters[0].as_str()), (Some("simulator-1"), 5, "Slot 1"));
        h.call(Command::FilterWheelSettings { names: names(&["Lum", "Red"]), slots: None }).await.unwrap();
        // back to the first: its own names and its 7 slots
        h.call(Command::OpenFilterWheel { driver: "simulator".into(), id: "0".into() }).await.unwrap();
        let w = wheel_status(&h).await;
        assert_eq!((w.slots, w.filters[..5].join(",")), (7, "L,R,G,B,Ha".to_string()));
        h.call(Command::OpenFilterWheel { driver: "simulator".into(), id: "1".into() }).await.unwrap();
        let w = wheel_status(&h).await;
        assert_eq!((w.slots, w.filters[..2].join(",")), (5, "Lum,Red".to_string()));
        // closed and opened again, and after a restart of the app: still there
        h.call(Command::CloseFilterWheel).await.unwrap();
        h.call(Command::OpenFilterWheel { driver: "simulator".into(), id: "1".into() }).await.unwrap();
        assert_eq!(wheel_status(&h).await.filters[0], "Lum");
        let saved = saved_wheels(&dir);
        assert_eq!(saved["simulator-0"]["names"][0], "L");
        assert_eq!(saved["simulator-0"]["slots"], 7);
        assert_eq!(saved["simulator-1"]["names"][1], "Red");
        assert!(saved.get("names").is_none(), "the new layout is a map by wheel");
    }

    #[tokio::test]
    async fn the_names_saved_in_the_old_layout_go_to_the_first_wheel_opened_and_are_saved_in_the_new_layout() {
        let (h, dir) = engine_in("wheel-migrate", |d| {
            crate::config::set(&d.join("cfg.json"), "filter_wheel", json!({ "names": ["L", "Ha", "OIII"], "slots": 7 })).unwrap();
        });
        h.call(Command::OpenFilterWheel { driver: "simulator".into(), id: "0".into() }).await.unwrap();
        let w = wheel_status(&h).await;
        assert_eq!((w.slots, w.filters[..3].join(",")), (7, "L,Ha,OIII".to_string()));
        let saved = saved_wheels(&dir);
        assert_eq!(saved["simulator-0"]["names"][1], "Ha", "migrated at once: {saved}");
        assert!(saved.get("names").is_none() && saved.get("slots").is_none());
        // a wheel opened after that does not get them
        h.call(Command::OpenFilterWheel { driver: "simulator".into(), id: "1".into() }).await.unwrap();
        let w = wheel_status(&h).await;
        assert_eq!((w.slots, w.filters[0].as_str()), (5, "Slot 1"));
    }

    fn lane(name: &str, filter: Option<&str>) -> LaneSpec {
        LaneSpec { name: name.into(), exposure_us: 2000.0, gain: None, frames: Some(3), seconds: None, mask_disc: false, filter: filter.map(String::from) }
    }

    fn all_notes(dir: &std::path::Path) -> Vec<Value> {
        notes(dir).into_iter().map(|(_, v)| v).collect()
    }

    #[tokio::test]
    async fn a_recording_through_a_filter_is_refused_without_a_wheel_or_with_a_filter_it_does_not_have() {
        let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
        let (h, _dir) = engine_in("filter-refuse", |_| {});
        open(&h).await;
        let go = |f: &str| Command::CaptureBursts { name: None, frames: Some(3), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, filter: Some(f.into()) };
        let e = h.call(go("Ha")).await.unwrap_err();
        assert!(e.contains("no filter wheel is connected"), "{e}");
        open_wheel_named(&h).await;
        let e = h.call(go("Luminance")).await.unwrap_err();
        assert!(e.contains("no filter called Luminance") && e.contains("OIII"), "{e}");
        assert_eq!(h.status.borrow().capture.state, "idle", "nothing started");
    }

    #[tokio::test]
    async fn a_sequence_turns_the_wheel_before_its_first_frame_and_says_so_in_the_note_and_the_name() {
        let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
        let (h, dir) = engine_in("filter-seq", |_| {});
        open(&h).await;
        open_wheel_named(&h).await;
        // the wheel is at slot 1 (L); the recording asks for OIII, two slots away (0.8 s on the simulated wheel)
        start(&h, || Command::CaptureBursts { name: Some("moonrun".into()), frames: Some(3), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, filter: Some("oiii".into()) }).await;
        until(&h, 30.0, "done", |s| s.capture.state == "idle" && s.capture.last_file.is_some() || s.capture.state == "idle" && s.capture.phase.contains("captured")).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        let n = all_notes(&dir);
        assert_eq!(n.len(), 1, "{n:?}");
        assert_eq!(n[0]["filter"], json!("OIII"), "{:?}", n[0]);
        assert!(n[0]["filter_turn_s"].as_f64().unwrap() >= 0.7, "the turn was waited for: {:?}", n[0]["filter_turn_s"]);
        assert!(n[0]["duration_s"].as_f64().unwrap() < 5.0, "its timing does not hold the turn");
        assert_eq!(h.status.borrow().filter_wheel.as_ref().unwrap().position, Some(2));
        let named: Vec<String> = notes(&dir).into_iter().map(|(p, _)| p.file_name().unwrap().to_string_lossy().to_string()).collect();
        assert!(named[0].contains("_OIII_moonrun"), "the filter is in the name: {named:?}");
        let note: Value = serde_json::from_slice(&std::fs::read(notes(&dir)[0].0.clone()).unwrap()).unwrap();
        assert_eq!(note["calibration_key"]["filter"], json!("OIII"));
    }

    #[tokio::test]
    async fn each_lane_has_its_own_filter_and_the_wheel_turns_only_when_they_differ() {
        let (h, dir) = engine_in("filter-lanes", |_| {});
        open(&h).await;
        open_wheel_named(&h).await;
        // lane order: Ha, Ha (same filter: no turn), OIII (turn), with no filter on the last (it stays where it was)
        let cmd = || Command::CaptureLanes { name: None, kind: None, cycle_interval_s: None, lanes: vec![lane("a", Some("Ha")), lane("b", Some("Ha")), lane("c", Some("OIII")), lane("d", None)], cycles: Some(1), format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false };
        start(&h, cmd).await;
        until(&h, 60.0, "done", |s| s.capture.state == "idle").await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        let n = all_notes(&dir);
        assert_eq!(n.len(), 4, "{n:?}");
        let f = |lane: &str| n.iter().find(|v| v["lane"] == json!(lane)).unwrap().clone();
        assert_eq!(f("a")["filter"], json!("Ha"));
        assert!(f("a")["filter_turn_s"].as_f64().is_some(), "the first lane turned the wheel from L");
        assert_eq!(f("b")["filter"], json!("Ha"));
        assert!(f("b")["filter_turn_s"].is_null(), "same filter as the lane before: no turn");
        assert_eq!(f("c")["filter"], json!("OIII"));
        assert!(f("c")["filter_turn_s"].as_f64().is_some());
        assert_eq!(f("d")["filter"], json!("OIII"), "no filter chosen: the wheel stays");
        assert!(f("d")["filter_turn_s"].is_null());
        let names: Vec<String> = notes(&dir).into_iter().map(|(p, _)| p.file_name().unwrap().to_string_lossy().to_string()).collect();
        assert!(names.iter().any(|x| x.starts_with("a_Ha_c001")) && names.iter().any(|x| x.starts_with("c_OIII_c001")) && names.iter().any(|x| x.starts_with("d_c001")), "{names:?}");
        let manifest: Value = serde_json::from_slice(&std::fs::read(notes(&dir)[0].0.parent().unwrap().parent().unwrap().join("session.json")).unwrap()).unwrap();
        assert_eq!(manifest["details"]["lanes"][2]["filter"], json!("OIII"));
    }

    #[tokio::test]
    async fn a_camera_drop_mid_sequence_carries_on_with_the_numbering() {
        let (h, dir) = engine_in("drop", |_| {});
        open(&h).await;
        start(&h, || bursts("sunrun")).await;
        until(&h, 30.0, "burst 2", |s| s.capture.burst.unwrap_or(0) >= 2).await;
        assert!(plan_on_file(&dir).is_some(), "the plan is on the app's disk while it runs");
        h.call(Command::SimCameraDrop).await.unwrap();
        let cut = plan_on_file(&dir).expect("the drop keeps the plan").burst_no;
        assert!(cut >= 2);
        {
            let st = h.status.borrow();
            assert!(!matches!(st.capture.state, "bursts" | "sequence"), "{}", st.capture.state);
            let p = st.capture.resume_pending.as_ref().expect("a pending resume is shown");
            assert_eq!((p.after, p.burst), ("camera_drop", cut + 1));
            assert_eq!(p.waiting_for.as_deref(), Some("the camera"));
        }
        open(&h).await;
        until(&h, 30.0, "the sequence carries on", |s| s.capture.burst == Some(cut + 1)).await;
        let lr = h.status.borrow().capture.last_resume.clone().expect("the last resume is told");
        assert_eq!((lr.after, lr.burst), ("camera_drop", cut + 1));
        assert!(h.status.borrow().capture.resume_pending.is_none());
        assert_eq!(h.status.borrow().capture.resumes, 1);
        h.call(Command::CaptureStop).await.unwrap();
        until(&h, 20.0, "stopped", |s| s.capture.state == "idle").await;
        assert!(plan_on_file(&dir).is_none(), "a stop by the user clears the plan");
        let notes = notes(&dir);
        let numbers: Vec<u64> = notes.iter().map(|(_, v)| v["burst"].as_u64().unwrap()).collect();
        let mut uniq = numbers.clone();
        uniq.dedup();
        assert_eq!(numbers, uniq, "no burst number is used twice: {numbers:?}");
        assert!(numbers.contains(&(cut as u64 + 1)), "{numbers:?}");
        for (p, _) in &notes {
            let n = p.to_string_lossy();
            assert!(!n.contains("-resumed") && !n.contains("resumed"), "no suffix in names: {n}");
        }
        let after = notes.iter().find(|(_, v)| v["burst"].as_u64() == Some(cut as u64 + 1)).unwrap();
        assert_eq!(after.1["resumed_after"], json!("camera_drop"));
        assert!(after.1["gap_s"].as_f64().is_some_and(|g| g >= 0.0));
        let first = notes.iter().find(|(_, v)| v["burst"].as_u64() == Some(1)).unwrap();
        assert!(first.1["resumed_after"].is_null(), "bursts before the drop say nothing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_user_stop_is_never_resumed_and_the_switch_and_cancel_work() {
        let (h, dir) = engine_in("stop", |_| {});
        open(&h).await;
        start(&h, || bursts("stopped")).await;
        until(&h, 30.0, "burst 1", |s| s.capture.burst.unwrap_or(0) >= 1).await;
        h.call(Command::CaptureStop).await.unwrap();
        until(&h, 20.0, "stopped", |s| s.capture.state == "idle").await;
        assert!(plan_on_file(&dir).is_none());
        h.call(Command::SimCameraDrop).await.unwrap();
        assert!(h.status.borrow().capture.resume_pending.is_none(), "nothing was running: nothing to resume");
        open(&h).await;
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert_eq!(h.status.borrow().capture.state, "idle");

        // a pending resume is cancelled: the plan goes, nothing starts
        start(&h, || bursts("cancelled")).await;
        until(&h, 30.0, "burst 1", |s| s.capture.burst.unwrap_or(0) >= 1).await;
        h.call(Command::SimCameraDrop).await.unwrap();
        assert!(h.status.borrow().capture.resume_pending.is_some());
        h.call(Command::CancelSequenceResume).await.unwrap();
        assert!(h.status.borrow().capture.resume_pending.is_none() && plan_on_file(&dir).is_none());
        open(&h).await;
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert_eq!(h.status.borrow().capture.state, "idle");
        assert!(h.call(Command::CancelSequenceResume).await.is_err(), "nothing is pending");

        // Stop while a resume is pending is a stop too
        start(&h, || bursts("stoppending")).await;
        until(&h, 30.0, "burst 1", |s| s.capture.burst.unwrap_or(0) >= 1).await;
        h.call(Command::SimCameraDrop).await.unwrap();
        h.call(Command::CaptureStop).await.unwrap();
        assert!(h.status.borrow().capture.resume_pending.is_none() && plan_on_file(&dir).is_none());

        // switched off: a drop leaves nothing to resume
        h.call(Command::SetSequenceResume { enabled: Some(false), window_min: Some(30) }).await.unwrap();
        assert_eq!((h.status.borrow().capture.auto_resume.enabled, h.status.borrow().capture.auto_resume.window_min), (false, 30));
        assert!(h.call(Command::SetSequenceResume { enabled: None, window_min: Some(0) }).await.is_err());
        open(&h).await;
        start(&h, || bursts("off")).await;
        until(&h, 30.0, "burst 1", |s| s.capture.burst.unwrap_or(0) >= 1).await;
        h.call(Command::SimCameraDrop).await.unwrap();
        assert!(h.status.borrow().capture.resume_pending.is_none() && plan_on_file(&dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_restart_with_a_plan_on_file_carries_on_after_it() {
        let (h, dir) = engine_in("restart", |d| {
            crate::seqplan::save(&crate::seqplan::path(&d.join("cfg.json")), &a_plan(44, 20, vec![])).unwrap();
        });
        open(&h).await;
        until(&h, 30.0, "b045", |s| s.capture.burst == Some(45)).await;
        let lr = h.status.borrow().capture.last_resume.clone().unwrap();
        assert_eq!(lr.after, "restart");
        assert!(lr.gap_s >= 19.0 && lr.gap_s < 120.0, "{}", lr.gap_s);
        assert_eq!(h.status.borrow().capture.bursts_total, Some(100), "the total of the plan is not made smaller");
        until(&h, 20.0, "b046", |s| s.capture.burst == Some(46)).await;
        h.call(Command::CaptureStop).await.unwrap();
        until(&h, 20.0, "stopped", |s| s.capture.state == "idle").await;
        assert!(plan_on_file(&dir).is_none());
        let notes = notes(&dir);
        let n45 = notes.iter().find(|(_, v)| v["burst"] == json!(45)).expect("b045 has its note");
        assert_eq!((n45.1["resumed_after"].clone(), n45.1["name"].clone()), (json!("restart"), json!("restartrun")));
        assert!(n45.0.to_string_lossy().contains("_b045"), "{:?}", n45.0);
        assert!(!notes.iter().any(|(p, _)| p.to_string_lossy().contains("resumed")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_stale_corrupt_or_overused_plan_is_ignored_with_a_notice() {
        for (name, pre, wants) in [
            ("stale", Box::new(|d: &std::path::Path| { crate::seqplan::save(&crate::seqplan::path(&d.join("cfg.json")), &a_plan(7, 3600, vec![])).unwrap(); }) as Box<dyn FnOnce(&std::path::Path)>, "last seen running"),
            ("corrupt", Box::new(|d: &std::path::Path| { std::fs::write(crate::seqplan::path(&d.join("cfg.json")), b"{ \"version\": 1, \"spec\": ").unwrap(); }), "damaged"),
            ("six", Box::new(|d: &std::path::Path| { let n = unix_now(); crate::seqplan::save(&crate::seqplan::path(&d.join("cfg.json")), &a_plan(7, 5, (1..=6).map(|i| n - i * 100).collect())).unwrap(); }), "6 times"),
        ] {
            let (h, dir) = engine_in(name, pre);
            open(&h).await;
            until(&h, 15.0, "a notice says why", |s| s.notices.iter().any(|n| n.text.contains(wants))).await;
            tokio::time::sleep(Duration::from_secs(2)).await;
            assert_eq!(h.status.borrow().capture.state, "idle", "{name}: nothing was started");
            assert!(h.status.borrow().capture.resume_pending.is_none());
            assert!(!crate::seqplan::path(&dir.join("cfg.json")).exists(), "{name}: the file is gone");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// Six resumes in an hour is the most: the seventh drop stops with an error notice (a camera that keeps dropping is to be reported).
    #[tokio::test]
    async fn the_seventh_drop_in_an_hour_is_not_resumed() {
        let (h, dir) = engine_in("limit", |_| {});
        open(&h).await;
        start(&h, || bursts("limit")).await;
        for i in 1..=6u32 {
            until(&h, 30.0, "running", |s| s.capture.state != "idle").await;
            until(&h, 30.0, "a burst", |s| s.capture.burst.unwrap_or(0) >= 1).await;
            h.call(Command::SimCameraDrop).await.unwrap();
            open(&h).await;
            until(&h, 30.0, "resumed", |s| s.capture.resumes == i && s.capture.state != "idle").await;
        }
        h.call(Command::SimCameraDrop).await.unwrap();
        open(&h).await;
        until(&h, 20.0, "the limit is said", |s| s.notices.iter().any(|n| n.level == "error" && n.text.contains("6 times"))).await;
        assert_eq!(h.status.borrow().capture.state, "idle");
        assert!(plan_on_file(&dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #329: an engine that remembers the simulated camera (so it reconnects it by itself after a drop).
    fn engine_remembering_camera(name: &str) -> (Handle, PathBuf) {
        engine_in(name, |d| {
            crate::config::set(&d.join("cfg.json"), "startup", json!({ "enabled": true, "camera": ["simulator", "sim_cooled"] })).unwrap();
        })
    }

    fn gave_up_notices(h: &Handle) -> usize {
        h.status.borrow().notices.iter().filter(|n| n.text.contains("not reconnected any more")).count()
    }

    /// The camera is open and has delivered a picture.
    fn has_picture(s: &Status) -> bool { s.camera.as_ref().is_some_and(|c| c.width > 0) }

    #[tokio::test]
    async fn three_openings_without_a_picture_stop_the_reconnecting_and_a_manual_open_starts_the_count_again() {
        let (h, dir) = engine_remembering_camera("gaveup");
        h.call(Command::SimCameraSilent { on: true }).await.unwrap();
        open(&h).await;
        for i in 1..=2 {
            h.call(Command::SimCameraDrop).await.unwrap();
            assert!(h.status.borrow().camera.is_none(), "drop {i}");
            until(&h, 20.0, "the camera is reconnected by itself", |s| s.camera.is_some()).await;
        }
        assert_eq!(gave_up_notices(&h), 0);
        h.call(Command::SimCameraDrop).await.unwrap();
        {
            let st = h.status.borrow();
            let g = st.camera_gave_up.as_ref().expect("the status says it gave up");
            assert_eq!((g.tries, g.last_error.contains("simulated drop")), (3, true));
            assert!(st.camera.is_none());
        }
        assert_eq!(gave_up_notices(&h), 1);
        let text = h.status.borrow().notices.iter().find(|n| n.text.contains("not reconnected any more")).unwrap().text.clone();
        assert!(text.contains("usbfs_memory_mb") && text.contains("dmesg") && text.contains("simulated drop"), "{text}");
        // it stays closed (the reconnecting looks every 5 s at first)
        tokio::time::sleep(Duration::from_secs(8)).await;
        assert!(h.status.borrow().camera.is_none(), "no reconnecting after it gave up");
        assert_eq!(gave_up_notices(&h), 1, "one notice, not one per try");
        // by hand: the count starts again, so two more empty openings are still reconnected
        open(&h).await;
        assert!(h.status.borrow().camera_gave_up.is_none());
        for _ in 0..2 {
            h.call(Command::SimCameraDrop).await.unwrap();
            until(&h, 20.0, "reconnected", |s| s.camera.is_some()).await;
        }
        assert!(h.status.borrow().camera_gave_up.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_camera_that_gives_pictures_between_its_drops_keeps_being_reconnected() {
        let (h, dir) = engine_remembering_camera("frames");
        open(&h).await;
        for i in 1..=4 {
            until(&h, 20.0, "a picture", has_picture).await;
            h.call(Command::SimCameraDrop).await.unwrap();
            until(&h, 20.0, &format!("reconnected after drop {i}"), |s| s.camera.is_some()).await;
        }
        assert!(h.status.borrow().camera_gave_up.is_none());
        assert_eq!(gave_up_notices(&h), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_sequence_is_not_resumed_into_a_camera_that_was_given_up() {
        let (h, dir) = engine_remembering_camera("gaveupseq");
        open(&h).await;
        start(&h, || bursts("gaveup")).await;
        until(&h, 30.0, "a burst", |s| s.capture.burst.unwrap_or(0) >= 1).await;
        h.call(Command::SimCameraSilent { on: true }).await.unwrap();
        h.call(Command::SimCameraDrop).await.unwrap(); // this camera had pictures: not counted
        assert!(h.status.borrow().capture.resume_pending.is_some());
        for _ in 0..2 {
            until(&h, 20.0, "reconnected", |s| s.camera.is_some()).await;
            h.call(Command::SimCameraDrop).await.unwrap();
        }
        until(&h, 20.0, "reconnected", |s| s.camera.is_some()).await;
        assert!(h.status.borrow().camera_gave_up.is_none());
        h.call(Command::SimCameraDrop).await.unwrap();
        {
            let st = h.status.borrow();
            assert!(st.camera_gave_up.is_some() && st.camera.is_none());
            assert!(st.capture.resume_pending.is_none(), "nothing waits to resume");
            assert!(st.notices.iter().any(|n| n.text.contains("was not started again") && n.text.contains("sent no picture")), "{:?}", st.notices.iter().map(|n| &n.text).collect::<Vec<_>>());
        }
        assert!(plan_on_file(&dir).is_none(), "the plan is forgotten");
        h.call(Command::SimCameraSilent { on: false }).await.unwrap();
        open(&h).await;
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert_eq!(h.status.borrow().capture.state, "idle", "a manual open does not start the sequence again");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The old pause and resume: the same name (no `-resumed`), the numbering carried on after the burst that was cut off.
    #[tokio::test]
    async fn pause_and_resume_keep_the_name_and_the_counter() {
        let (h, dir) = engine_in("pause", |_| {});
        open(&h).await;
        start(&h, || bursts("pausable")).await;
        until(&h, 30.0, "burst 2", |s| s.capture.burst.unwrap_or(0) >= 2).await;
        h.call(Command::CapturePause).await.unwrap();
        let cut = notes(&dir).iter().filter_map(|(_, v)| v["burst"].as_u64()).max().unwrap();
        assert!(plan_on_file(&dir).is_none(), "a pause by the user is not resumed by a restart");
        let t0 = Instant::now();
        while let Err(e) = h.call(Command::CaptureResume).await {
            // the buffer of the burst that was cut off is still being written: the same wait a person has before pressing Resume
            assert!(e.contains("still writing") && t0.elapsed().as_secs() < 20, "{e}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        until(&h, 30.0, "the counter carries on", |s| s.capture.burst == Some(cut as u32 + 1)).await;
        h.call(Command::CaptureStop).await.unwrap();
        until(&h, 20.0, "stopped", |s| s.capture.state == "idle").await;
        let notes = notes(&dir);
        assert!(!notes.iter().any(|(p, _)| p.to_string_lossy().contains("resumed")));
        let after = notes.iter().find(|(_, v)| v["burst"].as_u64() == Some(cut + 1)).unwrap();
        assert_eq!((after.1["resumed_after"].clone(), after.1["name"].clone()), (json!("pause"), json!("pausable")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// How old the mount's position may be for learning the pointing offset: twice the interval it is read at, never under 3 s.
fn pointing_max_age(every_ms: u64) -> Duration {
    Duration::from_millis((2 * every_ms).max(3_000))
}

/// How often the mount is asked where it points, in ms (see `Engine::read_mount_pointing`): an iOptron whose position reads answer quickly is asked
/// every second while the pad moves it, every 2 s while it slews and every 10 s at rest; one that is slow to answer every 5 s and 30 s; any other mount every 2 s while it slews and 5 s otherwise.
fn pointing_every_ms(ioptron: bool, pad: bool, slewing: bool, slow_reply: bool) -> u64 {
    if !ioptron {
        return if slewing { 2_000 } else { 5_000 };
    }
    match (pad, slewing, slow_reply) {
        (true, _, false) => 1_000,
        (true, _, true) => 5_000,
        (false, true, false) => 2_000,
        (false, true, true) => 5_000,
        (false, false, false) => 10_000,
        (false, false, true) => 30_000,
    }
}

#[cfg(test)]
mod pointing_rate_tests {
    use super::{pointing_every_ms, pointing_max_age};
    use std::time::Duration;

    #[test]
    fn the_age_a_position_may_have_follows_the_interval_it_is_read_at() {
        // a mount read every 5 s (a Sky-Watcher, any non-iOptron at rest): a reading up to 10 s old is a reading, not a refusal half the time
        let every = pointing_every_ms(false, false, false, false);
        assert_eq!(every, 5_000);
        assert_eq!(pointing_max_age(every), Duration::from_secs(10));
        // never under 3 s, also for a mount read every second or every 2 s
        assert_eq!(pointing_max_age(pointing_every_ms(true, true, false, false)), Duration::from_secs(3));
        assert_eq!(pointing_max_age(2_000), Duration::from_secs(4));
        // an iOptron at rest (10 s) and a slow one (30 s)
        assert_eq!(pointing_max_age(pointing_every_ms(true, false, false, false)), Duration::from_secs(20));
        assert_eq!(pointing_max_age(pointing_every_ms(true, false, false, true)), Duration::from_secs(60));
    }

    #[test]
    fn an_ioptron_that_answers_fast_is_asked_every_second_while_the_pad_moves_it_and_a_slow_one_is_spared() {
        assert_eq!(pointing_every_ms(true, true, false, false), 1_000, "pad held, fast mount");
        assert_eq!(pointing_every_ms(true, true, false, true), 5_000, "pad held, slow replies");
        assert_eq!(pointing_every_ms(true, false, true, false), 2_000, "slewing");
        assert_eq!(pointing_every_ms(true, false, false, false), 10_000, "at rest, fast");
        assert_eq!(pointing_every_ms(true, false, false, true), 30_000, "at rest, slow: the old rule");
        // other mounts keep their old rates, whatever the pad does
        assert_eq!(pointing_every_ms(false, true, false, false), 5_000);
        assert_eq!(pointing_every_ms(false, false, true, false), 2_000);
    }
}

#[cfg(test)]
mod resume_record_tests {
    use super::*;

    #[test]
    fn a_fresh_record_comes_back_an_old_or_odd_one_does_not() {
        let j = resume_to_json("sun_disc", Some(1228.5), Some(true), 1_000_000);
        let r = resume_from_json(&j, 1_000_300, Instant::now()).expect("five minutes old");
        assert_eq!((r.mode, r.radius, r.guide), ("sun_disc", Some(1228.5), Some(true)));
        // not guiding when the record said so
        assert_eq!(resume_from_json(&resume_to_json("planet", None, None, 1_000_000), 1_000_010, Instant::now()).unwrap().guide, None);
        // a quarter of an hour: too old (a session from before), an anchor and an unknown mode: nothing to put back by itself
        assert!(resume_from_json(&j, 1_000_901, Instant::now()).is_none());
        assert!(resume_from_json(&resume_to_json("anchor", None, None, 1_000_000), 1_000_010, Instant::now()).is_none());
        assert!(resume_from_json(&resume_to_json("whatever", None, None, 1_000_000), 1_000_010, Instant::now()).is_none());
        assert!(resume_from_json(&serde_json::Value::Null, 1_000_010, Instant::now()).is_none());
        assert!(resume_from_json(&json!({ "mode": "limb" }), 1_000_010, Instant::now()).is_none(), "no time: not trusted");
    }
}

#[cfg(test)]
mod power_tests {
    use super::*;

    fn engine(name: &str) -> (Handle, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("skyctl-power-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
        (h, dir)
    }

    async fn until<F: Fn(&Status) -> bool>(h: &Handle, secs: f64, what: &str, f: F) {
        let t0 = Instant::now();
        while t0.elapsed().as_secs_f64() < secs * test_slack() {
            if f(&h.status.borrow()) { return; }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("{what}: not within {secs} s");
    }

    /// The simulated camera open and a recording that runs for a long time (it is stopped by the test or by the rule).
    async fn recording(h: &Handle) {
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        let t0 = Instant::now();
        loop {
            match h.call(Command::CaptureBursts { name: Some("power".into()), frames: Some(100_000), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: None, home_when_done: false, filter: None }).await {
                Ok(_) => return,
                Err(e) if e.contains("no frame received yet") && t0.elapsed().as_secs() < 15 => tokio::time::sleep(Duration::from_millis(200)).await,
                Err(e) => panic!("starting the recording: {e}"),
            }
        }
    }

    async fn battery(h: &Handle, percent: f64, charging: bool, on_ac: bool) {
        h.call(Command::SimPower { battery_percent: Some(percent), charging, on_ac, undervoltage: false, input_v: None, can_sleep: true, has_lid: true, clear: false }).await.unwrap();
    }

    fn notices(h: &Handle) -> String { h.status.borrow().notices.iter().map(|n| n.text.clone()).collect::<Vec<_>>().join(" | ") }

    #[tokio::test]
    async fn a_nearly_empty_battery_stops_and_flushes_a_recording_but_only_while_it_discharges() {
        let (h, dir) = engine("battery");
        recording(&h).await;
        until(&h, 20.0, "the recording runs", |s| s.capture.state != "idle").await;
        // on the mains, at 3 percent, however many readings: nothing happens
        for _ in 0..5 { battery(&h, 3.0, true, true).await; }
        // a computer that reports 3 percent but is plugged in and not "charging" (a full-power adapter): still the mains
        for _ in 0..5 { battery(&h, 3.0, false, true).await; }
        assert_ne!(h.status.borrow().capture.state, "idle", "the mains protects the recording");
        // discharging above the level: nothing
        for _ in 0..5 { battery(&h, 40.0, false, false).await; }
        assert_ne!(h.status.borrow().capture.state, "idle");
        let warnings = notices(&h);
        assert!(!warnings.contains("flushed"), "{warnings}");
        // discharging at 4 percent: two readings are not enough, the third stops it
        battery(&h, 4.0, false, false).await;
        battery(&h, 4.0, false, false).await;
        assert_ne!(h.status.borrow().capture.state, "idle", "two readings are not enough");
        battery(&h, 4.0, false, false).await;
        until(&h, 20.0, "the recording is stopped", |s| s.capture.state == "idle").await;
        assert!(notices(&h).contains("stopped and flushed"), "{}", notices(&h));
        assert_eq!(h.status.borrow().power.low_battery_action, Some("stopped"));
        // plugged in again: the state clears, and a new fall can stop a new recording
        battery(&h, 4.0, true, true).await;
        assert_eq!(h.status.borrow().power.low_battery_action, None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn the_low_battery_stop_can_be_switched_off_and_a_scheduled_power_off_is_cancelled_when_power_returns() {
        let (h, dir) = engine("battery-off");
        recording(&h).await;
        until(&h, 20.0, "the recording runs", |s| s.capture.state != "idle").await;
        h.call(Command::SetPowerSettings { patch: json!({ "low_battery_stop": false }) }).await.unwrap();
        for _ in 0..6 { battery(&h, 2.0, false, false).await; }
        assert_ne!(h.status.borrow().capture.state, "idle", "switched off: the recording goes on");
        // switched on with a power-off: the stop, then the power-off is scheduled (20 s), and power coming back cancels it
        h.call(Command::SetPowerSettings { patch: json!({ "low_battery_stop": true, "low_battery_poweroff": true }) }).await.unwrap();
        for _ in 0..3 { battery(&h, 2.0, false, false).await; }
        until(&h, 20.0, "stopped", |s| s.capture.state == "idle").await;
        assert_eq!(h.status.borrow().power.low_battery_action, Some("poweroff"));
        assert!(notices(&h).contains("powers off in 20 seconds"));
        let before = POWER_OFF_CALLS.load(std::sync::atomic::Ordering::SeqCst);
        battery(&h, 2.0, true, true).await;
        assert_eq!(h.status.borrow().power.low_battery_action, None);
        assert!(notices(&h).contains("will not be powered off"), "{}", notices(&h));
        assert_eq!(POWER_OFF_CALLS.load(std::sync::atomic::Ordering::SeqCst), before, "nothing was powered off");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn the_battery_is_warned_about_at_15_and_10_percent_once_each() {
        let (h, dir) = engine("battery-warn");
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        battery(&h, 30.0, false, false).await;
        assert!(!notices(&h).contains("The battery is at"));
        battery(&h, 15.0, false, false).await;
        battery(&h, 14.0, false, false).await;
        let n = h.status.borrow().notices.iter().filter(|n| n.text.contains("The battery is at 15%")).count();
        assert_eq!(n, 1, "once: {}", notices(&h));
        battery(&h, 10.0, false, false).await;
        assert!(notices(&h).contains("The battery is at 10%"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn an_under_voltage_is_said_once_per_episode_counted_and_can_stop_a_recording_when_asked() {
        let (h, dir) = engine("undervoltage");
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        let uv = |on: bool, v: Option<f64>| Command::SimPower { battery_percent: None, charging: false, on_ac: false, undervoltage: on, input_v: v, can_sleep: false, has_lid: false, clear: false };
        h.call(uv(true, Some(4.5))).await.unwrap();
        h.call(uv(true, Some(4.4))).await.unwrap();
        let p = h.status.borrow().power.clone();
        assert_eq!(p.undervoltage_events, 1, "one episode");
        assert_eq!(p.lowest_input_v, Some(4.4));
        assert!(p.pi.as_ref().is_some_and(|x| x.undervoltage_now));
        assert_eq!(h.status.borrow().notices.iter().filter(|n| n.text.contains("too weak")).count(), 1, "said once");
        h.call(uv(false, Some(5.1))).await.unwrap();
        h.call(uv(true, Some(4.6))).await.unwrap();
        assert_eq!(h.status.borrow().power.undervoltage_events, 2, "a new episode");
        h.call(uv(false, None)).await.unwrap();
        // the stop is off by default: a recording is not touched by an under-voltage
        recording(&h).await;
        until(&h, 20.0, "the recording runs", |s| s.capture.state != "idle").await;
        h.call(uv(true, None)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(1500)).await;
        h.call(uv(true, None)).await.unwrap();
        assert_ne!(h.status.borrow().capture.state, "idle", "by default only a warning");
        // asked for: after a second of continuous under-voltage the recording is stopped and flushed
        h.call(Command::SetPowerSettings { patch: json!({ "undervoltage_stop_s": 1.0 }) }).await.unwrap();
        h.call(uv(false, None)).await.unwrap();
        h.call(uv(true, None)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(1300)).await;
        h.call(uv(true, None)).await.unwrap();
        until(&h, 20.0, "stopped by the under-voltage", |s| s.capture.state == "idle").await;
        assert!(notices(&h).contains("as you asked"), "{}", notices(&h));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn the_computer_is_kept_awake_where_it_can_sleep_and_by_the_chosen_mode() {
        let (h, dir) = engine("awake");
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        let hw = |can_sleep: bool, lid: bool| Command::SimPower { battery_percent: None, charging: false, on_ac: false, undervoltage: false, input_v: None, can_sleep, has_lid: lid, clear: false };
        // the default mode: only while something is busy
        h.call(hw(true, true)).await.unwrap();
        assert!(!h.status.borrow().power.awake_held, "idle: not held");
        recording(&h).await;
        until(&h, 20.0, "the recording runs", |s| s.capture.state != "idle").await;
        h.call(hw(true, true)).await.unwrap();
        assert!(h.status.borrow().power.awake_held, "recording on a machine that can sleep: held");
        // a Raspberry Pi: nothing could sleep, nothing is held, whatever the mode
        h.call(Command::SetPowerSettings { patch: json!({ "keep_awake": "always" }) }).await.unwrap();
        h.call(hw(false, false)).await.unwrap();
        assert!(!h.status.borrow().power.awake_held, "nothing to prevent");
        h.call(Command::CaptureStop).await.unwrap();
        // always: held even idle; never: released
        h.call(hw(true, false)).await.unwrap();
        assert!(h.status.borrow().power.awake_held, "always, on a machine without a lid that can sleep");
        h.call(Command::SetPowerSettings { patch: json!({ "keep_awake": "never" }) }).await.unwrap();
        assert!(!h.status.borrow().power.awake_held);
        // refusals
        assert!(h.call(Command::SetPowerSettings { patch: json!({ "keep_awake": "sometimes" }) }).await.is_err());
        assert!(h.call(Command::SetPowerSettings { patch: json!({ "nonsense": 1 }) }).await.unwrap_err().contains("not a power setting"));
        assert!(h.call(Command::SetPowerSettings { patch: json!({ "low_battery_percent": 0 }) }).await.is_err());
        // the hook is for the simulated camera only (the capture must have finished flushing before the camera closes)
        until(&h, 30.0, "the capture is idle", |s| s.capture.state == "idle").await;
        h.call(Command::CloseCamera).await.unwrap();
        assert!(h.call(hw(true, true)).await.unwrap_err().contains("simulated camera"));
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod calibration_return_tests {
    use super::*;
    use skyctl_core::sim::SimSky;

    fn jsonl_files(dir: &std::path::Path, want: &dyn Fn(&str) -> bool) -> Vec<PathBuf> {
        fn find(d: &std::path::Path, want: &dyn Fn(&str) -> bool, out: &mut Vec<PathBuf>) {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() { find(&p, want, out) } else if p.file_name().is_some_and(|n| want(&n.to_string_lossy())) { out.push(p) }
            }
        }
        let mut files = Vec::new();
        find(dir, want, &mut files);
        files
    }

    fn lines_of(files: Vec<PathBuf>) -> Vec<Value> {
        files.iter().filter_map(|f| std::fs::read_to_string(f).ok()).flat_map(|t| t.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).collect::<Vec<_>>()).collect()
    }

    fn events_named(dir: &std::path::Path, name: &str) -> Vec<Value> {
        lines_of(jsonl_files(dir, &|n| n == "events.jsonl")).into_iter().filter(|v| v["event"] == name).collect()
    }

    fn session_lines(dir: &std::path::Path) -> Vec<Value> {
        lines_of(jsonl_files(dir, &|n| n.starts_with("session_") && n.ends_with(".jsonl")))
    }

    async fn until<F: Fn(&Status) -> bool>(h: &Handle, secs: f64, what: &str, f: F) {
        let t0 = Instant::now();
        while t0.elapsed().as_secs_f64() < secs * test_slack() {
            if f(&h.status.borrow()) { return; }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("{what}: not within {secs} s");
    }

    /// #434: a calibration whose target disappears (cloud over a planet) ends after a bounded time with a plain message and a
    /// `calibration_failed` event, instead of waiting for ever; the mount is stopped and the message says the target was not back.
    #[tokio::test]
    async fn a_calibration_that_loses_its_target_ends_after_a_bounded_time_with_a_message() {
        let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
        let dir = std::env::temp_dir().join(format!("skyctl-callost-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
        let sky = SimSky::new();
        let (h, _jh) = spawn_with_sky(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()), sky.clone());
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        h.call(Command::SetProfile { id: "sun_ha".into() }).await.unwrap();
        h.call(Command::SetOptics { focal_length_mm: Some(242.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await.unwrap();
        h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
        h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
        until(&h, 15.0, "the Sun is found", |s| s.sun.is_some()).await;
        h.call(Command::StartTracking { mode: "limb".into(), x: None, y: None, radius: None }).await.unwrap();
        until(&h, 15.0, "the tracker runs", |s| s.tracking.as_ref().is_some_and(|t| !t.lost)).await;
        h.call(Command::Calibrate).await.unwrap();
        until(&h, 10.0, "the calibration runs", |s| s.guiding.state == "calibrating").await;
        tokio::time::sleep(Duration::from_secs(3)).await;
        h.call(Command::SetControl { id: "sim_scene".into(), value: 1.0 }).await.unwrap(); // the target is gone for good
        let lost_at = Instant::now();
        until(&h, 60.0, "the calibration ends", |s| s.guiding.state == "off").await;
        let waited = lost_at.elapsed().as_secs_f64();
        assert!(waited < 45.0, "the calibration waited {waited:.0} s without its target");
        let failed = events_named(&dir, "calibration_failed");
        assert_eq!(failed.len(), 1, "calibration_failed: {failed:?}");
        let why = failed[0]["detail"]["why"].as_str().unwrap_or("");
        assert!(why.contains("lost") && why.contains("not back"), "{why}");
        assert_eq!(failed[0]["detail"]["kept_calibration"], json!(false));
        let notes: String = h.status.borrow().notices.iter().map(|n| n.text.clone()).collect::<Vec<_>>().join(" | ");
        assert!(notes.contains("lost"), "{notes}");
        assert!(h.status.borrow().guiding.calibration.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #434: what counts as lost. A blink (a few seconds between measurements, even a few of them in a row) is ridden out; a calibration
    /// that has been fed nothing for `CAL_LOST_LIMIT` is over, however the loss came about (a tracker that fails, one that is held, a model
    /// that only predicts), and the limit is measured from the last measurement, not from a loss that may begin again and again.
    #[test]
    fn a_calibration_is_lost_only_after_the_limit_without_a_measurement() {
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        assert!(!calibration_blind(t0, at(5)), "a blink of 5 s");
        assert!(!calibration_blind(at(20), at(40)), "a measurement at 20 s restarts the count");
        // a flickering target: found for a frame every 10 s never adds up
        let mut fed = t0;
        for s in (10..200).step_by(10) {
            assert!(!calibration_blind(fed, at(s)), "flicker at {s} s");
            fed = at(s);
        }
        assert!(!calibration_blind(t0, t0 + CAL_LOST_LIMIT - Duration::from_millis(1)));
        assert!(calibration_blind(t0, t0 + CAL_LOST_LIMIT));
    }

    /// #437: setting the same rate again, or switching tracking on again with it, refreshes the time of the app's own record of the rate.
    #[tokio::test]
    async fn setting_the_same_rate_again_refreshes_the_time_of_the_rate_record() {
        let dir = std::env::temp_dir().join(format!("skyctl-rate-refresh-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = dir.join("cfg.json");
        let storage = Arc::new(Storage::load(cfg.clone(), dir.join("data")));
        let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
        h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
        until(&h, 10.0, "the mount", |s| s.mount.is_some()).await;
        let record_at = || crate::config::read(&cfg).get("mount_rates").and_then(|m| m.get("Simulated mount")).and_then(|r| r.get("at")).and_then(|a| a.as_i64());
        h.call(Command::MountTracking { enabled: None, rate: Some(TrackingRate::Lunar) }).await.unwrap();
        until(&h, 10.0, "the rate is recorded", |_| record_at().is_some()).await;
        let old = chrono::Utc::now().timestamp() - 3000;
        let _ = crate::config::set(&cfg, "mount_rates", json!({ "Simulated mount": { "rate": TrackingRate::Lunar, "at": old } }));
        h.call(Command::MountTracking { enabled: None, rate: Some(TrackingRate::Lunar) }).await.unwrap(); // the same rate again
        until(&h, 10.0, "the time of the record moves on", |_| record_at().is_some_and(|a| a > old + 2000)).await;
        // and tracking switched on again with it, after a stop
        h.call(Command::MountTracking { enabled: Some(false), rate: None }).await.unwrap();
        let old2 = chrono::Utc::now().timestamp() - 3000;
        let _ = crate::config::set(&cfg, "mount_rates", json!({ "Simulated mount": { "rate": TrackingRate::Lunar, "at": old2 } }));
        h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
        until(&h, 10.0, "the time moves on again", |_| record_at().is_some_and(|a| a > old2 + 2000)).await;
    }

    /// Every `event(...)` goes through the journal (ADR 0054): the engine's event is in the ring with a seq, the same line on the disk carries the
    /// same seq and the epoch, the status says where the journal ends, and a client that was at the seq before gets that one event and no other.
    #[tokio::test]
    async fn an_engine_event_is_journalled_with_its_seq_and_the_disk_line_carries_it() {
        let dir = std::env::temp_dir().join(format!("skyctl-journal-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
        // the box id is random, made once and kept in the settings file (never a serial number)
        assert!(h.journal.box_id().starts_with("b_"));
        assert_eq!(crate::config::read(&dir.join("cfg.json")).get("box_id").and_then(|v| v.as_str()), Some(h.journal.box_id()));
        let before = h.journal.head();
        h.call(Command::SetGuideParams { window_s: 10.0, deadband_px: 2.0, gain: 0.5, speed: 0.5, fast_speed: 0.9, fast_above_px: 20.0, pause_while_recording: Some(true) }).await.unwrap();
        let page = h.journal.since(before, 100);
        let mine: Vec<_> = page.events.iter().filter(|e| e["event"] == "guide_params_set").collect();
        assert_eq!(mine.len(), 1, "exactly the event that happened since the client's position: {:?}", page.events);
        assert!(page.gap.is_none());
        let seq = mine[0]["seq"].as_u64().unwrap();
        let mut s = Status::default();
        h.mark_stall(&mut s);
        assert!(s.event_head >= seq && s.epoch == h.journal.epoch() && s.server_time_unix_ms > 0);
        // the long memory: the disk line is the same event, with the same seq and epoch
        let t0 = Instant::now();
        loop {
            let disk = events_named(&dir, "guide_params_set");
            if let Some(l) = disk.first() {
                assert_eq!(l["seq"].as_u64(), Some(seq));
                assert_eq!(l["epoch"], h.journal.epoch());
                assert!(l.get("exposure_us").is_some() && l.get("mount_tracking").is_some(), "the disk format is as before, with seq and epoch added");
                break;
            }
            assert!(t0.elapsed() < Duration::from_secs(10), "the event reached the disk");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The calibration through the real engine on the simulators: it moves out on both axes, brings the target back with equal and opposite
    /// pulses, says so in the event log, and the mount is stopped at the end. While a recording runs the session log keeps writing the
    /// tracker's position (the Saturn session of 2026-12-07 had none after 02:43).
    #[tokio::test]
    async fn the_calibration_returns_the_target_and_the_session_log_survives_a_recording() {
        let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
        let dir = std::env::temp_dir().join(format!("skyctl-calret-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
        let sky = SimSky::new();
        let (h, _jh) = spawn_with_sky(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()), sky.clone());
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        h.call(Command::SetProfile { id: "sun_ha".into() }).await.unwrap();
        h.call(Command::SetOptics { focal_length_mm: Some(242.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await.unwrap();
        h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
        h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
        until(&h, 15.0, "the Sun is found", |s| s.sun.is_some()).await;
        h.call(Command::StartTracking { mode: "limb".into(), x: None, y: None, radius: None }).await.unwrap();
        until(&h, 15.0, "the tracker runs", |s| s.tracking.as_ref().is_some_and(|t| !t.lost)).await;
        h.call(Command::SetSessionLog { enabled: true, frame_every_s: None }).await.unwrap();
        let before = sky.offset();
        h.call(Command::Calibrate).await.unwrap();
        until(&h, 120.0, "calibration finishes", |s| s.guiding.state == "off" && s.guiding.calibration.is_some()).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        let after = sky.offset();
        let moved_back = ((after.x - before.x).powi(2) + (after.y - before.y).powi(2)).sqrt();
        assert!(moved_back < 25.0, "the simulated Sun ended {moved_back:.1} px from where the calibration began");
        let returning = events_named(&dir, "calibration_returning");
        let done = events_named(&dir, "calibration_done");
        assert_eq!(returning.len(), 1, "calibration_returning");
        assert_eq!(done.len(), 1, "calibration_done");
        assert_eq!(done[0]["detail"]["returned"], json!(true), "{}", done[0]);
        assert!(done[0]["detail"]["moved_px"][0].as_f64().unwrap() > 5.0);
        // the residual needs three pictures in the settling window: a slow machine may not have them, and then it is null (not measured), not wrong
        if let Some(r) = done[0]["detail"]["residual_px"].as_f64() { assert!(r < 25.0, "the target came back to within {r:.1} px"); }
        assert!(h.status.borrow().error.is_none(), "{:?}", h.status.borrow().error);

        // a recording runs: the session log still gets its line a second, with the tracker's position
        let n0 = session_lines(&dir).len();
        h.call(Command::CaptureBursts { name: Some("slog".into()), frames: Some(100_000), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, filter: None }).await.unwrap();
        // the log gets a line a second (the file is flushed every few lines): wait for three lines of the recording instead of timing six seconds
        let t_rec = Instant::now();
        loop {
            let during = session_lines(&dir).iter().skip(n0).filter(|l| l["capture"] != json!("idle")).count();
            if during >= 3 || t_rec.elapsed().as_secs_f64() > 60.0 * test_slack() { break; }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        assert_ne!(h.status.borrow().capture.state, "idle");
        h.call(Command::SetSessionLog { enabled: false, frame_every_s: None }).await.unwrap(); // flushes
        let lines = session_lines(&dir);
        h.call(Command::CaptureStop).await.unwrap();
        let during: Vec<&Value> = lines.iter().skip(n0).filter(|l| l["capture"] != json!("idle")).collect();
        assert!(during.len() >= 3, "{} session lines during the recording", during.len());
        assert!(during.iter().all(|l| l["tracker"]["x"].as_f64().is_some()), "the tracker's position is missing in a line");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// "Pause corrections while recording" through the real engine on the simulators: with it on, no guide pulse starts while a burst is
    /// being captured, the corrections come in the gaps, and the session log says which is which (`capturing`, `burst`). The status
    /// counts both. Setting it persists, and the API field is optional (an older client keeps the setting).
    #[tokio::test]
    async fn pausing_corrections_while_recording_sends_them_between_bursts_and_the_session_log_says_so() {
        let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
        let dir = std::env::temp_dir().join(format!("skyctl-pause-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
        let sky = SimSky::new();
        let (h, _jh) = spawn_with_sky(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()), sky.clone());
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        h.call(Command::SetProfile { id: "sun_ha".into() }).await.unwrap();
        h.call(Command::SetOptics { focal_length_mm: Some(242.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await.unwrap();
        h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
        h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
        until(&h, 15.0, "the Sun is found", |s| s.sun.is_some()).await;
        h.call(Command::StartTracking { mode: "limb".into(), x: None, y: None, radius: None }).await.unwrap();
        until(&h, 15.0, "the tracker runs", |s| s.tracking.as_ref().is_some_and(|t| !t.lost)).await;
        h.call(Command::Calibrate).await.unwrap();
        until(&h, 120.0, "calibration finishes", |s| s.guiding.state == "off" && s.guiding.calibration.is_some()).await;
        let gp = h.status.borrow().guide_params.clone();
        assert!(!gp.pause_while_recording, "off by default");
        let set = |pause: Option<bool>| Command::SetGuideParams { window_s: gp.window_s, deadband_px: gp.deadband_px, gain: gp.gain, speed: gp.speed, fast_speed: gp.fast_speed, fast_above_px: gp.fast_above_px, pause_while_recording: pause };
        h.call(set(Some(true))).await.unwrap();
        assert!(h.status.borrow().guide_params.pause_while_recording);
        h.call(set(None)).await.unwrap(); // a client that does not know the field leaves it alone
        assert!(h.status.borrow().guide_params.pause_while_recording);
        assert!(std::fs::read_to_string(dir.join("cfg.json")).unwrap().contains("\"pause_while_recording\": true"));
        h.call(Command::SetSessionLog { enabled: true, frame_every_s: None }).await.unwrap();
        h.call(Command::StartGuiding { center: false }).await.unwrap();
        // a push off the target now and then makes the guider work; bursts of 3 s every 12 s
        h.call(Command::CaptureBursts { name: Some("pause".into()), frames: None, seconds: Some(3.0), interval_s: Some(12.0), bursts: None, format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, filter: None }).await.unwrap();
        // push the Sun 25 px off the target every 6 s (at any moment of a burst or a gap) until a correction has been sent between bursts
        let t0 = Instant::now();
        let mut n = 0u32;
        while h.status.borrow().guiding.pulses_between < 1 || n < 4 {
            assert!(t0.elapsed().as_secs_f64() < 240.0 * test_slack(), "no correction was sent between bursts within {:.0} s", 240.0 * test_slack());
            sky.nudge(Vec2::new(if n % 2 == 0 { 25.0 } else { -25.0 }, 0.0));
            n += 1;
            tokio::time::sleep(Duration::from_secs(6)).await;
        }
        let st = h.status.borrow().guiding.clone();
        h.call(Command::SetSessionLog { enabled: false, frame_every_s: None }).await.unwrap(); // flushes
        h.call(Command::CaptureStop).await.unwrap();
        let pulses: Vec<Value> = session_lines(&dir).iter().flat_map(|l| l["pulses"].as_array().cloned().unwrap_or_default()).collect();
        assert!(pulses.iter().all(|p| p["capturing"].is_boolean()), "every pulse says whether frames were captured: {pulses:?}");
        let started: Vec<&Value> = pulses.iter().filter(|p| p["p"].as_f64() != Some(0.0) || p["s"].as_f64() != Some(0.0)).collect();
        assert!(!started.is_empty(), "the guider sent no pulse in 75 s: {pulses:?}");
        assert!(started.iter().all(|p| p["capturing"] == json!(false)), "a pulse started while a burst was captured: {started:?}");
        assert!(started.iter().all(|p| p["burst"].as_u64().is_some()), "the burst number is logged");
        assert_eq!(st.pulses_capturing, 0, "counts {} {} {} {}", st.pulses_capturing, st.pulses_between, st.pulses_held, st.pulses_forced);
        assert!(st.pulses_between >= 1 && st.pulses_forced == 0, "counts {} {} {} {}", st.pulses_capturing, st.pulses_between, st.pulses_held, st.pulses_forced);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod calibration_load_and_stop_tests {
    use super::*;

    fn engine(name: &str) -> (Handle, PathBuf) {
        let dir = std::env::temp_dir().join(format!("skyctl-calload-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        (spawn_in(&dir), dir)
    }

    fn spawn_in(dir: &std::path::Path) -> Handle {
        let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
        spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default())).0
    }

    async fn until<F: Fn(&Status) -> bool>(h: &Handle, secs: f64, what: &str, f: F) {
        let t0 = Instant::now();
        while t0.elapsed().as_secs_f64() < secs * test_slack() {
            if f(&h.status.borrow()) { return; }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("{what}: not within {secs} s");
    }

    fn write_master(dir: &std::path::Path, rel: &str) {
        let path = dir.join("data").join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let m = Frame::new(4, 4, skyctl_core::PixelFormat::Mono16, vec![0x10; 32]);
        write_png(&path, &m).unwrap();
    }

    fn saved_dark(rel: &str) -> String {
        json!({ "calibration": { "simulator/sim0": { "dark": { "master": rel, "enabled": true, "exposure_us": 1000.0, "gain": 1.0 } } } }).to_string()
    }

    fn fresh_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("skyctl-calload-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 2026-12-08: the drive was away when the camera was reopened, the saved dark failed to load and nothing tried again.
    #[tokio::test]
    async fn a_saved_master_that_cannot_be_read_is_loaded_when_the_drive_is_back() {
        let dir = fresh_dir("pending");
        let rel = "calibration/darks/test_master.png";
        std::fs::write(dir.join("cfg.json"), saved_dark(rel)).unwrap();
        let h = spawn_in(&dir);
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        // a file that is not there (a new drive) is a calm state on the line, not a warning
        until(&h, 5.0, "not on this drive", |s| s.darks.not_on_drive).await;
        let s = h.status.borrow().clone();
        assert!(!s.darks.available);
        assert!(s.darks.load_error.is_some(), "the readout says why");
        assert!(!s.notices.iter().any(|n| n.level == "warning"), "no warning for a master that is simply not on this drive");

        // the drive comes back: the dark is loaded by itself and the owner is told
        write_master(&dir, rel);
        until(&h, 20.0, "the dark loads", |s| s.darks.available).await;
        until(&h, 5.0, "the info notice", |s| s.notices.iter().any(|n| n.level == "info" && n.text.contains("Your dark was loaded"))).await;
        let s = h.status.borrow().clone();
        assert_eq!(s.darks.name.as_deref(), Some(rel));
        assert!(s.darks.load_error.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A file that is there and cannot be read is a real problem: it still warns (and is not "not on this drive").
    #[tokio::test]
    async fn a_saved_master_that_is_there_but_unreadable_still_warns() {
        let dir = fresh_dir("corrupt");
        let rel = "calibration/darks/bad_master.png";
        std::fs::write(dir.join("cfg.json"), saved_dark(rel)).unwrap();
        let path = dir.join("data").join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"not a picture").unwrap();
        let h = spawn_in(&dir);
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        until(&h, 5.0, "the warning", |s| s.notices.iter().any(|n| n.level == "warning" && n.text.contains("Your dark could not be loaded"))).await;
        assert!(!h.status.borrow().darks.not_on_drive);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A live master is not thrown away because reloading the saved one failed (the camera was reopened, or the binning changed).
    #[tokio::test]
    async fn a_live_master_survives_a_failed_reload_of_the_same_camera() {
        let dir = fresh_dir("live");
        let rel = "calibration/darks/live_master.png";
        write_master(&dir, rel);
        std::fs::write(dir.join("cfg.json"), saved_dark(rel)).unwrap();
        let h = spawn_in(&dir);
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        assert!(h.status.borrow().darks.available, "loaded at open");
        // the drive goes away, the camera is reopened
        std::fs::remove_file(dir.join("data").join(rel)).unwrap();
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        let s = h.status.borrow().clone();
        assert!(s.darks.available, "the live dark is kept");
        assert!(s.darks.load_error.is_none(), "nothing is missing: the live master is the saved one");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Stop with nothing capturing, writing or stacking is still an error; while the buffer drains it is accepted, nothing is lost.
    #[tokio::test]
    async fn stop_works_while_the_buffer_drains_and_answers_when_idle() {
        let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
        let (h, dir) = engine("stop");
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        assert!(h.call(Command::CaptureStop).await.unwrap_err().contains("nothing is being captured"));
        let t0 = Instant::now();
        loop {
            match h.call(Command::CaptureBursts { name: Some("stopdrain".into()), frames: Some(100_000), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: None, home_when_done: false, filter: None }).await {
                Ok(_) => break,
                Err(e) if e.contains("no frame received yet") && t0.elapsed().as_secs() < 15 => tokio::time::sleep(Duration::from_millis(200)).await,
                Err(e) => panic!("{e}"),
            }
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
        h.call(Command::CaptureStop).await.unwrap();
        // a second Stop is accepted while the buffer is still being written, and refused cleanly once everything is saved
        match h.call(Command::CaptureStop).await {
            Ok(v) => assert_eq!(v["waiting"], true),
            Err(e) => assert!(e.contains("nothing is being captured"), "{e}"),
        }
        until(&h, 20.0, "saved", |s| s.capture.state == "idle" && s.capture.stopping.is_none()).await;
        let sers: Vec<_> = walk(&dir.join("data")).into_iter().filter(|p| p.extension().is_some_and(|e| e == "ser")).collect();
        assert!(!sers.is_empty() && sers.iter().all(|p| std::fs::metadata(p).map_or(0, |m| m.len()) > 178), "the recording is on disk");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Issue #289: a dark at the flat's own exposure, linked to the flat, found for it, not made the live dark, and the imaging exposure restored.
    #[tokio::test]
    async fn flat_darks_are_taken_at_the_flats_exposure_linked_to_it_and_found_for_the_live_flat() {
        let (h, dir) = engine("flatdark");
        std::fs::create_dir_all(dir.join("data")).unwrap();
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        until(&h, 15.0, "a frame", |s| s.camera.as_ref().is_some_and(|c| c.width > 0)).await;
        h.call(Command::StopTracking).await.unwrap();
        h.call(Command::SetControl { id: "sim_scene".into(), value: 1.0 }).await.unwrap(); // the simulator's flat field
        h.call(Command::SetControl { id: CTRL_EXPOSURE_US.into(), value: 300.0 }).await.unwrap();
        let t0 = Instant::now();
        loop {
            match h.call(Command::CaptureFlats { name: None, frames: 3, level: Some(0.5) }).await {
                Ok(_) => break,
                Err(e) if e.contains("no frame received yet") && t0.elapsed().as_secs() < 15 => tokio::time::sleep(Duration::from_millis(200)).await,
                Err(e) => panic!("{e}"),
            }
        }
        until(&h, 60.0, "the flats", |s| s.capture.state == "idle" && s.flats.available).await;
        let imaging = h.status.borrow().camera.as_ref().unwrap().controls.iter().find(|c| c.id == CTRL_EXPOSURE_US).unwrap().value;
        let s = h.status.borrow().clone();
        assert!(s.flats.flat_dark.is_none(), "a flat without a flat dark says so");
        let flat_png = s.flats.name.clone().unwrap();
        // the note: the key carries the restored imaging exposure, the details the one the flat used
        let flat_note: Value = serde_json::from_slice(&std::fs::read(dir.join("data").join(flat_png.replace("_master.png", ".json"))).unwrap()).unwrap();
        let used = flat_note["details"]["exposure_us"].as_f64().unwrap();
        assert_eq!(flat_note["calibration_key"]["exposure_us"].as_f64().unwrap(), imaging);

        assert!(h.call(Command::CaptureFlatDarks { flat: Some("calibration/none/flats/x.ser".into()), frames: 2 }).await.unwrap_err().contains("not a flat"));
        h.call(Command::CaptureFlatDarks { flat: None, frames: 2 }).await.unwrap();
        until(&h, 60.0, "the flat darks", |s| s.capture.state == "idle" && s.flats.flat_dark.is_some()).await;
        let s = h.status.borrow().clone();
        assert!(!s.darks.available, "a flat dark does not become the live dark");
        let now = s.camera.as_ref().unwrap().controls.iter().find(|c| c.id == CTRL_EXPOSURE_US).unwrap().value;
        assert_eq!(now, imaging, "the imaging exposure is put back");
        let dark_png = s.flats.flat_dark.clone().unwrap();
        let dark_note: Value = serde_json::from_slice(&std::fs::read(dir.join("data").join(dark_png.replace("_master.png", ".json"))).unwrap()).unwrap();
        // the flat is named by its library file, which is its master now that the frames are not kept (ADR 0033)
        assert_eq!(dark_note["details"]["flat_for"], json!(flat_png.replace("_master.png", "_master.fits")));
        assert_eq!(dark_note["calibration_key"]["exposure_us"].as_f64().unwrap(), used, "its key is the flat's own exposure, so it is an ordinary dark of those settings");
        assert!(dark_png.contains("/darks/"), "{dark_png}");
        // the library lists the match beside the flat
        let lib = h.call(Command::CalibrationLibrary).await.unwrap();
        let flat = lib["files"].as_array().unwrap().iter().find(|f| f["kind"] == "flat").unwrap().clone();
        assert_eq!(flat["flat_dark"]["match"], "exact");
        assert_eq!(flat["flat_exposure_us"].as_f64().unwrap(), used);
        // the frames are gone, the float masters are there with their frame counts, and the library says so
        let data = dir.join("data");
        assert!(walk(&data).iter().all(|p| p.extension().map_or(true, |e| e != "ser" || p.to_string_lossy().contains("/burst"))), "no raw calibration frames are left");
        assert_eq!((flat["master"].as_str(), flat["frames"].as_u64(), flat["frames_kept"].clone()), (Some(flat_png.replace("_master.png", "_master.fits").as_str()), Some(3), json!(false)));
        assert!(flat["file"].as_str().unwrap().ends_with("_master.fits"));
        let m = skyctl_stack::master::read(&data.join(flat_png.replace("_master.png", "_master.fits"))).unwrap();
        assert_eq!((m.frames(), m.rejected(), m.card("IMAGETYP")), (Some(3), Some(0), Some("Master Flat")));
        let dm = skyctl_stack::master::read(&data.join(dark_png.replace("_master.png", "_master.fits"))).unwrap();
        assert_eq!((dm.frames(), dm.card("FLATFOR").is_some()), (Some(2), true));
        assert_eq!(lib["keep_frames"], json!(false));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// ADR 0033: the setting that keeps the frames, and an older library (frames and a picture only) next to a new master.
    #[tokio::test]
    async fn the_setting_keeps_the_frames_and_an_older_library_of_frames_still_lists() {
        let (h, dir) = engine("keepframes");
        let data = dir.join("data");
        std::fs::create_dir_all(&data).unwrap();
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        until(&h, 15.0, "a frame", |s| s.camera.as_ref().is_some_and(|c| c.width > 0)).await;
        h.call(Command::StopTracking).await.unwrap();
        assert_eq!(h.call(Command::SetKeepCalibrationFrames { enabled: true }).await.unwrap()["keep_frames"], json!(true));
        let t0 = Instant::now();
        loop {
            match h.call(Command::CaptureDarks { name: None, frames: 3 }).await {
                Ok(_) => break,
                Err(e) if e.contains("no frame received yet") && t0.elapsed().as_secs() < 15 => tokio::time::sleep(Duration::from_millis(200)).await,
                Err(e) => panic!("{e}"),
            }
        }
        until(&h, 60.0, "the darks", |s| s.capture.state == "idle" && s.darks.available).await;
        let files = walk(&data);
        let ext = |e: &str| files.iter().filter(|p| p.to_string_lossy().contains("/darks/") && p.to_string_lossy().ends_with(e)).count();
        assert_eq!((ext(".ser"), ext("_master.fits"), ext("_master.png"), ext(".json")), (1, 1, 1, 1), "frames kept beside the master, picture and note: {files:?}");
        // an older library: raw frames, a note and a picture, no master FITS (copied from the new one, which is then removed)
        let ser = files.iter().find(|p| p.to_string_lossy().contains("/darks/") && p.extension().is_some_and(|e| e == "ser")).unwrap().clone();
        let old = ser.with_file_name("dark_old.ser");
        for (from, to) in [(ser.clone(), old.clone()), (ser.with_extension("json"), old.with_extension("json"))] {
            std::fs::copy(from, to).unwrap();
        }
        let lib = h.call(Command::CalibrationLibrary).await.unwrap();
        assert_eq!(lib["keep_frames"], json!(true));
        let darks: Vec<&Value> = lib["files"].as_array().unwrap().iter().filter(|f| f["kind"] == "dark").collect();
        assert_eq!(darks.len(), 2);
        let new = darks.iter().find(|f| f["master"].is_string()).unwrap();
        let older = darks.iter().find(|f| f["master"].is_null()).unwrap();
        assert_eq!((new["frames"].as_u64(), new["frames_kept"].clone(), new["file"].as_str().unwrap().ends_with("_master.fits")), (Some(3), json!(true), true));
        assert_eq!((older["frames"].as_u64(), older["frames_kept"].clone(), older["file"].as_str().unwrap().ends_with("dark_old.ser")), (Some(3), json!(true), true), "a library of frames alone works as before");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Issue #436: a stopped run with enough frames becomes a master marked as interrupted, one with too few leaves no file, and an
    /// old raw file with no master and no note is removed at start-up.
    #[tokio::test]
    async fn a_stopped_calibration_run_makes_a_master_or_leaves_no_raw_file() {
        let (h, dir) = engine("stoppedruns");
        let data = dir.join("data");
        std::fs::create_dir_all(&data).unwrap();
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        until(&h, 15.0, "a frame", |s| s.camera.as_ref().is_some_and(|c| c.width > 0)).await;
        h.call(Command::StopTracking).await.unwrap();
        let start = |frames: u32| {
            let h = h.clone();
            async move {
                let t0 = Instant::now();
                loop {
                    match h.call(Command::CaptureDarks { name: None, frames }).await {
                        Ok(_) => break,
                        Err(e) if e.contains("no frame received yet") && t0.elapsed().as_secs() < 15 => tokio::time::sleep(Duration::from_millis(200)).await,
                        Err(e) => panic!("{e}"),
                    }
                }
            }
        };
        // stopped after the first frames: too few, so the raw file is removed and the notice says so
        start(500).await;
        until(&h, 30.0, "a first frame", |s| s.capture.state == "flats" && s.capture.done >= 1).await;
        h.call(Command::CaptureStop).await.unwrap();
        until(&h, 30.0, "idle", |s| s.capture.state == "idle").await;
        let cal = |ext: &str| walk(&data).into_iter().filter(|p| p.to_string_lossy().contains("/darks/") && p.to_string_lossy().ends_with(ext)).count();
        assert_eq!((cal(".ser"), cal("_master.fits")), (0, 0), "a few frames leave nothing: {:?}", walk(&data));
        assert!(h.status.borrow().notices.iter().any(|n| n.text.contains("too few for a master")), "the notice says so");
        // stopped with enough frames: a master from them, marked, and the raw frames deleted after the check
        start(500).await;
        let need = crate::calmaster::MIN_INTERRUPTED_FRAMES;
        until(&h, 60.0, "enough frames", |s| s.capture.state == "flats" && s.capture.done >= need).await;
        h.call(Command::CaptureStop).await.unwrap();
        until(&h, 30.0, "idle", |s| s.capture.state == "idle").await;
        assert_eq!((cal(".ser"), cal("_master.fits")), (0, 1), "{:?}", walk(&data));
        let fits = walk(&data).into_iter().find(|p| p.to_string_lossy().ends_with("_master.fits")).unwrap();
        let m = skyctl_stack::master::read(&fits).unwrap();
        assert!(m.frames().unwrap() >= need, "the master is the mean of the frames taken");
        let note: Value = serde_json::from_slice(&std::fs::read(skyctl_stack::master::note_path(&fits)).unwrap()).unwrap();
        assert_eq!(note["details"]["interrupted"], json!(true));
        assert!(note["details"]["interrupted_note"].as_str().unwrap().starts_with("interrupted, "));
        assert_eq!(note["details"]["frames_kept"], json!(false));
        // an old orphan raw file is swept when the engine starts, a master-less young one is not
        let folder = fits.parent().unwrap().to_path_buf();
        let old = folder.join("dark_old_orphan.ser");
        let young = folder.join("dark_young_orphan.ser");
        std::fs::write(&old, b"x").unwrap();
        std::fs::write(&young, b"x").unwrap();
        std::fs::File::options().write(true).open(&old).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(3 * 86400)).unwrap();
        let h2 = spawn_in(&dir);
        until(&h2, 15.0, "the sweep", |_| !old.exists()).await;
        assert!(young.exists() && fits.exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    // ---- the plan, the held settings, the progress and the journal (ADR 0033, addendum) ----

    async fn start_when_ready(h: &Handle, c: impl Fn() -> Command) {
        let t0 = Instant::now();
        loop {
            match h.call(c()).await {
                Ok(_) => return,
                Err(e) if e.contains("no frame received yet") && t0.elapsed().as_secs() < 15 => tokio::time::sleep(Duration::from_millis(200)).await,
                Err(e) => panic!("{e}"),
            }
        }
    }

    async fn open_sim(h: &Handle) -> String {
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        until(h, 15.0, "a frame", |s| s.camera.as_ref().is_some_and(|c| c.width > 0)).await;
        h.call(Command::StopTracking).await.unwrap();
        h.status.borrow().camera.as_ref().unwrap().name.clone()
    }

    fn set_plan(dir: &std::path::Path, camera: &str, step: crate::catalog::Step, pick: crate::catalog::Pick) {
        crate::config::update(&dir.join("cfg.json"), |m| {
            let plans = crate::catalog::Plans::from_config(m);
            m.insert("calibration_plan".into(), plans.with(camera, "sun_ha", step, &pick));
        })
        .unwrap();
    }

    fn events(h: &Handle, name: &str) -> Vec<Value> {
        h.journal.since(0, 1000).events.into_iter().filter(|e| e["event"] == name).collect()
    }

    /// The plan decides which master the recorder applies: auto is the best fit, skip applies none, a chosen file applies that one while it
    /// fits and otherwise none (never another one), for the library the sheet reads and for the catalog a recording gets.
    #[tokio::test]
    async fn the_plan_decides_which_master_the_recorder_applies() {
        let _turn = crate::engine::real_time_turn().await;
        let (h, dir) = engine("plan");
        let camera = open_sim(&h).await;
        // two darks at two gains: the second one fits the camera as it is left
        h.call(Command::SetControl { id: "gain".into(), value: 100.0 }).await.unwrap();
        start_when_ready(&h, || Command::CaptureDarks { name: None, frames: 3 }).await;
        until(&h, 60.0, "the first dark", |s| s.capture.state == "idle" && s.darks.available).await;
        let lib = h.call(Command::CalibrationLibrary).await.unwrap();
        let first = lib["dark"]["file"].as_str().unwrap().to_string();
        h.call(Command::SetControl { id: "gain".into(), value: 120.0 }).await.unwrap();
        start_when_ready(&h, || Command::CaptureDarks { name: None, frames: 3 }).await;
        until(&h, 60.0, "the second dark", |s| s.capture.state == "idle" && s.darks.available).await;
        let lib = h.call(Command::CalibrationLibrary).await.unwrap();
        let second = lib["dark"]["file"].as_str().unwrap().to_string();
        assert_ne!(first, second);
        // nothing stored: auto, and the library says so
        assert_eq!((lib["dark"]["match"].as_str(), lib["plan"]["dark"].clone(), lib["plan"]["flat"].clone()), (Some("exact"), json!("auto"), json!("auto")));

        // a recording: its catalog follows the plan (the call site of the recording's catalog)
        start_when_ready(&h, || Command::CaptureBursts { name: Some("plan".into()), frames: Some(5), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: None, home_when_done: false, filter: None }).await;
        until(&h, 60.0, "the burst", |s| s.capture.state == "idle" && s.capture.last_file.is_some()).await;
        let catalog = || -> Value {
            let p = walk(&dir.join("data")).into_iter().find(|p| p.file_name().is_some_and(|n| n == "catalog.json")).expect("a catalog.json");
            serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
        };
        let dark_of = |c: &Value| (c["recordings"][0]["dark"]["match"].as_str().unwrap().to_string(), c["recordings"][0]["dark"]["file"].as_str().map(|f| f.rsplit('/').next().unwrap().to_string()));
        assert_eq!(dark_of(&catalog()).0, "exact");

        // skip: none is applied, in the library and in the catalog (and the stacker's note says "skipped by choice", tested with the stacker)
        set_plan(&dir, &camera, crate::catalog::Step::Dark, crate::catalog::Pick::Skip);
        let lib = h.call(Command::CalibrationLibrary).await.unwrap();
        assert_eq!((lib["dark"]["file"].clone(), lib["dark"]["match"].as_str(), lib["plan"]["dark"].clone()), (Value::Null, Some("skipped"), json!("skip")));
        h.call(Command::RefreshCatalog { path: None }).await.unwrap();
        assert_eq!(dark_of(&catalog()), ("skipped".to_string(), None));
        assert_eq!(catalog()["recordings"][0]["flat"]["match"], "none", "the other steps are not touched");

        // a chosen master that fits is applied, even when another is newer ...
        set_plan(&dir, &camera, crate::catalog::Step::Dark, crate::catalog::Pick::File(second.clone()));
        let lib = h.call(Command::CalibrationLibrary).await.unwrap();
        assert_eq!((lib["dark"]["file"].as_str(), lib["dark"]["match"].as_str()), (Some(second.as_str()), Some("exact")));
        // ... and one that does not fit (another gain) applies NOTHING and says why: never a substitute
        set_plan(&dir, &camera, crate::catalog::Step::Dark, crate::catalog::Pick::File(first.clone()));
        let lib = h.call(Command::CalibrationLibrary).await.unwrap();
        assert_eq!((lib["dark"]["file"].clone(), lib["dark"]["match"].as_str(), lib["dark"]["chosen"].as_str(), lib["dark"]["differs"].clone()), (Value::Null, Some("pin_not_fitting"), Some(first.as_str()), json!(["gain"])));
        h.call(Command::RefreshCatalog { path: None }).await.unwrap();
        let c = catalog();
        assert_eq!((c["recordings"][0]["dark"]["match"].as_str(), c["recordings"][0]["dark"]["file"].clone()), (Some("pin_not_fitting"), Value::Null));
        // a chosen master that is gone
        set_plan(&dir, &camera, crate::catalog::Step::Dark, crate::catalog::Pick::File("calibration/x/darks/gone.ser".into()));
        assert_eq!(h.call(Command::CalibrationLibrary).await.unwrap()["dark"]["match"], "pin_missing");
        // back to auto: the best fit again
        set_plan(&dir, &camera, crate::catalog::Step::Dark, crate::catalog::Pick::Auto);
        assert_eq!(h.call(Command::CalibrationLibrary).await.unwrap()["dark"]["file"].as_str(), Some(second.as_str()));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// E2, E3 and E4 on a dark run: its settings are held, its progress is structured and rises, and the journal says what it left.
    #[tokio::test]
    async fn a_dark_run_holds_its_settings_reports_its_progress_and_journals_what_it_left() {
        let _turn = crate::engine::real_time_turn().await;
        let (h, dir) = engine("calrun");
        let _ = open_sim(&h).await;
        start_when_ready(&h, || Command::CaptureDarks { name: None, frames: 500 }).await;
        until(&h, 30.0, "a first frame", |s| s.capture.state == "flats" && s.capture.done >= 1).await;
        let p = h.status.borrow().capture.calibration.clone().expect("the run's progress");
        assert_eq!((p.kind, p.total, p.state), ("dark", 500, "taking"));
        // E2: what the master depends on is refused (exposure, gain, offset, bit depth), other controls are not
        for id in [CTRL_EXPOSURE_US, "gain", "offset", "high_bit_depth"] {
            let e = h.call(Command::SetControl { id: id.into(), value: 1.0 }).await.unwrap_err();
            assert!(e.contains("a dark or flat is being taken"), "{id}: {e}");
            assert_eq!(crate::msg::lookup(&e).unwrap().0, "error.not_while_a_dark_or_flat_is_being_taken");
        }
        h.call(Command::SetControl { id: "sim_scene".into(), value: 0.0 }).await.unwrap();
        let before = p.done;
        until(&h, 60.0, "the count rises", |s| s.capture.calibration.as_ref().is_some_and(|c| c.done > before.max(1))).await;
        h.call(Command::CaptureStop).await.unwrap();
        until(&h, 30.0, "idle", |s| s.capture.state == "idle").await;
        assert!(h.status.borrow().capture.calibration.is_none(), "no run, no progress");
        assert_eq!(events(&h, "calibration_discarded").len() + events(&h, "calibration_saved").len(), 1, "a stopped run is either saved (8 frames or more) or discarded, once");
        // outside a run the same change is accepted
        h.call(Command::SetControl { id: "gain".into(), value: 140.0 }).await.unwrap();

        // a run that finishes: a saved master, journaled with its name (no path), its frames and the settings it was taken with
        start_when_ready(&h, || Command::CaptureDarks { name: None, frames: 3 }).await;
        until(&h, 60.0, "the dark", |s| s.capture.state == "idle" && s.darks.available).await;
        let saved: Vec<Value> = events(&h, "calibration_saved").into_iter().filter(|e| e["detail"]["interrupted"] == false).collect();
        assert_eq!(saved.len(), 1, "{saved:?}");
        let d = &saved[0]["detail"];
        assert_eq!((d["kind"].as_str(), d["frames"].as_u64()), (Some("dark"), Some(3)));
        let master = d["master"].as_str().unwrap();
        assert!(master.ends_with("_master.fits") && !master.contains('/'), "a name, never a path: {master}");
        assert_eq!(d["settings"]["gain"].as_f64(), Some(140.0));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// E3 and E4 on a flat run: the structured progress, the held settings, and a stopped run with enough frames journaled as an interrupted master.
    #[tokio::test]
    async fn a_flat_run_reports_its_progress_and_an_interrupted_master_is_journaled() {
        let _turn = crate::engine::real_time_turn().await;
        let (h, dir) = engine("calflat");
        let _ = open_sim(&h).await;
        h.call(Command::SetControl { id: "sim_scene".into(), value: 1.0 }).await.unwrap();
        start_when_ready(&h, || Command::CaptureFlats { name: None, frames: 400, level: Some(0.5) }).await;
        until(&h, 60.0, "taking", |s| s.capture.calibration.as_ref().is_some_and(|c| c.kind == "flat" && c.state == "taking" && c.done >= crate::calmaster::MIN_INTERRUPTED_FRAMES)).await;
        assert_eq!(h.status.borrow().capture.calibration.as_ref().unwrap().total, 400);
        assert!(h.call(Command::SetControl { id: "gain".into(), value: 130.0 }).await.is_err(), "held while the flat is taken");
        h.call(Command::CaptureStop).await.unwrap();
        until(&h, 30.0, "idle", |s| s.capture.state == "idle").await;
        let saved = events(&h, "calibration_saved");
        assert_eq!(saved.len(), 1, "{saved:?}");
        assert_eq!((saved[0]["detail"]["kind"].as_str(), saved[0]["detail"]["interrupted"].clone()), (Some("flat"), json!(true)));
        assert!(saved[0]["detail"]["frames"].as_u64().unwrap() >= crate::calmaster::MIN_INTERRUPTED_FRAMES as u64);
        let _ = std::fs::remove_dir_all(dir);
    }

    fn walk(d: &std::path::Path) -> Vec<PathBuf> {
        let mut out = vec![];
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() { out.extend(walk(&p)) } else { out.push(p) }
        }
        out
    }
}
