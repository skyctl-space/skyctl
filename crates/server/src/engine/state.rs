use super::*;

/// How long after a sync the mount's position is read back (it takes the new model in about this time). Nothing talks to the mount before then.
pub(super) const SYNC_READBACK_AFTER: Duration = Duration::from_millis(400);

/// What a sync needs to finish: the read-back, the event, the notice and the reply (`Engine::finish_sync_readback`).
pub(super) struct SyncReadback {
    pub(super) due: Instant,
    pub(super) target: String,
    pub(super) name: String,
    pub(super) ra: f64,
    pub(super) dec: f64,
    pub(super) before: Option<f64>,
    pub(super) off_px: f64,
    pub(super) off_centre: Option<f64>,
    pub(super) unknown_side: bool,
    pub(super) centred: bool,
    /// The request that made the sync (`Engine::dispatch` numbers them), or none when the engine made it itself: only that request's reply is held for
    /// the read-back, and a sync with no request just finishes at its due time.
    pub(super) origin: Option<u64>,
    pub(super) reply: Option<oneshot::Sender<Reply>>,
    pub(super) request_id: Option<String>,
}

/// A connection the person asked for (`ConnectMount`), opened on a thread of its own: a Bluetooth scan and pairing take up to 20 s and a serial
/// handshake seconds, and the engine thread must keep turning meanwhile (three stalls of 8 to 12 s on 2026-12-23). The request's reply waits here
/// until `step_mount_connect` adopts the mount or passes the error on.
pub(super) struct MountConnecting {
    pub(super) rx: Receiver<Result<Box<dyn Mount>, String>>,
    pub(super) driver: String,
    pub(super) device: Option<String>,
    /// The request that asked for it (`Engine::dispatch` numbers them): only that request's reply is held.
    pub(super) origin: Option<u64>,
    pub(super) reply: Option<oneshot::Sender<Reply>>,
    pub(super) request_id: Option<String>,
}

pub(super) struct MountUnit {
    pub(super) mount: Mounted,
    /// A sync whose read-back is still to come.
    pub(super) sync_readback: Option<SyncReadback>,
    /// The request `dispatch` is running now, and the count of them.
    pub(super) dispatching: Option<u64>,
    pub(super) request_count: u64,
    /// The motion-intent record (intent.rs).
    pub(super) intent: super::intent::Intent,
    pub(super) tracking: bool,
    /// The rate the mount tracks at (or will when tracking is switched on): the Sun's unless a Go to or the user chose another.
    pub(super) rate: TrackingRate,
    /// Whether the mount's position is trusted after its link was lost (`PowerOnDoubt`).
    pub(super) power_on_doubt: PowerOnDoubt,
    /// Where `mount_rate` comes from (`RateSource`).
    pub(super) rate_source: RateSource,
    /// The rate last written to the record (`persist_mount_rate`), to write it only when it changes.
    pub(super) rate_persisted: Option<TrackingRate>,
    /// The rate and the time of the app's own record it was restored from after a connect, while it still stands.
    pub(super) rate_record: Option<(TrackingRate, i64)>,
    /// A rate was set by the app or the person since this mount was connected (the deep-sky default stands down).
    pub(super) rate_chosen: bool,
    /// What the mount itself last reported (it can be changed from outside: its buttons, another app).
    pub(super) state: MountState,
    pub(super) last_poll: Instant,
    /// Where the mount said it points, and when it was asked.
    pub(super) pointing: Option<((f64, f64), Instant)>,
    /// The mount was moving (or just had) when `mount_pointing` was read: such a position says nothing about where it stopped.
    pub(super) pointing_read_moving: bool,
    /// After a stop of ours the mount's tracking flag may change (a board that ends its tracking with the stop): followed without a notice until then.
    pub(super) own_stop_until: Option<Instant>,
    pub(super) last_pointing_read: Option<Instant>,
    /// How long the last position read took (ms): a mount that answers `:GEP#` in tens of milliseconds can be asked every second while the pad moves it.
    pub(super) pointing_read_ms: Option<u128>,
    pub(super) poll_failures: u32,
    /// A Bluetooth connection attempt running on its own thread (auto-reconnect must not stall the engine).
    pub(super) pending: Option<Receiver<Result<Box<dyn Mount>, String>>>,
    /// A connection the person asked for, still being opened on its own thread.
    pub(super) connecting: Option<MountConnecting>,
    /// What the automatic reconnect tried since the mount was last connected (told rate-limited: `reconnect_log.rs`).
    pub(super) reconnect_log: super::reconnect_log::ReconnectLog,
    /// The mount's link was lost (a power cycle, a re-plug): what was learned about its pointing may belong to a model it no longer has (#612).
    pub(super) link_was_lost: bool,
    /// The mount's hour angle (hours) when we last positioned it (a Go to or a sync): a sync is refused once the mount has tracked across the meridian since.
    pub(super) sync_ha_ref: Option<f64>,
    /// Where (RA hours, Dec degrees, of date) the mount was last synced in this connection: a solve that fails near it does not blame the mount's position (#613).
    pub(super) position_synced_at: Option<(f64, f64)>,
    /// The mount reports tracking off and no move of ours explains it: since when, and whether the user has been told.
    pub(super) tracking_off_since: Option<Instant>,
    pub(super) tracking_off_noticed: bool,
}

