//! The star guider's corrections (ADR 0083, amendment of 2026-12-23): Dec guide mode, backlash compensation, minimum moves and aggressiveness.
//! They are a property of one guide camera (its optics and binning) on one mount, so they are stored under the same key as its calibration
//! ([`crate::calstore::Context`]) in the box's settings file, read when the guider starts and applied to a running one at its next frame.
//! The defaults are the guider as it was: Dec both ways, no compensation.

use crate::calstore::{Context, Side};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use skyctl_tracking::phd2::smartmove::smart_default_or_unknown;
use skyctl_tracking::starguide::{AxisAlgo, AxisParams, DecMode, GuideParams, MAX_BACKLASH_MS};
use std::path::Path;

const KEY: &str = "star_guide_settings";

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PerAxis { pub ra: f64, pub dec: f64 }

/// Which axes have their minimum move on Auto: the smart default of the image scale (stage 4 of the PHD2 parity plan), followed live, not a
/// number copied once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoAxes { pub ra: bool, pub dec: bool }

/// The starting minimum move of the version 1 settings and of the first version 2 ones (`AxisParams` before stage 4): a saved value exactly
/// equal to it was a starting value nobody chose, so it is Auto now (plan section 9).
pub const OLD_DEFAULT_MIN_MOVE_PX: f64 = 0.15;

/// How one axis corrects (stage 2.4 of the PHD2 parity plan): PHD2's algorithm names, by their words in the API.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Algo {
    #[serde(rename = "hysteresis")]
    Hysteresis,
    /// Dec only, as in PHD2.
    #[serde(rename = "resist_switch")]
    ResistSwitch,
    #[serde(rename = "low_pass")]
    LowPass,
    #[serde(rename = "low_pass_2")]
    LowPass2,
    #[serde(rename = "z_filter")]
    ZFilter,
}

/// PHD2's defaults of the parameters (`guide_algorithm_*.cpp`): what an absent value means.
pub const DEFAULT_HYSTERESIS: f64 = 0.1;
pub const DEFAULT_AGGRESSION_HYSTERESIS: f64 = 0.7;
pub const DEFAULT_AGGRESSION_RESIST: f64 = 1.0;
pub const DEFAULT_SLOPE_WEIGHT: f64 = 5.0;
pub const DEFAULT_AGGRESSIVENESS: f64 = 80.0;
pub const DEFAULT_EXP_FACTOR: f64 = 2.0;
/// The safety layer's per-frame outlier guard (decision D2 of the plan: 10 px).
pub const DEFAULT_MAX_MOVE_PX: f64 = 10.0;
/// PHD2's default longest pulse, and its range.
pub const DEFAULT_MAX_PULSE_MS: f64 = 2500.0;
pub const PULSE_RANGE_MS: (f64, f64) = (50.0, 8000.0);

/// One axis: the algorithm and, for the values the person chose, their parameters. An absent value follows PHD2's default, so a future
/// change of a default reaches it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AxisChoice {
    pub algorithm: Algo,
    /// Hysteresis: the share of the last correction kept in the next, 0 to 0.99 (PHD2: 10 %).
    pub hysteresis: Option<f64>,
    /// Hysteresis: 0 to 2 (70 %); Resist Switch: 0.01 to 1 (100 %). PHD2 keeps one per algorithm; here a value out of the range of a newly chosen algorithm is dropped.
    pub aggression: Option<f64>,
    /// Low-pass: the weight of the slope, 0 to 20 (5).
    pub slope_weight: Option<f64>,
    /// Low-pass 2: a percentage, 0 to 100 (80).
    pub aggressiveness: Option<f64>,
    /// ZFilter: 1 to 20 (2).
    pub exp_factor: Option<f64>,
    /// Resist Switch: switch at once on a large deflection (on).
    pub fast_switch: Option<bool>,
}

impl AxisChoice {
    fn new(algorithm: Algo) -> AxisChoice { AxisChoice { algorithm, hysteresis: None, aggression: None, slope_weight: None, aggressiveness: None, exp_factor: None, fast_switch: None } }
    /// PHD2's default for RA.
    pub fn ra() -> AxisChoice { AxisChoice::new(Algo::Hysteresis) }
    /// PHD2's default for Dec.
    pub fn dec() -> AxisChoice { AxisChoice::new(Algo::ResistSwitch) }
    /// The aggression in use.
    pub fn aggression_now(&self) -> f64 { self.aggression.unwrap_or(if self.algorithm == Algo::ResistSwitch { DEFAULT_AGGRESSION_RESIST } else { DEFAULT_AGGRESSION_HYSTERESIS }) }
    fn hysteresis_now(&self) -> f64 { self.hysteresis.unwrap_or(DEFAULT_HYSTERESIS) }
    fn slope_weight_now(&self) -> f64 { self.slope_weight.unwrap_or(DEFAULT_SLOPE_WEIGHT) }
    fn aggressiveness_now(&self) -> f64 { self.aggressiveness.unwrap_or(DEFAULT_AGGRESSIVENESS) }
    fn exp_factor_now(&self) -> f64 { self.exp_factor.unwrap_or(DEFAULT_EXP_FACTOR) }
    fn fast_switch_now(&self) -> bool { self.fast_switch.unwrap_or(true) }

