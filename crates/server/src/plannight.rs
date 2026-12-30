//! The model night of a plan (docs/project/deep-sky/plan-workspace.md, "Start times" and "The dry run output"; PR PL3): what a plan WOULD do on a night, worked
//! out from the plan's form, the box's place and the time zone. **Pure**: no clock, no disk, no device, no catalogue; the function of
//! (form, night, run start, site, zone, solver facts) and nothing else, so the same inputs give the same answer. The route (`planapi::plan_check`) reads
//! those inputs and runs this on the sky's own pool. Nothing here moves a mount, and nothing here could: it is arithmetic.
//!
//! **The model** (one target at a time, in the plan's order; a target that is off is left out and keeps its number):
//!
//! * The run starts at `run_start`. Nothing of a target starts before the Sun is below the plan's limit (`start.when_sun_below_deg`): the first target
//!   waits for dark. The plan ends at the first of dawn (the Sun above `end.when_sun_above_deg`) and the plan's clock time.
//! * **A start time is "not before"** (`rule: at_time`): the target starts at the first moment (on a grid of a minute) at or after its time, and after the
//!   previous target ended, when its constraints hold: altitude at least its minimum, the Moon at least its minimum distance. A time that comes while
//!   the target is too low or too near the Moon waits; the target is skipped, with the reason, when its window closes first. `when_up` is the same with
//!   no time. `asap` starts when the previous target ended.
//! * **A start time ends the target before it** (its `at_next_start`): the previous target finishes the frame it is exposing, then ends, so the next
//!   start may be late by up to one frame. A target also ends when all its frames are done (`when_done`), at its own clock time, when it falls below its
//!   end altitude (`below_alt_deg`, else its minimum altitude), and at the plan's end.
//! * **Between two targets** the mount stays on the previous target, tracking; **tracking is switched off at the flip limit** (the transit plus the
//!   plan's `flip.after_min`) if that comes during the wait (a stop, never a move). A target that starts past its meridian is reached on the right side by
//!   its own Go to and needs no flip; a target that would start within its flip window waits for the flip point first; a target imaged across its flip
//!   point flips between two frames.
//! * **The estimates are guesses** ([`CENTRE_S`], [`AUTOFOCUS_S`], [`FLIP_S`]: Go to and centre in 3 minutes, an autofocus in 4, a flip in 5), said so in
//!   the answer, until they are measured on a Pi. A frame costs its exposure and nothing else (no download, no filter change).
//!
//! The checks that need the sky (a target near the Sun, never up, the Moon near, a late start, a short window, a wait for the rise, an idle gap, a start in
//! daylight, a start time already passed) are issues of the same pass, each a key `plan.check.*` of `messages.en.json` with its parameters.
//!
//! The Sun guard of the Go to (ADR 0070, R2: 15 degrees from the Sun while the Sun is up) is the engine's own number
//! (`engine/goto_point.rs`, private to the engine): a target the guard would refuse at its computed start is a blocking error here, and a run never gets a
//! way past it.

#![allow(dead_code)]

use crate::plandoc::{issue, parse_hhmm, shown, CheckIssue, Form, Target as PlanTarget};
use serde_json::{json, Map, Value};
use skyctl_sky::events::rise_transit_set;
use crate::limits::{Closed, Horizon, Rules};
use skyctl_sky::horizon::Site;
use skyctl_sky::separation::sun_separation_deg;
use skyctl_sky::target::Target;
use skyctl_sky::time::{civil_from_unix, local_noon, unix_from_civil};
use skyctl_sky::twilight::{object_windows, sun_altitude, sun_dark_intervals, Interval};
use skyctl_sky::visibility::night_start;

/// GUESS: a Go to and a centre (and a plain Go to) take this long.
pub const CENTRE_S: f64 = 180.0;
/// GUESS: an autofocus on stars (at the start and every N frames).
pub const AUTOFOCUS_S: f64 = 240.0;
/// GUESS: a meridian flip with its centring.
pub const FLIP_S: f64 = 300.0;
/// A wait of this long or more between two targets is said (a warning).
pub const IDLE_GAP_S: f64 = 600.0;
/// The Sun guard of a Go to: the same numbers as `engine/goto_point.rs` (`SUN_GUARD_DEG`, `SUN_UP_ALT_DEG`).
pub const SUN_GUARD_DEG: f64 = 15.0;
pub const SUN_UP_ALT_DEG: f64 = -1.0;
/// The grid on which a start is looked for, in seconds.
const GRID_S: f64 = 60.0;
/// The Moon moves 0.5 degree an hour: its distance is looked at every ten minutes.
const MOON_BUCKET_S: f64 = 600.0;

// ------------------------------------------------------------------ the zone and the night

/// The box's time zone: the offset from UTC at a moment (seconds east). The box's own is `chrono::Local`; a test names its own.
pub trait Zone {
    fn offset_s(&self, unix: f64) -> i32;
}

/// A zone with no clock change.
pub struct FixedZone(pub i32);

impl Zone for FixedZone {
    fn offset_s(&self, _unix: f64) -> i32 {
        self.0
    }
}

impl Zone for chrono::Local {
    fn offset_s(&self, unix: f64) -> i32 {
        use chrono::{Offset, TimeZone};
        match chrono::Local.timestamp_opt(unix.floor() as i64, 0).single() {
            Some(t) => t.offset().fix().local_minus_utc(),
            None => 0,
        }
    }
}

/// What a local time did on its night.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Moved {
    No,
    /// The time does not exist (a clock change forward): the first valid minute after it was taken.
    Gap,
    /// The time occurs twice (a clock change back): the first was taken.
    Twice,
}

/// The Unix time of a local civil time and what the zone did to it.
pub fn local_to_unix(z: &dyn Zone, day: (i64, i64, i64), hour: i64, minute: i64) -> (f64, Moved) {
    let one = |naive: f64| -> Option<(f64, Moved)> {
        let mut cands: Vec<f64> = Vec::new();
        for probe in [naive - 86400.0, naive + 86400.0] {
            let c = naive - z.offset_s(probe) as f64;
            if (c + z.offset_s(c) as f64 - naive).abs() < 0.5 && !cands.iter().any(|x| (x - c).abs() < 0.5) {
                cands.push(c);
            }
        }
        cands.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        match cands.len() {
            0 => None,
            1 => Some((cands[0], Moved::No)),
            _ => Some((cands[0], Moved::Twice)),
        }
    };
    let naive = unix_from_civil(day.0, day.1, day.2, hour, minute, 0.0);
    if let Some(r) = one(naive) {
        return r;
    }
    // a time that does not exist: the first minute after it that does
    for k in 1..=180 {
        if let Some((t, _)) = one(naive + 60.0 * k as f64) {
            return (t, Moved::Gap);
        }
    }
    (naive - z.offset_s(naive) as f64, Moved::Gap)
}

fn next_day(d: (i64, i64, i64)) -> (i64, i64, i64) {
    let (y, m, dd, ..) = civil_from_unix(unix_from_civil(d.0, d.1, d.2, 12, 0, 0.0) + 86400.0);
    (y, m, dd)
}

/// `HH:MM` on a night that began on the evening of `evening` (the night runs from local noon: 12:00 to 23:59 are that evening, 00:00 to 11:59 the next day).
pub fn on_night(z: &dyn Zone, evening: (i64, i64, i64), hhmm: &str) -> Option<(f64, Moved)> {
    let m = parse_hhmm(hhmm)?;
    let (h, mi) = ((m / 60) as i64, (m % 60) as i64);
    let day = if h >= 12 { evening } else { next_day(evening) };
    Some(local_to_unix(z, day, h, mi))
}