pub(super) struct PadState {
    pub(super) manual_slew_until: Instant,
    /// Confirms the stops we send (see stopwatch.rs) and the axes the slew pad is moving now.
    pub(super) stop_watch: crate::stopwatch::StopWatch,
    pub(super) axes: [bool; 2],
    /// The speed each held pad axis was last given (a renewal is the same request again) and its lease: the deadline and the lease in ms.
    pub(super) speed: [f64; 2],
    pub(super) lease: [Option<(Instant, u64)>; 2],
}

pub(super) struct PointingState {
    /// The mount's pointing offset per pier side (ADR 0047), loaded when a mount connects, and the learning state.
    pub(super) store: crate::pointing::Store,
    pub(super) centred_since: Option<Instant>,
    pub(super) last_learn: Option<Instant>,
    /// What the last Go to or flip was given, for the status.
    pub(super) used: Option<crate::pointing::Used>,
    /// From when the screen asks the owner to centre the object and say so (set when a Go to or a flip ends; it ends when an offset is learned (by itself or by a tap), when it is cleared, or when the mount goes home or is parked; it does not time out (#1277)).
    pub(super) prompt_after: Option<Instant>,
    /// Since when the object has been in view, tracked and still after a Go to (and where it was then): the by-itself learning of `maybe_learn_after_goto`.
    pub(super) settled: Option<(Instant, Vec2)>,
}

pub(super) struct SiteTimeState {
    /// What the mount said about its own site and clock, with the Pi's clock when it said it and when (Unix seconds) it was read. Compared with the Pi's saved site at publish time.
    pub(super) mount: Option<(skyctl_core::MountSiteTime, f64, i64)>,
    /// Whether the driver reports its own site and clock: `None` until a read has answered on this connection, `Some(false)` for one that cannot
    /// (a Sky-Watcher board), which the automatic send then serves without comparing.
    pub(super) mount_reports: Option<bool>,
    /// When the Pi's site and time were last given to the mount on this connection (the Pi's Unix seconds): by the automatic send, the button,
    /// a Go to, a Sync or a flip. What the Aim tab shows for a mount that cannot report its own.
    pub(super) sent: Option<i64>,
    pub(super) last_read: Option<Instant>,
    /// The automatic site and time sync has been decided for this connection (sent, or not needed): it happens once per connection.
    pub(super) auto_sync_done: bool,
    /// The saved setting `auto_sync_site_time` (on by default).
    pub(super) auto_sync_pref: bool,
    pub(super) site: Option<Site>,
    pub(super) ntp_sync: Option<bool>,
    /// The sampler's answer about the clock as `publish` last saw it: a new one replaces `ntp_sync` (a forced check in a command is kept until then).
    pub(super) ntp_seen: Option<bool>,
}

pub(super) struct FocusUnit {
    pub(super) drivers: Vec<Box<dyn skyctl_core::FocuserDriver>>,
    pub(super) focuser: Option<OpenFocuser>,
    pub(super) last_poll: Instant,
    pub(super) last_try: Instant,
    pub(super) autofocus: Option<AutoFocus>,
    pub(super) autofocus_result: Option<AutofocusStatus>,
    /// Why the last automatic sweep went back to where it started (the key of the notice), when it did.
    pub(super) last_back: Option<&'static str>,
    pub(super) state: Option<FocusState>,
    /// The last focus found when no optical setup is active (with one, it is kept in the setup).
    pub(super) found: Option<crate::setups::FocusFound>,
    /// The star autofocus's learned width when no optical setup is active (with one, it is kept in the setup).
    pub(super) star_span: Option<u32>,
    /// Where the focuser was before the last successful run: what Undo goes back to.
    pub(super) undo: Option<u32>,
    /// The ranges the person set (steps either side): Find focus's wide pass, Refocus. None: the default, or what the last Find focus learned.
    pub(super) range_find: Option<u32>,
    pub(super) range_refocus: Option<u32>,
    /// Refocus during a recording (decision D7): the setting and what it is doing in this recording.
    pub(super) periodic: refocus::Periodic,
}

pub(super) struct WheelUnit {
    pub(super) drivers: Vec<Box<dyn skyctl_core::FilterWheelDriver>>,
    pub(super) wheel: Option<wheel::OpenWheel>,
    pub(super) settings: wheel::WheelSettings,
    /// It was turning when last looked at (`note_wheel_settle`).
    pub(super) was_turning: bool,
    /// When the last turn was seen to end: nothing exposed before it is used.
    pub(super) settled_at: Option<Instant>,
    /// Video frames still to drop after that turn.
    pub(super) settle_frames: u32,
    /// The frame being handled saw the wheel move (`wheel_spoils`).
    pub(super) spoiled: bool,
    pub(super) last_poll: Instant,
    pub(super) last_try: Instant,
}

