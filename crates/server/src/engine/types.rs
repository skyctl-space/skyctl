use super::*;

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
    pub(super) flip_unix: i64,
    /// How the turn-over was known: "the picture" or "assumed".
    pub(super) turned_over_from: &'static str,
}

impl FlipRotation {
    /// The sidecar fragment (`details.flip_rotation`) of a burst whose frames were turned by this flip.
    pub(super) fn sidecar(&self) -> Value {
        json!({ "rotated180": true, "flip_unix": self.flip_unix,
            "flip_utc": chrono::DateTime::from_timestamp(self.flip_unix, 0).map(|t| t.to_rfc3339()),
            "turned_over_from": self.turned_over_from })
    }
}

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

/// What the engine does not trust about a mount that has no absolute encoders (Sky-Watcher) after its link was lost and came back (issue #600): the
/// mount may have been switched off and on again somewhere else, and then its zero, which Home goes to, and its pointing model are wherever it
/// was switched on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum PowerOnDoubt {
    #[default]
    None,
    /// Nothing that depends on where the mount thinks it points is sent (Go to, flip, Home) until it is synced; Home until it is said to be at home.
    Position,
    /// Synced since: a Go to and a flip are safe again (the model is right), Home still goes to the power-on position and waits for the owner's word.
    HomeOnly,
}

/// Where the rate shown for the mount comes from (`status.mount.rate_source`): what the mount said, what the app set, the app's own record, or nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum RateSource {
    /// The mount's own answer when it was connected (ZWO `:GT#`, iOptron `:GLS#`).
    Read,
    /// The app chose it in this session (a rate or a Go to), or it is the one the app will send when tracking is switched on (the mount was not tracking when found).
    #[default]
    Set,
    /// The app's own record of the last rate set for this mount (a mount that cannot report it), kept across a restart.
    Record,
    /// The mount was found tracking and can neither say at what rate nor has a record: the app does not know and shows no rate.
    Unknown,
}

impl RateSource {
    pub(super) fn word(self) -> &'static str {
        match self { RateSource::Read => "read", RateSource::Set => "set", RateSource::Record => "record", RateSource::Unknown => "unknown" }
    }
}