/// `HH:MM`, the box's local time of a moment (to the nearest minute).
pub fn local_hhmm(z: &dyn Zone, unix: f64) -> String {
    let (_, _, _, h, m, _) = civil_from_unix(unix + z.offset_s(unix) as f64 + 30.0);
    format!("{h:02}:{m:02}")
}

/// `YYYY-MM-DD` of a civil date.
pub fn date_text(d: (i64, i64, i64)) -> String {
    format!("{:04}-{:02}-{:02}", d.0, d.1, d.2)
}

/// A night: its start (a local mean solar noon, Unix seconds) and the civil date of the evening it begins on.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Night {
    pub t0: f64,
    pub evening: (i64, i64, i64),
}

impl Night {
    pub fn t1(&self) -> f64 {
        self.t0 + 86400.0
    }
}

/// The night of a plan: the evening named (`YYYY-MM-DD`), or the night in progress, or the next one (the same night `skytonight.rs` uses).
pub fn night_of(site: Site, night: Option<&str>, now: f64, z: &dyn Zone) -> Night {
    let named = night.and_then(|s| {
        let b = s.as_bytes();
        if b.len() != 10 {
            return None;
        }
        Some((s.get(0..4)?.parse::<i64>().ok()?, s.get(5..7)?.parse::<i64>().ok()?, s.get(8..10)?.parse::<i64>().ok()?))
    });
    match named {
        Some((y, m, d)) => Night { t0: local_noon(unix_from_civil(y, m, d, 12, 0, 0.0), site.lon_east_deg), evening: (y, m, d) },
        None => {
            let t0 = night_start(site, now);
            let (y, m, d, ..) = civil_from_unix(t0 + z.offset_s(t0) as f64);
            Night { t0, evening: (y, m, d) }
        }
    }
}

/// The night the plan's CHECK judges, with its model night. A named evening is that evening. With none it is the night [`night_of`] means, except that after
/// the local midnight a night that is all but over is not judged: when the plan asked about it would be refused only because what is left of the dark is
/// short (a target that "never rises" because it has already set, no dark, under an hour left, or no target that gets a frame), the COMING night is judged
/// instead, when it does no worse. A night in progress that the plan can still use stays the one judged.
#[allow(clippy::too_many_arguments)]
pub fn judge(form: &Form, site: Site, named: Option<&str>, now: f64, z: &dyn Zone, solver_ready: bool, focal_mm: Option<f64>, horizon: &Horizon) -> (Night, Dry) {
    let run = |n: Night| {
        let run_start = if n.t0 <= now && now < n.t1() { now } else { skyctl_sky::twilight::sun_limit(site, n.t0, skyctl_sky::twilight::SUNRISE_DEG).down.unwrap_or(n.t0) };
        let dry = dry_run(&Facts { form, site, night: n, run_start, zone: z, solver_ready, focal_mm, horizon });
        (n, dry)
    };
    let night = night_of(site, named, now, z);
    let (night, dry) = run(night);
    // noon to noon: past twelve hours of it is past the local midnight
    if named.is_some() || now - night.t0 < 43200.0 || now >= night.t1() {
        return (night, dry);
    }
    let lost = |d: &Dry| d.issues.iter().filter(|i| i.blocking && (i.key == "plan.check.never_up" || i.key == "plan.check.never_clear" || i.key == "plan.check.no_dark")).count();
    let takes = |d: &Dry| d.targets.iter().any(|t| t.frames_done > 0);
    let enabled = form.targets.iter().any(|t| t.enabled);
    let nearly_over = dry.dark.is_none_or(|(from, to)| to - from < 3600.0);
    if !(lost(&dry) > 0 || nearly_over || (enabled && !takes(&dry))) {
        return (night, dry);
    }
    let t0 = night.t0 + 86400.0;
    let (y, m, d, ..) = civil_from_unix(t0 + z.offset_s(t0) as f64);
    let (next, coming) = run(Night { t0, evening: (y, m, d) });
    if lost(&coming) <= lost(&dry) { (next, coming) } else { (night, dry) }
}

// ------------------------------------------------------------------ the inputs and the output

/// Everything the model night reads.
pub struct Facts<'a> {
    pub form: &'a Form,
    pub site: Site,
    pub night: Night,
    /// When Start is pressed in the model: now for a night in progress, else the sunset of the night.
    pub run_start: f64,
    pub zone: &'a dyn Zone,
    /// A plate solver is ready for the optics (a target that centres at its start needs one).
    pub solver_ready: bool,
    pub focal_mm: Option<f64>,
    /// The box's custom horizon.
    pub horizon: &'a Horizon,
}

/// One line of the model night: a moment, what happens and why, as a key with its parameters.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub t: f64,
    pub kind: &'static str,
    pub target_id: Option<String>,
    pub node_id: Option<String>,
    pub key: String,
    pub params: Map<String, Value>,
    /// The time of this line depends on an estimate that is a guess.
    pub guess: bool,
}