pub(super) struct RotatorUnit {
    pub(super) drivers: Vec<Box<dyn skyctl_core::RotatorDriver>>,
    pub(super) rotator: Option<rotator::OpenRotator>,
    pub(super) settings: rotator::RotatorSettings,
    pub(super) last_poll: Instant,
    /// The next time the remembered rotator is looked for, and how many tries in a row have failed (the wait grows).
    pub(super) retry: rotator::Retry,
    /// When the last "stopped answering" notice was shown (a rotator that comes and goes does not fill the screen with them).
    pub(super) last_notice: Option<Instant>,
}

pub(super) struct CoverUnit {
    pub(super) drivers: Vec<Box<dyn skyctl_core::FlatCoverDriver>>,
    pub(super) cover: Option<cover::OpenCover>,
    pub(super) last_poll: Instant,
    pub(super) last_try: Instant,
}

pub(super) struct SolveUnit {
    /// Plate solving: the user's longest focal length and storage, the index-file downloader, the solve running and the last answer.
    pub(super) settings: crate::solverdata::SolverSettings,
    pub(super) dl: crate::solverdata::Downloader,
    pub(super) program: Option<std::path::PathBuf>,
    pub(super) refresh: Option<Instant>,
    pub(super) installed: Vec<crate::solverdata::Installed>,
    pub(super) job: Option<solve::SolveJob>,
    pub(super) last: Option<solve::SolvedPosition>,
    pub(super) exposure_astrometry: Option<solve::ExposureAstrometry>,
    /// What the last plate solve measured: arcseconds per SENSOR pixel (it stays true when the binning changes). Forgotten when another camera is opened.
    pub(super) measured_scale: Option<f64>,
}

pub(super) struct PowerUnit {
    pub(super) off: Option<PowerOff>,
    /// Switching the cooler off when a recording finishes by itself is armed (since when), and its notice is due when the cooler is off.
    pub(super) cooler_off_armed: Option<Instant>,
    /// A camera drop ended the run and the sequence waits to start again by itself: the arms were kept for it (`step_power_off_drop_watch`).
    pub(super) waiting_drop_resume: bool,
    /// Power: the sampler's snapshot, the settings, the awake lock and the state of the rules that read the battery and the supply (power.rs).
    pub(super) src: Arc<Mutex<crate::power::Snapshot>>,
    /// The clock's answer from the sampler's thread (`power::NtpPoll`).
    pub(super) ntp: crate::power::NtpCell,
    /// What the bus check says about cameras whose library is missing (the thread of `sdkcheck`).
    pub(super) sdk_src: Arc<Mutex<Vec<crate::sdkcheck::SdkProblem>>>,
    pub(super) override_: Option<crate::power::Snapshot>,
    pub(super) settings: crate::power::PowerSettings,
    pub(super) awake: Option<crate::power::AwakeLock>,
    pub(super) awake_retry: Instant,
    pub(super) low_batt: crate::power::LowBatteryRule,
    pub(super) batt_warn: crate::power::BatteryWarnings,
    pub(super) uv_prev: bool,
    pub(super) uv_since: Option<Instant>,
    pub(super) uv_stopped: bool,
    pub(super) uv_events: u32,
    pub(super) lowest_v: Option<f64>,
    pub(super) low_stop: Option<LowBatteryStop>,
    pub(super) last_step: Instant,
    pub(super) awake_error: Option<String>,
    pub(super) sig: String,
}

pub(super) struct GotoUnit {
    pub(super) state: Option<GotoState>,
    /// The name and the coordinates (the mount's frame: hours, degrees) of the last Go to to a named point, for the FITS `OBJECT`. Memory only.
    pub(super) last_point: Option<(String, f64, f64)>,
    /// The FITS cards that came with that Go to (`goto_point::GotoReq::cards`), written while it names the frames.
    pub(super) last_cards: Vec<(String, String)>,
    /// The planet last gone to: what the planet profile's meridian flip follows.
    pub(super) planet_target: Option<skyctl_tracking::bodies::Body>,
    /// The Sun guard's distance (None: off, a test build only) and the near-Sun tickets out now (memory only: never written, never in a status).
    pub(super) guard_deg: Option<f64>,
    pub(super) tickets: Vec<goto_point::Ticket>,
    pub(super) ticket_life: Duration,
}