    /// Every value in use (the chosen ones and the defaults), for the answer.
    pub fn effective(&self) -> Value {
        serde_json::json!({
            "algorithm": self.algorithm, "hysteresis": self.hysteresis_now(), "aggression": self.aggression_now(), "slope_weight": self.slope_weight_now(),
            "aggressiveness": self.aggressiveness_now(), "exp_factor": self.exp_factor_now(), "fast_switch": self.fast_switch_now(),
        })
    }

    fn apply(&self, min_move_px: f64, max_move_px: f64) -> AxisParams {
        let mut a = if self.algorithm == Algo::ResistSwitch { AxisParams::dec() } else { AxisParams::ra() };
        a.min_move_px = min_move_px;
        a.max_move_px = max_move_px;
        a.resist_switch = self.algorithm == Algo::ResistSwitch;
        a.algorithm = match self.algorithm { Algo::LowPass => AxisAlgo::LowPass, Algo::LowPass2 => AxisAlgo::LowPass2, Algo::ZFilter => AxisAlgo::ZFilter, _ => AxisAlgo::Standard };
        a.aggression = self.aggression_now();
        a.hysteresis = if self.algorithm == Algo::Hysteresis { self.hysteresis_now() } else { 0.0 };
        a.fast_switch = self.fast_switch_now();
        a.slope_weight = self.slope_weight_now();
        a.aggressiveness = self.aggressiveness_now();
        a.exp_factor = self.exp_factor_now();
        a
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The version of the saved shape: 2 is this one (1, a single aggressiveness and `advanced`, is read and migrated).
    pub v: u32,
    /// `both`, `north_only`, `south_only` or `off`.
    pub dec_mode: String,
    /// Added to the first Dec pulse after a reversal (milliseconds; 0 is off).
    pub backlash_ms: f64,
    /// The amount follows what the star does after it (less on an overshoot, more when nothing moved).
    pub backlash_adjust: bool,
    /// The minimum moves the person typed (pixels). An axis on Auto (`min_move_auto`) does not use its number; it is kept in the file only
    /// so that a version before Auto reads something sensible.
    pub min_move_px: PerAxis,
    /// Auto: PHD2's smart default of the guide camera's image scale, `max(0.1515 + 0.1548 / scale, 0.15)`. The default of every axis.
    pub min_move_auto: AutoAxes,
    pub ra: AxisChoice,
    pub dec: AxisChoice,
    /// PHD2's Max RA and Max Dec Duration (milliseconds, 50 to 8000; absent is 2500). Over Bluetooth the computer cuts a pulse shorter (decision D4).
    pub max_ra_ms: Option<f64>,
    pub max_dec_ms: Option<f64>,
    /// The safety layer's outlier guard, not PHD2's: a frame that says the star jumped further is not acted on (absent is 10 px).
    pub max_move_px: Option<f64>,
    /// Stage 7: read only a box around the star while guiding (PHD2's Use Subframes; off by default, as PHD2's). Only where the guide camera reports a region of interest.
    pub subframes: bool,
    /// The side of the pier the telescope was on when the mode was chosen.
    pub dec_side: Option<Side>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            v: 2, dec_mode: "both".into(), backlash_ms: 0.0, backlash_adjust: true,
            min_move_px: PerAxis { ra: OLD_DEFAULT_MIN_MOVE_PX, dec: OLD_DEFAULT_MIN_MOVE_PX }, min_move_auto: AutoAxes { ra: true, dec: true },
            ra: AxisChoice::ra(), dec: AxisChoice::dec(), max_ra_ms: None, max_dec_ms: None, max_move_px: None, subframes: false, dec_side: None,
        }
    }
}

/// The settings saved before version 2 (one aggressiveness, `advanced`). Only read, to be migrated.
#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
struct V1 {
    dec_mode: String,
    backlash_ms: f64,
    backlash_adjust: bool,
    min_move_px: PerAxis,
    aggression: f64,
    advanced: V1Advanced,
    dec_side: Option<Side>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(default)]
struct V1Advanced { ra_hysteresis: f64, dec_resist_switch: bool, max_move_px: f64 }

impl Default for V1Advanced {
    fn default() -> Self { V1Advanced { ra_hysteresis: 0.1, dec_resist_switch: true, max_move_px: 5.0 } }
}

impl Default for V1 {
    fn default() -> Self {
        let d = Settings::default();
        V1 { dec_mode: d.dec_mode, backlash_ms: 0.0, backlash_adjust: true, min_move_px: d.min_move_px, aggression: 0.7, advanced: V1Advanced { ra_hysteresis: 0.1, dec_resist_switch: true, max_move_px: 5.0 }, dec_side: None }
    }
}

fn is(v: f64, old_default: f64) -> bool { (v - old_default).abs() < 1e-9 }

