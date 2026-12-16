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
