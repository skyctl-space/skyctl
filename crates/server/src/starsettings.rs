//! The star guider's corrections (ADR 0083, amendment of 2026-12-23): Dec guide mode, backlash compensation, minimum moves and aggressiveness.
//! They are a property of one guide camera (its optics and binning) on one mount, so they are stored under the same key as its calibration
//! ([`crate::calstore::Context`]) in the box's settings file, read when the guider starts and applied to a running one at its next frame.
//! The defaults are the guider as it was: Dec both ways, no compensation.

use crate::calstore::{Context, Side};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use skyctl_tracking::starguide::{DecMode, GuideParams, MAX_BACKLASH_MS};
use std::path::Path;

const KEY: &str = "star_guide_settings";

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PerAxis { pub ra: f64, pub dec: f64 }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Advanced { pub ra_hysteresis: f64, pub dec_resist_switch: bool, pub max_move_px: f64 }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// `both`, `north_only`, `south_only` or `off`.
    pub dec_mode: String,
    /// Added to the first Dec pulse after a reversal (milliseconds; 0 is off).
    pub backlash_ms: f64,
    /// The amount follows what the star does after it (less on an overshoot, more when nothing moved).
    pub backlash_adjust: bool,
    pub min_move_px: PerAxis,
    pub aggression: f64,
    pub advanced: Advanced,
    /// The side of the pier the telescope was on when the mode was chosen.
    pub dec_side: Option<Side>,
}

impl Default for Settings {
    fn default() -> Self {
        let p = GuideParams::default();
        Settings {
            dec_mode: "both".into(), backlash_ms: 0.0, backlash_adjust: true,
            min_move_px: PerAxis { ra: p.ra.min_move_px, dec: p.dec.min_move_px }, aggression: p.ra.aggression,
            advanced: Advanced { ra_hysteresis: p.ra.hysteresis, dec_resist_switch: p.dec.resist_switch, max_move_px: p.ra.max_move_px },
            dec_side: None,
        }
    }
}

/// A change: any subset of the settings.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Patch {
    pub dec_mode: Option<String>,
    pub backlash_ms: Option<f64>,
    pub backlash_adjust: Option<bool>,
    pub min_move_px: Option<PatchAxes>,
    pub aggression: Option<f64>,
    pub advanced: Option<PatchAdvanced>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PatchAxes { pub ra: Option<f64>, pub dec: Option<f64> }

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PatchAdvanced { pub ra_hysteresis: Option<f64>, pub dec_resist_switch: Option<bool>, pub max_move_px: Option<f64> }

pub fn parse(word: &str) -> Option<DecMode> {
    match word {
        "both" => Some(DecMode::Both),
        "north_only" => Some(DecMode::NorthOnly),
        "south_only" => Some(DecMode::SouthOnly),
        "off" => Some(DecMode::Off),
        _ => None,
    }
}

pub fn word(mode: DecMode) -> &'static str {
    match mode {
        DecMode::Both => "both",
        DecMode::NorthOnly => "north_only",
        DecMode::SouthOnly => "south_only",
        DecMode::Off => "off",
    }
}

impl Patch {
    pub fn is_empty(&self) -> bool {
        self.dec_mode.is_none() && self.backlash_ms.is_none() && self.backlash_adjust.is_none() && self.min_move_px.is_none() && self.aggression.is_none() && self.advanced.is_none()
    }
}

impl Settings {
    /// The settings with the change made, or the message key of what is wrong with it. `side_now` is recorded when the Dec mode is chosen.
    pub fn patched(&self, p: &Patch, side_now: Option<Side>) -> Result<Settings, &'static str> {
        let within = |v: f64, lo: f64, hi: f64, key: &'static str| if (lo..=hi).contains(&v) { Ok(v) } else { Err(key) };
        let mut s = self.clone();
        if let Some(m) = &p.dec_mode {
            parse(m).ok_or("error.guide.dec_mode")?;
            s.dec_mode = m.clone();
            s.dec_side = side_now;
        }
        if let Some(v) = p.backlash_ms { s.backlash_ms = within(v, 0.0, MAX_BACKLASH_MS, "error.guide.backlash_range")?; }
        if let Some(v) = p.backlash_adjust { s.backlash_adjust = v; }
        if let Some(a) = p.min_move_px {
            if let Some(v) = a.ra { s.min_move_px.ra = within(v, 0.0, 5.0, "error.guide.min_move_range")?; }
            if let Some(v) = a.dec { s.min_move_px.dec = within(v, 0.0, 5.0, "error.guide.min_move_range")?; }
        }
        if let Some(v) = p.aggression { s.aggression = within(v, 0.1, 1.0, "error.guide.aggression_range")?; }
        if let Some(a) = p.advanced {
            if let Some(v) = a.ra_hysteresis { s.advanced.ra_hysteresis = within(v, 0.0, 0.9, "error.guide.hysteresis_range")?; }
            if let Some(v) = a.dec_resist_switch { s.advanced.dec_resist_switch = v; }
            if let Some(v) = a.max_move_px { s.advanced.max_move_px = within(v, 0.5, 20.0, "error.guide.max_move_range")?; }
        }
        Ok(s)
    }

    /// North and south are chosen on one side of the pier. Where the mount's Dec guide command changes its sense on the sky with the side
    /// (`follows_pier`), the pulses swap on the other side. A side that is not known changes nothing.
    pub fn effective_mode(&self, side_now: Option<Side>, follows_pier: bool) -> DecMode {
        let mode = parse(&self.dec_mode).unwrap_or(DecMode::Both);
        let swap = follows_pier && matches!((self.dec_side, side_now), (Some(a), Some(b)) if a != b);
        match mode {
            DecMode::NorthOnly if swap => DecMode::SouthOnly,
            DecMode::SouthOnly if swap => DecMode::NorthOnly,
            m => m,
        }
    }

    /// The guider's parameters with these settings.
    pub fn params(&self, side_now: Option<Side>, follows_pier: bool) -> GuideParams {
        let mut p = GuideParams::default();
        p.ra.aggression = self.aggression;
        p.dec.aggression = self.aggression;
        p.ra.min_move_px = self.min_move_px.ra;
        p.dec.min_move_px = self.min_move_px.dec;
        p.ra.hysteresis = self.advanced.ra_hysteresis;
        p.dec.resist_switch = self.advanced.dec_resist_switch;
        p.ra.max_move_px = self.advanced.max_move_px;
        p.dec.max_move_px = self.advanced.max_move_px;
        p.dec_mode = self.effective_mode(side_now, follows_pier);
        p.dec_backlash_ms = self.backlash_ms.clamp(0.0, MAX_BACKLASH_MS);
        p.dec_backlash_adjust = self.backlash_adjust;
        p
    }
}