impl Settings {
    /// What was saved, in the shape of version 2: a version 1 entry is migrated here in memory (the file is rewritten when the person next saves, so an older
    /// version can still read it). A value equal to the old default was a starting value nobody chose: it follows PHD2's default now (plan, section 9).
    pub fn from_stored(v: &Value) -> Option<Settings> {
        if v.get("v").and_then(Value::as_u64) == Some(2) {
            let mut s: Settings = serde_json::from_value(v.clone()).ok()?;
            // a version 2 entry saved before Auto existed wrote every minimum move as a number: the starting value is Auto now
            if v.get("min_move_auto").is_none() { s.min_move_auto = AutoAxes { ra: is(s.min_move_px.ra, OLD_DEFAULT_MIN_MOVE_PX), dec: is(s.min_move_px.dec, OLD_DEFAULT_MIN_MOVE_PX) }; }
            return Some(s);
        }
        let o: V1 = serde_json::from_value(v.clone()).ok()?;
        let auto = AutoAxes { ra: is(o.min_move_px.ra, OLD_DEFAULT_MIN_MOVE_PX), dec: is(o.min_move_px.dec, OLD_DEFAULT_MIN_MOVE_PX) };
        let mut s = Settings { dec_mode: o.dec_mode, backlash_ms: o.backlash_ms, backlash_adjust: o.backlash_adjust, min_move_px: o.min_move_px, min_move_auto: auto, dec_side: o.dec_side, ..Settings::default() };
        let chosen = (!is(o.aggression, 0.7)).then_some(o.aggression);
        s.ra.aggression = chosen;
        s.dec.aggression = chosen;
        s.ra.hysteresis = (!is(o.advanced.ra_hysteresis, 0.1)).then_some(o.advanced.ra_hysteresis);
        if o.advanced.dec_resist_switch { s.dec.algorithm = Algo::ResistSwitch } else { s.dec.algorithm = Algo::Hysteresis; s.dec.hysteresis = Some(0.0) }
        s.max_move_px = (!is(o.advanced.max_move_px, 5.0)).then_some(o.advanced.max_move_px);
        Some(s)
    }

    /// The minimum moves in use (pixels): an axis on Auto follows the image scale (0.2 while the optics are not known, as PHD2).
    pub fn min_move(&self, scale_arcsec_px: Option<f64>) -> PerAxis {
        let smart = smart_default_or_unknown(scale_arcsec_px);
        PerAxis { ra: if self.min_move_auto.ra { smart } else { self.min_move_px.ra }, dec: if self.min_move_auto.dec { smart } else { self.min_move_px.dec } }
    }

    /// The answer of `GET /api/guide/settings`: every value in use. `scale_arcsec_px` is the guide camera's image scale, when its optics are set.
    pub fn document(&self, scale_arcsec_px: Option<f64>) -> Value {
        serde_json::json!({
            "v": 2, "dec_mode": self.dec_mode, "backlash_ms": self.backlash_ms, "backlash_adjust": self.backlash_adjust, "min_move_px": self.min_move(scale_arcsec_px),
            "min_move_auto": self.min_move_auto, "min_move_smart_px": smart_default_or_unknown(scale_arcsec_px), "scale_arcsec_px": scale_arcsec_px.filter(|s| s.is_finite() && *s > 0.0),
            "ra": self.ra.effective(), "dec": self.dec.effective(),
            "max_ra_ms": self.max_ra_ms.unwrap_or(DEFAULT_MAX_PULSE_MS), "max_dec_ms": self.max_dec_ms.unwrap_or(DEFAULT_MAX_PULSE_MS),
            "max_move_px": self.max_move_px.unwrap_or(DEFAULT_MAX_MOVE_PX), "subframes": self.subframes,
        })
    }
}

/// A change: any subset of the settings. `aggression` and `advanced` are the version 1 shape, still read for one release (`deprecated`).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Patch {
    pub dec_mode: Option<String>,
    pub backlash_ms: Option<f64>,
    pub backlash_adjust: Option<bool>,
    pub min_move_px: Option<PatchAxes>,
    /// `true` puts an axis back on Auto; `false` keeps the value in use as the person's own. A number for the same axis in `min_move_px` is the
    /// person's own and wins over a `false`, and `true` wins over a number.
    pub min_move_auto: Option<PatchAuto>,
    pub ra: Option<PatchAxis>,
    pub dec: Option<PatchAxis>,
    pub max_ra_ms: Option<f64>,
    pub max_dec_ms: Option<f64>,
    pub max_move_px: Option<f64>,
    pub subframes: Option<bool>,
    pub aggression: Option<f64>,
    pub advanced: Option<PatchAdvanced>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PatchAxes { pub ra: Option<f64>, pub dec: Option<f64> }

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PatchAuto { pub ra: Option<bool>, pub dec: Option<bool> }

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PatchAxis {
    pub algorithm: Option<Algo>,
    pub hysteresis: Option<f64>,
    pub aggression: Option<f64>,
    pub slope_weight: Option<f64>,
    pub aggressiveness: Option<f64>,
    pub exp_factor: Option<f64>,
    pub fast_switch: Option<bool>,
}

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
        self.dec_mode.is_none() && self.backlash_ms.is_none() && self.backlash_adjust.is_none() && self.min_move_px.is_none() && self.min_move_auto.is_none() && self.ra.is_none() && self.dec.is_none()
            && self.max_ra_ms.is_none() && self.max_dec_ms.is_none() && self.max_move_px.is_none() && self.subframes.is_none() && self.aggression.is_none() && self.advanced.is_none()
    }

    /// The change uses the version 1 names (`aggression`, `advanced`); they are read for one release.
    pub fn deprecated(&self) -> bool { self.aggression.is_some() || self.advanced.is_some() }
}

