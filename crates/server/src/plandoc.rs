//! The Plan's document (docs/project/deep-sky/plan-workspace.md, "The data model"; PR PL1): a plan is a sequence document (`rundoc.rs`) whose
//! **form** a person edits and whose **tree** the server generates from the form (`plancompile.rs`). Pure: no clock, no disk, no device.
//!
//! * `schema_version` starts at 1. A newer version is refused whole (`parse` says `Newer`), never rewritten in the old shape.
//! * Every struct keeps the fields it does not know (`extra`, a flattened map), at every level, so a plan saved by a newer editor survives a load and a
//!   save here.
//! * Ids: a target is `tgt_<13 characters>` and a block `blk_<13 characters>`, made by the server once and never changed by an edit; the nodes of the
//!   tree take theirs from them (`plancompile.rs`), so the run journal's lines stay true across edits.
//! * `normalize` is the one place a form is made storable: ids minted or checked, text cleaned (`clean_text`), numbers and words checked against the
//!   limits below, the override fields (ADR 0070 R3) are not fields of anything stored. A target's object name and position are a copy the SERVER
//!   makes (the API fills them from the catalogue or the store, R1); `normalize` only checks their shape.
//! * `check` is the structural validation (no sky): what refuses Start (`blocking`) and what is only said (`warning`), each a key of
//!   `crates/server/data/messages.en.json` with its parameters. The sky checks (altitude, Moon, Sun, meridian) are `GET /api/plans/{id}/check` in PL3.

#![allow(dead_code)]

use crate::rundoc;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use skyctl_core::text::{clean_text, TextLimit};
use std::collections::{BTreeMap, HashSet};

/// The schema of a plan file this build writes and reads.
pub const SCHEMA_VERSION: u32 = 1;
pub const KIND: &str = "skyctl.sequence";
pub const MAX_PLANS: usize = 200;
pub const MAX_TARGETS: usize = 50;
/// Blocks a target (or the defaults) may have: the night runner's steps.
pub const MAX_BLOCKS: usize = crate::night::MAX_STEPS;
pub const MAX_ROUNDS: u32 = crate::night::MAX_ROUNDS;
pub const MAX_FRAMES: u32 = crate::night::MAX_FRAMES;
pub const MAX_EXPOSURE_S: f64 = crate::night::MAX_EXPOSURE_S;
pub const MAX_FILE_BYTES: usize = 2 * 1024 * 1024;

const RESERVED: [&str; 7] = ["schema_version", "kind", "id", "rev", "created_utc", "changed_utc", "tree"];

// ------------------------------------------------------------------ errors

