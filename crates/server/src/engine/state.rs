use super::*;

pub(super) struct MountUnit {
    pub(super) mount: Option<Box<dyn Mount>>,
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
    /// From when the screen asks the owner to centre the object and say so (set when a Go to or a flip ends; it ends when an offset is learned, after 10 minutes, or when cleared).
    pub(super) prompt_after: Option<Instant>,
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
    pub(super) last_ntp_check: Instant,
}

pub(super) struct FocusUnit {
    pub(super) drivers: Vec<Box<dyn skyctl_core::FocuserDriver>>,
    pub(super) focuser: Option<OpenFocuser>,
    pub(super) last_poll: Instant,
    pub(super) last_try: Instant,
    pub(super) autofocus: Option<AutoFocus>,
    pub(super) autofocus_result: Option<AutofocusStatus>,
    pub(super) state: Option<FocusState>,
}

pub(super) struct WheelUnit {
    pub(super) drivers: Vec<Box<dyn skyctl_core::FilterWheelDriver>>,
    pub(super) wheel: Option<wheel::OpenWheel>,
    pub(super) settings: wheel::WheelSettings,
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
    /// Power: the sampler's snapshot, the settings, the awake lock and the state of the rules that read the battery and the supply (power.rs).
    pub(super) src: Arc<Mutex<crate::power::Snapshot>>,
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