fn within(v: f64, lo: f64, hi: f64, key: &'static str) -> Result<f64, &'static str> { if (lo..=hi).contains(&v) { Ok(v) } else { Err(key) } }

/// The range of the aggression of an algorithm (PHD2's: Hysteresis 0 to 2, Resist Switch 0.01 to 1 as its dialog has it).
fn aggression_range(a: Algo) -> (f64, f64, &'static str) {
    if a == Algo::ResistSwitch { (0.01, 1.0, "error.guide.aggression_resist_range") } else { (0.0, 2.0, "error.guide.aggression_range") }
}

impl AxisChoice {
    /// The axis with the change made. A value of another algorithm is kept (PHD2 keeps them too) except an aggression the new algorithm cannot take.
    fn patched(&self, p: &PatchAxis, is_dec: bool) -> Result<AxisChoice, &'static str> {
        let mut c = *self;
        if let Some(a) = p.algorithm {
            if a == Algo::ResistSwitch && !is_dec { return Err("error.guide.algorithm_ra"); }
            c.algorithm = a;
        }
        if let Some(v) = p.hysteresis { c.hysteresis = Some(within(v, 0.0, 0.99, "error.guide.hysteresis_range")?); }
        if let Some(v) = p.slope_weight { c.slope_weight = Some(within(v, 0.0, 20.0, "error.guide.slope_range")?); }
        if let Some(v) = p.aggressiveness { c.aggressiveness = Some(within(v, 0.0, 100.0, "error.guide.aggressiveness_range")?); }
        if let Some(v) = p.exp_factor { c.exp_factor = Some(within(v, 1.0, 20.0, "error.guide.exp_factor_range")?); }
        if let Some(v) = p.fast_switch { c.fast_switch = Some(v); }
        let (lo, hi, key) = aggression_range(c.algorithm);
        match p.aggression {
            Some(v) => c.aggression = Some(within(v, lo, hi, key)?),
            None => if c.aggression.is_some_and(|v| !(lo..=hi).contains(&v)) { c.aggression = None },
        }
        Ok(c)
    }
}

impl Settings {
    /// The settings with the change made, or the message key of what is wrong with it. `side_now` is recorded when the Dec mode is chosen.
    pub fn patched(&self, p: &Patch, side_now: Option<Side>, scale_arcsec_px: Option<f64>) -> Result<Settings, &'static str> {
        let mut s = self.clone();
        s.v = 2;
        if let Some(m) = &p.dec_mode {
            parse(m).ok_or("error.guide.dec_mode")?;
            s.dec_mode = m.clone();
            s.dec_side = side_now;
        }
        if let Some(v) = p.backlash_ms { s.backlash_ms = within(v, 0.0, MAX_BACKLASH_MS, "error.guide.backlash_range")?; }
        if let Some(v) = p.backlash_adjust { s.backlash_adjust = v; }
        // a number is the person's own; Auto false alone keeps the value in use as their own; Auto true wins
        let in_use = self.min_move(scale_arcsec_px);
        if let Some(a) = p.min_move_px {
            if let Some(v) = a.ra { s.min_move_px.ra = within(v, 0.0, 20.0, "error.guide.min_move_range")?; s.min_move_auto.ra = false; }
            if let Some(v) = a.dec { s.min_move_px.dec = within(v, 0.0, 20.0, "error.guide.min_move_range")?; s.min_move_auto.dec = false; }
        }
        if let Some(a) = p.min_move_auto {
            if let Some(on) = a.ra {
                if !on && self.min_move_auto.ra && p.min_move_px.and_then(|x| x.ra).is_none() { s.min_move_px.ra = in_use.ra; }
                s.min_move_auto.ra = on;
            }
            if let Some(on) = a.dec {
                if !on && self.min_move_auto.dec && p.min_move_px.and_then(|x| x.dec).is_none() { s.min_move_px.dec = in_use.dec; }
                s.min_move_auto.dec = on;
            }
        }
        // the version 1 names first, so the version 2 ones of the same request win
        if let Some(v) = p.aggression {
            let v = within(v, 0.01, 1.0, "error.guide.aggression_resist_range")?;
            s.ra.aggression = Some(v);
            s.dec.aggression = Some(v);
        }
        if let Some(a) = p.advanced {
            if let Some(v) = a.ra_hysteresis { s.ra.hysteresis = Some(within(v, 0.0, 0.99, "error.guide.hysteresis_range")?); }
            if let Some(on) = a.dec_resist_switch {
                s.dec.algorithm = if on { Algo::ResistSwitch } else { Algo::Hysteresis };
                if !on { s.dec.hysteresis = Some(0.0); }
            }
            if let Some(v) = a.max_move_px { s.max_move_px = Some(within(v, 0.5, 20.0, "error.guide.max_move_range")?); }
        }
        if let Some(a) = &p.ra { s.ra = s.ra.patched(a, false)?; }
        if let Some(a) = &p.dec { s.dec = s.dec.patched(a, true)?; }
        if let Some(v) = p.max_ra_ms { s.max_ra_ms = Some(within(v, PULSE_RANGE_MS.0, PULSE_RANGE_MS.1, "error.guide.pulse_range")?); }
        if let Some(v) = p.max_dec_ms { s.max_dec_ms = Some(within(v, PULSE_RANGE_MS.0, PULSE_RANGE_MS.1, "error.guide.pulse_range")?); }
        if let Some(v) = p.max_move_px { s.max_move_px = Some(within(v, 0.5, 20.0, "error.guide.max_move_range")?); }
        if let Some(v) = p.subframes { s.subframes = v; }
        // PHD2's Resist Switch refuses a minimum move of 0 (and would silently use its default of 0.2)
        if s.dec.algorithm == Algo::ResistSwitch && s.min_move(scale_arcsec_px).dec <= 0.0 { return Err("error.guide.min_move_resist"); }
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