/// Why a form or a file cannot be kept: a key of the server's catalog with its parameters (`400`, or `413` for a count over its cap).
#[derive(Clone, Debug, PartialEq)]
pub struct PlanError {
    pub key: &'static str,
    pub params: Vec<(&'static str, String)>,
    pub too_big: bool,
}

impl PlanError {
    fn bad(key: &'static str) -> PlanError {
        PlanError { key, params: vec![], too_big: false }
    }
    fn field(field: &str) -> PlanError {
        PlanError { key: "error.plan.bad_value", params: vec![("field", field.to_string())], too_big: false }
    }
    fn big(key: &'static str, max: usize) -> PlanError {
        PlanError { key, params: vec![("max", max.to_string())], too_big: true }
    }
}

type Res<T> = Result<T, PlanError>;

#[derive(Clone, Debug, PartialEq)]
pub enum DocError {
    /// Not JSON, or not a plan (the reason is for the log; the file is left alone or set aside by the store).
    Damaged(String),
    /// Written by a newer build: never read further, never rewritten.
    Newer { found: u64, known: u32 },
}

// ------------------------------------------------------------------ the form

fn t() -> bool {
    true
}
fn one() -> u32 {
    1
}
fn s_fits() -> String {
    "fits".into()
}
fn s_in_turn() -> String {
    "in_turn".into()
}
fn s_asap() -> String {
    "asap".into()
}
fn s_tracking_off() -> String {
    "tracking_off".into()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Block {
    /// `blk_...`; empty only in the defaults' blocks (they are templates).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(default = "t")]
    pub enabled: bool,
    /// The filter's name; none: the wheel is left as it is.
    pub filter: Option<String>,
    pub exposure_s: f64,
    pub count: u32,
    pub gain: Option<f64>,
    pub offset: Option<f64>,
    #[serde(default = "one")]
    pub bin: u32,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Block {
    fn default() -> Self {
        Block { id: String::new(), enabled: true, filter: Some("L".into()), exposure_s: 120.0, count: 20, gain: None, offset: None, bin: 1, extra: Map::new() }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Constraints {
    pub min_alt_deg: Option<f64>,
    pub moon_min_sep_deg: Option<f64>,
    /// Degrees (0 to 90): the target is not imaged higher than this.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_alt_deg: Option<f64>,
    /// Percent (0 to 100): not imaged while the Moon is up and more lit than this.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub moon_max_illumination_pct: Option<f64>,
    /// True: imaged only while the Moon is down.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub moon_down_only: Option<bool>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Autofocus {
    pub at_start: bool,
    pub every_frames: Option<u32>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Dither {
    pub every_frames: u32,
    pub arcsec: f64,
    pub settle_s: f64,
    /// `walk` (absent: ADR 0077's seeded walk), `random` or `spiral` (PHD2's patterns; the star guider only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    /// Along right ascension only.
    #[serde(default, skip_serializing_if = "is_false")]
    pub ra_only: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn is_false(b: &bool) -> bool { !*b }

impl Default for Dither {
    fn default() -> Self {
        Dither { every_frames: 1, arcsec: 5.0, settle_s: 10.0, mode: None, ra_only: false, extra: Map::new() }
    }
}

/// What a run does when a target fails (error-handling.md section 5, `on_error`; only the outcomes the runner carries out today). Every field is optional.
/// `then` is one of [`ON_ERROR_THEN`]: `skip_to_end` (the default and what a run always did: the night ends and the End area runs), `skip_target` (this
/// target is given up and the next one goes on) or `wait` (the run stops and waits for a person, nothing moves). A mount fault (the mount did not do what
/// it was told) is never resolved away: the run waits whatever `then` says.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct OnError {
    pub then: Option<String>,
    /// How many times the target is tried before `then` applies (1 to 5; left out: 1).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attempts: Option<u32>,
    /// Seconds to wait before the next try (0 to 3600; left out: 60).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_delay_s: Option<f64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// What holds for the whole night, besides imaging the targets. Left out, everything here is off (`af_after_flip`: on).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Rules {
    /// True: the run starts the guide camera's guider after the centre, stops it before the flip and starts it again after (nothing without a guide camera).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub guiding: bool,
    /// True: the flat cover is opened (and its panel light switched off) at the start.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub cover_open: bool,
    /// True: the flat cover is closed (and its panel light switched off) at the end.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub cover_close: bool,
    /// True: when the frames show no stars the run holds (takes no frames), alerts and goes on when the stars return. It never moves or parks.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub cloud_hold: bool,
    /// Seconds between two test frames of a held run (10 to 900; left out: 120).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cloud_check_s: Option<f64>,
    /// Minutes between two plate solves that check for drift (5 to 240; left out: never).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recentre_every_min: Option<f64>,
    /// The drift in arcminutes above which the target is centred again (0.2 to 60; left out: 1).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recentre_over_arcmin: Option<f64>,
    /// Autofocus again when this many minutes have passed since the last one (5 to 600).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub af_every_min: Option<f64>,
    /// Autofocus when the filter changes (with focus offsets on and learned for both filters the focuser is moved by the offset instead).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub af_on_filter_change: bool,
    /// Autofocus when the focuser's temperature has moved this many degrees Celsius since the last one (0.5 to 10). Nothing without a sensor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub af_on_temp_c: Option<f64>,
    /// False: no autofocus after the meridian flip. Left out: one is made whenever a focuser is connected.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub af_after_flip: Option<bool>,
    /// Minutes in a row without guiding (in a run that guides) after which `unguided_then` applies (1 to 600).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unguided_after_min: Option<f64>,
    /// `continue` (the default: keep exposing), `wait` or `skip_target`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unguided_then: Option<String>,
    /// True: say it (status, run journal, phone alert) when the stars grow over the step's best frames. Nothing is stopped or moved.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hfr_alert: bool,
    /// How far over the best frames, percent (10 to 200; left out: 40).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hfr_rise_pct: Option<f64>,
    /// Frames in a row over it (3 to 20; left out: 5).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hfr_rise_frames: Option<u32>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Rules {
    pub fn is_default(&self) -> bool {
        *self == Rules::default()
    }
}

/// The values of `on_error.unguided_then`.
pub const UNGUIDED_THEN: [&str; 3] = ["continue", "wait", "skip_target"];

/// The values of `on_error.then` this build carries out.
pub const ON_ERROR_THEN: [&str; 3] = ["skip_to_end", "skip_target", "wait"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Defaults {
    pub blocks: Vec<Block>,
    pub constraints: Constraints,
    #[serde(default = "t")]
    pub centre_on_start: bool,
    pub autofocus: Autofocus,
    pub dither: Option<Dither>,
    #[serde(default = "s_fits")]
    pub format: String,
    /// What happens when a target fails, for the targets that say nothing (none: `skip_to_end`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_error: Option<OnError>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Defaults {
    fn default() -> Self {
        Defaults {
            blocks: vec![Block::default()],
            constraints: Constraints { min_alt_deg: Some(30.0), ..Constraints::default() },
            centre_on_start: true,
            autofocus: Autofocus::default(),
            dither: None,
            format: "fits".into(),
            on_error: None,
            extra: Map::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Cool {
    pub target_c: Option<f64>,
    /// The person switched cooling off for this plan. Left out: a cooled camera is cooled at Start (to `target_c`, else the camera's last target).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Cool {
    fn default() -> Self {
        Cool { target_c: None, off: false, extra: Map::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct PlanStart {
    pub when_sun_below_deg: f64,
    /// Not before this local time (`HH:MM` on the plan's night): a run started earlier waits. The Sun's limit holds as well.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at_local: Option<String>,
    pub cool: Cool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for PlanStart {
    fn default() -> Self {
        PlanStart { when_sun_below_deg: -12.0, at_local: None, cool: Cool::default(), extra: Map::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct PlanEnd {
    pub when_sun_above_deg: f64,
    pub at_local: Option<String>,
    /// `park`, `home`, `tracking_off` (the default when a plan says nothing: tracking off, no move, decided 2026-12-21) or `none` (leave the mount as it
    /// is). A saved plan keeps what it says; the Target form chooses `park` by itself.
    #[serde(default = "s_tracking_off")]
    pub then: String,
    #[serde(default = "t")]
    pub cooler_off: bool,
    /// Warm the camera up over this many minutes (5 to 30) instead of switching the cooler off at once (ADR 0099); it wins over `cooler_off`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warm_min: Option<u32>,
    /// Take flats with the cover's light panel at the end (nothing without a panel).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub panel_flats: bool,
    /// Take sky flats at the zenith in twilight at the end (moves the mount).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub sky_flats: bool,
    /// Frames of each filter's flat (left out: 20).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flats_frames: Option<u32>,
    /// The longest wait for twilight before the sky flats are given up, minutes (1 to 180; left out: 90).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sky_flats_wait_min: Option<f64>,
    /// Switch the box off once the mount is parked or home.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub power_off: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for PlanEnd {
    fn default() -> Self {
        PlanEnd { when_sun_above_deg: -12.0, at_local: None, then: "tracking_off".into(), cooler_off: true, warm_min: None, panel_flats: false, sky_flats: false, flats_frames: None, sky_flats_wait_min: None, power_off: false, extra: Map::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Flip {
    pub after_min: f64,
    #[serde(default = "t")]
    pub recentre: bool,
    pub settle_s: f64,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Flip {
    fn default() -> Self {
        Flip { after_min: 5.0, recentre: true, settle_s: 10.0, extra: Map::new() }
    }
}

/// The object of a target: always an id (`dso:`, `star:` or `user:`); the rest is a copy the server made.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Object {
    pub id: String,
    pub name: String,
    pub ra_deg: f64,
    pub dec_deg: f64,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct TargetStart {
    /// `asap` (when the previous target ends), `at_time` (not before `at_local`) or `when_up` (not before it rises above its minimum).
    #[serde(default = "s_asap")]
    pub rule: String,
    /// `HH:MM`, the box's local time on the plan's night.
    pub at_local: Option<String>,
    /// For `when_up`: the altitude in degrees to be above (left out: the target's minimum altitude).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub above_deg: Option<f64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for TargetStart {
    fn default() -> Self {
        TargetStart { rule: "asap".into(), at_local: None, above_deg: None, extra: Map::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct TargetEnd {
    #[serde(default = "t")]
    pub when_done: bool,
    #[serde(default = "t")]
    pub at_next_start: bool,
    pub at_local: Option<String>,
    pub below_alt_deg: Option<f64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for TargetEnd {
    fn default() -> Self {
        TargetEnd { when_done: true, at_next_start: true, at_local: None, below_alt_deg: None, extra: Map::new() }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Framing {
    pub angle_deg: Option<f64>,
    /// The frame's centre east of the object (toward increasing right ascension), arcminutes on the sky, -600 to 600. Left out or zero: on the object.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset_east_arcmin: Option<f64>,
    /// The frame's centre north of the object, arcminutes, -600 to 600. Left out or zero: on the object.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset_north_arcmin: Option<f64>,
    /// The target is a grid of panels about its centre (ADR 0092).
    pub mosaic: Option<crate::mosaic::Mosaic>,
    /// Which panel this is, in a form `mosaic::expand` made. Never stored.
    #[serde(skip)]
    pub panel: Option<crate::mosaic::PanelPoint>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Framing {
    pub fn offset(&self) -> crate::aim::Offset {
        crate::aim::Offset { panel: self.panel, ..crate::aim::Offset::new(self.offset_east_arcmin, self.offset_north_arcmin) }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Target {
    /// `tgt_...`, made by the server.
    pub id: String,
    pub object: Object,
    #[serde(default = "t")]
    pub enabled: bool,
    pub note: String,
    pub start: TargetStart,
    pub end: TargetEnd,
    pub constraints: Constraints,
    pub framing: Framing,
    #[serde(default = "t")]
    pub centre_on_start: bool,
    pub autofocus: Autofocus,
    pub dither: Option<Dither>,
    /// `in_turn` (L R G B, L R G B) or `one_after_another` (all L, then all R).
    #[serde(default = "s_in_turn")]
    pub order: String,
    #[serde(default = "one")]
    pub rounds: u32,
    pub blocks: Vec<Block>,
    /// The goal across nights: hours of light wanted per filter (the key is the block's filter name; `""` for frames without a filter).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub goal_h: BTreeMap<String, f64>,
    /// What happens when this target fails (none: the plan's `defaults.on_error`, then `skip_to_end`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_error: Option<OnError>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Target {
    fn default() -> Self {
        Target {
            id: String::new(),
            object: Object::default(),
            enabled: true,
            note: String::new(),
            start: TargetStart::default(),
            end: TargetEnd::default(),
            constraints: Constraints::default(),
            framing: Framing::default(),
            centre_on_start: true,
            autofocus: Autofocus::default(),
            dither: None,
            order: "in_turn".into(),
            rounds: 1,
            blocks: vec![],
            goal_h: BTreeMap::new(),
            on_error: None,
            extra: Map::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Form {
    pub defaults: Defaults,
    pub start: PlanStart,
    pub end: PlanEnd,
    pub flip: Flip,
    #[serde(skip_serializing_if = "Rules::is_default")]
    pub rules: Rules,
    pub targets: Vec<Target>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Target {
    /// The altitude the target must be above before it is started: its lowest altitude, or a higher "when above" of its start rule.
    pub fn start_altitude_deg(&self) -> Option<f64> {
        let above = if self.start.rule == "when_up" { self.start.above_deg } else { None };
        [self.constraints.min_alt_deg, above].into_iter().flatten().reduce(f64::max)
    }
}

impl Form {
    /// A target with the plan's defaults (blocks, constraints, centring, autofocus, dither) and no id yet.
    pub fn new_target(&self, object: Object) -> Target {
        let d = &self.defaults;
        Target {
            object,
            constraints: Constraints { extra: Map::new(), ..d.constraints.clone() },
            centre_on_start: d.centre_on_start,
            autofocus: d.autofocus.clone(),
            dither: d.dither.clone(),
            blocks: d.blocks.iter().map(|b| Block { id: String::new(), ..b.clone() }).collect(),
            on_error: d.on_error.clone(),
            ..Target::default()
        }
    }

    /// What the run does when `t` fails: the target's own `on_error.then`, else the plan's default, else `skip_to_end` (what a run always did).
    /// One field of the target's `on_error`, over the plan's default.
    pub fn on_error_field<T>(&self, t: &Target, f: impl Fn(&OnError) -> Option<T>) -> Option<T> {
        t.on_error.as_ref().and_then(&f).or_else(|| self.defaults.on_error.as_ref().and_then(&f))
    }

    pub fn on_error_of(&self, t: &Target) -> &'static str {
        let then = t.on_error.as_ref().and_then(|o| o.then.as_deref()).or_else(|| self.defaults.on_error.as_ref().and_then(|o| o.then.as_deref()));
        ON_ERROR_THEN.iter().copied().find(|x| Some(*x) == then).unwrap_or("skip_to_end")
    }
}

// ------------------------------------------------------------------ the document

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PlanDoc {
    pub schema_version: u32,
    pub kind: String,
    pub id: String,
    pub rev: u64,
    pub name: String,
    /// The evening the plan is for (`YYYY-MM-DD`); none: the next night that has not ended ("Tonight").
    #[serde(default)]
    pub night: Option<String>,
    pub created_utc: String,
    pub changed_utc: String,
    pub form: Form,
    /// Generated from the form by `plancompile::compile`, never sent by a client.
    pub tree: rundoc::Document,
    /// Everything this build does not know (`unattended`, `on_error`, `resolved_defaults`, a newer editor's fields), kept as it was.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl PlanDoc {
    /// Reads a plan file. The schema version is looked at first, on the bare JSON, so a newer plan is refused whatever else it holds.
    pub fn parse(bytes: &[u8]) -> Result<PlanDoc, DocError> {
        let v: Value = serde_json::from_slice(bytes).map_err(|e| DocError::Damaged(crate::skystore::json_error(&e)))?;
        let obj = v.as_object().ok_or_else(|| DocError::Damaged("not a JSON object".into()))?;
        let found = obj.get("schema_version").and_then(Value::as_u64).ok_or_else(|| DocError::Damaged("no schema_version".into()))?;
        if found == 0 {
            return Err(DocError::Damaged("schema_version 0".into()));
        }
        if found > SCHEMA_VERSION as u64 {
            return Err(DocError::Newer { found, known: SCHEMA_VERSION });
        }
        if obj.get("kind").and_then(Value::as_str) != Some(KIND) {
            return Err(DocError::Damaged("not a sequence document".into()));
        }
        serde_json::from_value(v).map_err(|e| DocError::Damaged(crate::skystore::json_error(&e)))
    }

    pub fn to_vec(&self) -> Vec<u8> {
        serde_json::to_vec_pretty(self).unwrap_or_default()
    }

    /// A plan around a form that `normalize` has already accepted: the tree is compiled now.
    pub fn assemble(id: String, name: String, night: Option<String>, form: Form, extra: Map<String, Value>, now: &str) -> PlanDoc {
        let mut d = PlanDoc {
            schema_version: SCHEMA_VERSION,
            kind: KIND.into(),
            id,
            rev: 1,
            name,
            night,
            created_utc: now.into(),
            changed_utc: now.into(),
            tree: rundoc::Document::new(),
            form,
            extra,
        };
        d.recompile();
        d
    }

    /// The tree of the form as it is now (also called after every change of the form).
    pub fn recompile(&mut self) {
        self.tree = crate::plancompile::compile(&self.form, &self.name, self.rev);
    }

    /// What a list of plans shows.
    pub fn summary(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "rev": self.rev, "night": self.night, "targets": self.form.targets.len(), "created_utc": self.created_utc, "changed_utc": self.changed_utc })
    }

    /// The JSON Schema of the plan file.
    pub fn json_schema() -> Value {
        serde_json::to_value(schemars::schema_for!(PlanDoc)).unwrap_or(Value::Null)
    }

    /// The keys of `extra` a request may not set (they are the server's).
    pub fn strip_reserved(extra: &mut Map<String, Value>) {
        for k in RESERVED {
            extra.remove(k);
        }
    }
}

// ------------------------------------------------------------------ ids

const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// A new id: the prefix and 13 characters (65 random bits). Not in `taken`.
pub fn mint(prefix: &str, taken: &HashSet<String>) -> String {
    loop {
        let b = skyctl_access::random_bytes::<9>();
        let mut n: u128 = 0;
        for x in b {
            n = (n << 8) | x as u128;
        }
        let id: String = format!("{prefix}_{}", (0..13).map(|i| CROCKFORD[((n >> (5 * i)) & 31) as usize] as char).collect::<String>());
        if !taken.contains(&id) {
            return id;
        }
    }
}

fn id_ok(id: &str, prefix: &str) -> bool {
    id.strip_prefix(prefix).and_then(|r| r.strip_prefix('_')).is_some_and(|r| !r.is_empty() && r.len() <= 32 && r.bytes().all(|c| c.is_ascii_alphanumeric()))
}

// ------------------------------------------------------------------ small checks

/// The most hours a goal asks for in one filter.
pub const MAX_GOAL_H: f64 = 1000.0;

/// `HH:MM` (two digits each, 00:00 to 23:59) as minutes after midnight.
pub fn parse_hhmm(s: &str) -> Option<u32> {
    let b = s.as_bytes();
    if b.len() != 5 || b[2] != b':' || !b[..2].iter().chain(&b[3..]).all(u8::is_ascii_digit) {
        return None;
    }
    let (h, m) = (s[..2].parse::<u32>().ok()?, s[3..].parse::<u32>().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// Where a local time falls in the night, which runs from local noon: 12:00 is 0, 18:00 is 360, 01:30 is 810, 11:59 is 1439. Start times must not go
/// down along this.
pub fn night_minute(hhmm: &str) -> Option<u32> {
    parse_hhmm(hhmm).map(|m| (m + 1440 - 720) % 1440)
}

pub fn valid_night(s: &str) -> bool {
    s.len() == 10 && chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok()
}

fn within(v: f64, lo: f64, hi: f64) -> bool {
    v.is_finite() && v >= lo && v <= hi
}

fn opt_within(v: Option<f64>, lo: f64, hi: f64) -> bool {
    v.is_none_or(|v| within(v, lo, hi))
}

/// A plan's or a target's name: cleaned, 1 to 120 characters.
pub fn clean_name(s: &str) -> Res<String> {
    let c = clean_text(s, TextLimit::NAME);
    if c.is_empty() {
        return Err(PlanError::bad("error.plan.bad_name"));
    }
    Ok(c)
}

fn check_constraints(c: &Constraints, at: &str) -> Res<()> {
    if !opt_within(c.min_alt_deg, 0.0, 90.0) || !opt_within(c.moon_min_sep_deg, 0.0, 180.0) || !opt_within(c.max_alt_deg, 0.0, 90.0) || !opt_within(c.moon_max_illumination_pct, 0.0, 100.0) {
        return Err(PlanError::field(&format!("{at}.constraints")));
    }
    Ok(())
}

fn check_autofocus(a: &Autofocus, at: &str) -> Res<()> {
    if a.every_frames.is_some_and(|n| !(1..=10_000).contains(&n)) {
        return Err(PlanError::field(&format!("{at}.autofocus")));
    }
    Ok(())
}

fn check_dither(d: &Option<Dither>, at: &str) -> Res<()> {
    if let Some(d) = d {
        if !(1..=10_000).contains(&d.every_frames) || !within(d.arcsec, 0.1, 60.0) || !within(d.settle_s, 0.0, 300.0) || d.mode.as_deref().is_some_and(|m| skyctl_tracking::stardither::DitherPattern::from_word(m).is_none()) {
            return Err(PlanError::field(&format!("{at}.dither")));
        }
    }
    Ok(())
}

fn check_on_error(o: &Option<OnError>, at: &str) -> Res<()> {
    if let Some(o) = o {
        if o.attempts.is_some_and(|n| !(1..=5).contains(&n)) || !opt_within(o.retry_delay_s, 0.0, 3600.0) {
            return Err(PlanError::field(&format!("{at}.on_error")));
        }
    }
    if let Some(then) = o.as_ref().and_then(|o| o.then.as_deref()) {
        if !ON_ERROR_THEN.contains(&then) {
            return Err(PlanError::field(&format!("{at}.on_error.then")));
        }
    }
    Ok(())
}

fn normalize_block(b: &mut Block, at: &str) -> Res<()> {
    if let Some(f) = &b.filter {
        let c = clean_text(f, TextLimit::LABEL);
        b.filter = (!c.is_empty()).then_some(c);
    }
    if !(b.exposure_s.is_finite() && b.exposure_s > 0.0 && b.exposure_s <= MAX_EXPOSURE_S) {
        return Err(PlanError::field(&format!("{at}.exposure_s")));
    }
    if b.count == 0 || b.count > MAX_FRAMES {
        return Err(PlanError::field(&format!("{at}.count")));
    }
    if !opt_within(b.gain, 0.0, 100_000.0) || !opt_within(b.offset, 0.0, 100_000.0) {
        return Err(PlanError::field(&format!("{at}.gain")));
    }
    if !(1..=8).contains(&b.bin) {
        return Err(PlanError::field(&format!("{at}.bin")));
    }
    Ok(())
}

impl Form {
    /// Makes a form storable or says why not. `taken` are the ids of the targets and blocks that already exist in the plan (a block or target that
    /// arrives with an id keeps it; one with none gets a new one; an id twice is refused). Idempotent: a form that is already normal stays as it is.
    pub fn normalize(&mut self) -> Res<()> {
        let d = &mut self.defaults;
        if d.blocks.len() > MAX_BLOCKS {
            return Err(PlanError::big("error.plan.too_many_blocks", MAX_BLOCKS));
        }
        for (i, b) in d.blocks.iter_mut().enumerate() {
            b.id.clear();
            normalize_block(b, &format!("defaults.blocks[{i}]"))?;
        }
        check_constraints(&d.constraints, "defaults")?;
        check_autofocus(&d.autofocus, "defaults")?;
        check_dither(&d.dither, "defaults")?;
        check_on_error(&d.on_error, "defaults")?;
        if !["fits", "ser"].contains(&d.format.as_str()) {
            return Err(PlanError::field("defaults.format"));
        }
        if !within(self.start.when_sun_below_deg, -30.0, 0.0) || !opt_within(self.start.cool.target_c, -60.0, 40.0) {
            return Err(PlanError::field("start"));
        }
        if !within(self.end.when_sun_above_deg, -30.0, 0.0) || !["park", "home", "tracking_off", "none"].contains(&self.end.then.as_str()) {
            return Err(PlanError::field("end"));
        }
        if self.end.at_local.as_deref().is_some_and(|t| parse_hhmm(t).is_none()) {
            return Err(PlanError::bad("error.plan.bad_time"));
        }
        if self.start.at_local.as_deref().is_some_and(|t| parse_hhmm(t).is_none()) {
            return Err(PlanError::bad("error.plan.bad_time"));
        }
        if self.end.flats_frames.is_some_and(|n| !(1..=500).contains(&n)) || !opt_within(self.end.sky_flats_wait_min, 1.0, 180.0) {
            return Err(PlanError::field("end"));
        }
        if !within(self.flip.after_min, 0.0, 15.0) || !within(self.flip.settle_s, 0.0, 300.0) {
            return Err(PlanError::field("flip"));
        }
        let r = &self.rules;
        if !opt_within(r.hfr_rise_pct, 10.0, 200.0) || r.hfr_rise_frames.is_some_and(|n| !(3..=20).contains(&n)) {
            return Err(PlanError::field("rules"));
        }
        if !opt_within(r.cloud_check_s, 10.0, 900.0) || !opt_within(r.recentre_every_min, 5.0, 240.0) || !opt_within(r.recentre_over_arcmin, 0.2, 60.0)
            || !opt_within(r.af_every_min, 5.0, 600.0) || !opt_within(r.af_on_temp_c, 0.5, 10.0) || !opt_within(r.unguided_after_min, 1.0, 600.0)
            || r.unguided_then.as_deref().is_some_and(|t| !UNGUIDED_THEN.contains(&t))
        {
            return Err(PlanError::field("rules"));
        }
        if self.targets.len() > MAX_TARGETS {
            return Err(PlanError::big("error.plan.too_many_targets", MAX_TARGETS));
        }
        // ids that arrive are kept, once each
        let mut taken: HashSet<String> = HashSet::new();
        for t in &self.targets {
            if !t.id.is_empty() {
                if !id_ok(&t.id, "tgt") {
                    return Err(PlanError::bad("error.plan.bad_id"));
                }
                if !taken.insert(t.id.clone()) {
                    return Err(PlanError::bad("error.plan.duplicate_id"));
                }
            }
            if t.blocks.len() > MAX_BLOCKS {
                return Err(PlanError::big("error.plan.too_many_blocks", MAX_BLOCKS));
            }
            for b in &t.blocks {
                if !b.id.is_empty() {
                    if !id_ok(&b.id, "blk") {
                        return Err(PlanError::bad("error.plan.bad_id"));
                    }
                    if !taken.insert(b.id.clone()) {
                        return Err(PlanError::bad("error.plan.duplicate_id"));
                    }
                }
            }
        }
        for (i, t) in self.targets.iter_mut().enumerate() {
            let at = format!("targets[{i}]");
            if t.id.is_empty() {
                t.id = mint("tgt", &taken);
                taken.insert(t.id.clone());
            }
            normalize_object(&mut t.object)?;
            if t.goal_h.len() > MAX_BLOCKS || t.goal_h.values().any(|h| !within(*h, 0.0, MAX_GOAL_H) || *h == 0.0) {
                return Err(PlanError::field(&format!("{at}.goal_h")));
            }
            t.goal_h = std::mem::take(&mut t.goal_h).into_iter().map(|(f, h)| (clean_text(&f, TextLimit::LABEL), h)).collect();
            t.note = clean_text(&t.note, TextLimit::NOTE);
            match (t.start.rule.as_str(), &t.start.at_local) {
                ("asap", _) | ("when_up", _) => {}
                ("at_time", Some(h)) if parse_hhmm(h).is_some() => {}
                ("at_time", _) => return Err(PlanError::bad("error.plan.bad_time")),
                _ => return Err(PlanError::field(&format!("{at}.start.rule"))),
            }
            if !opt_within(t.start.above_deg, 0.0, 89.0) {
                return Err(PlanError::field(&format!("{at}.start.above_deg")));
            }
            if t.start.rule != "at_time" {
                t.start.at_local = None;
            }
            if t.end.at_local.as_deref().is_some_and(|h| parse_hhmm(h).is_none()) {
                return Err(PlanError::bad("error.plan.bad_time"));
            }
            if !opt_within(t.end.below_alt_deg, 0.0, 80.0) {
                return Err(PlanError::field(&format!("{at}.end")));
            }
            check_constraints(&t.constraints, &at)?;
            if !opt_within(t.framing.angle_deg, -360.0, 360.0) || !t.framing.offset().is_valid() {
                return Err(PlanError::field(&format!("{at}.framing")));
            }
            // zero says nothing: one way to write "on the object"
            t.framing.offset_east_arcmin = t.framing.offset_east_arcmin.filter(|v| *v != 0.0);
            t.framing.offset_north_arcmin = t.framing.offset_north_arcmin.filter(|v| *v != 0.0);
            let angle = crate::mosaic::angle_of(t);
            if let Some(m) = &mut t.framing.mosaic {
                crate::mosaic::normalize(m, &at, angle, t.rounds, &mut taken)?;
            }
            check_autofocus(&t.autofocus, &at)?;
            check_dither(&t.dither, &at)?;
            check_on_error(&t.on_error, &at)?;
            if !["in_turn", "one_after_another"].contains(&t.order.as_str()) {
                return Err(PlanError::field(&format!("{at}.order")));
            }
            if t.rounds == 0 || t.rounds > MAX_ROUNDS {
                return Err(PlanError::field(&format!("{at}.rounds")));
            }
            for (j, b) in t.blocks.iter_mut().enumerate() {
                if b.id.is_empty() {
                    b.id = mint("blk", &taken);
                    taken.insert(b.id.clone());
                }
                normalize_block(b, &format!("{at}.blocks[{j}]"))?;
            }
        }
        Ok(())
    }
}

/// Checks the shape of an object copy: an id of the three kinds a plan may target, and a position on the sky.
fn normalize_object(o: &mut Object) -> Res<()> {
    o.id = clean_text(&o.id, TextLimit { chars: 128, bytes: 512 });
    let Some((scheme, rest)) = o.id.split_once(':') else { return Err(PlanError { key: "error.plan.bad_object", params: vec![("id", o.id.clone())], too_big: false }) };
    let ok = match scheme {
        "dso" => !rest.trim().is_empty(),
        "star" => !rest.is_empty() && rest.len() <= 9 && rest.bytes().all(|b| b.is_ascii_digit()),
        "user" => crate::skystore::parse_uuid(rest).is_some_and(|u| u == rest),
        "body" => return Err(PlanError::bad("error.plan.body_target")),
        _ => false,
    };
    if !ok {
        return Err(PlanError { key: "error.plan.bad_object", params: vec![("id", o.id.clone())], too_big: false });
    }
    o.name = clean_text(&o.name, TextLimit::NAME);
    if !within(o.ra_deg, 0.0, 360.0) || o.ra_deg >= 360.0 || !within(o.dec_deg, -90.0, 90.0) {
        return Err(PlanError { key: "error.plan.bad_object", params: vec![("id", o.id.clone())], too_big: false });
    }
    Ok(())
}

/// Reads a body into a form and the top-level fields it does not know: overrides stripped (their number is returned), the client's tree ignored.
pub fn read_body(mut v: Value) -> Res<(Value, usize)> {
    let dropped = crate::skystore::strip_overrides(&mut v);
    if let Some(o) = v.as_object_mut() {
        o.remove("tree");
    }
    Ok((v, dropped))
}

// ------------------------------------------------------------------ the check

/// One thing the check found. `blocking` refuses Start; a warning is read and logged.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CheckIssue {
    pub blocking: bool,
    pub target_id: Option<String>,
    pub key: String,
    pub params: Map<String, Value>,
    pub text: String,
}

pub(crate) fn issue(blocking: bool, target_id: Option<&str>, key: &str, params: &[(&str, String)]) -> CheckIssue {
    let m = crate::msg::msg(key, params);
    CheckIssue { blocking, target_id: target_id.map(str::to_string), key: m.key, params: m.params, text: m.text }
}

/// A slot the person has not named: the wheel's own placeholder ("Slot 3").
pub fn is_unnamed_slot(name: &str) -> bool {
    name.strip_prefix("Slot ").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The filter a new plan's first block names: the wheel's first named filter; none (the wheel is left as it is) without a wheel or with every slot unnamed.
pub fn default_filter(wheel: Option<&[String]>) -> Option<String> {
    wheel?.iter().find(|f| !f.trim().is_empty() && !is_unnamed_slot(f)).cloned()
}

/// A block (of a target and a block that are on) that names a filter the connected wheel has no slot for is a blocking problem: the recording would not start.
/// `wheel` is the wheel's names by slot. The problem says whether the wheel's slots are unnamed (then the way out is to name them).
pub fn check_filters(form: &Form, wheel: &[String]) -> Vec<CheckIssue> {
    let mut out = Vec::new();
    let all_unnamed = wheel.iter().all(|f| is_unnamed_slot(f));
    for (i, t) in form.targets.iter().enumerate().filter(|(_, t)| t.enabled) {
        let name = shown(t, i + 1);
        let mut seen: Vec<&str> = Vec::new();
        for f in t.blocks.iter().filter(|b| b.enabled).filter_map(|b| b.filter.as_deref()).filter(|f| !f.is_empty()) {
            if wheel.iter().any(|w| w == f) || seen.contains(&f) {
                continue;
            }
            seen.push(f);
            let key = if all_unnamed { "plan.check.filter_unnamed" } else { "plan.check.filter_not_in_wheel" };
            out.push(issue(true, Some(&t.id), key, &[("target", name.clone()), ("filter", f.to_string())]));
        }
    }
    out
}

/// The warning for a camera whose gain and offset were not set under Deep sky: only when some block that runs leaves one of them to the camera.
pub fn check_camera_gain(form: &Form, gain: &str, offset: &str) -> Option<CheckIssue> {
    form.targets
        .iter()
        .filter(|t| t.enabled)
        .flat_map(|t| t.blocks.iter().filter(|b| b.enabled))
        .any(|b| b.gain.is_none() || b.offset.is_none())
        .then(|| issue(false, None, "plan.check.gain_not_deep_sky", &[("gain", gain.to_string()), ("offset", offset.to_string())]))
}

/// A block whose exposure the connected camera cannot take: refused (at Check and at Start), never shortened without a word. One issue per target.
pub fn check_exposure(form: &Form, camera: &crate::status::CameraStatus) -> Vec<CheckIssue> {
    let Some(c) = camera.controls.iter().find(|c| c.id == skyctl_core::camera::CTRL_EXPOSURE_US) else { return vec![] };
    let (min, max) = (c.min / 1e6, c.max / 1e6);
    let secs = |v: f64| format!("{}", (v * 1000.0).round() / 1000.0);
    form.targets
        .iter()
        .enumerate()
        .filter(|(_, t)| t.enabled)
        .filter_map(|(i, t)| {
            let bad = t.blocks.iter().filter(|b| b.enabled).find(|b| b.exposure_s > max * 1.000001 || b.exposure_s < min * 0.999999)?;
            let (key, limit) = if bad.exposure_s > max { ("plan.check.exposure_too_long", max) } else { ("plan.check.exposure_too_short", min) };
            Some(issue(true, Some(&t.id), key, &[("target", shown(t, i + 1)), ("exposure", secs(bad.exposure_s)), ("limit", secs(limit))]))
        })
        .collect()
}

pub(crate) fn shown(t: &Target, n: usize) -> String {
    if t.object.name.is_empty() { format!("#{n}") } else { t.object.name.clone() }
}

/// The structural validation of a form (no sky, no clock, pure): the same answer for the same form, in the plan's order.
pub fn check(form: &Form) -> Vec<CheckIssue> {
    let mut out = Vec::new();
    let on: Vec<(usize, &Target)> = form.targets.iter().enumerate().filter(|(_, t)| t.enabled).collect();
    if on.is_empty() {
        out.push(issue(true, None, "plan.check.no_targets", &[]));
    }
    out.extend(crate::mosaic::check(form));
    // start times along the plan's order (the night runs from local noon: 01:30 comes after 23:30)
    let mut last: Option<(u32, &str, String)> = None;
    for (i, t) in &on {
        let name = shown(t, i + 1);
        if !t.blocks.iter().any(|b| b.enabled) {
            out.push(issue(true, Some(&t.id), "plan.check.no_frames", &[("target", name.clone())]));
        }
        if t.autofocus.every_frames.is_some() {
            out.push(issue(false, Some(&t.id), "plan.check.autofocus_untried", &[("n", t.autofocus.every_frames.unwrap_or(0).to_string())]));
        }
        if t.start.rule == "at_time" {
            let Some(h) = t.start.at_local.as_deref() else { continue };
            let Some(m) = night_minute(h) else { continue };
            if let Some((pm, ph, pname)) = &last {
                if m < *pm {
                    out.push(issue(true, Some(&t.id), "plan.check.start_before_previous", &[("target", name.clone()), ("time", h.to_string()), ("previous", pname.clone()), ("previous_time", ph.to_string())]));
                } else if m == *pm {
                    out.push(issue(true, Some(&t.id), "plan.check.same_start", &[("target", name.clone()), ("other", pname.clone()), ("time", h.to_string())]));
                }
            }
            last = Some((m, h, name));
        }
    }
    out
}

// ------------------------------------------------------------------ the old device setting

/// *Plan 1* from the page's device setting `capture-plan` (the old `RunPlan`): its blocks, rounds, end, flip, dither and cooler choices and **no
/// target** (the old implicit "last object looked at" never comes back through the migration). Anything missing or wrong takes the default; the
/// result is not yet normalized.
pub fn form_from_run_plan(v: &Value) -> Form {
    let mut f = Form::default();
    let num = |k: &str| v.get(k).and_then(Value::as_f64);
    let frames = num("frames").filter(|n| *n >= 1.0 && *n <= MAX_FRAMES as f64).map_or(30, |n| n as u32);
    let filt = |s: Option<&Value>| s.and_then(Value::as_str).map(|x| clean_text(x, TextLimit::LABEL)).filter(|x| !x.is_empty());
    let mut blocks = vec![Block { filter: filt(v.get("filter")), count: frames, ..Block::default() }];
    for x in v.get("extra").and_then(Value::as_array).into_iter().flatten().take(MAX_BLOCKS - 1) {
        let count = x.get("frames").and_then(Value::as_f64).filter(|n| *n >= 1.0 && *n <= MAX_FRAMES as f64).map_or(frames, |n| n as u32);
        let exposure_s = x.get("seconds").and_then(Value::as_f64).filter(|s| *s > 0.0 && *s <= MAX_EXPOSURE_S).unwrap_or(120.0);
        blocks.push(Block { filter: filt(x.get("filter")), count, exposure_s, ..Block::default() });
    }
    f.defaults.blocks = blocks;
    if v.get("format").and_then(Value::as_str) == Some("ser") {
        f.defaults.format = "ser".into();
    }
    if v.get("endDawn").and_then(Value::as_bool) == Some(false) {
        f.end.when_sun_above_deg = 0.0;
    }
    f.end.at_local = v.get("endAt").and_then(Value::as_str).filter(|h| parse_hhmm(h).is_some()).map(str::to_string);
    if let Some(a) = num("minAlt").filter(|a| (0.0..=80.0).contains(a)) {
        f.defaults.constraints.min_alt_deg = Some(a);
    }
    if let Some(th) = v.get("then").and_then(Value::as_str).filter(|x| ["none", "home", "park", "tracking_off"].contains(x)) {
        f.end.then = th.into();
    }
    f.end.cooler_off = v.get("coolerOff").and_then(Value::as_bool).unwrap_or(false);
    if let Some(m) = num("flipMin").filter(|m| (0.0..=15.0).contains(m)) {
        f.flip.after_min = m;
    }
    if let Some(d) = v.get("dither").filter(|d| d.is_object()) {
        let every = d.get("every").and_then(Value::as_u64).filter(|n| (1..=10_000).contains(n)).map_or(1, |n| n as u32);
        let arcsec = d.get("arcsec").and_then(Value::as_f64).filter(|a| (0.1..=60.0).contains(a)).unwrap_or(5.0);
        let settle_s = d.get("settle").and_then(Value::as_f64).filter(|s| (0.0..=300.0).contains(s)).unwrap_or(10.0);
        f.defaults.dither = Some(Dither { every_frames: every, arcsec, settle_s, mode: None, ra_only: false, extra: Map::new() });
    }
    f.defaults.autofocus = Autofocus::default();
    f
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn object(n: u32) -> Object {
        Object { id: format!("dso:M {n}"), name: format!("Object {n}"), ra_deg: (n as f64 * 7.0) % 360.0, dec_deg: -5.0 + n as f64, extra: Map::new() }
    }

    #[test]
    fn the_default_filter_is_the_wheels_first_named_filter_else_none() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(default_filter(None), None);
        assert_eq!(default_filter(Some(&v(&["Slot 1", "Slot 2"]))), None);
        assert_eq!(default_filter(Some(&v(&["Slot 1", "Ha", "OIII"]))), Some("Ha".into()));
        assert_eq!(default_filter(Some(&v(&["L", "R"]))), Some("L".into()));
    }

    #[test]
    fn an_unchecked_gain_warns_only_when_a_block_leaves_it_to_the_camera() {
        let mut f = sample_form(1);
        let w = check_camera_gain(&f, "299", "12").expect("the sample blocks leave gain and offset to the camera");
        assert!(!w.blocking);
        for b in f.targets.iter_mut().flat_map(|t| t.blocks.iter_mut()) {
            (b.gain, b.offset) = (Some(100.0), Some(50.0));
        }
        assert!(check_camera_gain(&f, "299", "12").is_none());
    }

    #[test]
    fn a_block_with_a_filter_the_wheel_lacks_is_blocking_and_unnamed_slots_say_so() {
        let f = sample_form(2);
        assert!(f.targets[0].blocks.iter().any(|b| b.filter.as_deref() == Some("L")));
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(check_filters(&f, &v(&["L", "R"])).is_empty());
        let unnamed = check_filters(&f, &v(&["Slot 1", "Slot 2"]));
        assert_eq!(unnamed.len(), 2);
        assert!(unnamed.iter().all(|i| i.blocking && i.key == "plan.check.filter_unnamed"));
        let named = check_filters(&f, &v(&["Ha", "OIII"]));
        assert!(named.iter().all(|i| i.blocking && i.key == "plan.check.filter_not_in_wheel"));
        let mut g = f.clone();
        g.targets[0].blocks.iter_mut().for_each(|b| b.filter = None);
        assert_eq!(check_filters(&g, &v(&["Ha"])).len(), 1);
    }

    #[test]
    fn if_it_fails_is_checked_resolved_and_compiled_only_when_it_is_not_the_default() {
        let mut f = sample_form(2);
        assert_eq!(f.on_error_of(&f.targets[0]), "skip_to_end");
        f.defaults.on_error = Some(OnError { then: Some("wait".into()), ..Default::default() });
        f.targets[1].on_error = Some(OnError { then: Some("skip_target".into()), ..Default::default() });
        assert_eq!((f.on_error_of(&f.targets[0]), f.on_error_of(&f.targets[1])), ("wait", "skip_target"));
        let tree = crate::plancompile::compile(&f, "p", 1);
        let then = |k: usize| tree.targets.get(k).and_then(|n| n.fields.get("on_error")).and_then(|o| o["then"].as_str()).map(str::to_string);
        assert_eq!((then(0), then(1)), (Some("wait".into()), Some("skip_target".into())));
        f.targets[0].on_error = Some(OnError { then: Some("skip_to_end".into()), ..Default::default() });
        let tree = crate::plancompile::compile(&f, "p", 1);
        assert!(tree.targets[0].fields.get("on_error").is_none());
        let mut bad = sample_form(1);
        bad.targets[0].on_error = Some(OnError { then: Some("abort".into()), ..Default::default() });
        let e = bad.normalize().unwrap_err();
        assert_eq!((e.key, e.params[0].1.as_str()), ("error.plan.bad_value", "targets[0].on_error.then"));
    }

    pub(crate) fn sample_form(targets: u32) -> Form {
        let mut f = Form::default();
        for n in 1..=targets {
            let mut t = f.new_target(object(n));
            if n == 2 {
                t.start = TargetStart { rule: "at_time".into(), at_local: Some("23:30".into()), above_deg: None, extra: Map::new() };
            }
            f.targets.push(t);
        }
        f.normalize().unwrap();
        f
    }

    #[test]
    fn a_new_plan_has_the_documented_defaults() {
        let f = Form::default();
        assert_eq!((f.defaults.blocks.len(), f.defaults.format.as_str(), f.defaults.centre_on_start, f.start.when_sun_below_deg), (1, "fits", true, -12.0));
        assert_eq!((f.defaults.autofocus.at_start, f.defaults.autofocus.every_frames, f.defaults.dither.is_none()), (false, None, true), "autofocus and dither are off");
        assert_eq!((f.end.then.as_str(), f.end.cooler_off, f.flip.after_min), ("tracking_off", true, 5.0));
        // the example of the design loads as it is written
        let doc: Form = serde_json::from_value(json!({ "targets": [ { "object": { "id": "dso:M 42", "name": "Orion Nebula", "ra_deg": 83.82, "dec_deg": -5.39 }, "start": { "rule": "at_time", "at_local": "23:30" }, "blocks": [ { "id": "blk_01JFX3KA2M", "filter": "Ha", "exposure_s": 300, "count": 24, "gain": 200 } ] } ] })).unwrap();
        assert!(doc.targets[0].enabled && doc.targets[0].centre_on_start && doc.targets[0].order == "in_turn" && doc.targets[0].blocks[0].bin == 1);
    }

    #[test]
    fn ids_are_minted_once_and_kept() {
        let mut f = sample_form(3);
        let before: Vec<String> = f.targets.iter().flat_map(|t| std::iter::once(t.id.clone()).chain(t.blocks.iter().map(|b| b.id.clone()))).collect();
        assert!(before.iter().all(|i| i.len() == 17 && (i.starts_with("tgt_") || i.starts_with("blk_"))), "{before:?}");
        assert_eq!(before.iter().collect::<HashSet<_>>().len(), before.len(), "unique");
        f.normalize().unwrap();
        let again: Vec<String> = f.targets.iter().flat_map(|t| std::iter::once(t.id.clone()).chain(t.blocks.iter().map(|b| b.id.clone()))).collect();
        assert_eq!(before, again, "a second normalize changes nothing");
        f.targets[1].id = f.targets[0].id.clone();
        assert_eq!(f.normalize().unwrap_err().key, "error.plan.duplicate_id");
        f.targets[1].id = "no good".into();
        assert_eq!(f.normalize().unwrap_err().key, "error.plan.bad_id");
    }

    #[test]
    fn a_centre_offset_is_bounded_and_zero_is_left_out() {
        let mut f = sample_form(1);
        f.targets[0].framing = Framing { offset_east_arcmin: Some(-600.0), offset_north_arcmin: Some(0.0), ..Framing::default() };
        f.normalize().unwrap();
        let v = serde_json::to_value(&f.targets[0].framing).unwrap();
        assert_eq!((v["offset_east_arcmin"].as_f64(), v.get("offset_north_arcmin")), (Some(-600.0), None), "{v}");
        let back: Framing = serde_json::from_value(v).unwrap();
        assert!(back == f.targets[0].framing && back.extra.is_empty());
        for bad in [600.5, -601.0, f64::NAN, f64::INFINITY] {
            f.targets[0].framing = Framing { offset_north_arcmin: Some(bad), ..Framing::default() };
            let e = f.normalize().unwrap_err();
            assert_eq!((e.key, e.params[0].1.as_str()), ("error.plan.bad_value", "targets[0].framing"), "{bad}");
        }
    }

    #[test]
    fn limits_are_checked_and_say_which() {
        let mut f = sample_form(1);
        f.targets[0].blocks = (0..13).map(|_| Block::default()).collect();
        let e = f.normalize().unwrap_err();
        assert_eq!((e.key, e.too_big, e.params[0].1.as_str()), ("error.plan.too_many_blocks", true, "12"));
        let mut f = Form::default();
        f.targets = (0..51).map(|n| f.new_target(object(n))).collect();
        assert_eq!(f.normalize().unwrap_err().key, "error.plan.too_many_targets");
        for (what, ok) in [("exposure_s", 3601.0), ("exposure_s", 0.0), ("exposure_s", f64::NAN)] {
            let mut f = sample_form(1);
            if what == "exposure_s" {
                f.targets[0].blocks[0].exposure_s = ok;
            }
            assert_eq!(f.normalize().unwrap_err().key, "error.plan.bad_value", "{ok}");
        }
        let mut f = sample_form(1);
        f.targets[0].blocks[0].count = 100_001;
        assert!(f.normalize().is_err());
        let mut f = sample_form(1);
        f.targets[0].rounds = 101;
        assert!(f.normalize().is_err());
    }

    #[test]
    fn a_target_has_an_id_never_a_body_and_its_text_is_clean() {
        let mut f = sample_form(1);
        f.targets[0].object.id = "body:Moon".into();
        assert_eq!(f.normalize().unwrap_err().key, "error.plan.body_target");
        for bad in ["M 42", "dso:", "star:abc", "user:not-a-uuid", "foo:1", ""] {
            let mut f = sample_form(1);
            f.targets[0].object.id = bad.into();
            assert_eq!(f.normalize().unwrap_err().key, "error.plan.bad_object", "{bad}");
        }
        let mut f = sample_form(1);
        f.targets[0].note = "a\u{202e}b\u{7}c".into();
        f.targets[0].object.name = "x\u{200b}y".into();
        f.targets[0].blocks[0].filter = Some("H\u{202e}a".into());
        f.normalize().unwrap();
        assert_eq!((f.targets[0].note.as_str(), f.targets[0].object.name.as_str(), f.targets[0].blocks[0].filter.as_deref()), ("abc", "xy", Some("Ha")));
    }

    #[test]
    fn times_are_hh_mm_and_the_night_runs_from_noon() {
        for ok in ["00:00", "23:59", "01:30"] {
            assert!(parse_hhmm(ok).is_some(), "{ok}");
        }
        for bad in ["24:00", "1:30", "12:60", "12-30", "12:3", " 12:30", "ab:cd", "", "12:30:00"] {
            assert!(parse_hhmm(bad).is_none(), "{bad}");
        }
        assert!(night_minute("23:30") < night_minute("01:30"), "01:30 belongs to the night that began the evening before");
        assert!(night_minute("12:00") < night_minute("18:00"));
        assert!(valid_night("2026-12-21") && !valid_night("2026-13-01") && !valid_night("2026-2-1") && !valid_night("tonight"));
        let mut f = sample_form(2);
        f.targets[1].start.at_local = Some("25:00".into());
        assert_eq!(f.normalize().unwrap_err().key, "error.plan.bad_time");
        f.targets[1].start.at_local = None;
        assert_eq!(f.normalize().unwrap_err().key, "error.plan.bad_time", "at_time needs its time");
        f.targets[1].start.rule = "sometime".into();
        assert_eq!(f.normalize().unwrap_err().key, "error.plan.bad_value");
        f.targets[1].start = TargetStart { rule: "asap".into(), at_local: Some("23:30".into()), above_deg: None, extra: Map::new() };
        f.normalize().unwrap();
        assert_eq!(f.targets[1].start.at_local, None, "a time on a rule that does not use it is not kept");
    }

    #[test]
    fn the_check_blocks_what_refuses_start_and_says_why_in_keys() {
        assert_eq!(check(&Form::default())[0].key, "plan.check.no_targets");
        assert!(check(&Form::default())[0].blocking);
        let mut f = sample_form(3);
        assert!(check(&f).is_empty(), "{:?}", check(&f));
        // start times must not go down along the order, and two the same refuse
        f.targets[2].start = TargetStart { rule: "at_time".into(), at_local: Some("22:00".into()), above_deg: None, extra: Map::new() };
        let c = check(&f);
        assert_eq!((c.len(), c[0].key.as_str(), c[0].blocking, c[0].target_id.clone()), (1, "plan.check.start_before_previous", true, Some(f.targets[2].id.clone())), "{c:?}");
        assert!(c[0].text.contains("22:00") && c[0].text.contains("23:30"), "{}", c[0].text);
        f.targets[2].start.at_local = Some("23:30".into());
        assert_eq!(check(&f)[0].key, "plan.check.same_start");
        f.targets[2].start.at_local = Some("01:30".into());
        assert!(check(&f).is_empty(), "after midnight is later in the night");
        // a target with no block on refuses, a disabled one is not judged
        f.targets[0].blocks.iter_mut().for_each(|b| b.enabled = false);
        assert_eq!(check(&f)[0].key, "plan.check.no_frames");
        f.targets[0].enabled = false;
        assert!(check(&f).is_empty());
        f.targets[1].autofocus.every_frames = Some(10);
        let c = check(&f);
        assert_eq!((c[0].key.as_str(), c[0].blocking), ("plan.check.autofocus_untried", false));
        // the same form always gives the same answer
        assert_eq!(check(&f), check(&f.clone()));
    }

    #[test]
    fn unknown_fields_and_a_newer_schema() {
        let mut v = serde_json::to_value(PlanDoc::assemble("5b0c1111-2222-4333-8444-555566667777".into(), "Tonight".into(), None, sample_form(2), Map::new(), "2026-12-20T00:00:00Z")).unwrap();
        v["future_top"] = json!({ "a": [1, { "b": null }] });
        v["form"]["future_form"] = json!(7);
        v["form"]["defaults"]["future_defaults"] = json!("x");
        v["form"]["targets"][1]["future_target"] = json!([1, 2]);
        v["form"]["targets"][1]["blocks"][0]["future_block"] = json!(true);
        v["form"]["targets"][1]["object"]["future_object"] = json!(null);
        v["unattended"] = json!({ "choice": "wait" });
        let doc = PlanDoc::parse(v.to_string().as_bytes()).unwrap();
        let back: Value = serde_json::from_slice(&doc.to_vec()).unwrap();
        assert_eq!(back, v, "nothing is dropped");
        let newer = json!({ "schema_version": 2, "kind": KIND, "form": "another shape" });
        assert_eq!(PlanDoc::parse(newer.to_string().as_bytes()), Err(DocError::Newer { found: 2, known: 1 }));
        for bad in [&b""[..], b"[]", b"{}", br#"{"schema_version":1}"#, br#"{"schema_version":1,"kind":"other"}"#, br#"{"schema_version":0,"kind":"skyctl.sequence"}"#] {
            assert!(matches!(PlanDoc::parse(bad), Err(DocError::Damaged(_))), "{}", String::from_utf8_lossy(bad));
        }
    }

    #[test]
    fn the_old_device_setting_becomes_a_form_with_no_target() {
        let f = form_from_run_plan(&json!({ "name": null, "frames": 40, "format": "ser", "filter": "Ha", "extra": [ { "filter": "OIII", "frames": 20, "seconds": 300 } ], "rounds": 2, "endDawn": true, "minAlt": 35, "then": "home", "endAt": "04:30", "coolerOff": true, "flipMin": 7, "dither": { "every": 3, "arcsec": 4, "settle": 8 } }));
        let mut f2 = f.clone();
        f2.normalize().unwrap();
        assert!(f.targets.is_empty());
        assert_eq!((f.defaults.blocks.len(), f.defaults.blocks[0].count, f.defaults.blocks[1].exposure_s, f.defaults.format.as_str()), (2, 40, 300.0, "ser"));
        assert_eq!((f.end.then.as_str(), f.end.at_local.as_deref(), f.end.cooler_off, f.flip.after_min, f.defaults.constraints.min_alt_deg), ("home", Some("04:30"), true, 7.0, Some(35.0)));
        assert_eq!(f.defaults.dither.as_ref().map(|d| d.every_frames), Some(3));
        // rubbish becomes the defaults and still normalizes
        for v in [json!(null), json!("x"), json!({ "frames": -3, "flipMin": 99, "then": "fly", "endAt": "soon", "extra": 7, "dither": 5 })] {
            let mut f = form_from_run_plan(&v);
            f.normalize().unwrap();
            assert!(f.targets.is_empty());
        }
    }
}