fn entries(file: &Path) -> Vec<Value> { crate::config::read(file).remove(KEY).and_then(|v| v.as_array().cloned()).unwrap_or_default() }

fn of(e: &Value) -> Option<Context> { e.get("context").and_then(|c| serde_json::from_value(c.clone()).ok()) }

/// The settings of this camera on this mount; the defaults when none were saved.
pub fn load(file: &Path, ctx: &Context) -> Settings {
    entries(file).iter().find(|e| of(e).as_ref() == Some(ctx)).and_then(|e| serde_json::from_value(e.get("settings")?.clone()).ok()).unwrap_or_default()
}

pub fn save(file: &Path, ctx: &Context, s: &Settings) -> Result<(), String> {
    let mut all = entries(file);
    all.retain(|e| of(e).as_ref() != Some(ctx));
    all.push(serde_json::json!({ "context": ctx, "settings": s }));
    // the newest few rigs are kept
    let drop = all.len().saturating_sub(16);
    all.drain(..drop);
    crate::config::set(file, KEY, Value::Array(all))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_the_guider_as_it_was_and_a_change_is_checked() {
        let d = Settings::default();
        let (p, was) = (d.params(None, true), GuideParams::default());
        assert_eq!((p.dec_mode, p.dec_backlash_ms, p.ra.min_move_px, p.dec.min_move_px, p.ra.aggression, p.ra.hysteresis), (was.dec_mode, 0.0, was.ra.min_move_px, was.dec.min_move_px, was.ra.aggression, was.ra.hysteresis));
        let patch = |j: &str| serde_json::from_str::<Patch>(j).unwrap();
        let s = d.patched(&patch(r#"{"dec_mode":"south_only","backlash_ms":3000,"min_move_px":{"dec":0.3},"advanced":{"max_move_px":4}}"#), None).unwrap();
        assert_eq!((s.dec_mode.as_str(), s.backlash_ms, s.min_move_px.ra, s.min_move_px.dec, s.advanced.max_move_px), ("south_only", 3000.0, d.min_move_px.ra, 0.3, 4.0));
        for (j, key) in [(r#"{"dec_mode":"north"}"#, "error.guide.dec_mode"), (r#"{"backlash_ms":3001}"#, "error.guide.backlash_range"), (r#"{"aggression":0}"#, "error.guide.aggression_range"), (r#"{"min_move_px":{"ra":9}}"#, "error.guide.min_move_range")] {
            assert_eq!(d.patched(&patch(j), None), Err(key), "{j}");
        }
        assert!(serde_json::from_str::<Patch>(r#"{"backlash":1}"#).is_err(), "a misspelt name is not silently ignored");
    }

    #[test]
    fn one_way_swaps_on_the_other_side_only_where_the_command_follows_the_pier() {
        let s = Settings { dec_mode: "north_only".into(), dec_side: Some(Side::East), ..Settings::default() };
        assert_eq!(s.effective_mode(Some(Side::East), true), DecMode::NorthOnly);
        assert_eq!(s.effective_mode(Some(Side::West), true), DecMode::SouthOnly);
        assert_eq!(s.effective_mode(Some(Side::West), false), DecMode::NorthOnly);
        assert_eq!(s.effective_mode(None, true), DecMode::NorthOnly);
        assert_eq!(Settings { dec_side: None, ..s }.effective_mode(Some(Side::West), true), DecMode::NorthOnly);
    }

    #[test]
    fn each_camera_and_mount_keeps_its_own() {
        let d = std::env::temp_dir().join(format!("skyctl-starset-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("cfg.json");
        let (a, b) = (Context::new("Guide cam", Some(240.0), Some(3.75), 1, "Mount X"), Context::new("Guide cam", Some(240.0), Some(3.75), 1, "Mount Y"));
        save(&f, &a, &Settings { backlash_ms: 500.0, ..Settings::default() }).unwrap();
        save(&f, &b, &Settings { dec_mode: "off".into(), ..Settings::default() }).unwrap();
        save(&f, &a, &Settings { backlash_ms: 700.0, ..Settings::default() }).unwrap();
        assert_eq!((load(&f, &a).backlash_ms, load(&f, &a).dec_mode.as_str(), load(&f, &b).dec_mode.as_str()), (700.0, "both", "off"));
        assert_eq!(entries(&f).len(), 2);
    }
}