    /// The guider's parameters with these settings (the longest pulses are the person's; the engine lowers them for the link).
    pub fn params(&self, side_now: Option<Side>, follows_pier: bool, scale_arcsec_px: Option<f64>) -> GuideParams {
        let mut p = GuideParams::default();
        let cap = self.max_move_px.unwrap_or(DEFAULT_MAX_MOVE_PX);
        let min_move = self.min_move(scale_arcsec_px);
        p.ra = self.ra.apply(min_move.ra, cap);
        p.dec = self.dec.apply(min_move.dec, cap);
        p.max_ra_ms = self.max_ra_ms.unwrap_or(DEFAULT_MAX_PULSE_MS);
        p.max_dec_ms = self.max_dec_ms.unwrap_or(DEFAULT_MAX_PULSE_MS);
        p.dec_mode = self.effective_mode(side_now, follows_pier);
        p.dec_backlash_ms = self.backlash_ms.clamp(0.0, MAX_BACKLASH_MS);
        p.dec_backlash_adjust = self.backlash_adjust;
        p
    }
}

fn entries(file: &Path) -> Vec<Value> { crate::config::read(file).remove(KEY).and_then(|v| v.as_array().cloned()).unwrap_or_default() }

fn of(e: &Value) -> Option<Context> { e.get("context").and_then(|c| serde_json::from_value(c.clone()).ok()) }

/// What the migration of a version 1 entry changed in how guiding behaves (plan section 9): the Dec aggressiveness (percent) where the old default was
/// kept and PHD2's is a different number, and the largest move a frame (pixels) where the old default was kept.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Migrated { pub dec_aggression_pct: Option<f64>, pub max_move_px: Option<f64> }

/// What migrating this stored entry changes, or `None` when it is a version 2 entry or nothing it holds behaves differently now (a person's own values are kept).
pub fn migration_change(stored: &Value) -> Option<Migrated> {
    if stored.get("v").and_then(Value::as_u64) == Some(2) { return None; }
    let old: V1 = serde_json::from_value(stored.clone()).ok()?;
    let new = Settings::from_stored(stored)?;
    let dec = new.dec.aggression_now();
    let max = new.max_move_px.unwrap_or(DEFAULT_MAX_MOVE_PX);
    let m = Migrated {
        dec_aggression_pct: ((dec - old.aggression).abs() > 1e-9).then(|| (dec * 100.0).round()),
        max_move_px: ((max - old.advanced.max_move_px).abs() > 1e-9).then_some(max),
    };
    (m.dec_aggression_pct.is_some() || m.max_move_px.is_some()).then_some(m)
}

/// The migration's change for this camera on this mount, when its saved entry is still a version 1 one (it is rewritten when the person next saves).
pub fn stored_migration_change(file: &Path, ctx: &Context) -> Option<Migrated> {
    entries(file).iter().find(|e| of(e).as_ref() == Some(ctx)).and_then(|e| migration_change(e.get("settings")?))
}

/// The minimum moves (pixels) a saved entry that was made before Auto existed has now, when moving an untouched 0.15 to Auto changed one of them by
/// more than 0.004 px (`None` for an entry that has the Auto flag already, or nothing saved, or nothing that changed). One-time notice of plan section 9.
pub fn stored_min_move_change(file: &Path, ctx: &Context, scale_arcsec_px: Option<f64>) -> Option<PerAxis> {
    let entry = entries(file).into_iter().find(|e| of(e).as_ref() == Some(ctx))?;
    let stored = entry.get("settings")?;
    if stored.get("min_move_auto").is_some() { return None; }
    let s = Settings::from_stored(stored)?;
    let now = s.min_move(scale_arcsec_px);
    let changed = |auto: bool, v: f64| auto && (v - OLD_DEFAULT_MIN_MOVE_PX).abs() > 0.004;
    (changed(s.min_move_auto.ra, now.ra) || changed(s.min_move_auto.dec, now.dec)).then_some(now)
}

