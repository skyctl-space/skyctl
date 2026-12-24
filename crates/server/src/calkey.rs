//! The settings a master dark or flat was taken with ("calibration key"), and what differs from the camera's state now.
//!
//! A dark only helps when it was taken with the same camera, region (size *and* position: hot pixels and vignetting belong to the
//! place on the sensor), bit depth, offset, gain and exposure, and at about the same sensor temperature. A flat depends on the camera,
//! region, bit depth, gain and the whole optical train (dust and vignetting), so it also names the optical setup. The key is written
//! into the master's note when it is taken, so it travels with the file; the comparison names each thing that differs.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Degrees Celsius a dark may differ from the sensor's current temperature before it is called different.
pub const TEMP_TOLERANCE_C: f64 = 3.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CalKey {
    /// Camera name as the driver reports it.
    pub camera: String,
    /// Region of the sensor: x, y, width, height.
    pub roi: Option<[u32; 4]>,
    pub exposure_us: Option<f64>,
    pub gain: Option<f64>,
    pub offset: Option<f64>,
    /// The camera was set to 16-bit output.
    pub bit16: Option<bool>,
    pub temp_c: Option<f64>,
    /// The named optical setup in use, when there is one.
    pub setup: Option<String>,
    /// The camera's binning (1 = none). Older notes do not have it.
    #[serde(default)]
    pub binning: Option<u32>,
    /// The filter in the light path (its name on the wheel) when the recording or the flat was taken. `None`: no wheel, or none recorded (every
    /// master from before filters). A flat belongs to a filter; a dark does not (it is taken in the dark), see ADR 0042.
    #[serde(default)]
    pub filter: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Dark,
    Flat,
}

/// Below this exposure a dark is mostly bias and pattern: one taken at another short exposure is used when none is exact (ADR 0033,
/// addendum of 2026-12-24).
pub const SHORT_EXPOSURE_US: f64 = 2000.0;

/// Both exposures are known and under 2 ms.
pub fn both_short(taken_us: Option<f64>, now_us: Option<f64>) -> bool {
    matches!((taken_us, now_us), (Some(a), Some(b)) if a < SHORT_EXPOSURE_US && b < SHORT_EXPOSURE_US)
}

/// A dark that is not exact but is applied all the same because both exposures are under 2 ms: nothing differs but the exposure (and
/// perhaps the temperature, which is applied anyway).
pub fn short_dark(differs: &[&str], taken_us: Option<f64>, now_us: Option<f64>) -> bool {
    both_short(taken_us, now_us) && differs.contains(&"exposure") && differs.iter().all(|d| *d == "exposure" || *d == "temperature")
}

fn close(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => (a - b).abs() <= 0.01 * a.abs().max(b.abs()).max(1.0),
        _ => true, // not known on one side: nothing to compare
    }
}

/// Whether a flat taken through `taken` does not fit a picture taken through `now` (ADR 0042). Two names differ when they are not the same
/// (case aside). A picture with NO filter (no wheel, or none recorded) takes every flat: what is not known on one side is not a difference, as for
/// the other settings, so a master from before filters keeps working on a camera without a wheel. A picture through a filter does NOT take a flat
/// with none recorded: it could be the flat of any other one.
fn filter_differs(taken: Option<&str>, now: Option<&str>) -> bool {
    match (taken, now) {
        (Some(a), Some(b)) => !a.trim().eq_ignore_ascii_case(b.trim()),
        (None, Some(_)) => true,
        _ => false,
    }
}

/// What differs between the settings a master was taken with and the camera's settings now, in words; empty when it fits. A flat does not
/// depend on the gain (ADR 0033, addendum of 2026-12-24): a dark does.
pub fn differences(taken: &CalKey, now: &CalKey, kind: Kind) -> Vec<&'static str> {
    let mut d = Vec::new();
    if taken.camera != now.camera {
        d.push("camera");
    }
    if taken.roi != now.roi && taken.roi.is_some() && now.roi.is_some() {
        d.push("region");
    }
    if taken.binning != now.binning && taken.binning.is_some() && now.binning.is_some() {
        d.push("binning");
    }
    if taken.bit16 != now.bit16 && taken.bit16.is_some() && now.bit16.is_some() {
        d.push("bit depth");
    }
    match kind {
        Kind::Dark => {
            if !close(taken.gain, now.gain) {
                d.push("gain");
            }
            if !close(taken.offset, now.offset) {
                d.push("offset");
            }
            if !close(taken.exposure_us, now.exposure_us) {
                d.push("exposure");
            }
            if let (Some(a), Some(b)) = (taken.temp_c, now.temp_c) {
                if (a - b).abs() > TEMP_TOLERANCE_C {
                    d.push("temperature");
                }
            }
        }
        Kind::Flat => {
            if let (Some(a), Some(b)) = (&taken.setup, &now.setup) {
                if a != b {
                    d.push("optical setup");
                }
            }
            if filter_differs(taken.filter.as_deref(), now.filter.as_deref()) {
                d.push("filter");
            }
        }
    }
    d
}