/// What became of one target.
#[derive(Clone, Debug, PartialEq)]
pub struct TargetRun {
    pub id: String,
    /// 1-based, in the plan's order, off targets included.
    pub number: usize,
    /// `off`, `imaged` or `skipped`.
    pub status: &'static str,
    pub start: Option<f64>,
    pub end: Option<f64>,
    /// `done`, `next_start`, `dawn`, `clock`, `low`, `high`, `horizon`, `moon`, `moon_bright`, `moon_up`; for a skipped target one of the last six or `window`.
    pub reason: Option<&'static str>,
    pub frames_done: u64,
    pub frames_total: u64,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Totals {
    pub targets: usize,
    pub imaged: usize,
    pub skipped: usize,
    pub short: usize,
    pub frames_planned: u64,
    pub frames_done: u64,
    pub exposure_done_s: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dry {
    pub timeline: Vec<Line>,
    pub issues: Vec<CheckIssue>,
    pub targets: Vec<TargetRun>,
    /// The dark time the plan works in (the Sun below the plan's limit): from and to.
    pub dark: Option<(f64, f64)>,
    pub totals: Totals,
}

fn p(pairs: &[(&str, String)]) -> Map<String, Value> {
    crate::msg::params_object(pairs)
}

fn minutes(s: f64) -> String {
    format!("{}", (s / 60.0).round() as i64)
}

// ------------------------------------------------------------------ the frames of a target

/// The chunks of a target's exposures in the order they are taken: (block index, frames, exposure_s).
fn chunks(t: &PlanTarget) -> Vec<(usize, u64, f64)> {
    let on: Vec<(usize, &crate::plandoc::Block)> = t.blocks.iter().enumerate().filter(|(_, b)| b.enabled).collect();
    let rounds = t.rounds.max(1) as u64;
    if t.order == "one_after_another" {
        on.iter().map(|(i, b)| (*i, b.count as u64 * rounds, b.exposure_s)).collect()
    } else {
        let mut v = Vec::new();
        for _ in 0..rounds {
            for (i, b) in &on {
                v.push((*i, b.count as u64, b.exposure_s));
            }
        }
        v
    }
}

fn frames_total(t: &PlanTarget) -> u64 {
    chunks(t).iter().map(|c| c.1).sum()
}

fn longest_exposure(t: &PlanTarget) -> f64 {
    t.blocks.iter().filter(|b| b.enabled).map(|b| b.exposure_s).fold(0.0, f64::max)
}

struct Imaged {
    end: f64,
    frames: u64,
    exposure_s: f64,
    flip_at: Option<f64>,
    af_every_at: Vec<f64>,
}

/// Takes the frames of a target from `t` (the first frame may start) until `limit`: a frame starts only before `limit`, and finishes. A flip due at
/// `flip_due` happens between two frames. An autofocus every `af_every` frames costs [`AUTOFOCUS_S`] (never after the last frame).
fn take_frames(t: &PlanTarget, mut at: f64, limit: f64, flip_due: Option<f64>) -> Imaged {
    let total = frames_total(t);
    let af_every = t.autofocus.every_frames.filter(|n| *n > 0).map(u64::from);
    let mut out = Imaged { end: at, frames: 0, exposure_s: 0.0, flip_at: None, af_every_at: vec![] };
    let mut since_af = 0u64;
    let mut flip_pending = flip_due;
    for (_, n, e) in chunks(t) {
        let mut left = n;
        while left > 0 {
            if at >= limit {
                out.end = at;
                return out;
            }
            // the flip comes between two frames, at the first boundary at or after its time
            if let Some(f) = flip_pending {
                if at >= f {
                    out.flip_at = Some(at);
                    at += FLIP_S;
                    flip_pending = None;
                    continue;
                }
            }
            let bound = match flip_pending {
                Some(f) => f.min(limit),
                None => limit,
            };
            let fits = (((bound - at) / e).ceil().max(1.0)) as u64;
            let until_af = af_every.map_or(u64::MAX, |k| k - since_af % k);
            let k = left.min(fits).min(until_af);
            at += k as f64 * e;
            out.frames += k;
            out.exposure_s += k as f64 * e;
            left -= k;
            since_af += k;
            if let Some(kk) = af_every {
                if since_af % kk == 0 && out.frames < total && at < limit {
                    out.af_every_at.push(at);
                    at += AUTOFOCUS_S;
                }
            }
        }
    }
    out.end = at;
    out
}

// ------------------------------------------------------------------ the model night

fn first_ok(from: f64, to: f64, mut ok: impl FnMut(f64) -> bool) -> Option<f64> {
    let mut t = from;
    while t < to {
        if ok(t) {
            return Some(t);
        }
        t += GRID_S;
    }
    None
}

struct Prev {
    number: usize,
    name: String,
    end: f64,
    flip_time: Option<f64>,
    flipped: bool,
}

/// The model night of a plan. See the module's text.
pub fn dry_run(f: &Facts) -> Dry {
    // a plan with its own start time does nothing before it
    let at = f.form.start.at_local.as_deref().and_then(|h| on_night(f.zone, f.night.evening, h)).map(|(u, _)| u);
    let f = &Facts { form: f.form, site: f.site, night: f.night, run_start: at.map_or(f.run_start, |a| a.max(f.run_start)), zone: f.zone, solver_ready: f.solver_ready, focal_mm: f.focal_mm, horizon: f.horizon };
    let z = f.zone;
    // a mosaic is its panels (ADR 0092): the same list the run takes
    let expanded = crate::mosaic::expand(f.form);
    let form = &*expanded;
    let site = f.site;
    let mut d = Dry { timeline: vec![], issues: vec![], targets: vec![], dark: None, totals: Totals::default() };
    let hm = |t: f64| local_hhmm(z, t);
    let line = |d: &mut Dry, t: f64, kind: &'static str, tid: Option<&str>, key: &str, params: &[(&str, String)], guess: bool| {
        d.timeline.push(Line { t, kind, target_id: tid.map(str::to_string), node_id: tid.map(|i| format!("{i}.acquire")).filter(|_| kind == "start"), key: key.to_string(), params: p(params), guess });
    };

    let on: Vec<(usize, &PlanTarget)> = form.targets.iter().enumerate().filter(|(_, t)| t.enabled).collect();
    for (i, t) in form.targets.iter().enumerate() {
        if !t.enabled {
            d.targets.push(TargetRun { id: t.id.clone(), number: crate::mosaic::number_in(&f.form.targets, &t.id), status: "off", start: None, end: None, reason: None, frames_done: 0, frames_total: 0 });
        }
    }
    if on.is_empty() {
        return d;
    }

    // ---- the dark: from the run's start, the Sun below the plan's limit
    let (t0, t1) = (f.night.t0, f.night.t1());
    let sun_limit = form.start.when_sun_below_deg;
    let dark_ivs = sun_dark_intervals(site, t0, t1, sun_limit);
    let Some(iv) = dark_ivs.iter().find(|iv| iv.end > f.run_start + GRID_S) else {
        d.issues.push(issue(true, None, "plan.check.no_dark", &[("date", date_text(f.night.evening)), ("deg", fmt_num(sun_limit))]));
        for (i, t) in &on {
            d.targets.push(TargetRun { id: t.id.clone(), number: crate::mosaic::number_in(&f.form.targets, &t.id), status: "skipped", start: None, end: None, reason: Some("window"), frames_done: 0, frames_total: frames_total(t) });
        }
        d.targets.sort_by_key(|t| t.number);
        return d;
    };
    let dark_start = iv.start.max(f.run_start);
    // dawn: the end of the stretch where the Sun is below the end limit that overlaps this dark time (the same limit gives the same end)
    let mut plan_end = iv.end;
    let end_limit = form.end.when_sun_above_deg;
    if (end_limit - sun_limit).abs() > 1e-9 {
        let ends = sun_dark_intervals(site, t0, t1, end_limit);
        if let Some(e) = ends.iter().find(|e| e.start < iv.end && e.end > iv.start) {
            plan_end = e.end;
        }
    }
    let mut plan_end_reason = "dawn";
    if let Some(h) = form.end.at_local.as_deref() {
        if let Some((tc, _)) = on_night(z, f.night.evening, h) {
            if tc < plan_end && tc > dark_start {
                plan_end = tc;
                plan_end_reason = "clock";
            }
        }
    }
    let plan_end = plan_end.max(dark_start);
    d.dark = Some((dark_start, plan_end));

    // ---- the start of the run
    if let Some(c) = form.start.cool.target_c {
        line(&mut d, f.run_start, "cool", None, "plan.dry.cool", &[("target_c", fmt_num(c))], false);
    }
    if f.run_start + GRID_S < dark_start {
        line(&mut d, f.run_start, "wait_dark", None, "plan.dry.wait_dark", &[("deg", fmt_num(sun_limit)), ("time", hm(dark_start))], false);
    }

    // the start times of the enabled targets, resolved once
    let resolved: Vec<Option<(f64, Moved)>> = on.iter().map(|(_, t)| if t.start.rule == "at_time" { t.start.at_local.as_deref().and_then(|h| on_night(z, f.night.evening, h)) } else { None }).collect();

    let mut cursor = dark_start;
    let mut prev: Option<Prev> = None;
    let mut last_end = dark_start;
    let mut totals = Totals::default();

    for (k, (i, t)) in on.iter().enumerate() {
        let number = crate::mosaic::number_in(&f.form.targets, &t.id);
        let name = shown(t, number);
        let tid = t.id.as_str();
        let total = frames_total(t);
        totals.targets += 1;
        totals.frames_planned += total;
        let (ra_h, dec) = crate::mosaic::position(t);
        let tgt = Target::fixed(ra_h, dec);
        let min_alt = t.constraints.min_alt_deg.unwrap_or(0.0);
        let end_alt = t.end.below_alt_deg.unwrap_or(min_alt);
        let samp = tgt.sampler(site, 0.5 * (dark_start + plan_end));
        let alt = |x: f64| samp.altitude(x);

        // ---- its checks that need no timeline
        if t.centre_on_start && !f.solver_ready {
            match f.focal_mm {
                Some(mm) => d.issues.push(issue(true, Some(tid), "plan.check.no_solver", &[("target", name.clone()), ("focal", fmt_num(mm))])),
                None => d.issues.push(issue(true, Some(tid), "plan.check.no_solver_no_focal", &[("target", name.clone())])),
            }
        }
        // "when above N degrees" starts no lower than N (the run does the same)
        let start_alt = t.start_altitude_deg().unwrap_or(0.0).max(min_alt);
        let up = object_windows(tgt, site, &[Interval { start: dark_start, end: plan_end }], start_alt);
        if up.is_empty() {
            d.issues.push(issue(true, Some(tid), "plan.check.never_up", &[("target", name.clone()), ("alt", fmt_num(start_alt)), ("date", date_text(f.night.evening))]));
        }
        let rules = Rules { moon_min_sep_deg: t.constraints.moon_min_sep_deg, moon_max_illumination_pct: t.constraints.moon_max_illumination_pct, moon_down_only: t.constraints.moon_down_only == Some(true), max_alt_deg: t.constraints.max_alt_deg };
        if !up.is_empty() && crate::limits::clear_windows(f.horizon, rules.max_alt_deg, tgt, site, up).is_empty() {
            d.issues.push(issue(true, Some(tid), "plan.check.never_clear", &[("target", name.clone()), ("date", date_text(f.night.evening))]));
        }
        if let Some((_, Moved::Gap)) = resolved[k] {
            d.issues.push(issue(false, Some(tid), "plan.check.time_moved", &[("target", name.clone()), ("time", t.start.at_local.clone().unwrap_or_default())]));
        }
        if let Some((_, Moved::Twice)) = resolved[k] {
            d.issues.push(issue(false, Some(tid), "plan.check.time_twice", &[("target", name.clone()), ("time", t.start.at_local.clone().unwrap_or_default())]));
        }

        // ---- when it may start at the earliest
        let not_before = resolved[k].map(|r| r.0);
        if let Some(nb) = not_before {
            if nb < f.run_start - 0.5 {
                d.issues.push(issue(false, Some(tid), "plan.check.start_passed", &[("target", name.clone()), ("time", hm(nb))]));
            }
            if nb < dark_start - 0.5 {
                d.issues.push(issue(false, Some(tid), "plan.check.daylight_start", &[("target", name.clone()), ("time", hm(nb)), ("dark", hm(dark_start))]));
            }
        }
        let cand = cursor.max(not_before.unwrap_or(cursor));

        // ---- when its window ends, and why
        let next = (k + 1..on.len()).find(|j| crate::mosaic::base_id(&on[*j].1.id) != crate::mosaic::base_id(tid));
        let next_name = next.map(|j| shown(on[j].1, crate::mosaic::number_in(&f.form.targets, &on[j].1.id))).unwrap_or_default();
        let mut wend = plan_end;
        let mut wreason = plan_end_reason;
        if t.end.at_next_start {
            if let Some(Some((nb, _))) = next.map(|j| resolved[j]) {
                if nb < wend {
                    wend = nb;
                    wreason = "next_start";
                }
            }
        }
        if let Some(h) = t.end.at_local.as_deref() {
            if let Some((tc, _)) = on_night(z, f.night.evening, h) {
                if tc < wend {
                    wend = tc;
                    wreason = "clock";
                }
            }
        }

        // ---- the first moment its constraints hold
        let moon_cache = std::cell::Cell::new((i64::MIN, None::<Closed>));
        let moon_why = |x: f64| -> Option<Closed> {
            if rules.moon_min_sep_deg.is_none() && rules.moon_max_illumination_pct.is_none() && !rules.moon_down_only {
                return None;
            }
            let b = (x / MOON_BUCKET_S).floor() as i64;
            let (cb, cv) = moon_cache.get();
            if cb == b {
                return cv;
            }
            let v = crate::limits::moon_closed(&rules, tgt, site, b as f64 * MOON_BUCKET_S);
            moon_cache.set((b, v));
            v
        };
        let place_why = |x: f64| crate::limits::place_closed(&rules, f.horizon, tgt, site, x);
        let alt_ok = |x: f64| alt(x) >= start_alt;
        let find = |from: f64| -> Result<f64, (&'static str, f64)> {
            if wend <= from {
                return Err(("window", from));
            }
            // a target starts only while the Sun is below the plan's start limit (its imaging may go on to the plan's end)
            let bound = wend.min(iv.end);
            let Some(ta) = first_ok(from, bound, alt_ok) else { return Err(("low", from)) };
            let clear = |x: f64| alt_ok(x) && place_why(x).is_none();
            let Some(tc) = first_ok(ta, bound, clear) else { return Err((place_why(ta).map_or("low", |c| c.word()), ta)) };
            first_ok(tc, bound, |x| clear(x) && moon_why(x).is_none()).ok_or_else(|| (moon_why(tc).map_or("moon", |c| c.word()), tc))
        };
        // the flip point of this target around its start: the first transit that is not yet a flip behind
        let after_s = form.flip.after_min * 60.0;
        let transit_from = |x: f64| rise_transit_set(tgt, site, x - after_s - 1.0, -45.0).transit;
        let mut s_try = find(cand);
        if let Ok(s) = s_try {
            if let Some(tr) = transit_from(s) {
                if tr < s && s < tr + after_s {
                    s_try = find(tr + after_s);
                }
            }
        }
        let moon_near_at = |x: f64| Closed::MoonNear { sep_deg: skyctl_sky::separation::moon_separation_deg(tgt, site, x) };
        // what is in the way of a start, as a warning of the check
        let warn = |d: &mut Dry, c: Closed, at: f64| {
            let (target, time) = (("target", name.clone()), ("time", hm(at)));
            let tenth = |v: f64| fmt_num((v * 10.0).round() / 10.0);
            let (key, params) = match c {
                Closed::MoonNear { sep_deg } => ("plan.check.moon_near", vec![("sep", tenth(sep_deg)), target, time, ("min", fmt_num(rules.moon_min_sep_deg.unwrap_or(0.0)))]),
                Closed::MoonBright { pct, max_pct } => ("plan.check.moon_bright", vec![("pct", fmt_num(pct.round())), ("max", fmt_num(max_pct)), target, time]),
                Closed::MoonUp => ("plan.check.moon_up", vec![target, time]),
                Closed::High { alt_deg, max_deg } => ("plan.check.too_high", vec![target, ("alt", tenth(alt_deg)), ("max", fmt_num(max_deg)), time]),
                Closed::Horizon { alt_deg, .. } => ("plan.check.behind_horizon", vec![target, ("alt", tenth(alt_deg)), time]),
            };
            d.issues.push(issue(false, Some(tid), key, &params));
        };
        let s = match s_try {
            Ok(s) => s,
            Err((why, at)) => {
                if matches!(why, "moon" | "moon_bright" | "moon_up" | "high" | "horizon") {
                    if why == "moon" {
                        warn(&mut d, moon_near_at(cand), cand);
                    } else if let Some(c) = if why.starts_with("moon") { crate::limits::moon_closed(&rules, tgt, site, at) } else { place_why(at) } {
                        warn(&mut d, c, at);
                    }
                }
                let key = match why {
                    "low" => "plan.dry.skipped_low",
                    "moon" => "plan.dry.skipped_moon",
                    "moon_bright" => "plan.dry.skipped_moon_bright",
                    "moon_up" => "plan.dry.skipped_moon_up",
                    "high" => "plan.dry.skipped_high",
                    "horizon" => "plan.dry.skipped_horizon",
                    _ => "plan.dry.skipped_window",
                };
                line(&mut d, cand.min(plan_end), "skipped", Some(tid), key, &[("n", number.to_string()), ("target", name.clone()), ("alt", fmt_num(start_alt))], false);
                d.targets.push(TargetRun { id: t.id.clone(), number, status: "skipped", start: None, end: None, reason: Some(why), frames_done: 0, frames_total: total });
                totals.skipped += 1;
                continue;
            }
        };
        if not_before.is_some() || alt(cand) < start_alt {
            if s > cand + GRID_S && not_before.map_or(true, |nb| s > nb + GRID_S) && alt(cand.max(not_before.unwrap_or(cand))) < start_alt {
                d.issues.push(issue(false, Some(tid), "plan.check.waits_for_rise", &[("target", name.clone()), ("time", hm(s)), ("alt", fmt_num(start_alt))]));
            }
        }
        let asked = cand.max(not_before.unwrap_or(cand));
        match moon_why(asked) {
            // (for the Moon's distance the check names the moment asked about, as it always did)
            Some(Closed::MoonNear { .. }) => warn(&mut d, moon_near_at(cand), cand),
            Some(c) => warn(&mut d, c, asked),
            None => {}
        }
        if alt_ok(asked) && asked < s {
            if let Some(c) = place_why(asked) {
                warn(&mut d, c, asked);
            }
        }

        // ---- the Sun guard at its start
        let sun_sep = sun_separation_deg(tgt, site, s);
        if sun_altitude(site, s) > SUN_UP_ALT_DEG && sun_sep < SUN_GUARD_DEG {
            d.issues.push(issue(true, Some(tid), "plan.check.near_sun", &[("target", name.clone()), ("distance", fmt_num((sun_sep * 10.0).round() / 10.0)), ("time", hm(s))]));
        }

        // ---- the wait before it
        if let Some(pv) = &prev {
            if let Some(ft) = pv.flip_time {
                if !pv.flipped && ft > pv.end && ft < s {
                    line(&mut d, ft, "tracking_off", Some(tid), "plan.dry.tracking_off", &[("previous", pv.name.clone())], false);
                }
            }
            if s - pv.end >= IDLE_GAP_S {
                d.issues.push(issue(false, Some(tid), "plan.check.idle_gap", &[("minutes", minutes(s - pv.end)), ("target", name.clone())]));
            }
            if s - pv.end > GRID_S {
                line(&mut d, pv.end, "wait", Some(tid), "plan.dry.wait_start", &[("previous", pv.name.clone()), ("target", name.clone()), ("time", hm(s))], false);
            }
        } else if s - cursor > GRID_S {
            line(&mut d, cursor, "wait", Some(tid), "plan.dry.wait_first", &[("target", name.clone()), ("time", hm(s))], false);
        }

        // ---- its imaging
        let centre_key = if t.centre_on_start { "plan.dry.start_centre" } else { "plan.dry.start_plain" };
        line(&mut d, s, "start", Some(tid), centre_key, &[("n", number.to_string()), ("target", name.clone()), ("frames", total.to_string())], true);
        let mut at = s + CENTRE_S;
        if t.autofocus.at_start {
            line(&mut d, at, "autofocus", Some(tid), "plan.dry.autofocus", &[("n", number.to_string()), ("target", name.clone())], true);
            at += AUTOFOCUS_S;
        }
        // the flip: a transit still ahead, whose flip point comes before the window ends
        let flip_due = transit_from(s).filter(|tr| *tr >= s).map(|tr| tr + after_s).filter(|ft| *ft < wend);
        // the end of the frames: its window, the altitude it falls below, all of them
        let mut limit = wend;
        let mut reason = wreason;
        if let Some(fell) = first_ok(s, wend, |x| alt(x) < end_alt) {
            if fell < limit {
                limit = fell;
                reason = "low";
            }
        }
        // the horizon, the maximum altitude and the Moon end the target (as the run does)
        if let Some(near) = first_ok(s, limit, |x| place_why(x).is_some()) {
            limit = near;
            reason = place_why(near).map_or("low", |c| c.word());
        }
        if let Some(near) = first_ok(s, limit, |x| moon_why(x).is_some()) {
            limit = near;
            reason = moon_why(near).map_or("moon", |c| c.word());
        }
        let img = take_frames(t, at, limit, flip_due);
        let all_done = img.frames >= total && t.end.when_done;
        let end = if all_done { img.end } else if t.end.when_done || img.frames < total { img.end.max(limit.min(img.end.max(at))) } else { limit.max(img.end) };
        let end = end.max(img.end);
        if let Some(ft) = img.flip_at {
            line(&mut d, ft, "flip", Some(tid), "plan.dry.flip", &[("n", number.to_string()), ("target", name.clone())], true);
        }
        let ends_reason: &'static str = if all_done { "done" } else { reason };
        let key = match ends_reason {
            "done" => "plan.dry.ends_done",
            "next_start" => "plan.dry.ends_next",
            "clock" => "plan.dry.ends_clock",
            "low" => "plan.dry.ends_low",
            "moon" => "plan.dry.ends_moon",
            "moon_bright" => "plan.dry.ends_moon_bright",
            "moon_up" => "plan.dry.ends_moon_up",
            "high" => "plan.dry.ends_high",
            "horizon" => "plan.dry.ends_horizon",
            _ => "plan.dry.ends_dawn",
        };
        line(&mut d, end, "end", Some(tid), key, &[("n", number.to_string()), ("target", name.clone()), ("next", next_name.clone()), ("done", img.frames.to_string()), ("total", total.to_string()), ("frames", total.to_string())], img.flip_at.is_some() || t.autofocus.at_start);
        if !all_done {
            totals.short += 1;
            let rkey = match ends_reason {
                "next_start" => "plan.check.short_window.next_start",
                "clock" => "plan.check.short_window.clock",
                "low" => "plan.check.short_window.low",
                "moon" => "plan.check.short_window.moon",
                "moon_bright" => "plan.check.short_window.moon_bright",
                "moon_up" => "plan.check.short_window.moon_up",
                "high" => "plan.check.short_window.high",
                "horizon" => "plan.check.short_window.horizon",
                _ => "plan.check.short_window.dawn",
            };
            d.issues.push(issue(false, Some(tid), rkey, &[("target", name.clone()), ("minutes", minutes((end - s).max(0.0))), ("frames", img.frames.to_string()), ("total", total.to_string())]));
            if ends_reason == "next_start" && longest_exposure(t) >= 60.0 {
                d.issues.push(issue(false, Some(tid), "plan.check.late_start", &[("target", next_name.clone()), ("minutes", format!("{}", (longest_exposure(t) / 60.0).ceil() as i64)), ("previous", name.clone())]));
            }
        }
        totals.imaged += 1;
        totals.frames_done += img.frames;
        totals.exposure_done_s += img.exposure_s;
        d.targets.push(TargetRun { id: t.id.clone(), number, status: "imaged", start: Some(s), end: Some(end), reason: Some(ends_reason), frames_done: img.frames, frames_total: total });
        let flip_time = transit_from(s).map(|tr| tr + after_s);
        prev = Some(Prev { number, name, end, flip_time, flipped: img.flip_at.is_some() });
        cursor = end;
        last_end = end;
    }

    // ---- the end of the plan
    if totals.imaged > 0 {
        if let Some(m) = form.end.warm_min {
            line(&mut d, last_end, "warm_camera", None, "plan.dry.warm_camera", &[("minutes", m.to_string())], false);
        } else if form.end.cooler_off {
            line(&mut d, last_end, "cooler_off", None, "plan.dry.cooler_off", &[], false);
        }
        let key = match form.end.then.as_str() {
            "park" => "plan.dry.end_park",
            "home" => "plan.dry.end_home",
            _ => "plan.dry.end_none",
        };
        line(&mut d, last_end, "finish", None, key, &[], false);
    }
    d.totals = totals;
    d.timeline.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
    d.targets.sort_by_key(|t| t.number);
    d
}

fn fmt_num(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v}")
    }
}

