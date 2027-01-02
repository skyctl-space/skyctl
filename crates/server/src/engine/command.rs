use super::*;

/// One exposure of a dark series; without `gain` the camera's gain at the start, without `frames` the number that follows the exposure.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct DarkRequest {
    pub exposure_us: f64,
    pub gain: Option<f64>,
    pub frames: Option<u32>,
}

/// One lane to judge: without `gain` or `filter`, the camera's own now.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct CheckLane {
    pub name: Option<String>,
    pub exposure_us: f64,
    pub gain: Option<f64>,
    pub filter: Option<String>,
}

pub enum Command {
    ListCameras,
    /// The cameras that can be the guide camera, and which role (`main`, `guide`) each is in (ADR 0083).
    GuideCameraList,
    GuideCameraConnect { driver: String, id: String },
    GuideCameraDisconnect,
    /// Starts the star guider on the guide camera's pictures (ADR 0083, G5). `source`: `guide_camera` (the default; the main camera as a source is a later slice).
    StarGuideStart { source: Option<String> },
    StarGuideStop,
    /// The mount was turned over the pier by a night flip that was checked (`Mount::pier_pose` changed): the loaded star calibration is turned over with it, kept
    /// for the side it holds now and saved so (ADR 0037). Refused while the guider runs; nothing when no calibration is loaded.
    StarGuideFlipped,
    /// The star guider's corrections (`/api/guide/settings`): any subset changes them, an empty one only reads.
    StarGuideSettings(crate::starsettings::Patch),
    /// Calibrates the star guider on the guide camera (ADR 0083, G6): pulses on each axis, the star's places, the fit.
    StarGuideCalibrate,
    /// The Guiding Assistant (slice GA3): start, stop, read.
    GuideAssistantStart { seconds: f64, backlash: bool },
    GuideAssistantStop,
    GuideAssistant,
    /// One dither through the star guider (ADR 0083, G7; ADR 0077 item 5 as amended): the guider moves its lock position by the next step of the seeded
    /// walk and brings the picture there; `status.guide.dither` says when it has settled. `arcsec` is the radius of the walk (sky), `seed` the walk's,
    /// `tolerance_px` / `settle_s` / `timeout_s` the settle (guide pixels, seconds), `restart_walk` after a Go to or a flip.
    StarGuideDither { arcsec: f64, seed: u64, tolerance_px: Option<f64>, settle_s: Option<f64>, timeout_s: Option<f64>, restart_walk: bool, pattern: Option<skyctl_tracking::stardither::DitherPattern>, ra_only: bool },
    /// Test hook: a calibration for the star guider (the calibration run of G6 makes it in use).
    #[cfg(test)]
    TestStarCalibration(skyctl_tracking::starguide::StarCalibration),
    /// Test hook: the same, made on this side of the pier (`east` or `west`), as a real calibration is.
    #[cfg(test)]
    TestStarCalibrationSide(skyctl_tracking::starguide::StarCalibration, &'static str),
    /// Test hook: this result is what a finished calibration run made (it is judged, kept and saved as one is).
    #[cfg(test)]
    TestStarCalResult(skyctl_tracking::starcal::StarCalResult),
    /// Test hook: Dec backlash (guide pixels) of the simulated guide camera's mount.
    #[cfg(test)]
    TestSimGuideBacklash(f64),
    /// Test hook: the primary star of the running star calibration disappears from the simulated guide camera's sky for good.
    #[cfg(test)]
    TestSimGuideHidePrimary,
    /// Test hook: the next n frames of the simulated guide camera show an empty sky.
    #[cfg(test)]
    TestSimGuideBlank(u64),
    /// Test hook: the sensor (width, height) of the simulated guide camera opened next.
    #[cfg(test)]
    TestSimGuideSensor(usize, usize),
    /// Test hook: the size of every frame the simulated guide camera has handed over, and whether it was empty.
    #[cfg(test)]
    TestSimGuideFrames,
    /// Exposure (seconds), gain, binning and the guide optics (focal length in mm, pixel size in micrometres) of the open guide camera; any subset.
    GuideCameraSettings { exposure_s: Option<f64>, gain: Option<f64>, binning: Option<u32>, focal_mm: Option<f64>, pixel_um: Option<f64> },
    /// Test hook: the simulated guide camera drops as if unplugged.
    SimGuideCameraDrop,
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
    AutofocusStart { span: Option<u32>, points: Option<u32>, bursts: Option<u32>, mode: Option<String> },
    /// Goes back to where the focuser was before the last successful autofocus.
    AutofocusUndo,
    /// The ranges of Find focus and Refocus (steps either side); 0 clears one (back to the default, or what Find focus learned).
    SetFocusRanges { find: Option<u32>, refocus: Option<u32> },
    /// The night's autofocus on stars learned this sweep width (steps, end to end) for the active optical setup (`focuscurve::sweep_span_for`).
    StarFocusSpan { span: u32 },
    AutofocusStop,
    /// Refocus during a recording: on or off, the trigger ("interval" or "softer"), the interval in minutes, the threshold in percent.
    SetRefocusRecording { enabled: Option<bool>, trigger: Option<String>, interval_min: Option<u32>, softer_pct: Option<u32>, /** clear a stop and refocus at the next gap between bursts */ try_now: Option<bool> },
    /// Eclipse mode (`auto`, `off`, `force`) and the automatic eclipse trace.
    SetEclipse { mode: Option<String>, trace: Option<bool> },
    /// The next eclipse of the Sun at the site within `days` that is above the horizon at its middle, with its contact times (good to about a minute).
    EclipseNext { days: f64 },
    /// Tell the mount that where it points now is where `target` (`sun`, `moon`, `mercury`, `venus`, `mars`, `jupiter`, `saturn`, `uranus`, `neptune`) is: the object must be centred in the picture
    /// (or, with `centred` and the Moon, the middle of the picture is taken as its centre).
    MountSync { target: String, allow_unsynced_clock: bool, centred: bool },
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
    /// Test hook: forgets the last plate solve and puts the simulated solver back (the browser tests share one server).
    SimReset,
    /// After a solve: tell the mount where the picture points (and with `goto`, then Go to that target: `moon`, `sun`, a planet).
    SolveSync { goto: Option<String>, allow_unsynced_clock: bool },
    /// The longest focal length and the storage limit for plate solving's index files.
    SolverSettings { settings: crate::solverdata::SolverSettings },
    /// `start` or `stop` the background download of the index files.
    SolverDownload { action: String },
    /// Arm or disarm powering the Pi off when a recording finishes by itself (never when it is stopped, and never with the cooler on).
    SetPowerOff { enabled: bool },
    /// The end of a plan run that says so: power the box off after the countdown (the mount is already parked). Never with the cooler on.
    PowerOffAfterRun,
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
    /// Warm the camera up (ADR 0099): the target rises 1 degree at a time over `minutes` and the cooler is switched off at the end. `then` is what follows.
    WarmUp { minutes: Option<u32>, then: cooler_warmup::WarmThen, by: &'static str },
    /// Cancel a warm-up: the cooler holds the target it reached.
    CancelWarmUp,
    ConnectMount { driver: String, device: Option<String> },
    DisconnectMount,
    /// `enabled: None` with a rate changes the rate only and leaves tracking as it is (on or off)
    MountTracking { enabled: Option<bool>, rate: Option<TrackingRate> },
    /// `lease_ms`: a dead-man lease for a held move (issue #446, `PAD_LEASE_MIN_MS` to `PAD_LEASE_MAX_MS`): the axis is stopped when no renewal (the same request again) comes in time.
    MountSlew { axis: Axis, speed: f64, lease_ms: Option<u64>, renew: bool },
    MountStop,
    /// Internal (PA-2): turn the mount about its right-ascension axis by a planned angle; no route sends it yet (the polar run, PA-3, does).
    PolarTurn(Box<polar::TurnReq>),
    /// The polar alignment run (PA-3, `engine/polar.rs`): start, continue (after Stop motion, a failure, or "I turned it" by hand), return to the first
    /// picture, three new pictures, pause or resume the live updates, finish, and Stop motion for the run.
    PolarStart(Box<polar::RunReq>),
    PolarContinue,
    PolarReturn { confirm: bool },
    PolarMeasureAgain { confirm: bool },
    PolarUpdates { on: bool },
    PolarFinish,
    PolarStop,
    /// Moves the mount to its home (zero) position; the API asks for explicit confirmation.
    MountHome { switched_on_at_home: bool },
    /// Finds the mount's mechanical zero with its homing sensors (iOptron `:MSH#`) and makes it the new zero. Moves the mount.
    MountSearchHome,
    /// Park (ADR 0074): the mount's own park, or a guarded Go to the box's park position and tracking off. Moves the mount.
    MountPark,
    /// Releases the parked state; nothing moves.
    MountUnpark,
    /// Where the mount points now becomes the park position; nothing moves.
    MountSetParkPosition,
    /// Sync site and time, slew to the target's current position, then switch tracking on at the target's rate. Moves the mount.
    /// `target`: "sun" (the default) or a body id (moon, mercury, venus, mars, jupiter, saturn, uranus, neptune). Below the horizon only with `allow_below_horizon`.
    MountGoto { target: String, allow_unsynced_clock: bool, allow_below_horizon: bool },
    /// The Go to of the sky (ADR 0070): a body or a J2000 point, `check_only` (judges, moves nothing, may mint a one-use near-Sun ticket) or the move.
    MountGotoSky(Box<goto_point::GotoReq>),
    /// Observer site (decimal degrees, east-positive longitude).
    SetSite { latitude: f64, longitude: f64 },
    /// Sends the Pi's saved site and clock to the mount (`Mount::set_site_time`) and reads them back. Moves nothing.
    SyncSiteTime,
    /// Switches the automatic site and time sync on connecting on or off (saved in the settings file; on by default).
    SetAutoSiteSync { enabled: bool },
    /// Sets the Go to top speed of the connected mount (a multiple of sidereal, `Mount::set_goto_speed`) and saves it for this model of mount.
    SetGotoSpeed { x: f64 },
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
    /// The answer to the question after a framing that was not reached: `resume` or `recentre` (ADR 0079).
    FlipAnswer { answer: String, recording: Option<String> },
    /// Forget the stored flip jump of this mount and site.
    ClearFlipJump,
    /// Debugging: engine internals as JSON.
    DebugState,
    /// Test hook: shortens the limits of the flip's search for the target (seconds: whole search, dark without a break) and, when asked, makes the
    /// darkness judge trust the light it sees now as its reference, as it does after a minute of analysis (so a test does not depend on how long the engine has been up).
    #[cfg(test)]
    TestFlipSearch { total_s: Option<f64>, dark_s: Option<f64>, settle_light_reference: bool },
    /// Sets the frame level the flip's search sees (None: the camera's own).
    #[cfg(test)]
    TestFlipLevel { level: Option<f64> },
    /// The flip's search does not take the target as found before a look has ended with a sighting. Whether the tracker holds a returned target within
    /// the look it returned in, or only after that look, depends on the speed of the machine, and with it the `flip_search_sighted` event.
    #[cfg(test)]
    TestFlipHoldUntilSighted,
    /// Test only: how long the framing may take, how long the owner has to answer (seconds) and the tolerance (pixels).
    #[cfg(test)]
    TestFlipFraming { limit_s: f64, ask_s: f64, tolerance_px: f64, cloud_patience_s: f64 },
    /// Test only: the learned pointing offsets (as the store keeps them).
    #[cfg(test)]
    TestPointingStore(crate::pointing::Store),
    /// Test only: the writer of a stopped recording never reports that it is done, until released (a drive still busy with the buffered frames).
    #[cfg(test)]
    TestHoldDrain(bool),
    /// Test only: a calibration that takes over while a guide move of the replaced guider is still running.
    #[cfg(test)]
    TestCalibrateOverPulse,
    /// Test hook: what a look that sees only a sliver of limb does: `n` free fits of radius `r` given to the radius learning.
    #[cfg(test)]
    TestSliver { r: f64, n: u32 },
    /// Test hook: the facts under the motion predicates now; with `age_moves` a Go to and a flip in progress are made to have started an hour ago.
    #[cfg(test)]
    TestMotion { age_moves: bool },
    /// Test hook: the motion-intent record now and the kinds of move begun so far.
    #[cfg(test)]
    TestIntent,
    CalibrationLibrary,
    /// Debugging: save the latest frame and a note now; returns the path under the storage folder.
    DebugSnapshot,
    /// Hands a copy of the latest frame (a still's, in Still mode) to the sender, for a measurement made off the engine's thread (star size); the
    /// reply is `{ "bayer": bool, "seq": n }`, or an error when there is no picture. Moves and changes nothing.
    LastFrame(std::sync::mpsc::Sender<Frame>),
    /// Save the frame and a note whenever tracking is lost (debugging).
    SetLostFrames { enabled: bool },
    /// Keep the individual frames of a new dark or flat next to its master (debugging; off by default, ADR 0033).
    SetKeepCalibrationFrames { enabled: bool },
    /// Automatic meridian flip on/off and its timing (minutes before the meridian to record, minutes after to flip).
    SetAutoFlip { enabled: bool, record_min: f64, flip_min: f64 },
    /// Turning frames over after a flip that turned the mount over (issue #81); a field left out stays as it is.
    SetFlipRotation { rotate_recordings: Option<bool>, rotate_live: Option<bool> },
    /// Focusing after a meridian flip (on by default) and the sweep's steps either side of the focuser's position; a field left out stays as it is.
    SetFlipAutofocus { enabled: Option<bool>, span: Option<u32> },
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
    CaptureDarks { name: Option<String>, frames: Option<u32> },
    /// One run of master darks, one per exposure (and gain), cap on once; exposure and gain are put back at the end (docs/project/darks-per-lane).
    CaptureDarkSeries { name: Option<String>, frames: Option<u32>, series: Vec<DarkRequest> },
    /// What the recorder would apply to each of these lanes: `catalog::choose_all` per lane. Changes nothing.
    CalibrationCheck { lanes: Vec<CheckLane> },
    /// Master dark at a flat's own exposure, gain and offset (cap on), linked to that flat (default: the flat in the live view).
    CaptureFlatDarks { flat: Option<String>, frames: Option<u32> },
    SetDarkApplied { enabled: bool },
    /// Prominence view: mask the Sun's disc in the live view (display only).
    SetCoronagraph { enabled: bool, scale: f64 },
    /// What is being imaged: one of `status::PROFILES`.
    SetProfile { id: String },
    /// White balance of a colour camera: mode off / auto / manual, manual red and blue gains (green = 1).
    SetColour { mode: String, r: f64, b: f64 },
    /// Focus assist on or off; `reset` clears the history and the best score.
    SetFocus { enabled: bool, reset: bool },
    /// The collimation aid: start, teach the screws, collimate, end (`engine/collim.rs`).
    Collimation(CollimCmd),
    /// Rebuild `catalog.json` in the recording folders under `path` (a day or one folder, relative to the storage folder; none: every day).
    RefreshCatalog { path: Option<String> },
    /// Copy the calibration files a folder's catalog names into the folder (`calibration/`) and point the catalog at the copies.
    ExportCatalog { path: String },
    /// The tags used in folder and file names (cameras and optical setups), and the rename of one.
    GetTags,
    SetTag { scope: String, full: String, tag: String },
    /// Guiding tuning; takes effect the next time guiding starts.
    SetGuideParams { window_s: f64, deadband_px: f64, gain: f64, speed: f64, fast_speed: f64, fast_above_px: f64, pause_while_recording: Option<bool> },
    /// The setting "real-length pulses" (issue #540): guide pulses as long as the rate asks, applied over a USB mount link only.
    SetGuideRealPulses { enabled: bool },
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
    CaptureBursts { name: Option<String>, frames: Option<u32>, seconds: Option<f64>, interval_s: Option<f64>, bursts: Option<u32>, format: Option<String>, on_full: Option<String>, home_when_done: bool, /** one file from Start until Stop (no frames, seconds or interval) */ until_stopped: bool, filter: Option<String> },
    SetBuffer { mb: u64 },
    SetAfterBurst { patch: Value },
    /// Write recordings with O_DIRECT (skipping the page cache) instead of through it; see `skyctl_capture::set_direct_io`.
    SetDirectIo { enabled: bool },
    /// A read-only question to the mount (see `Mount::query`), for diagnosing it.
    MountQuery { what: String },
    /// DEBUG ONLY (issue #367): one axis of a Sky-Watcher at a multiple of sidereal for a short time, to measure the board's real speed.
    MountSpeedTest { axis: Axis, multiple: i64, duration_s: f64, unloaded: bool },
    AckNotices { id: Option<u64> },
    /// A notice from outside the engine (the shut down that waits for a warm-up, ADR 0099): a key of `messages.en.json` and its parameters.
    PostNotice { level: &'static str, key: &'static str, params: Vec<(&'static str, String)> },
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
    /// Keeps the person's own telescope drawing for a setup (the validator of `drawing.rs`); `ResetDrawing` goes back to the built-in one.
    SaveDrawing { name: String, text: String },
    ResetDrawing { name: String },
    /// A search for a target by hand at a long focal length: a square spiral of Go tos around where the mount points, a frame at each, stopping at the first
    /// with a target in it (issue #1333). `HandSearchStop` ends it (and stops the mount).
    HandSearchStart { max_looks: Option<usize>, radius_deg: Option<f64>, allow_unsynced_clock: bool },
    HandSearchStop,
    /// The offset between the guide camera and the main camera of a setup (issue #1334): stored from `{east_arcmin, north_arcmin}` or measured from
    /// `{guide: {ra_hours, dec_deg}, main: {ra_hours, dec_deg}}` (`side` east or west optional); `ClearGuideOffset` forgets it. Moves nothing.
    SetGuideOffset { name: String, body: Value },
    ClearGuideOffset { name: String },
    /// Read only: where the main camera looks when the guide camera's frame is centred at `ra_hours`, `dec_deg` (the setup's offset applied).
    CorrectGuideSolve { name: String, ra_hours: f64, dec_deg: f64, side: Option<String> },
    /// Makes a setup the current optics and profile and re-selects its flat and dark. Moves and starts nothing.
    ApplySetup { name: String },
}

pub(super) struct Request {
    pub(super) cmd: Command,
    /// The id of the HTTP request that sent it (`X-Request-Id`, ADR 0057): the journal events raised while it runs carry it.
    pub(super) request_id: Option<String>,
    pub(super) reply: oneshot::Sender<Reply>,
}

/// Cloneable handle used by the HTTP layer.
#[derive(Clone)]
pub struct Handle {
    pub(super) tx: mpsc::Sender<Input>,
    /// Alive as long as any handle is: a threaded camera keeps the inbox open, so the engine asks this to know when to stop.
    pub(super) _alive: Arc<()>,
    /// Set by `request_stop`: the engine shuts down at its next turn even while handles are still held (a page's socket, a preview stream).
    pub(super) stop: Arc<std::sync::atomic::AtomicBool>,
    pub status: watch::Receiver<Status>,
    pub preview: watch::Receiver<Option<Arc<Vec<u8>>>>,
    /// The last guide camera picture, stretched for the screen (ADR 0083); `None` while there is none.
    pub guide_preview: watch::Receiver<Option<Arc<Vec<u8>>>>,
    /// The engine's last turn: read without the engine thread, so it still works when the engine sleeps in a device call.
    pub heartbeat: Arc<crate::heartbeat::Heartbeat>,
    /// The event journal (ADR 0054): every `Engine::event`, with a position.
    pub journal: Arc<crate::journal::Journal>,
    /// The star guider's recent samples (`GET /api/guide/samples`): read without the engine thread.
    pub guide_samples: Arc<crate::guidesamples::GuideSamples>,
    /// The tags the next frame written carries (`SKYFLAGS`): read and set by the night run without the engine thread.
    pub frame_tags: Arc<skyctl_capture::FrameTags>,
}

impl Handle {
    /// Asks the engine to shut down now (SIGTERM): waiting for every handle to be dropped is not enough, as a task the server cannot end (a page's
    /// status socket, a preview stream) keeps one, and the engine and the process then waited until systemd killed them (2026-12-22).
    pub fn request_stop(&self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = self.tx.send(Input::Tick); // wakes a wait for a command
    }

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
        self.tx.send(Input::Request(Request { cmd, request_id, reply })).map_err(|_| "engine stopped".to_string())?;
        rx.await.map_err(|_| "engine stopped".to_string())?
    }
}

impl Command {
    /// The command that starts what `spec` describes, with its name as it is.
    pub(super) fn from_spec(spec: ResumeSpec) -> Command {
        Engine::spec_command(spec, "")
    }
}

/// The range of the dead-man lease a held pad move may ask for (`lease_ms` of `POST /api/mount/slew`), in milliseconds.
pub const PAD_LEASE_MIN_MS: u64 = 200;

pub const PAD_LEASE_MAX_MS: u64 = 5000;