/// The settings of this camera on this mount; the defaults when none were saved.
pub fn load(file: &Path, ctx: &Context) -> Settings {
    entries(file).iter().find(|e| of(e).as_ref() == Some(ctx)).and_then(|e| Settings::from_stored(e.get("settings")?)).unwrap_or_default()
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

    fn patch(j: &str) -> Patch { serde_json::from_str::<Patch>(j).unwrap() }

    #[test]
    fn the_defaults_are_phd2s_and_a_change_is_checked() {
        let d = Settings::default();
        let (p, was) = (d.params(None, true, None), GuideParams::default());
        // the minimum moves are on Auto: 0.2 px while the optics are not known, as PHD2
        assert_eq!((p.dec_mode, p.dec_backlash_ms, p.ra.min_move_px, p.dec.min_move_px), (was.dec_mode, 0.0, 0.2, 0.2));
        // PHD2's defaults: RA Hysteresis 70 % and 10 %, Dec Resist Switch 100 % with fast switch, 2500 ms, and our guard of 10 px (decision D2)
        assert_eq!((p.ra.resist_switch, p.ra.aggression, p.ra.hysteresis), (false, 0.7, 0.1));
        assert_eq!((p.dec.resist_switch, p.dec.aggression, p.dec.fast_switch, p.max_ra_ms, p.max_dec_ms, p.ra.max_move_px), (true, 1.0, true, 2500.0, 2500.0, 10.0));
        let s = d.patched(&patch(r#"{"dec_mode":"south_only","backlash_ms":3000,"min_move_px":{"dec":0.3},"max_move_px":4}"#), None, None).unwrap();
        assert_eq!((s.dec_mode.as_str(), s.backlash_ms, s.min_move_auto, s.min_move_px.dec, s.max_move_px), ("south_only", 3000.0, AutoAxes { ra: true, dec: false }, 0.3, Some(4.0)));
        for (j, key) in [
            (r#"{"dec_mode":"north"}"#, "error.guide.dec_mode"), (r#"{"backlash_ms":3001}"#, "error.guide.backlash_range"), (r#"{"aggression":0}"#, "error.guide.aggression_resist_range"),
            (r#"{"min_move_px":{"ra":21}}"#, "error.guide.min_move_range"), (r#"{"min_move_px":{"dec":0}}"#, "error.guide.min_move_resist"),
            (r#"{"ra":{"algorithm":"resist_switch"}}"#, "error.guide.algorithm_ra"),
            (r#"{"ra":{"hysteresis":1}}"#, "error.guide.hysteresis_range"), (r#"{"ra":{"aggression":2.1}}"#, "error.guide.aggression_range"), (r#"{"dec":{"aggression":1.5}}"#, "error.guide.aggression_resist_range"),
            (r#"{"ra":{"slope_weight":20.5}}"#, "error.guide.slope_range"), (r#"{"ra":{"aggressiveness":100.5}}"#, "error.guide.aggressiveness_range"), (r#"{"ra":{"exp_factor":0.9}}"#, "error.guide.exp_factor_range"),
            (r#"{"max_ra_ms":49}"#, "error.guide.pulse_range"), (r#"{"max_dec_ms":8001}"#, "error.guide.pulse_range"),
        ] {
            assert_eq!(d.patched(&patch(j), None, None), Err(key), "{j}");
        }
        assert!(serde_json::from_str::<Patch>(r#"{"backlash":1}"#).is_err(), "a misspelt name is not silently ignored");
        assert!(serde_json::from_str::<Patch>(r#"{"ra":{"algorithm":"median"}}"#).is_err());
    }

    #[test]
    fn each_axis_chooses_its_algorithm_and_only_that_ones_values_reach_the_guider() {
        let s = Settings::default().patched(&patch(r#"{"ra":{"algorithm":"low_pass_2","aggressiveness":60},"dec":{"algorithm":"z_filter","exp_factor":3.5},"max_dec_ms":1200}"#), None, None).unwrap();
        let p = s.params(None, true, None);
        assert_eq!((p.ra.algorithm, p.ra.aggressiveness, p.dec.algorithm, p.dec.exp_factor, p.dec.resist_switch, p.max_dec_ms), (AxisAlgo::LowPass2, 60.0, AxisAlgo::ZFilter, 3.5, false, 1200.0));
        // a value of another algorithm is kept for when it is chosen again; an aggression its range refuses is not
        let s = s.patched(&patch(r#"{"ra":{"algorithm":"hysteresis","aggression":1.6}}"#), None, None).unwrap();
        assert_eq!((s.ra.algorithm, s.ra.aggressiveness, s.ra.aggression), (Algo::Hysteresis, Some(60.0), Some(1.6)));
        let d = s.patched(&patch(r#"{"dec":{"algorithm":"hysteresis","aggression":1.6}}"#), None, None).unwrap().patched(&patch(r#"{"dec":{"algorithm":"resist_switch"}}"#), None, None).unwrap();
        assert_eq!((d.dec.algorithm, d.dec.aggression, d.dec.aggression_now()), (Algo::ResistSwitch, None, 1.0));
        let doc = s.document(None);
        assert_eq!((doc["ra"]["algorithm"].as_str(), doc["dec"]["algorithm"].as_str(), doc["ra"]["aggression"].as_f64(), doc["max_ra_ms"].as_f64()), (Some("hysteresis"), Some("z_filter"), Some(1.6), Some(2500.0)));
    }

    /// Plan section 9: the six version 1 entries and what they become.
    #[test]
    fn a_version_1_entry_is_migrated_and_a_starting_value_follows_the_new_default() {
        let m = |j: &str| Settings::from_stored(&serde_json::from_str(j).unwrap()).unwrap();
        let all_default = m(r#"{"dec_mode":"both","backlash_ms":0,"backlash_adjust":true,"min_move_px":{"ra":0.15,"dec":0.15},"aggression":0.7,"advanced":{"ra_hysteresis":0.1,"dec_resist_switch":true,"max_move_px":5},"dec_side":null}"#);
        assert_eq!(all_default, Settings::default());
        assert_eq!(all_default.params(None, true, None).dec.aggression, 1.0);
        let custom = m(r#"{"aggression":0.4,"advanced":{"ra_hysteresis":0.3,"dec_resist_switch":true,"max_move_px":5}}"#);
        assert_eq!((custom.ra.aggression, custom.dec.aggression, custom.ra.hysteresis, custom.dec.algorithm), (Some(0.4), Some(0.4), Some(0.3), Algo::ResistSwitch));
        let no_resist = m(r#"{"advanced":{"ra_hysteresis":0.1,"dec_resist_switch":false,"max_move_px":5}}"#);
        let p = no_resist.params(None, true, None);
        assert_eq!((no_resist.dec.algorithm, p.dec.resist_switch, p.dec.hysteresis, p.dec.aggression), (Algo::Hysteresis, false, 0.0, 0.7));
        let own = m(r#"{"min_move_px":{"ra":0.4,"dec":0.25}}"#);
        assert_eq!((own.min_move_px, own.min_move_auto), (PerAxis { ra: 0.4, dec: 0.25 }, AutoAxes { ra: false, dec: false }));
        // only the axis that still holds the old starting value goes to Auto
        assert_eq!(m(r#"{"min_move_px":{"ra":0.15,"dec":0.25}}"#).min_move_auto, AutoAxes { ra: true, dec: false });
        assert_eq!(m(r#"{"advanced":{"ra_hysteresis":0.1,"dec_resist_switch":true,"max_move_px":8}}"#).max_move_px, Some(8.0));
        let unknown = m(r#"{"dec_mode":"north_only","something_new":1}"#);
        assert_eq!((unknown.dec_mode.as_str(), unknown.v), ("north_only", 2));
        // a version 2 entry of stage 2.4, saved before Auto existed, wrote every minimum move as a number: 0.15 was the starting value
        let v2 = |j: &str| Settings::from_stored(&serde_json::from_str(j).unwrap()).unwrap();
        assert_eq!(v2(r#"{"v":2,"min_move_px":{"ra":0.15,"dec":0.15}}"#).min_move_auto, AutoAxes { ra: true, dec: true });
        assert_eq!(v2(r#"{"v":2,"min_move_px":{"ra":0.15,"dec":0.3}}"#).min_move_auto, AutoAxes { ra: true, dec: false });
        // one that has the flag is taken as it is: a person who typed 0.15 after Auto existed keeps it
        assert_eq!(v2(r#"{"v":2,"min_move_px":{"ra":0.15,"dec":0.15},"min_move_auto":{"ra":false,"dec":true}}"#).min_move_auto, AutoAxes { ra: false, dec: true });
        // a version 2 entry is read as it is, and it is what is written back
        let again = Settings::from_stored(&serde_json::to_value(&custom).unwrap()).unwrap();
        assert_eq!(again, custom);
        assert_eq!(serde_json::to_value(&custom).unwrap()["v"], 2);
    }

    /// The one-time notice's content: only what behaves differently now, and only for a version 1 entry.
    #[test]
    fn the_migration_says_what_changed_and_only_that() {
        let c = |j: &str| migration_change(&serde_json::from_str(j).unwrap());
        // every default kept: Dec 70 % becomes 100 %, and the largest move 5 becomes 10 px
        assert_eq!(c(r#"{"aggression":0.7,"advanced":{"ra_hysteresis":0.1,"dec_resist_switch":true,"max_move_px":5}}"#), Some(Migrated { dec_aggression_pct: Some(100.0), max_move_px: Some(10.0) }));
        assert_eq!(c(r#"{}"#), Some(Migrated { dec_aggression_pct: Some(100.0), max_move_px: Some(10.0) }));
        // an own aggression goes to both axes as it was, so nothing about Dec changes; an own largest move is kept
        assert_eq!(c(r#"{"aggression":0.4,"advanced":{"ra_hysteresis":0.1,"dec_resist_switch":true,"max_move_px":8}}"#), None);
        assert_eq!(c(r#"{"aggression":0.4}"#), Some(Migrated { dec_aggression_pct: None, max_move_px: Some(10.0) }));
        assert_eq!(c(r#"{"aggression":0.6,"advanced":{"ra_hysteresis":0.1,"dec_resist_switch":false,"max_move_px":5}}"#), Some(Migrated { dec_aggression_pct: None, max_move_px: Some(10.0) }));
        // without Resist Switch the Dec default stays 70 %
        assert_eq!(c(r#"{"aggression":0.7,"advanced":{"ra_hysteresis":0.1,"dec_resist_switch":false,"max_move_px":7}}"#), None);
        // a version 2 entry has nothing to say
        assert_eq!(migration_change(&serde_json::to_value(Settings::default()).unwrap()), None);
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
    /// Stage 4: Auto is a state that follows the image scale; a typed number stays whatever the optics do.
    #[test]
    fn auto_follows_the_scale_and_a_typed_number_stays() {
        let d = Settings::default();
        assert_eq!(d.min_move_auto, AutoAxes { ra: true, dec: true });
        // PHD2's smart default: max(0.1515 + 0.1548 / scale, 0.15)
        let at = |scale: Option<f64>| d.min_move(scale);
        assert!((at(Some(1.2)).ra - 0.2805).abs() < 1e-12 && (at(Some(1.2)).dec - 0.2805).abs() < 1e-12);
        assert_eq!(at(None).ra, 0.2);
        assert!(at(Some(4.0)).ra < at(Some(1.2)).ra);
        // the guider gets the number in use, and it follows the scale when the optics change
        assert_eq!(d.params(None, true, Some(1.2)).ra.min_move_px, at(Some(1.2)).ra);
        assert_eq!(d.params(None, true, Some(4.0)).dec.min_move_px, at(Some(4.0)).dec);
        // typing a number leaves Auto for that axis only; the other still follows
        let s = d.patched(&patch(r#"{"min_move_px":{"dec":0.35}}"#), None, Some(1.2)).unwrap();
        assert_eq!(s.min_move_auto, AutoAxes { ra: true, dec: false });
        let m = s.min_move(Some(4.0));
        assert_eq!((m.dec, m.ra), (0.35, at(Some(4.0)).ra));
        // back to Auto; or "not Auto" alone keeps the number that was in use as the person's own
        let back = s.patched(&patch(r#"{"min_move_auto":{"dec":true}}"#), None, Some(1.2)).unwrap();
        assert_eq!(back.min_move_auto, AutoAxes { ra: true, dec: true });
        let frozen = d.patched(&patch(r#"{"min_move_auto":{"ra":false}}"#), None, Some(1.2)).unwrap();
        assert_eq!((frozen.min_move_auto.ra, frozen.min_move(Some(4.0)).ra), (false, at(Some(1.2)).ra));
        // in one request Auto true wins over a number (what the Guiding Assistant sends when its estimate fell back to the smart default)
        let both = d.patched(&patch(r#"{"min_move_px":{"ra":0.4},"min_move_auto":{"ra":true}}"#), None, Some(1.2)).unwrap();
        assert!(both.min_move_auto.ra);
        // the answer says what is in use, whether it is Auto, and what Auto gives
        let doc = s.document(Some(1.2));
        assert_eq!((doc["min_move_px"]["dec"].as_f64(), doc["min_move_auto"]["ra"].as_bool(), doc["scale_arcsec_px"].as_f64()), (Some(0.35), Some(true), Some(1.2)));
        assert!((doc["min_move_smart_px"].as_f64().unwrap() - 0.2805).abs() < 1e-12);
        assert!(s.document(None)["scale_arcsec_px"].is_null());
        // Resist Switch needs a minimum move above 0: an own 0 is refused, Auto never is
        assert_eq!(d.patched(&patch(r#"{"min_move_px":{"dec":0}}"#), None, None), Err("error.guide.min_move_resist"));
    }

    /// What is written keeps a number for a version before Auto (0.15, the old default) and the flag; reading it back is the same.
    #[test]
    fn auto_is_saved_as_a_flag_beside_a_number_an_older_version_can_read() {
        let v = serde_json::to_value(Settings::default()).unwrap();
        assert_eq!((v["min_move_px"]["ra"].as_f64(), v["min_move_auto"]["dec"].as_bool()), (Some(0.15), Some(true)));
        assert_eq!(Settings::from_stored(&v).unwrap(), Settings::default());
    }

    /// The one-time notice about the minimum move: only an entry from before Auto, only when moving 0.15 to Auto changed it.
    #[test]
    fn the_min_move_notice_is_for_an_entry_from_before_auto_that_changes() {
        let d = std::env::temp_dir().join(format!("skyctl-starset-mm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("cfg.json");
        let c = |n: &str| Context::new(n, Some(240.0), Some(3.75), 1, "Mount X");
        let raw = |ctx: &Context, settings: Value| {
            let mut all = entries(&f);
            all.push(serde_json::json!({ "context": ctx, "settings": settings }));
            crate::config::set(&f, KEY, Value::Array(all)).unwrap();
        };
        raw(&c("a"), serde_json::json!({ "v": 2, "min_move_px": { "ra": 0.15, "dec": 0.15 } }));
        raw(&c("b"), serde_json::json!({ "v": 2, "min_move_px": { "ra": 0.3, "dec": 0.4 } }));
        raw(&c("c"), serde_json::json!({ "min_move_px": { "ra": 0.15, "dec": 0.15 } }));
        raw(&c("e"), serde_json::to_value(Settings::default()).unwrap());
        let m = stored_min_move_change(&f, &c("a"), Some(1.2)).unwrap();
        assert!((m.ra - 0.2805).abs() < 1e-12);
        assert!(stored_min_move_change(&f, &c("b"), Some(1.2)).is_none(), "own numbers are kept, nothing to say");
        assert!(stored_min_move_change(&f, &c("c"), Some(1.2)).is_some(), "a version 1 entry too");
        assert!(stored_min_move_change(&f, &c("e"), Some(1.2)).is_none(), "it has the flag: nothing is being changed");
        assert!(stored_min_move_change(&f, &c("z"), Some(1.2)).is_none(), "nothing saved");
        // at a scale where Auto is the old 0.15 there is nothing to say either
        assert!(stored_min_move_change(&f, &c("a"), Some(1000.0)).is_none());
    }
}