// ------------------------------------------------------------------ the answer

/// A moment as the answer shows it: `t` (Unix seconds), `t_utc` (ISO 8601) and `t_local` (the box's `HH:MM`).
fn when(z: &dyn Zone, t: f64) -> Value {
    let (y, m, d, h, mi, s) = civil_from_unix(t);
    json!({ "t": t.round() as i64, "t_utc": format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{:02}Z", s.floor() as i64), "t_local": local_hhmm(z, t) })
}

fn merge(mut a: Value, b: Value) -> Value {
    if let (Some(x), Some(y)) = (a.as_object_mut(), b.as_object()) {
        for (k, v) in y {
            x.insert(k.clone(), v.clone());
        }
    }
    a
}

/// The timeline, the targets, the dark time and the totals as the API shows them.
pub fn to_json(d: &Dry, z: &dyn Zone) -> Value {
    let timeline: Vec<Value> = d
        .timeline
        .iter()
        .map(|l| {
            let pairs: Vec<(String, String)> = l.params.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect();
            let refs: Vec<(&str, String)> = pairs.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
            merge(
                when(z, l.t),
                json!({ "kind": l.kind, "target_id": l.target_id, "node_id": l.node_id, "key": l.key, "params": l.params, "text": crate::msg::msg(&l.key, &refs).text, "guess": l.guess }),
            )
        })
        .collect();
    let targets: Vec<Value> = d
        .targets
        .iter()
        .map(|t| {
            json!({
                "id": t.id, "number": t.number, "status": t.status, "reason": t.reason,
                "start": t.start.map(|x| when(z, x)), "end": t.end.map(|x| when(z, x)),
                "frames_done": t.frames_done, "frames_total": t.frames_total,
            })
        })
        .collect();
    json!({
        "timeline": timeline,
        "targets": targets,
        "dark": d.dark.map(|(a, b)| json!({ "start": when(z, a), "end": when(z, b) })),
        "totals": {
            "targets": d.totals.targets, "imaged": d.totals.imaged, "skipped": d.totals.skipped, "short": d.totals.short,
            "frames_planned": d.totals.frames_planned, "frames_done": d.totals.frames_done, "exposure_s": d.totals.exposure_done_s,
        },
        "estimates": { "guess": true, "centre_s": CENTRE_S, "autofocus_s": AUTOFOCUS_S, "flip_s": FLIP_S },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plancompile::tests::{generated, Rng};
    use crate::plandoc::tests::object;
    use crate::plandoc::{Block, TargetStart};

    // a fictitious site and a fixed zone: nothing here is anybody's place
    const SITE: Site = Site { lat_deg: 47.0, lon_east_deg: 8.0 };

    fn none() -> &'static Horizon {
        static H: std::sync::OnceLock<Horizon> = std::sync::OnceLock::new();
        H.get_or_init(Horizon::default)
    }

    fn night_dec21() -> Night {
        night_of(SITE, Some("2026-12-21"), 0.0, &FixedZone(3600))
    }

    fn facts<'a>(form: &'a Form, z: &'a dyn Zone, run_start: f64) -> Facts<'a> {
        Facts { form, site: SITE, night: night_of(SITE, Some("2026-12-21"), 0.0, z), run_start, zone: z, solver_ready: true, focal_mm: Some(1000.0), horizon: none() }
    }

    /// A target at a given right ascension (hours) and declination: M-numbers of the test objects are not used for the sky.
    fn at(f: &mut Form, ra_h: f64, dec: f64, n: u32) -> usize {
        let mut o = object(n);
        o.ra_deg = ra_h * 15.0;
        o.dec_deg = dec;
        let t = f.new_target(o);
        f.targets.push(t);
        f.targets.len() - 1
    }

    fn sunset(night: Night) -> f64 {
        skyctl_sky::twilight::sun_limit(SITE, night.t0, skyctl_sky::twilight::SUNRISE_DEG).down.unwrap_or(night.t0)
    }

    fn run(form: &Form) -> Dry {
        let mut f = form.clone();
        f.normalize().unwrap();
        let z = FixedZone(3600);
        let n = night_dec21();
        dry_run(&facts(&f, &z, sunset(n)))
    }

    #[test]
    fn local_times_resolve_on_their_own_night_and_a_clock_change_is_said() {
        let z = FixedZone(3600);
        let ev = (2026, 12, 21);
        let (a, _) = on_night(&z, ev, "23:30").unwrap();
        let (b, _) = on_night(&z, ev, "01:30").unwrap();
        assert!(b > a, "01:30 belongs to the night that began the evening before");
        assert_eq!(b - a, 2.0 * 3600.0);
        assert_eq!(local_hhmm(&z, a), "23:30");
        assert_eq!(on_night(&z, ev, "25:00"), None);
        // a clock change forward at 02:00 (to 03:00) on the night of 2026-03-28: 02:30 does not exist; the first valid minute after it is taken
        let change = unix_from_civil(2026, 3, 29, 1, 0, 0.0);
        struct Spring(f64);
        impl Zone for Spring {
            fn offset_s(&self, u: f64) -> i32 {
                if u < self.0 { 3600 } else { 7200 }
            }
        }
        let z = Spring(change);
        let (t, m) = on_night(&z, (2026, 3, 28), "02:30").unwrap();
        assert_eq!(m, Moved::Gap);
        assert_eq!(local_hhmm(&z, t), "03:00", "the first valid minute after the gap");
        let (t, m) = on_night(&z, (2026, 3, 28), "03:30").unwrap();
        assert_eq!((m, local_hhmm(&z, t)), (Moved::No, "03:30".to_string()));
        // a clock change back at 03:00 (to 02:00) on the night of 2026-10-24: 02:30 occurs twice, the first is taken
        let back = unix_from_civil(2026, 10, 25, 1, 0, 0.0);
        struct Autumn(f64);
        impl Zone for Autumn {
            fn offset_s(&self, u: f64) -> i32 {
                if u < self.0 { 7200 } else { 3600 }
            }
        }
        let z = Autumn(back);
        let (t, m) = on_night(&z, (2026, 10, 24), "02:30").unwrap();
        assert_eq!(m, Moved::Twice);
        assert_eq!(t, back - 1800.0 - 0.0, "the first 02:30 is half an hour before the change");
        // the night "tonight": the evening's civil date is the box's
        let n = night_of(SITE, None, unix_from_civil(2026, 12, 21, 22, 0, 0.0), &FixedZone(3600));
        assert_eq!(n.evening, (2026, 12, 21));
        let n = night_of(SITE, None, unix_from_civil(2026, 12, 22, 2, 0, 0.0), &FixedZone(3600));
        assert_eq!(n.evening, (2026, 12, 21), "01:30 is still the night of the evening before");
    }

    #[test]
    fn a_start_time_is_not_before_and_ends_the_target_before_it_after_its_frame() {
        let mut f = Form::default();
        f.defaults.blocks = vec![Block { count: 200, exposure_s: 300.0, ..Block::default() }];
        // Orion and a second object high at the same time
        let a = at(&mut f, 5.6, -5.4, 1);
        let b = at(&mut f, 5.4, 2.0, 2);
        f.targets[b].start = TargetStart { rule: "at_time".into(), at_local: Some("23:30".into()), above_deg: None, extra: Default::default() };
        f.targets[a].constraints.min_alt_deg = Some(20.0);
        f.targets[b].constraints.min_alt_deg = Some(20.0);
        let d = run(&f);
        let (ta, tb) = (&d.targets[0], &d.targets[1]);
        assert_eq!((ta.status, tb.status), ("imaged", "imaged"), "{:?}", d.timeline);
        let z = FixedZone(3600);
        let (nb, _) = on_night(&z, (2026, 12, 21), "23:30").unwrap();
        assert!(tb.start.unwrap() >= nb, "not before its time");
        assert!(tb.start.unwrap() - nb < 301.0, "late by at most one frame of 300 s: {}", tb.start.unwrap() - nb);
        assert_eq!(ta.reason, Some("next_start"));
        assert!(ta.end.unwrap() >= nb, "the frame in progress is finished");
        assert!(d.issues.iter().any(|i| i.key == "plan.check.late_start" && !i.blocking), "{:?}", d.issues.iter().map(|i| &i.key).collect::<Vec<_>>());
        assert!(d.issues.iter().any(|i| i.key == "plan.check.short_window.next_start"));
    }

    #[test]
    fn the_first_target_waits_for_dark_and_never_starts_in_daylight() {
        let mut f = Form::default();
        at(&mut f, 5.6, -5.4, 1);
        f.targets[0].start = TargetStart { rule: "at_time".into(), at_local: Some("14:00".into()), above_deg: None, extra: Default::default() };
        let d = run(&f);
        let (dark, _) = d.dark.unwrap();
        assert!(d.targets[0].start.unwrap() >= dark);
        assert!(d.issues.iter().any(|i| i.key == "plan.check.daylight_start"));
        assert!(d.timeline.iter().any(|l| l.kind == "wait_dark" || l.kind == "wait"), "{:?}", d.timeline.iter().map(|l| l.kind).collect::<Vec<_>>());
        assert!(sun_altitude(SITE, d.targets[0].start.unwrap()) <= -12.0 + 0.05);
    }

    #[test]
    fn after_midnight_the_check_judges_the_coming_night_once_this_one_is_all_but_over() {
        let z = FixedZone(3600);
        let mut f = Form::default();
        at(&mut f, 5.59, -5.4, 20); // M 42: up in the evening, set before the dawn of 2026-12-22
        let never = |d: &Dry| d.issues.iter().any(|i| i.key == "plan.check.never_up");
        let ask = |day: i64, h: i64, named: Option<&str>| judge(&f, SITE, named, unix_from_civil(2026, 12, day, h, 0, 0.0) - 3600.0, &z, true, Some(1000.0), &Horizon::default());
        // 06:00 local: still dark, M 42 is down. The coming night is judged, and it rises in it
        let (n, d) = ask(22, 6, None);
        assert_eq!(n.evening, (2026, 12, 22), "{:?}", d.issues);
        assert!(!never(&d), "{:?}", d.issues);
        // 01:00: the night in progress still has M 42 up, so it is the one judged
        let (n, d) = ask(22, 1, None);
        assert_eq!(n.evening, (2026, 12, 21), "{:?}", d.issues);
        assert!(!never(&d), "{:?}", d.issues);
        // the evening, and a night named by the person, are never moved
        assert_eq!(ask(21, 22, None).0.evening, (2026, 12, 21));
        assert_eq!(ask(22, 6, Some("2026-12-21")).0.evening, (2026, 12, 21));
    }

    #[test]
    fn a_target_that_never_rises_is_blocking_and_skipped_with_its_reason() {
        let mut f = Form::default();
        at(&mut f, 5.6, -80.0, 1);
        let d = run(&f);
        assert!(d.issues.iter().any(|i| i.blocking && i.key == "plan.check.never_up"), "{:?}", d.issues);
        assert_eq!(d.targets[0].status, "skipped");
        assert_eq!(d.targets[0].reason, Some("low"));
        assert!(d.timeline.iter().any(|l| l.key == "plan.dry.skipped_low"));
    }

    #[test]
    fn a_target_near_the_sun_at_its_start_is_a_blocking_error() {
        // the Sun's place on the night of 2026-12-21 is near 18 h 0 min, -23.4: a start when the Sun is above the limit
        let mut f = Form::default();
        f.start.when_sun_below_deg = 0.0;
        f.end.when_sun_above_deg = 0.0;
        at(&mut f, 18.0, -23.0, 1);
        f.targets[0].constraints.min_alt_deg = None;
        let mut ff = f.clone();
        ff.normalize().unwrap();
        let z = FixedZone(3600);
        let n = night_dec21();
        let noon = n.t0 + 600.0;
        let d = dry_run(&Facts { run_start: noon, ..facts(&ff, &z, noon) });
        assert!(d.issues.iter().any(|i| i.blocking && i.key == "plan.check.near_sun"), "{:?}", d.issues.iter().map(|i| (&i.key, i.blocking)).collect::<Vec<_>>());
    }

    #[test]
    fn tracking_goes_off_at_the_flip_limit_during_a_wait_and_the_flip_is_between_frames() {
        let mut f = Form::default();
        f.flip.after_min = 5.0;
        f.defaults.blocks = vec![Block { count: 4, exposure_s: 60.0, ..Block::default() }];
        // a target that transits early in the night, then a late one
        let a = at(&mut f, 3.0, 10.0, 1);
        let b = at(&mut f, 9.0, 30.0, 2);
        f.targets[a].constraints.min_alt_deg = Some(10.0);
        f.targets[b].constraints.min_alt_deg = Some(10.0);
        f.targets[b].start = TargetStart { rule: "at_time".into(), at_local: Some("02:30".into()), above_deg: None, extra: Default::default() };
        let d = run(&f);
        assert!(d.timeline.iter().any(|l| l.kind == "tracking_off"), "{:?}", d.timeline.iter().map(|l| (l.kind, l.t)).collect::<Vec<_>>());
        // the tracking-off line is inside the wait: after the first target ended, before the second started
        let off = d.timeline.iter().find(|l| l.kind == "tracking_off").unwrap().t;
        assert!(off > d.targets[0].end.unwrap() && off < d.targets[1].start.unwrap());
        // a long target across its own flip point flips once, between frames
        let mut g = Form::default();
        g.flip.after_min = 0.0;
        g.defaults.blocks = vec![Block { count: 40, exposure_s: 600.0, ..Block::default() }];
        let t = at(&mut g, 4.0, 20.0, 1);
        g.targets[t].constraints.min_alt_deg = Some(10.0);
        let d = run(&g);
        let flips = d.timeline.iter().filter(|l| l.kind == "flip").count();
        assert!(flips <= 1, "{flips}");
    }

    #[test]
    fn an_autofocus_every_n_frames_costs_time_and_never_follows_the_last_frame() {
        let mut t = PlanTarget::default();
        t.blocks = vec![Block { count: 10, exposure_s: 100.0, ..Block::default() }];
        t.autofocus.every_frames = Some(5);
        let r = take_frames(&t, 0.0, 1.0e9, None);
        assert_eq!(r.frames, 10);
        assert_eq!(r.af_every_at.len(), 1, "after frame 5 only, never after the last");
        assert_eq!(r.end, 10.0 * 100.0 + AUTOFOCUS_S);
        // a window that ends mid-frame lets that frame finish
        let r = take_frames(&t, 0.0, 250.0, None);
        assert_eq!((r.frames, r.end), (3, 300.0));
        let s: u64 = chunks(&t).iter().map(|c| c.1).sum();
        assert_eq!(s, 10);
    }

    fn cases() -> impl Iterator<Item = (Form, f64)> {
        (0..120u64).map(|seed| {
            let mut f = generated(seed);
            let mut r = Rng(seed * 31 + 7);
            // generated plans point the targets anywhere: give them places on the whole sky, and altitudes
            for (n, t) in f.targets.iter_mut().enumerate() {
                t.object.ra_deg = (r.below(360)) as f64;
                t.object.dec_deg = r.below(150) as f64 - 75.0;
                t.constraints.min_alt_deg = Some(r.below(50) as f64);
                if r.chance(30) {
                    t.constraints.moon_min_sep_deg = Some(r.below(60) as f64);
                }
                if r.chance(25) {
                    t.end.below_alt_deg = Some(r.below(40) as f64);
                }
                let _ = n;
            }
            f.start.when_sun_below_deg = [-18.0, -12.0, -6.0][r.below(3) as usize];
            f.end.when_sun_above_deg = [-18.0, -12.0, -6.0][r.below(3) as usize];
            f.flip.after_min = r.below(15) as f64;
            f.normalize().unwrap();
            let n = night_dec21();
            (f, sunset(n) + r.below(8 * 3600) as f64)
        })
    }

    #[test]
    fn properties_starts_never_go_down_nothing_starts_in_daylight_or_below_its_minimum() {
        let z = FixedZone(3600);
        for (seed, (f, start)) in cases().enumerate() {
            let d = dry_run(&facts(&f, &z, start));
            let mut last = f64::MIN;
            let mut last_end = f64::MIN;
            for t in &d.targets {
                if t.status != "imaged" {
                    continue;
                }
                let (s, e) = (t.start.unwrap(), t.end.unwrap());
                assert!(s >= last, "seed {seed}: starts go down");
                assert!(s >= last_end - 1e-6, "seed {seed}: starts before the previous ended");
                assert!(e >= s, "seed {seed}");
                last = s;
                last_end = e;
                let tg = f.targets.iter().find(|x| x.id == t.id).unwrap();
                // never in daylight: the Sun is below the plan's limit at the start
                assert!(sun_altitude(SITE, s) <= f.start.when_sun_below_deg + 0.05, "seed {seed}: the Sun is up at a start: alt {} limit {} start {s} dark {:?} run {start} night {:?}", sun_altitude(SITE, s), f.start.when_sun_below_deg, d.dark, night_dec21());
                // never below its minimum
                let a = Target::fixed(tg.object.ra_deg / 15.0, tg.object.dec_deg).alt_az(SITE, s).0;
                assert!(a >= tg.constraints.min_alt_deg.unwrap_or(0.0) - 0.1, "seed {seed}: {a} under its minimum");
                // never before its start time
                if tg.start.rule == "at_time" {
                    let (nb, _) = on_night(&z, (2026, 12, 21), tg.start.at_local.as_deref().unwrap()).unwrap();
                    assert!(s >= nb - 1e-6, "seed {seed}: before its time");
                }
                assert!(t.frames_done <= t.frames_total, "seed {seed}");
            }
            // every skipped target says why, and every line is in time order
            for t in d.targets.iter().filter(|t| t.status == "skipped") {
                assert!(t.reason.is_some(), "seed {seed}");
                assert!(d.timeline.iter().any(|l| l.kind == "skipped" && l.target_id.as_deref() == Some(&t.id)) || d.dark.is_none(), "seed {seed}: no line for a skipped target");
            }
            assert!(d.timeline.windows(2).all(|w| w[0].t <= w[1].t), "seed {seed}: time order");
            // the numbers add up
            assert_eq!(d.totals.frames_done, d.targets.iter().map(|t| t.frames_done).sum::<u64>(), "seed {seed}");
        }
    }

    #[test]
    fn properties_the_answer_is_a_pure_function_of_its_inputs() {
        let z = FixedZone(3600);
        for (seed, (f, start)) in cases().take(40).enumerate() {
            let (a, b) = (dry_run(&facts(&f, &z, start)), dry_run(&facts(&f, &z, start)));
            assert_eq!(a, b, "seed {seed}");
            assert_eq!(to_json(&a, &z), to_json(&b, &z), "seed {seed}");
        }
    }

    #[test]
    fn every_key_the_dry_run_and_the_checks_use_is_in_the_catalog() {
        let z = FixedZone(3600);
        let mut seen = std::collections::BTreeSet::new();
        for (f, start) in cases() {
            let d = dry_run(&facts(&f, &z, start));
            for l in &d.timeline {
                seen.insert(l.key.clone());
            }
            for i in &d.issues {
                seen.insert(i.key.clone());
            }
        }
        for k in &seen {
            assert_ne!(&crate::msg::msg(k, &[]).text, k, "{k} is not in the catalog");
        }
        assert!(seen.len() > 6, "{seen:?}");
    }

    #[test]
    fn a_plan_with_off_targets_keeps_their_numbers() {
        let mut f = Form::default();
        at(&mut f, 5.6, -5.4, 1);
        at(&mut f, 5.4, 2.0, 2);
        f.targets[0].enabled = false;
        let d = run(&f);
        assert_eq!(d.targets.iter().map(|t| (t.number, t.status)).collect::<Vec<_>>(), vec![(1, "off"), (2, "imaged")]);
    }

    #[test]
    fn the_moon_the_maximum_altitude_and_the_horizon_hold_and_end_targets_in_the_dry_run() {
        // 21 December 2026: the Moon is nearly full and up for most of the night
        let z = FixedZone(3600);
        let start = night_dec21().t0 + 6.0 * 3600.0;
        let mut base = Form::default();
        base.defaults.blocks = vec![Block { count: 500, exposure_s: 120.0, ..Block::default() }];
        at(&mut base, 6.0, 30.0, 1);
        base.targets[0].start = TargetStart { rule: "asap".into(), ..Default::default() };
        base.targets[0].constraints = Default::default();
        base.targets[0].constraints.min_alt_deg = Some(10.0);
        base.targets[0].end.at_local = None;
        base.targets[0].end.below_alt_deg = None;
        base.start.at_local = None;
        base.end.at_local = None;
        let run = |f: &Form, h: &Horizon| dry_run(&Facts { horizon: h, ..facts(f, &z, start) });
        let none_h = Horizon::default();
        let plain = run(&base, &none_h);
        let plain_start = plain.targets[0].start.expect("imaged with no limits");
        let has = |d: &Dry, k: &str| d.issues.iter().any(|i| i.key == k);

        let mut f = base.clone();
        f.targets[0].constraints.moon_max_illumination_pct = Some(100.0);
        assert_eq!(run(&f, &none_h), plain, "a limit that never applies changes nothing");

        f.targets[0].constraints.moon_max_illumination_pct = Some(10.0);
        let d = run(&f, &none_h);
        assert!(d.targets[0].frames_done < plain.targets[0].frames_done, "{:?}", d.targets);
        assert!(has(&d, "plan.check.moon_bright") || has(&d, "plan.check.short_window.moon_bright"), "{:?}", d.issues);

        let mut f = base.clone();
        f.targets[0].constraints.moon_down_only = Some(true);
        let d = run(&f, &none_h);
        assert!(d.targets[0].frames_done < plain.targets[0].frames_done, "{:?}", d.targets);
        assert!(has(&d, "plan.check.moon_up") || has(&d, "plan.check.short_window.moon_up"), "{:?}", d.issues);
        if let Some(s) = d.targets[0].start {
            assert!(!crate::limits::moon_up(SITE, s + 600.0), "it starts with the Moon down");
        }

        // high in the south around the middle of the night: a ceiling ends it, or delays it
        let mut f = base.clone();
        f.targets[0].constraints.max_alt_deg = Some(50.0);
        let d = run(&f, &none_h);
        assert_eq!(d.targets[0].reason, Some("high"), "{:?}", d.targets);
        assert!(d.targets[0].frames_done < plain.targets[0].frames_done);

        // a horizon of 30 degrees delays the start past the one with none; a wall all round blocks it
        let h = |alt: f64| Horizon::new(vec![crate::limits::Point { az_deg: 0.0, alt_deg: alt, name: None }]).unwrap();
        let d = run(&base, &h(30.0));
        assert!(d.targets[0].start.unwrap() > plain_start, "{:?} {plain_start}", d.targets);
        assert!(has(&d, "plan.check.behind_horizon"), "{:?}", d.issues);
        let d = run(&base, &h(89.0));
        assert_eq!((d.targets[0].status, d.targets[0].reason), ("skipped", Some("horizon")));
        assert!(d.issues.iter().any(|i| i.blocking && i.key == "plan.check.never_clear"), "{:?}", d.issues);
    }
}