/// Reads the key from the note beside a master (`<stem>_master.png` has `<stem>.json`, with the key under `details.calibration_key`).
pub fn read_from_note(note: &Value) -> Option<CalKey> {
    let v = note.get("calibration_key").filter(|v| !v.is_null()).or_else(|| note.get("details")?.get("calibration_key"))?;
    serde_json::from_value(v.clone()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> CalKey {
        CalKey { camera: "ZWO ASI533MC Pro".into(), roi: Some([1248, 1248, 512, 512]), exposure_us: Some(8000.0), gain: Some(100.0), offset: Some(30.0), bit16: Some(true), temp_c: Some(18.0), setup: Some("c11-barlow2x".into()), binning: Some(1), filter: None }
    }

    #[test]
    fn a_short_dark_is_the_exposure_only_and_both_under_2_ms() {
        assert!(short_dark(&["exposure"], Some(1200.0), Some(1500.0)));
        assert!(short_dark(&["exposure", "temperature"], Some(100.0), Some(1999.0)));
        assert!(!short_dark(&["exposure"], Some(1200.0), Some(2000.0)), "2 ms is not under 2 ms");
        assert!(!short_dark(&["exposure"], Some(2500.0), Some(1500.0)));
        assert!(!short_dark(&["exposure", "gain"], Some(1200.0), Some(1500.0)));
        assert!(!short_dark(&["exposure"], None, Some(1500.0)));
    }

    #[test]
    fn a_flat_does_not_depend_on_the_gain_and_a_dark_does() {
        let mut other = key();
        other.gain = Some(300.0);
        assert!(differences(&key(), &other, Kind::Flat).is_empty());
        assert_eq!(differences(&key(), &other, Kind::Dark), vec!["gain"]);
    }

    #[test]
    fn the_same_settings_differ_in_nothing() {
        assert!(differences(&key(), &key(), Kind::Dark).is_empty());
        assert!(differences(&key(), &key(), Kind::Flat).is_empty());
    }

    #[test]
    fn a_dark_names_every_setting_that_differs() {
        let mut now = key();
        now.roi = Some([0, 0, 512, 512]); // the same size somewhere else on the sensor
        now.offset = Some(10.0);
        now.bit16 = Some(false);
        now.temp_c = Some(-10.0);
        assert_eq!(differences(&key(), &now, Kind::Dark), vec!["region", "bit depth", "offset", "temperature"]);
    }

    #[test]
    fn a_warm_dark_within_the_tolerance_fits_and_a_flat_ignores_offset_exposure_and_temperature() {
        let mut now = key();
        now.temp_c = Some(20.5);
        assert!(differences(&key(), &now, Kind::Dark).is_empty());
        now.offset = Some(5.0);
        now.exposure_us = Some(1.0);
        now.temp_c = Some(-20.0);
        assert!(differences(&key(), &now, Kind::Flat).is_empty());
    }

    #[test]
    fn a_flat_follows_the_optical_setup_and_the_camera() {
        let mut now = key();
        now.setup = Some("c11-native".into());
        assert_eq!(differences(&key(), &now, Kind::Flat), vec!["optical setup"]);
        now.camera = "Player One Apollo-M MINI".into();
        assert_eq!(differences(&key(), &now, Kind::Flat), vec!["camera", "optical setup"]);
    }

    #[test]
    fn a_flat_belongs_to_its_filter_and_a_dark_does_not() {
        let mut through_ha = key();
        through_ha.filter = Some("Ha".into());
        let mut now = key();
        now.filter = Some("OIII".into());
        assert_eq!(differences(&through_ha, &now, Kind::Flat), vec!["filter"]);
        assert!(differences(&through_ha, &now, Kind::Dark).is_empty(), "a dark is taken in the dark");
        now.filter = Some(" ha".into());
        assert!(differences(&through_ha, &now, Kind::Flat).is_empty(), "the same name, case and spaces aside");
        // no filter recorded on the master (old, or no wheel): it still serves a picture with no filter, but not one through a filter
        let old = key();
        assert!(differences(&old, &key(), Kind::Flat).is_empty());
        assert_eq!(differences(&old, &now, Kind::Flat), vec!["filter"]);
        // a master through a filter, a picture with the wheel absent or turning: not known, not a difference
        assert!(differences(&through_ha, &key(), Kind::Flat).is_empty());
    }

    #[test]
    fn what_is_not_known_on_one_side_is_not_a_difference() {
        let mut taken = key();
        taken.temp_c = None;
        taken.setup = None;
        taken.roi = None;
        let mut now = key();
        now.temp_c = Some(-10.0);
        assert!(differences(&taken, &now, Kind::Dark).is_empty());
        assert!(differences(&taken, &now, Kind::Flat).is_empty());
    }

    #[test]
    fn the_key_is_read_back_from_a_note() {
        let note = serde_json::json!({ "details": { "calibration_key": key() } });
        assert_eq!(read_from_note(&note), Some(key()));
        assert_eq!(read_from_note(&serde_json::json!({ "details": {} })), None);
    }
}