pub(super) struct FlipUnit {
    pub(super) state: Option<FlipState>,
    pub(super) last_flip: Option<Value>,
    /// The limits of the flip's search for the target (`FLIP_SEARCH_TOTAL_S`, `FLIP_SEARCH_DARK_S`); a field so that a test can shorten them.
    pub(super) search_limits: (Duration, Duration),
    /// After a flip that turned the mount over: until when, for which side and since when (unix) its offset is to be learned the moment the target is
    /// in view and steady, framed on its limb or not (ADR 0047, addendum 2026-12-15): the flip had no offset for the new side to aim with.
    pub(super) learn: Option<(Instant, crate::calstore::Side, i64)>,
    pub(super) learn_since: Option<Instant>,
    /// The event of the first sighting in a flip's search, written at the next step (the step holds the flip).
    pub(super) sight_event: Option<Value>,
    /// The learned disc radius (see `SunState::measured_radius`) as it was when a search began: what the search's looks teach is forgotten when it ends.
    pub(super) radius_before_search: Option<Option<f64>>,
    /// A test sets the frame level the search sees (a sighting or a cloud without relying on the simulated optics); None outside tests.
    pub(super) test_level: Option<f64>,
    /// A test holds the search back from trusting the picture until a look has ended with a sighting; false outside tests.
    pub(super) test_hold_until_sighted: bool,
    pub(super) auto: AutoFlip,
    /// Turn recordings over after a turned-over flip (issue #81; the saved setting `flip_rotation.rotate_recordings`, off by default).
    pub(super) rotate_recordings: bool,
    /// Also turn the live view over then (the saved setting `flip_rotation.rotate_live`, off by default).
    pub(super) rotate_live: bool,
    /// A flip assist turned the mount over in this run and no second one turned it back: frames recorded while
    /// this is set (and the matching option is on) are rotated 180 degrees. In memory only, on purpose: a new
    /// session starts unrotated, whatever yesterday's last flip did.
    pub(super) rotation: Option<FlipRotation>,
    /// Pointing and Sun position recorded shortly before the meridian by the automatic flip.
    pub(super) auto_pre: Option<Value>,
    /// The automatic flip has been started (or given up) for this crossing of the meridian.
    pub(super) auto_done: bool,
    /// The automatic flip was switched on after the moment to flip, with nothing recorded before it: it does nothing this crossing
    /// (the mount may already have been flipped by hand, and flipping it back would turn the Sun away).
    pub(super) auto_late: bool,
    /// When the last automatic or manual flip started: for a while after it the mount's own hour angle reading is not trusted to say a new crossing
    /// is coming or that the flip is late (it jumps while the mount turns over; on 2026-12-09 a finished flip raised "late").
    pub(super) started_at: Option<Instant>,
    /// Tries of the automatic flip at this crossing (the mount did not turn over), the earliest time of the next, and whether the flip being
    /// started is an automatic one.
    pub(super) auto_attempts: u32,
    pub(super) auto_not_before: Option<Instant>,
    pub(super) is_auto: bool,
    /// What the last flip did, in words, for the status line.
    pub(super) summary: Option<String>,
    pub(super) last_auto_check: Instant,
    pub(super) last_auto_warn: Option<Instant>,
    /// A recording paused for the automatic flip: what it was, and where its numbering carries on (the name does not change).
    pub(super) resume_after_flip: Option<(ResumeSpec, ResumeStart)>,
    /// The flip jump of this mount at this site (ADR 0079), loaded with the mount and written when a flip learns it.
    pub(super) jump: Option<crate::flipjump::Jump>,
    /// After a flip that turned the mount over and framed the target again: the offset the first side had (mount minus truth, degrees), the side the
    /// mount was on, until when and since when (unix): the jump is learned once the target is steady at its framing.
    pub(super) jump_learn: Option<JumpLearn>,
    /// A flip that ended because the target was not in view for too long: guiding and the recording wait for it to come back (ADR 0079).
    pub(super) afterwards: Option<Afterwards>,
    /// The paused recording is paused FOR a flip that did not finish (so the status says so and Resume continues it), not by the person.
    pub(super) paused_for_flip: bool,
    /// The question to the owner after a framing that was not reached, and the answer waiting to be read (`resume` or `recentre`).
    pub(super) ask: Option<FlipAsk>,
    pub(super) answer: Option<String>,
    /// How far off (pixels) the framing was when the flip went on at its best, for the notice and the record; read by `finish_flip`.
    pub(super) framing_off_px: Option<f64>,
    pub(super) jump_key: Option<String>,
    /// How long the framing may take, how long the owner has to answer, and how close (pixels) it must get: `FLIP_CENTRING_LIMIT_S`, `FLIP_ASK_TIMEOUT_S`,
    /// `FLIP_FRAMING_TOLERANCE_PX`; fields so that a test can shorten them.
    pub(super) framing_limits: (Duration, Duration, f64),
    /// How long the search waits for light after a flip that began in the dark (cloud) before it asks the person (`FLIP_CLOUD_PATIENCE_S`).
    pub(super) cloud_patience: Duration,
    /// What the flip needs from the person after it could not go on (`flip_help`), until they answer.
    pub(super) help: Option<FlipHelp>,
    /// The person asked to pause the search: read by the answer command, which ends the search at once.
    pub(super) search_total_override: Option<Duration>,
    /// Why the last search ended (`total`, `dark`, `paused`, `link`), read by `finish_flip` to name the reason it needs the person.
    pub(super) stop_kind: Option<&'static str>,
    /// The person aborted the automatic flip: it does not start again for this crossing.
    pub(super) aborted: bool,
    /// Focus after a flip (the saved setting `flip_autofocus`: on by default, and the steps either side of the focuser's position the sweep covers).
    pub(super) af_enabled: bool,
    /// An explicit width for the focus after a flip (None: the Refocus width, learned or set).
    pub(super) af_span: Option<u32>,
    /// The focus after a flip is running: the recording paused for the flip waits for it. Whether focus assist was on before it (else it is
    /// switched off again afterwards).
    pub(super) af_after: Option<AfterFlipAf>,
}

pub(super) struct AfterFlipAf {
    pub(super) focus_was_on: bool,
}

pub(super) struct JumpLearn {
    pub(super) pre_offset: (f64, f64),
    pub(super) from: crate::calstore::Side,
    pub(super) until: Instant,
    pub(super) steady_since: Option<Instant>,
}

/// The flip stopped and waits for the person (ADR 0079): why, since when, and the second the mount stops tracking if it did not turn over.
pub(super) struct FlipHelp {
    pub(super) reason: &'static str,
    pub(super) since_unix: f64,
    pub(super) deadline_unix: Option<f64>,
    pub(super) turned: Option<bool>,
}

/// What waits after a flip that gave up on the target being in view: the framing to return to, and until when.
pub(super) struct Afterwards {
    pub(super) target: (f64, f64),
    pub(super) until: Instant,
    pub(super) steady_since: Option<Instant>,
    pub(super) tolerance_px: f64,
}

pub(super) struct EclipseUnit {
    pub(super) occluder: crate::occluder::OccluderModel,
    /// The detector's latest location of the target: when, whether it was a partial disc, its radius, and whether the occluder model has counted it yet.
    /// The detector runs on every 20th analysis and the Moon fit twice a second: they do not fall on the same frame, so the model reads this.
    pub(super) last_detect: Option<(Instant, bool, f64, bool)>,
    pub(super) mode: &'static str,
    pub(super) trace: bool,
    /// The trace's session log was started by the eclipse (and is stopped by it, a few minutes after the eclipse ends); a session log the owner
    /// started is never stopped here.
    pub(super) trace_by_us: bool,
    pub(super) trace_idle_since: Option<Instant>,
    pub(super) keyframes: u32,
    pub(super) last_keyframe: Option<Instant>,
    /// Why a key frame is wanted at the next frame (a change of state), set by `refresh_eclipse_status`.
    pub(super) keyframe_due: Option<&'static str>,
    /// The trace could not be started (said once, so a full drive does not raise a notice every second).
    pub(super) trace_failed: bool,
    /// The eclipse state last logged and whether its warning was, so that a change is an event and a steady state is not.
    pub(super) logged: (&'static str, bool),
    pub(super) rehearsal: Option<Rehearsal>,
    pub(super) last_occluder_fit: Instant,
    pub(super) trace_dir: Option<std::path::PathBuf>,
}

pub(super) struct PlanUnit {
    /// A recording paused by the user: what it was, and where the numbering carries on.
    pub(super) paused: Option<ResumeSpec>,
    pub(super) paused_start: Option<ResumeStart>,
    /// The running plan, as kept in `sequence.plan` on the app's own disk, and when it was last written (issue #299).
    pub(super) current: Option<crate::seqplan::Plan>,
    pub(super) saved: Instant,
    pub(super) checked: bool,
    pub(super) seq_pending: Option<SeqPending>,
    pub(super) resume_start: Option<ResumeStart>,
    /// Tracking did not come back after a camera drop: the recording is not started either.
    pub(super) drop_resume_failed: bool,
    pub(super) last_resume: Option<LastResumeStatus>,
    /// The setting (More > Resume an interrupted sequence by itself), the window in minutes, and the wait before a resume starts.
    pub(super) seq_on: bool,
    pub(super) seq_window_min: u32,
    pub(super) seq_delay: Duration,
    /// The last capture that was started, and (while an automatic flip has paused one) the one to start again afterwards.
    pub(super) last_capture: Option<ResumeSpec>,
    pub(super) resume_at: Option<Instant>,
    /// What a camera drop took (tracking, guiding), to put back when the picture and the target are back (issue #95).
    pub(super) resume_after_drop: Option<ResumeAfterDrop>,
    /// When the resume record (what a restart would put back) was last written.
    pub(super) last_resume_save: Instant,
}

pub(super) struct CalLibrary {
    /// Keep the raw frames of a dark or flat after its master was saved. Setting `calibration_frames.keep`, off by default (ADR 0033).
    pub(super) keep_frames: bool,
    pub(super) flat: skyctl_capture::SharedFlat,
    /// Masters loaded for the live view while lanes run (by library path): a lane changes the exposure every few seconds.
    pub(super) lane_darks: std::collections::HashMap<String, std::sync::Arc<skyctl_capture::DarkFrame>>,
    /// Keys read from the notes of masters (by master path), so a master's settings are read once.
    pub(super) master_keys: std::collections::HashMap<String, crate::calkey::CalKey>,
    /// Saved masters that could not be read (the drive was away) and are tried again, and the camera whose masters are loaded.
    pub(super) pending: Vec<PendingCal>,
    pub(super) pending_at: Instant,
    pub(super) camera: Option<String>,
    /// Whether the "library has none" note was given.
    pub(super) no_library_noted: bool,
    /// The filter the live view's flat was last matched for (`follow_filter_flat`); `None` until the wheel has a filter and a camera is open, and again after a camera opens.
    pub(super) flat_filter: Option<String>,
    /// The flat was switched off by `follow_filter_flat` because none fits the filter (and is switched on again when one does); a person's own switch clears it.
    pub(super) flat_auto_off: bool,
}

pub(super) struct CameraUnit {
    pub(super) drivers: Vec<Arc<dyn CameraDriver>>,
    pub(super) camera: CameraPort,
    pub(super) sky: SimSky,
    /// Control values to re-apply when each camera is opened, keyed `driver/id`; written back lazily.
    pub(super) controls: serde_json::Map<String, Value>,
    pub(super) controls_dirty: Option<Instant>,
    /// While set, keep trying to reconnect the remembered camera/mount (they may not be enumerated yet at boot).
    pub(super) auto_until: Option<Instant>,
    pub(super) last_auto_try: Instant,
    pub(super) pixel_um: Option<f64>,
    pub(super) optics: OpticsSettings,
    /// Named optical setups (trains), and which one is in use.
    pub(super) setups: crate::setups::Setups,
    pub(super) startup: Startup,
    pub(super) last_analysis: Instant,
    pub(super) last_mean: f64,
    pub(super) last_frame: Option<Frame>,
    /// When the last frame came (or the camera was opened): a camera that sends none for twice the exposure and ten seconds has failed.
    pub(super) frame_wait: Instant,
    /// Manual (long) exposure: the live loop waits for `Expose` instead of exposing all the time.
    pub(super) manual_exposure: bool,
    pub(super) expose_pending: bool,
    /// The exposure `SaveLastExposure` wrote last (the frame's own monotonic time, the format, the file's path under the data folder): the same exposure is not written twice.
    pub(super) saved_exposure: Option<(Instant, bool, String)>,
    /// When `last_frame` was taken: it is refreshed at most twice a second (a 5.7 MB copy), which is plenty for snapshots and flats.
    pub(super) last_frame_saved: Instant,
    /// Counts analyses, to run the Sun detector now and then while the tracker is on.
    pub(super) analysis_n: u32,
    /// How long the engine spent on the previous frame (analysis, preview, pushing it to the recorder), to tell a stall in the
    /// camera's USB transfer from one in our own work (issue #86).
    pub(super) last_frame_work: Duration,
    /// Gaps between camera frames much longer than usual, to trace what stalled capture.
    pub(super) last_gap_event: Option<Instant>,
    /// Issue #329: the camera now open has delivered a frame; openings in a row that failed without one; the reconnecting was given up (until a manual Open).
    pub(super) frame_since_open: bool,
    pub(super) empty_opens: u32,
    pub(super) camera_gave_up: bool,
    /// Test hook: no frame is read.
    pub(super) sim_silent: bool,
    pub(super) last_frame_at: Option<Instant>,
    pub(super) last_temp: Instant,
    /// A warm-up the person started (ADR 0099, `cooler_warmup.rs`), how the last one ended, and the duration chosen per camera (`driver/id`).
    pub(super) warmup: Option<super::cooler_warmup::Warmup>,
    pub(super) warmup_last: Option<crate::status::WarmupEnd>,
    pub(super) warm_minutes: serde_json::Map<String, Value>,
    pub(super) fps_ema: f64,
    pub(super) rate_meter: crate::ratemeter::RateMeter,
    pub(super) last_preview: Instant,
}

pub(super) struct CaptureUnit {
    /// The series of darks that just ended: its settings are put back once the job is over.
    pub(super) series_done: Option<Box<DarkSeries>>,
    pub(super) job: Job,
    /// Sink of a finished/aborted capture that is still writing its buffered frames to disk.
    pub(super) draining: Option<FrameSink>,
    pub(super) draining_no: u64,
    #[cfg(test)]
    pub(super) test_hold_drain: bool,
    /// The finished recording's sink stays open until the bursts waiting for a stack are answered.
    pub(super) close_when_stacked: bool,
    pub(super) bridge: Bridge,
    /// The user's choice of direct writes (saved); whether it is in use is decided per recording against the drive.
    pub(super) direct_io: bool,
    /// Stop was pressed while the buffer was still draining or stacks were running: when, and whether it is reported done.
    pub(super) stopping_since: Option<Instant>,
    pub(super) job_no: u64,
    pub(super) sink_counter: u64,
    pub(super) ring_sent: Option<u64>,
    pub(super) buffer_mb: u64,
    pub(super) buffer_cap: usize,
    /// Real write speed of the most recent finished capture (MB/s), kept after the writer is gone.
    pub(super) last_disk_mb_s: f64,
    /// What the capture-state file last said and when (it is rewritten on a change and every 10 s as a heartbeat).
    pub(super) state_file: Option<(String, Instant)>,
}

pub(super) struct AfterBurstUnit {
    pub(super) state: AfterBurst,
    pub(super) jobs: std::collections::HashMap<u64, StackJob>,
    /// Bursts written as video that the stacker still has in its queue: (frames, when sent, estimated seconds).
    pub(super) behind: std::collections::HashMap<u64, (usize, Instant, f64)>,
    pub(super) s_per_frame: f64,
    pub(super) stacked: u32,
    pub(super) last_note: Option<String>,
    /// Whether guiding frames are on time while a burst is flushed or stacked (guidecadence.rs).
    pub(super) cadence: crate::guidecadence::GuideCadence,
}

pub(super) struct Housekeeping {
    /// File writes (event log, state file) happen on a low-priority thread, never on this one.
    pub(super) alog: crate::asynclog::AsyncLog,
    pub(super) slog: crate::sessionlog::SessionLog,
    pub(super) journal: Arc<crate::journal::Journal>,
    pub(super) guide_samples: Arc<crate::guidesamples::GuideSamples>,
    /// What was off while the frames were taken: the night run raises the tags, the FITS writer reads them (`skyctl_capture::FrameTags`).
    pub(super) frame_tags: Arc<skyctl_capture::FrameTags>,
    /// Stamped on every turn of the loop and every publish; the HTTP side reads it to say the engine stalled (ADR 0052).
    pub(super) heartbeat: Arc<crate::heartbeat::Heartbeat>,
    pub(super) last_prune: Option<Instant>,
    pub(super) notice_id: u64,
    /// What a restart still has to put back or say (`after_restart.rs`).
    pub(super) after_restart: super::after_restart::Pending,
    /// Memory as last sampled (every 5 s while the engine publishes), when, and when a low-memory notice was last raised / a memory event last logged.
    pub(super) mem_at: Option<Instant>,
    pub(super) low_mem_noticed: Option<Instant>,
    pub(super) mem_event_at: Option<Instant>,
    /// When each recording folder's catalog was last written (finished bursts rewrite it at most every 30 s).
    pub(super) catalog_written: std::collections::HashMap<PathBuf, Instant>,
    /// Folders whose catalog is out of date because a burst finished within 30 s of the last write: written when the drive is done or 30 s have passed.
    pub(super) catalog_pending: std::collections::HashSet<PathBuf>,
    /// When the USB bus was last looked at for a QHY camera waiting for its firmware (`usb_firmware.rs`).
    pub(super) usb_fw_checked: Option<Instant>,
    /// The searches for a Gemini focuser or flip-flat on another serial port (`port_probe.rs`).
    pub(super) port_searches: port_probe::PortSearches,
    /// Devices that stopped answering and are looked for again (`device_back.rs`): `camera`, `wheel`, `focuser`.
    pub(super) lost_devices: Vec<&'static str>,
    /// The recording drive's USB link speed, read at most every 30 s.
    pub(super) drive_link: Option<(Instant, Option<u32>)>,
    /// USB trouble seen (unix seconds, `camera` or `drive`): the status carries the counts, the last hour apart.
    pub(super) usb_events: Vec<(u64, &'static str)>,
    pub(super) last_publish: Instant,
    /// The stop asked for by `Handle::request_stop`.
    pub(super) stop: Arc<std::sync::atomic::AtomicBool>,
}

pub(super) struct StatusOut {
    pub(super) status: Status,
    pub(super) status_tx: watch::Sender<Status>,
    pub(super) preview_tx: SyncSender<Frame>,
    pub(super) corona: preview::SharedCorona,
    /// Auto-stretch to the brightest part of the frame instead of the 99.8th percentile (the planet profile: a planet covers well under 0.2 % of the frame).
    pub(super) peak_stretch: Arc<std::sync::atomic::AtomicBool>,
    pub(super) colour: preview::SharedColour,
    pub(super) demand: Arc<preview::Demand>,
}

pub(super) struct GuideUnit {
    pub(super) params: GuideParams,
    /// "Pause corrections while recording": the routine guiding corrections wait for the gap between bursts (skyctl.json `guide.pause_while_recording`).
    pub(super) pause_while_recording: bool,
    /// Since when a correction has been wanted but held back while frames were captured (for the 10 minute limit).
    pub(super) held_since: Option<Instant>,
    /// The held correction was forced during this hold (so the event is written once, not on every frame).
    pub(super) forced: bool,
    /// "Centre and hold" is still bringing the target to the middle: those pulses are not recording corrections and are never held.
    pub(super) centring: bool,
    /// Guiding sends nothing because an alt-az mount's target is too close to the zenith (`ALTAZ_ZENITH_DEG`).
    pub(super) zenith_held: bool,
    /// The flip's large-error centring stopped because a move made the picture go the wrong way (the `guide_centring` event): the flip ends with it.
    pub(super) centring_wrong_way: Option<serde_json::Value>,
    pub(super) cal_generation: u32,
    /// the camera, optics and mount a restore of the saved guiding calibration was last tried for (once each)
    pub(super) cal_restore_tried: Option<crate::calstore::Context>,
    /// since when the restore waits for the mount's first position (its side of the pier is read from the hour angle)
    pub(super) cal_restore_since: Option<Instant>,
    /// When the guiding calibration in use was saved, if it is one restored from an earlier session (not made now): shown on the Track tab (issue #135).
    pub(super) cal_restored_from: Option<String>,
    /// When the saved guiding calibration was refused at restore (the pier side rule): shown on the guiding card, not as a notice.
    pub(super) cal_refused_from: Option<String>,
    /// The restored calibration is doubted (`calcheck`): the guiding corrections are compared with it.
    pub(super) cal_check: Option<crate::calcheck::Check>,
    /// Since when the camera has been away, while a calibration is in use.
    pub(super) camera_gone_since: Option<Instant>,
    /// The side of the pier the guiding calibration in use is for (measured on it, restored for it, or turned over to it): None when that is not known.
    pub(super) cal_side: Option<crate::calstore::Side>,
    /// What each guiding correction was expected to do and what the picture did (guidediag.rs): for the event log.
    pub(super) gdiag: crate::guidediag::Diag,
    pub(super) state: GuideState,
    pub(super) calibration: Option<Calibration>,
    /// Guiding that was running when the target was lost: target spot and calibration, resumed when the limb is found again.
    pub(super) hold: Option<(Vec2, Calibration)>,
    /// A guide pulse is running (or just ended): the image moves on purpose, so the gate must follow the measurements.
    pub(super) pulse: super::guide::Pulse,
    /// Last trustworthy guide position: when, where, and the guider's applied motion then.
    pub(super) last_good: Option<(Instant, Vec2, Vec2)>,
    /// While the Sun cannot be seen: the guider is fed a dead-reckoned position so the framing holds.
    pub(super) dead: Option<DeadReckoning>,
    /// What the mount does on its own, learned while guiding works.
    pub(super) drift_model: DriftModel,
    /// The polar alignment advice (issue #541): the Dec drift over the threshold, one way, for five minutes.
    pub(super) polar: skyctl_tracking::guiding::PolarWatch,
    /// Lane recordings: the last position seen in a long-exposure frame, to turn the next one into a displacement.
    pub(super) lane_prev: Option<(Instant, Vec2)>,
    /// when the running calibration was last given a measurement (or started): `calibration_blind`
    pub(super) cal_fed: Instant,
}

pub(super) struct SunUnit {
    /// Last trustworthy Sun measurement (with the frame size): held for the mask and overlays while clouds hide the limb.
    pub(super) model: crate::sunmodel::SunModel,
    pub(super) held: bool,
    /// Mean frame brightness (0..1) seen while the Sun was being measured well: what "good light" means for this setup.
    pub(super) good_level: Option<f64>,
    /// When the tracker started failing (it is only called lost after a couple of seconds: shadows come and go).
    pub(super) fail_since: Option<Instant>,
    pub(super) fail_saved: bool,
    pub(super) last_event: Instant,
    /// A slow average of the picture's brightness while it was normal: when the picture falls far below it (a shadow over the telescope, thick cloud)
    /// the limb fit finds edges in noise and the Sun model followed them (2026-11-26: 400 px off in seconds, then 300 px of wrong corrections).
    pub(super) bright_ref: f64,
    /// The share of the frame the target's disc covered while `bright_ref` was learned (the same average).
    pub(super) bright_cov: f64,
    /// Since when the tracker has been returning "held" (the fit jumped further than half a radius and was ignored)
    pub(super) held_since: Option<Instant>,
    /// The engine's own darkness decision of the last analysis (with its hysteresis)
    pub(super) dark_now: bool,
    /// the sensitivity (exposure times gain) when the picture last turned dark: a picture that is bright only because the exposure was raised since is not light
    pub(super) dark_sens: f64,
    pub(super) tracker: Option<Tracker>,
    pub(super) lost: bool,
    /// Debug aid: keep the frame (and what the software knew) whenever tracking is lost. Setting `debug.lost_frames`, on by default.
    pub(super) save_lost: bool,
    pub(super) lost_saved: u32,
    pub(super) last_lost_saved: Option<Instant>,
    pub(super) was_analysing: bool,
    /// Expected solar radius in pixels (from optics), used to make partial-disc fits reliable.
    pub(super) expected_radius: Option<f64>,
    /// Recent radii measured from the limb when the optics' radius did not fit the data (see `fit_limb_auto`).
    pub(super) radius_samples: std::collections::VecDeque<f64>,
    /// Median of those, used as the radius hint once it is stable: it fixes the radius-centre degeneracy of short arcs.
    pub(super) measured_radius: Option<f64>,
    /// The radius of the disc measured when the limb tracker was started on a whole disc (`whole_disc_radius`): it counts while a tracker runs.
    pub(super) disc_radius: Option<f64>,
    /// consecutive partial-limb fits that agreed with the optics: a measured size is forgotten only after a run of them
    pub(super) radius_agree: u32,
    pub(super) last_exposure_change: Instant,
}
