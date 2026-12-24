//! A mosaic target (ADR 0092): one target of a plan that is taken as a grid of panels with one camera angle, panel after panel or a round on each.
//!
//! The plan keeps ONE target with `framing.mosaic`; [`expand`] makes it one target per enabled panel, and everything that says what a plan does (the
//! tree, the dry run, the run) reads the expanded form, so they cannot disagree. The geometry is `skyctl_sky::mosaic`. A panel target:
//!
//! * has the id `<target id>-<panel id>` (`-`, not `#`: a step node's `#2` is its round), the name `<object> P<n>` (`n`: its place in the order, a
//!   label and never a key) and aims at its point of the tangent plane ([`crate::aim::Offset::panel`]): the Go to, the centring, the flip, the Sun
//!   guard, the altitude and Moon limits all use it;
//! * with `visit: round_each` there is one such target per panel and round (`~<round>` after the id from the second on), each taking the blocks once;
//! * keeps the target's blocks, rounds, angle, constraints and end; only the first panel keeps the start time and the autofocus at the start.
//!
//! The target's offset (`framing.offset_*`) moves the centre of the whole mosaic from the object.

use crate::plandoc::{issue, mint, shown, CheckIssue, Form, PlanError, Target};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use skyctl_sky::separation::separation_deg;
use skyctl_sky::mosaic::{Grid, Panel as SkyPanel};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Rows or columns at most.
pub const MAX_SIDE: u32 = 5;
/// Panels of all the mosaics of a plan together, at most.
pub const MAX_PANELS_PLAN: u32 = 100;
pub const DEFAULT_OVERLAP_PCT: f64 = 15.0;
pub const OVERLAP_RANGE_PCT: std::ops::RangeInclusive<f64> = 5.0..=50.0;
/// The mosaic (from its own centre to a corner) and the centre's offset from the object together, degrees at most.
pub const MAX_REACH_DEG: f64 = 10.0;
pub const ORDERS: [&str; 4] = ["west_first", "east_first", "columns", "custom"];
/// How a night is spent on a mosaic: all of a panel's rounds then the next panel, or one round on each panel in turn.
pub const VISITS: [&str; 2] = ["panel_after_panel", "round_each"];
/// Visits of panels (panels times rounds) a `round_each` mosaic may make.
pub const MAX_VISITS: u32 = 100;

fn default_overlap() -> f64 {
    DEFAULT_OVERLAP_PCT
}
fn default_order() -> String {
    "west_first".into()
}
fn default_visit() -> String {
    VISITS[0].into()
}
fn one() -> u32 {
    1
}
fn t() -> bool {
    true
}

/// One cell of the grid. The server makes them; a client sends back what it got, with its changes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Panel {
    /// `pnl_...`: what frames, progress and the run refer to. Stable while the grid keeps its columns and rows.
    pub id: String,
    pub col: u32,
    pub row: u32,
    /// False: left out (empty sky).
    #[serde(default = "t")]
    pub enabled: bool,
    /// Its place in the order (1-based): the label `P<seq>`. Made by the server from `order`, except `custom`.
    pub seq: u32,
    /// Take it although it has reached its goal.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub again: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Panel {
    fn default() -> Self {
        Panel { id: String::new(), col: 0, row: 0, enabled: true, seq: 0, again: false, extra: Map::new() }
    }
}

/// `framing.mosaic`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Mosaic {
    /// Panels across the picture (1 to 5; not 1 x 1).
    #[serde(default = "one")]
    pub columns: u32,
    /// Panels down (1 to 5).
    #[serde(default = "one")]
    pub rows: u32,
    /// How much of a panel its neighbour repeats, percent, both ways (5 to 50; left out: 15).
    #[serde(default = "default_overlap")]
    pub overlap_pct: f64,
    /// `west_first` (default: the side that sets first, in a snake), `east_first`, `columns` or `custom`.
    #[serde(default = "default_order")]
    pub order: String,
    /// `panel_after_panel` (default: all the rounds of a panel, then the next; fewest Go tos) or `round_each` (one round of the blocks on each
    /// panel in turn: even depth if the night is cut short, a Go to and a centring every visit).
    #[serde(default = "default_visit")]
    pub visit: String,
    pub panels: Vec<Panel>,
    /// The field of one panel, degrees. Left out: the server fills it from the optics and the camera when the plan is saved.
    pub field_width_deg: Option<f64>,
    pub field_height_deg: Option<f64>,
    /// The position angle the camera sits at (the top edge of its picture, north through east), used when the target asks for no angle of its own
    /// (`framing.angle_deg`). Left out: the server fills it from the rotator or the last plate solve.
    pub sensor_angle_deg: Option<f64>,
    /// `<columns>x<rows>` of the panels listed, made by the server: a different grid makes new panels.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub layout: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Mosaic {
    fn default() -> Self {
        Mosaic { columns: 1, rows: 1, overlap_pct: DEFAULT_OVERLAP_PCT, order: default_order(), visit: default_visit(), panels: vec![], field_width_deg: None, field_height_deg: None, sensor_angle_deg: None, layout: String::new(), extra: Map::new() }
    }
}

/// Which panel a target of the expanded form is. Never stored: [`expand`] sets it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelPoint {
    /// On the tangent plane at the mosaic's centre (`skyctl_sky::mosaic`).
    pub xi: f64,
    pub eta: f64,
    pub number: u32,
    pub columns: u32,
    pub rows: u32,
    /// The round of this visit and how many there are (1 of 1 unless `visit: round_each`).
    pub round: u32,
    pub rounds: u32,
    id: [u8; 32],
}

impl PanelPoint {
    pub fn id(&self) -> &str {
        std::str::from_utf8(&self.id).unwrap_or("").trim_end_matches('\0')
    }

    pub fn label(&self) -> String {
        format!("P{}", self.number)
    }

    /// The FITS cards of a frame taken there: the mosaic's name, the panel, the grid and the planned centre (degrees, J2000).
    pub fn cards(&self, object: &str, ra_hours: f64, dec_deg: f64) -> Vec<(String, String)> {
        [
            ("MOSAIC", object.to_string()),
            ("PANEL", self.label()),
            ("PANELID", self.id().to_string()),
            ("MOSGRID", format!("{}x{}", self.columns, self.rows)),
            ("PANELRA", format!("{:.6}", ra_hours * 15.0)),
            ("PANELDEC", format!("{dec_deg:.6}")),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect()
    }
}

/// What `status.plan_run.panel` says.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct PanelStatus {
    pub id: String,
    pub label: String,
    /// The label's number and how many cells the grid has.
    pub n: u32,
    pub of: u32,
    /// The round of this visit and how many there are: more than 1 with `visit: round_each`.
    pub round: u32,
    pub rounds: u32,
}

/// The snake (or the kept custom order) through the grid: `seq` of every panel.
fn number(m: &mut Mosaic, angle_deg: f64) {
    if m.order == "custom" {
        m.panels.sort_by_key(|p| (if p.seq == 0 { u32::MAX } else { p.seq }, p.row, p.col));
    } else {
        // which grid direction runs mostly east-west at this angle, and whether counting up along it goes west
        let a = angle_deg.to_radians();
        let by_column = m.order == "columns" || a.cos().abs() >= a.sin().abs();
        let up_is_west = if by_column { a.cos() > 0.0 } else { a.sin() > 0.0 };
        // `columns` snakes from the first column; the others start at the side asked for
        let reverse = match m.order.as_str() {
            "west_first" => up_is_west,
            "east_first" => !up_is_west,
            _ => false,
        };
        let (lines, long) = if by_column { (m.columns, m.rows) } else { (m.rows, m.columns) };
        m.panels.sort_by_key(|p| {
            let (line, i) = if by_column { (p.col, p.row) } else { (p.row, p.col) };
            let line = if reverse { lines - 1 - line } else { line };
            (line, if line % 2 == 0 { i } else { long - 1 - i })
        });
    }
    for (i, p) in m.panels.iter_mut().enumerate() {
        p.seq = i as u32 + 1;
    }
}

/// Makes a mosaic storable or says why not (idempotent): the panels are the grid's cells, with ids, in order. `angle_deg` is the angle the grid sits
/// at, `taken` the ids already used in the plan.
pub fn normalize(m: &mut Mosaic, at: &str, angle_deg: f64, rounds: u32, taken: &mut HashSet<String>) -> Result<(), PlanError> {
    let bad = |f: &str| PlanError { key: "error.plan.bad_value", params: vec![("field", format!("{at}.framing.mosaic.{f}"))], too_big: false };
    if !(1..=MAX_SIDE).contains(&m.columns) || !(1..=MAX_SIDE).contains(&m.rows) || m.columns * m.rows < 2 {
        return Err(bad("columns"));
    }
    if !(m.overlap_pct.is_finite() && OVERLAP_RANGE_PCT.contains(&m.overlap_pct)) {
        return Err(bad("overlap_pct"));
    }
    for (name, v) in [("field_width_deg", m.field_width_deg), ("field_height_deg", m.field_height_deg)] {
        if v.is_some_and(|v| !(v.is_finite() && (0.01..=30.0).contains(&v))) {
            return Err(bad(name));
        }
    }
    if m.sensor_angle_deg.is_some_and(|v| !(v.is_finite() && v.abs() <= 360.0)) {
        return Err(bad("sensor_angle_deg"));
    }
    if !ORDERS.contains(&m.order.as_str()) {
        return Err(bad("order"));
    }
    if !VISITS.contains(&m.visit.as_str()) {
        return Err(bad("visit"));
    }
    let visits = (m.columns * m.rows).saturating_mul(rounds);
    if m.visit == "round_each" && visits > MAX_VISITS {
        return Err(PlanError { key: "error.plan.too_many_visits", params: vec![("visits", visits.to_string()), ("max", MAX_VISITS.to_string())], too_big: true });
    }
    let layout = format!("{}x{}", m.columns, m.rows);
    if !m.layout.is_empty() && m.layout != layout {
        m.panels.clear();
    }
    m.layout = layout;
    let mut cells = HashSet::new();
    for p in &m.panels {
        if p.col >= m.columns || p.row >= m.rows || !cells.insert((p.col, p.row)) {
            return Err(bad("panels"));
        }
        if !p.id.is_empty() {
            if !p.id.strip_prefix("pnl_").is_some_and(|r| !r.is_empty() && r.len() <= 26 && r.bytes().all(|c| c.is_ascii_alphanumeric())) || !taken.insert(p.id.clone()) {
                return Err(bad("panels"));
            }
        }
    }
    for row in 0..m.rows {
        for col in 0..m.columns {
            if !cells.contains(&(col, row)) {
                m.panels.push(Panel { col, row, ..Panel::default() });
            }
        }
    }
    for p in &mut m.panels {
        if p.id.is_empty() {
            p.id = mint("pnl", taken);
            taken.insert(p.id.clone());
        }
    }
    number(m, angle_deg);
    Ok(())
}

/// The id of the panel a target of the run is at (`<target>-<panel>` with `~<round>` from the second visit).
pub fn panel_of(id: &str) -> Option<&str> {
    id.split_once('-').map(|x| x.1.split('~').next().unwrap_or(x.1)).filter(|p| p.starts_with("pnl_"))
}

/// The id of the plan's target a (panel) target comes from.
pub fn base_id(id: &str) -> &str {
    id.split_once("-pnl_").map_or(id, |x| x.0)
}

/// The number (1-based, in the plan's order) of the plan's target a (panel) target comes from.
pub fn number_in(plan: &[Target], id: &str) -> usize {
    plan.iter().position(|t| t.id == base_id(id)).map_or(0, |i| i + 1)
}

/// The angle the grid sits at.
pub fn angle_of(t: &Target) -> f64 {
    t.framing.angle_deg.or(t.framing.mosaic.as_ref().and_then(|m| m.sensor_angle_deg)).unwrap_or(0.0)
}

/// The grid of a mosaic target, centred on the object plus the framing offset. `None`: no mosaic, or its field is not known.
pub fn grid(t: &Target) -> Option<Grid> {
    let m = t.framing.mosaic.as_ref()?;
    let (ra_hours, dec_deg) = t.framing.offset().apply(t.object.ra_deg / 15.0, t.object.dec_deg);
    Some(Grid {
        ra_hours,
        dec_deg,
        columns: m.columns.clamp(1, MAX_SIDE),
        rows: m.rows.clamp(1, MAX_SIDE),
        overlap: m.overlap_pct.clamp(0.0, 90.0) / 100.0,
        angle_deg: angle_of(t),
        width_deg: m.field_width_deg?,
        height_deg: m.field_height_deg?,
    })
}

/// The panels that are taken, in order.
pub fn panels(t: &Target) -> Vec<(Panel, SkyPanel)> {
    let Some((g, m)) = grid(t).zip(t.framing.mosaic.as_ref()) else { return vec![] };
    let places = g.panels();
    let mut out: Vec<(Panel, SkyPanel)> = m.panels.iter().filter(|p| p.enabled && p.col < g.columns && p.row < g.rows).map(|p| (p.clone(), places[(p.row * g.columns + p.col) as usize])).collect();
    out.sort_by_key(|p| p.0.seq);
    out
}

fn panel_target(t: &Target, g: &Grid, p: &Panel, at: &SkyPanel, visit: (u32, u32), first: bool) -> Target {
    let mut x = t.clone();
    x.id = format!("{}-{}", t.id, p.id);
    if visit.0 > 1 {
        x.id = format!("{}~{}", x.id, visit.0);
    }
    if visit.1 > 1 {
        x.rounds = 1;
    }
    let name = if t.object.name.is_empty() { String::new() } else { format!("{} ", t.object.name) };
    x.object.name = format!("{name}P{}", p.seq);
    let mut id = [0u8; 32];
    let n = p.id.len().min(32);
    id[..n].copy_from_slice(&p.id.as_bytes()[..n]);
    x.framing.panel = Some(PanelPoint { xi: at.xi, eta: at.eta, number: p.seq, columns: g.columns, rows: g.rows, round: visit.0, rounds: visit.1, id });
    x.framing.mosaic = None;
    if !first {
        // only the first panel waits for the start time and focuses at the start; "when it is up" holds for every panel
        if x.start.rule == "at_time" {
            x.start.rule = "asap".into();
            x.start.at_local = None;
        }
        x.autofocus.at_start = false;
    }
    x
}

/// Where a target of the expanded form points, `(ra_hours, dec_deg)`: the panel, or (as the dry run always did) the object.
pub fn position(t: &Target) -> (f64, f64) {
    let o = (t.object.ra_deg / 15.0, t.object.dec_deg);
    if t.framing.panel.is_some() {
        t.framing.offset().apply(o.0, o.1)
    } else {
        o
    }
}

/// The form with every mosaic target that runs replaced by its panels. A form without one is returned as it is; a mosaic whose field is not known
/// (the check refuses its Start) stays one target.
pub fn expand(form: &Form) -> Cow<'_, Form> {
    let runs = |t: &Target| t.enabled && grid(t).is_some();
    if !form.targets.iter().any(runs) {
        return Cow::Borrowed(form);
    }
    let mut out = form.clone();
    out.targets = form
        .targets
        .iter()
        .flat_map(|t| match grid(t).filter(|_| runs(t)) {
            Some(g) => {
                let cells = panels(t);
                let rounds = if t.framing.mosaic.as_ref().is_some_and(|m| m.visit == "round_each") { t.rounds.max(1) } else { 1 };
                (1..=rounds).flat_map(|r| cells.iter().enumerate().map(move |(i, c)| (r, i, c))).map(|(r, i, (p, at))| panel_target(t, &g, p, at, (r, rounds), r == 1 && i == 0)).collect()
            }
            None => vec![t.clone()],
        })
        .collect();
    Cow::Owned(out)
}

/// The panels of the form's mosaics that have reached the target's goal (`goal_h`, read per panel) in every filter it names, from the kept light per
/// panel id (`progress.rs`). One with `again` is not among them.
pub fn reached(form: &Form, kept: &HashMap<String, BTreeMap<String, f64>>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for t in form.targets.iter().filter(|t| !t.goal_h.is_empty()) {
        for p in t.framing.mosaic.iter().flat_map(|m| &m.panels).filter(|p| !p.again) {
            let Some(light) = kept.get(&p.id) else { continue };
            if t.goal_h.iter().all(|(f, h)| light.get(f).is_some_and(|s| *s + 0.5 >= h * 3600.0)) {
                out.insert(p.id.clone());
            }
        }
    }
    out
}

/// Whether a plan has a mosaic whose panels can be done: only then are the runs on the disk read before Start.
pub fn has_goals(form: &Form) -> bool {
    form.targets.iter().any(|t| t.framing.mosaic.is_some() && !t.goal_h.is_empty())
}

/// Leaves the panels `done` out of a copy of the form (never of the stored one).
pub fn without(form: &mut Form, done: &BTreeSet<String>) {
    for t in &mut form.targets {
        for p in t.framing.mosaic.iter_mut().flat_map(|m| &mut m.panels) {
            p.enabled &= !done.contains(&p.id);
        }
    }
}

/// How far a panel may move from where its frames were taken, as a part of its smaller side.
const MOVED_PART: f64 = 0.1;

/// A warning for each mosaic with panels that are no longer where their frames were taken (`places`, by panel id): a change of overlap, angle or offset
/// moved them by more than a tenth of their size. Panels that are left out, or new (another grid), are not judged.
pub fn moved(form: &Form, places: &HashMap<String, Vec<(f64, f64)>>) -> Vec<CheckIssue> {
    let mut out = Vec::new();
    for (i, t) in form.targets.iter().enumerate().filter(|(_, t)| t.enabled) {
        let Some(g) = grid(t) else { continue };
        let tol = MOVED_PART * g.width_deg.min(g.height_deg);
        let labels: Vec<String> = panels(t)
            .iter()
            .filter(|(p, at)| places.get(&p.id).is_some_and(|l| l.iter().any(|&(ra, dec)| separation_deg(at.ra_hours, at.dec_deg, ra / 15.0, dec) > tol)))
            .map(|(p, _)| format!("P{}", p.seq))
            .collect();
        if !labels.is_empty() {
            out.push(issue(false, Some(&t.id), "plan.check.mosaic_moved", &[("target", shown(t, i + 1)), ("panels", labels.join(", "))]));
        }
    }
    out
}

/// The structural problems of the mosaics of a form (`plandoc::check`).
pub fn check(form: &Form) -> Vec<CheckIssue> {
    let mut out = Vec::new();
    let mut total = 0;
    for (i, t) in form.targets.iter().enumerate().filter(|(_, t)| t.enabled) {
        let Some(m) = &t.framing.mosaic else { continue };
        let name = shown(t, i + 1);
        let Some(g) = grid(t) else {
            out.push(issue(true, Some(&t.id), "plan.check.mosaic_no_field", &[("target", name)]));
            continue;
        };
        let n = panels(t).len() as u32;
        total += n;
        if n == 0 {
            out.push(issue(true, Some(&t.id), "plan.check.mosaic_no_panels", &[("target", name.clone())]));
        }
        if t.framing.angle_deg.is_none() && m.sensor_angle_deg.is_none() {
            out.push(issue(false, Some(&t.id), "plan.check.mosaic_angle_unknown", &[("target", name.clone())]));
        }
        let off = t.framing.offset();
        let reach = g.radius_deg() + off.east_arcmin.hypot(off.north_arcmin) / 60.0;
        if g.covers_pole() {
            out.push(issue(true, Some(&t.id), "plan.check.mosaic_over_pole", &[("target", name)]));
        } else if reach > MAX_REACH_DEG {
            out.push(issue(true, Some(&t.id), "plan.check.mosaic_too_wide", &[("target", name), ("deg", format!("{reach:.0}")), ("max", format!("{MAX_REACH_DEG:.0}"))]));
        } else if g.smallest_overlap_pct().is_some_and(|o| o < m.overlap_pct / 3.0) {
            let o = g.smallest_overlap_pct().unwrap_or(0.0);
            out.push(issue(false, Some(&t.id), "plan.check.mosaic_overlap", &[("target", name), ("pct", format!("{o:.0}"))]));
        }
    }
    if total > MAX_PANELS_PLAN {
        out.push(issue(true, None, "plan.check.mosaic_too_many", &[("panels", total.to_string()), ("max", MAX_PANELS_PLAN.to_string())]));
    }
    out
}

/// Gives every mosaic without them the field of one panel and the camera's angle, from the status (the plan stays pure: the dry run and the run read
/// what is stored).
pub fn fill_from_status(status: &crate::status::Status, form: &mut Form) {
    if !form.targets.iter().any(|t| t.framing.mosaic.is_some()) {
        return;
    }
    let field = crate::skyapi::optics_of(status).0.and_then(|o| skyctl_sky::setup::fov(&o));
    let angle = crate::skyapi::angle_of(status).angle_deg();
    let r3 = |v: f64| (v * 1000.0).round() / 1000.0;
    for t in &mut form.targets {
        let Some(m) = &mut t.framing.mosaic else { continue };
        if let (Some(f), None, None) = (&field, m.field_width_deg, m.field_height_deg) {
            (m.field_width_deg, m.field_height_deg) = (Some(r3(f.width_deg)), Some(r3(f.height_deg)));
        }
        if m.sensor_angle_deg.is_none() {
            m.sensor_angle_deg = angle.map(|a| r3(a).rem_euclid(360.0));
        }
    }
}

/// The mosaic part of `GET /api/sky/framing`: the panels a grid about this centre would have.
pub fn framing_json(g: &Grid, order: &str, parity: skyctl_sky::framing::Parity) -> Value {
    let mut m = Mosaic { columns: g.columns, rows: g.rows, overlap_pct: g.overlap * 100.0, order: order.to_string(), ..Mosaic::default() };
    if normalize(&mut m, "query", g.angle_deg, 1, &mut HashSet::new()).is_err() {
        return Value::Null;
    }
    let places = g.panels();
    let panels: Vec<Value> = m
        .panels
        .iter()
        .map(|p| {
            let at = &places[(p.row * g.columns + p.col) as usize];
            let c = skyctl_sky::framing::corners(at.ra_hours, at.dec_deg, g.width_deg, g.height_deg, g.angle_deg, parity);
            json!({ "col": p.col, "row": p.row, "seq": p.seq, "ra_hours": at.ra_hours, "dec_deg": at.dec_deg,
                "corners": c.iter().map(|c| json!({ "ra_hours": c.ra_hours, "dec_deg": c.dec_deg })).collect::<Vec<_>>() })
        })
        .collect();
    let (w, h) = g.extent_deg();
    json!({ "columns": g.columns, "rows": g.rows, "overlap_pct": m.overlap_pct, "order": m.order, "panels": panels,
        "smallest_overlap_pct": g.smallest_overlap_pct(), "covered": { "width_deg": w, "height_deg": h }, "over_pole": g.covers_pole() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plancompile::compile;
    use crate::plandoc::tests::sample_form;
    use crate::planrun::tests::{call, entries_of, make_plan, plan_form, rig, until_state, until_unlocked};
    use crate::planrun::{target_runs, StartRule};
    use crate::plannight::{dry_run, Facts, FixedZone, Night};
    use axum::http::StatusCode;

    fn mosaic(columns: u32, rows: u32) -> Mosaic {
        Mosaic { columns, rows, field_width_deg: Some(1.2), field_height_deg: Some(0.8), sensor_angle_deg: Some(0.0), ..Mosaic::default() }
    }

    fn norm(m: &Mosaic, angle: f64) -> Result<Mosaic, PlanError> {
        let mut m = m.clone();
        normalize(&mut m, "t", angle, 1, &mut HashSet::new()).map(|()| m)
    }

    fn order(m: &Mosaic) -> Vec<(u32, u32)> {
        let mut p = m.panels.clone();
        p.sort_by_key(|p| p.seq);
        p.iter().map(|p| (p.col, p.row)).collect()
    }

    /// A 2 x 2 mosaic of M 31 and then a plain target.
    fn form() -> Form {
        let mut f = sample_form(2);
        (f.targets[0].object.ra_deg, f.targets[0].object.dec_deg) = (10.7, 41.3);
        f.targets[0].framing.mosaic = Some(mosaic(2, 2));
        f.targets[0].autofocus.at_start = true;
        f.normalize().unwrap();
        f
    }

    fn runs(f: &Form) -> Vec<crate::planrun::TargetRun> {
        target_runs(f, "P", (2026, 12, 21), &FixedZone(0), None, &BTreeMap::new())
    }

    #[test]
    fn a_plan_without_a_mosaic_is_left_alone() {
        let f = sample_form(3);
        assert!(matches!(expand(&f), Cow::Borrowed(_)));
        let v = serde_json::to_value(&f.targets[0].framing).unwrap();
        assert!(v.get("mosaic").is_some_and(Value::is_null) && v.get("panel").is_none(), "{v}");
    }

    #[test]
    fn the_server_makes_the_panels_and_keeps_their_ids_while_the_grid_stays() {
        let m = norm(&mosaic(3, 2), 0.0).unwrap();
        assert_eq!((m.panels.len(), m.layout.as_str()), (6, "3x2"));
        assert_eq!(norm(&m, 0.0).unwrap(), m, "idempotent");
        let mut changed = m.clone();
        changed.overlap_pct = 30.0;
        changed.panels[2].enabled = false;
        let back = norm(&changed, 0.0).unwrap();
        assert_eq!(back.panels.iter().map(|p| (&p.id, p.enabled)).collect::<Vec<_>>(), changed.panels.iter().map(|p| (&p.id, p.enabled)).collect::<Vec<_>>());
        // another grid makes new panels
        let new = norm(&Mosaic { columns: 2, ..m.clone() }, 0.0).unwrap();
        assert!(new.panels.len() == 4 && new.panels.iter().all(|p| m.panels.iter().all(|o| o.id != p.id)));
        // a new mosaic may say only what it changes
        let some = norm(&Mosaic { panels: vec![Panel { col: 1, row: 0, enabled: false, ..Panel::default() }], ..mosaic(2, 1) }, 0.0).unwrap();
        assert_eq!(some.panels.iter().filter(|p| p.enabled).map(|p| p.col).collect::<Vec<_>>(), [0]);
        for bad in [
            mosaic(1, 1),
            mosaic(6, 1),
            mosaic(0, 3),
            Mosaic { overlap_pct: 4.0, ..mosaic(2, 2) },
            Mosaic { overlap_pct: f64::NAN, ..mosaic(2, 2) },
            Mosaic { field_width_deg: Some(0.0), ..mosaic(2, 2) },
            Mosaic { order: "spiral".into(), ..mosaic(2, 2) },
            Mosaic { visit: "as_it_comes".into(), ..mosaic(2, 2) },
            Mosaic { panels: vec![Panel { col: 2, ..Panel::default() }], ..mosaic(2, 2) },
            Mosaic { panels: vec![Panel::default(), Panel::default()], ..mosaic(2, 2) },
        ] {
            assert!(norm(&bad, 0.0).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn west_goes_first_in_a_snake_whatever_the_angle() {
        // north up: column 0 is east, so the last column is the western one
        assert_eq!(order(&norm(&mosaic(3, 2), 0.0).unwrap()), [(2, 0), (2, 1), (1, 1), (1, 0), (0, 0), (0, 1)]);
        assert_eq!(order(&norm(&mosaic(3, 2), 180.0).unwrap())[0].0, 0);
        // a quarter turn: the rows run east-west, the bottom one (row 1) is west
        assert_eq!(order(&norm(&mosaic(3, 2), 90.0).unwrap()), [(0, 1), (1, 1), (2, 1), (2, 0), (1, 0), (0, 0)]);
        let east = norm(&Mosaic { order: "east_first".into(), ..mosaic(3, 2) }, 0.0).unwrap();
        assert_eq!(order(&east)[0], (0, 0));
        let cols = norm(&Mosaic { order: "columns".into(), ..mosaic(3, 2) }, 0.0).unwrap();
        assert_eq!(order(&cols), [(0, 0), (0, 1), (1, 1), (1, 0), (2, 0), (2, 1)]);
        let mut custom = norm(&Mosaic { order: "custom".into(), ..mosaic(2, 1) }, 0.0).unwrap();
        custom.panels.iter_mut().for_each(|p| p.seq = 2 - p.col);
        assert_eq!(order(&norm(&custom, 0.0).unwrap()), [(1, 0), (0, 0)]);
        // what is west is west on the sky
        let f = form();
        let p = panels(&f.targets[0]);
        assert!(p[0].1.ra_hours < p[3].1.ra_hours);
    }

    #[test]
    fn the_check_refuses_what_cannot_be_taken_and_says_the_rest() {
        let keys = |f: &Form| crate::plandoc::check(f).into_iter().filter(|i| i.key.starts_with("plan.check.mosaic")).map(|i| (i.key["plan.check.mosaic_".len()..].to_string(), i.blocking)).collect::<Vec<_>>();
        let with = |f: &mut Form, m: Mosaic| f.targets[0].framing.mosaic = Some(norm(&m, 0.0).unwrap());
        let mut f = form();
        assert_eq!(keys(&f), []);
        f.targets[0].framing.mosaic.as_mut().unwrap().field_width_deg = None;
        assert_eq!(keys(&f), [("no_field".to_string(), true)]);
        with(&mut f, Mosaic { sensor_angle_deg: None, ..mosaic(2, 2) });
        f.targets[0].framing.mosaic.as_mut().unwrap().panels.iter_mut().for_each(|p| p.enabled = false);
        assert_eq!(keys(&f), [("no_panels".to_string(), true), ("angle_unknown".to_string(), false)]);
        with(&mut f, mosaic(3, 3));
        f.targets[0].object.dec_deg = 87.0;
        assert_eq!(keys(&f), [("overlap".to_string(), false)]);
        f.targets[0].object.dec_deg = 89.5;
        assert_eq!(keys(&f), [("over_pole".to_string(), true)]);
        f.targets[0].object.dec_deg = 20.0;
        with(&mut f, Mosaic { field_width_deg: Some(5.0), field_height_deg: Some(4.0), ..mosaic(5, 5) });
        assert_eq!(keys(&f), [("too_wide".to_string(), true)]);
    }

    #[test]
    fn the_panels_become_targets_that_aim_on_the_tangent_plane() {
        let mut f = form();
        f.targets[0].start = crate::plandoc::TargetStart { rule: "at_time".into(), at_local: Some("22:00".into()), above_deg: None, extra: Map::new() };
        f.targets[1].start = crate::plandoc::TargetStart { rule: "at_time".into(), at_local: Some("23:30".into()), above_deg: None, extra: Map::new() };
        let m = f.targets[0].framing.mosaic.as_mut().unwrap();
        m.panels.iter_mut().find(|p| p.seq == 2).unwrap().enabled = false;
        let base = f.targets[0].id.clone();
        let want = panels(&f.targets[0]);
        let t = runs(&f);
        assert_eq!(t.iter().map(|t| t.id.clone()).collect::<Vec<_>>(), [format!("{base}-{}", want[0].0.id), format!("{base}-{}", want[1].0.id), format!("{base}-{}", want[2].0.id), f.targets[1].id.clone()]);
        assert_eq!(t.iter().take(3).map(|t| t.name.as_str()).collect::<Vec<_>>(), ["Object 1 P1", "Object 1 P3", "Object 1 P4"]);
        assert_eq!(t[0].panel.as_ref().map(|p| (p.n, p.of)), Some((1, 4)));
        assert_eq!(t[0].req.name.as_deref(), Some("Object 1 P1"));
        for (t, (_, at)) in t.iter().zip(&want) {
            assert!((t.ra_h - at.ra_hours).abs() < 1e-9 && (t.dec_deg - at.dec_deg).abs() < 1e-9);
            assert_eq!(t.aim().offset.apply(10.7 / 15.0, 41.3), (t.ra_h, t.dec_deg), "the Go to, the flip and the drift check aim at the panel");
            assert_eq!(t.req.run.target, Some((t.ra_h, t.dec_deg)));
            assert_eq!(t.object_id, "dso:M 1");
        }
        // the panel is not the flat east / cos(dec) shift
        let flat = crate::aim::Offset::new(Some((t[0].ra_h - 10.7 / 15.0) * 15.0 * 60.0 * 41.3f64.to_radians().cos()), Some((t[0].dec_deg - 41.3) * 60.0));
        assert_eq!(flat.panel, None);
        // only the first waits for the start time and focuses; the next target's start ends every panel
        assert!(matches!(t[0].start, StartRule::At(_)) && t[1].start == StartRule::Asap && t[2].start == StartRule::Asap);
        assert_eq!(t.iter().map(|t| t.autofocus_at_start).collect::<Vec<_>>(), [true, false, false, false]);
        let StartRule::At(next) = t[3].start else { panic!() };
        assert!(t[..3].iter().all(|t| t.req.end_at_unix == Some(next)));
        // one camera angle for all of them
        assert!(t.iter().all(|t| t.angle_deg.is_none()));
        f.targets[0].framing.angle_deg = Some(40.0);
        assert!(runs(&f).iter().take(3).all(|t| t.angle_deg == Some(40.0)));
        // the offset moves the whole mosaic
        let before = panels(&f.targets[0]);
        f.targets[0].framing.offset_north_arcmin = Some(60.0);
        assert!(panels(&f.targets[0]).iter().zip(&before).all(|(a, b)| a.1.dec_deg > b.1.dec_deg + 0.9));
    }

    #[test]
    fn a_round_on_each_panel_visits_them_all_before_the_next_round() {
        let mut f = form();
        f.targets[0].rounds = 3;
        f.targets[0].framing.mosaic.as_mut().unwrap().visit = "round_each".into();
        f.targets[0].start = crate::plandoc::TargetStart { rule: "at_time".into(), at_local: Some("22:00".into()), above_deg: None, extra: Map::new() };
        f.normalize().unwrap();
        let base = f.targets[0].id.clone();
        let cells: Vec<String> = panels(&f.targets[0]).iter().map(|p| format!("{base}-{}", p.0.id)).collect();
        let t = runs(&f);
        let want: Vec<String> = ["", "~2", "~3"].iter().flat_map(|r| cells.iter().map(move |c| format!("{c}{r}"))).chain([f.targets[1].id.clone()]).collect();
        assert_eq!(t.iter().map(|t| t.id.clone()).collect::<Vec<_>>(), want);
        assert_eq!(t[5].panel.as_ref().map(|p| (p.label.as_str(), p.round, p.rounds)), Some(("P2", 2, 3)));
        assert!(t[..12].iter().all(|t| t.req.rounds == Some(1) && base_id(&t.id) == base && panel_of(&t.id).is_some()));
        assert_eq!(t.iter().filter(|t| t.autofocus_at_start).count(), 1);
        assert!(matches!(t[0].start, StartRule::At(_)) && t[4].start == StartRule::Asap);
        let tree = compile(&f, "P", 1);
        assert_eq!(tree.targets.iter().map(|n| n.id.clone()).collect::<Vec<_>>(), want);
        assert!(crate::rundoc::validate(&tree).iter().all(|i| i.severity != crate::rundoc::Severity::Blocking));
        // the same frames either way
        let frames = |f: &Form| runs(f).iter().take_while(|t| base_id(&t.id) == base).map(|t| t.req.steps.iter().map(|s| s.frames * t.req.rounds.unwrap_or(1)).sum::<u32>()).sum::<u32>();
        let each = frames(&f);
        f.targets[0].framing.mosaic.as_mut().unwrap().visit = "panel_after_panel".into();
        assert_eq!(frames(&f), each);
        f.targets[0].rounds = 26;
        f.targets[0].framing.mosaic.as_mut().unwrap().visit = "round_each".into();
        assert_eq!(f.normalize().unwrap_err().key, "error.plan.too_many_visits");
    }

    #[test]
    fn a_panel_with_its_goal_is_not_taken_again_unless_asked() {
        let mut f = form();
        assert!(!has_goals(&f));
        f.targets[0].goal_h = [("Ha".to_string(), 1.0), ("L".to_string(), 0.5)].into();
        assert!(has_goals(&f));
        let ids: Vec<String> = f.targets[0].framing.mosaic.as_ref().unwrap().panels.iter().map(|p| p.id.clone()).collect();
        let kept: HashMap<String, BTreeMap<String, f64>> = [
            (ids[0].clone(), [("Ha".to_string(), 3600.0), ("L".to_string(), 1800.0)].into()),
            (ids[1].clone(), [("Ha".to_string(), 7200.0), ("L".to_string(), 600.0)].into()),
        ]
        .into();
        let done = reached(&f, &kept);
        assert_eq!(done, [ids[0].clone()].into());
        let mut less = f.clone();
        without(&mut less, &done);
        assert_eq!(runs(&less).len(), 4, "three panels and the plain target");
        f.targets[0].framing.mosaic.as_mut().unwrap().panels[0].again = true;
        assert!(reached(&f, &kept).is_empty());
    }

    #[test]
    fn the_tree_the_dry_run_and_the_run_take_the_same_panels_at_the_same_places() {
        let mut f = form();
        for t in &mut f.targets {
            t.blocks.iter_mut().for_each(|b| (b.count, b.exposure_s) = (3, 60.0));
        }
        f.targets[1].start = Default::default();
        f.targets[1].start.rule = "asap".into();
        let run = runs(&f);
        let ids: Vec<String> = run.iter().map(|t| t.id.clone()).collect();
        assert_eq!(ids.len(), 5);
        let tree = compile(&f, "P", 1);
        assert_eq!(tree.targets.iter().map(|n| n.id.clone()).collect::<Vec<_>>(), ids);
        for (n, t) in tree.targets.iter().zip(&run).take(4) {
            assert_eq!(n.fields["panel"]["of"], base_id(&t.id));
            assert!((n.fields["panel"]["ra_deg"].as_f64().unwrap() / 15.0 - t.ra_h).abs() < 1e-9);
            assert!((n.fields["panel"]["dec_deg"].as_f64().unwrap() - t.dec_deg).abs() < 1e-9);
        }
        let site = skyctl_sky::horizon::Site::new(50.0, 0.0);
        let night = Night { t0: skyctl_sky::time::unix_from_civil(2026, 12, 21, 12, 0, 0.0), evening: (2026, 12, 21) };
        let dry = dry_run(&Facts { form: &f, site, night, run_start: night.t0 + 6.0 * 3600.0, zone: &FixedZone(0), solver_ready: true, focal_mm: Some(500.0), horizon: &Default::default() });
        assert_eq!(dry.targets.iter().map(|t| t.id.clone()).collect::<Vec<_>>(), ids, "{:?}", dry.targets);
        assert_eq!(dry.targets.iter().map(|t| t.number).collect::<Vec<_>>(), [1, 1, 1, 1, 2], "the plan's numbers");
        assert!(dry.targets.iter().all(|t| t.status == "imaged" && t.frames_done == 3), "{:?}", dry.targets);
        assert!(dry.targets.windows(2).all(|w| w[1].start >= w[0].end), "one panel after the other");
        assert_eq!((dry.totals.targets, dry.totals.frames_planned), (5, 15));
        assert!(dry.issues.iter().all(|i| !i.blocking), "{:?}", dry.issues);
    }

    #[test]
    fn a_begun_panel_protects_its_mosaic() {
        let f = form();
        let mut state = crate::runstore::replay("x", &[]);
        state.frames.insert(format!("{}-{}.{}.expose", f.targets[0].id, f.targets[0].framing.mosaic.as_ref().unwrap().panels[1].id, f.targets[0].blocks[0].id), Default::default());
        assert!(crate::runedit::begun_ids(&state).contains(&f.targets[0].id));
    }

    /// The server's copy of where M 31 is (as a saved plan holds it), a 2 x 1 mosaic of wide panels, two 0.5 s frames each.
    async fn run_rig(name: &str) -> (crate::planrun::tests::Rig, Form) {
        let r = rig(name).await;
        let mut f = plan_form(None);
        f.targets.truncate(1);
        (f.targets[0].object.ra_deg, f.targets[0].object.dec_deg) = (10.6847, 41.2687);
        // saved without a field: the server fills it from the optics
        r.h.call(crate::engine::Command::SetOptics { focal_length_mm: Some(500.0), focal_multiplier: 1.0, pixel_size_um: Some(3.76), binning: 1 }).await.unwrap();
        f.targets[0].framing.mosaic = Some(Mosaic { columns: 2, ..Mosaic::default() });
        fill_from_status(&r.h.status_now(), &mut f);
        let m = f.targets[0].framing.mosaic.as_mut().unwrap();
        assert!(m.field_width_deg.is_some_and(|w| w > 0.0) && m.field_height_deg.is_some());
        (m.field_width_deg, m.field_height_deg) = (Some(2.0), Some(1.4));
        f.normalize().unwrap();
        (r, f)
    }

    /// The whole run on the simulators: a Go to each panel's own place, frames under each panel's ids, FITS `OBJECT` and cards; then a second run
    /// with a goal the panels have: nothing left to take.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_mosaic_runs_panel_by_panel_and_a_done_panel_is_not_retaken() {
        let _turn = crate::engine::real_time_turn().await;
        let (r, mut f) = run_rig("mosaic").await;
        f.targets[0].goal_h = [("L".to_string(), 1.0 / 3600.0)].into();
        let plan = make_plan(&r, f);
        let base = plan.form.targets[0].id.clone();
        let ids: Vec<String> = panels(&plan.form.targets[0]).iter().map(|p| format!("{base}-{}", p.0.id)).collect();
        let (s, v) = call(&r.app, "GET", &format!("/api/plans/{}/check", plan.id), json!({})).await;
        assert_eq!((s, v["totals"]["frames"].as_u64()), (StatusCode::OK, Some(4)), "{v}");
        let (s, v) = call(&r.app, "POST", "/api/run", json!({ "plan_id": plan.id })).await;
        assert_eq!((s, v["targets"].as_u64(), v["frames"].as_u64()), (StatusCode::OK, Some(2), Some(4)), "{v}");
        let run_id = v["run_id"].as_str().unwrap().to_string();
        let last = until_state(&r, &["done", "ended", "stopped", "failed"], 240).await;
        assert_eq!(last["state"], "done", "{last}");
        let nodes: BTreeSet<String> = entries_of(&r, &run_id).iter().filter(|(k, _)| k == "frame_accepted").map(|(_, e)| e["node"].as_str().unwrap().split('.').next().unwrap().to_string()).collect();
        assert_eq!(nodes, ids.iter().cloned().collect());
        let mut cards = BTreeSet::new();
        let mut dirs = vec![r.dir.join("data")];
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    dirs.push(p);
                } else if p.extension().is_some_and(|x| x == "fits") {
                    let head = std::fs::read(&p).unwrap();
                    let head = String::from_utf8_lossy(&head[..head.len().min(5760)]).to_string();
                    let card = |k: &str| head.find(&format!("{k:<8}= '")).and_then(|i| head[i + 11..].split('\'').next()).unwrap_or_default().trim_end().to_string();
                    let (object, mosaic, panel) = (card("OBJECT"), card("MOSAIC"), card("PANEL"));
                    assert_eq!(object, format!("{mosaic} {panel}"));
                    assert!(card("PANELID").starts_with("pnl_") && card("MOSGRID") == "2x1" && head.contains("PANELRA =") && head.contains("PANELDEC="), "{head}");
                    cards.insert(panel);
                }
            }
        }
        assert_eq!(cards, ["P1".to_string(), "P2".to_string()].into());
        let (s, v) = call(&r.app, "GET", &format!("/api/plans/{}/progress", plan.id), json!({})).await;
        let p = v["targets"][0]["panels"].as_array().cloned().unwrap_or_default();
        assert_eq!((s, p.len()), (StatusCode::OK, 2), "{v}");
        assert!(p.iter().all(|p| p["kept_s"]["L"].as_f64() == Some(1.0) && p["done"] == true), "{v}");
        until_unlocked(&r, &plan.id).await;
        // an offset of 5 arcminutes is within a tenth of the 1.4 degree panel, 20 is not: the check says which panels left their frames behind
        let base_form = r.st.opts.plans.get(&plan.id).unwrap().form;
        for (north, warned) in [(5.0, false), (20.0, true), (0.0, false)] {
            let d = r.st.opts.plans.get(&plan.id).unwrap();
            let mut form = base_form.clone();
            form.targets[0].framing.offset_north_arcmin = Some(north);
            r.st.opts.plans.replace(&d.id, &d.name, None, form, Default::default(), Some(d.rev)).unwrap();
            let (_, v) = call(&r.app, "GET", &format!("/api/plans/{}/check", plan.id), json!({})).await;
            let said: Vec<&Value> = v["warnings"].as_array().unwrap().iter().filter(|w| w["key"] == "plan.check.mosaic_moved").collect();
            assert_eq!(said.len(), usize::from(warned), "{north}: {v}");
            assert!(said.iter().all(|w| w["params"]["panels"] == "P1, P2"), "{v}");
        }
        let (s, v) = call(&r.app, "POST", "/api/run", json!({ "plan_id": plan.id })).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "nothing left to take: {v}");
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_skip_takes_the_panel_or_the_whole_mosaic() {
        let _turn = crate::engine::real_time_turn().await;
        for (to, left) in [("next_panel", 1), ("next_target", 0)] {
            let (r, mut f) = run_rig(&format!("mosaic-skip-{left}")).await;
            f.targets[0].blocks[0].exposure_s = 2.0;
            f.targets[0].blocks[0].count = 3;
            let plan = make_plan(&r, f);
            let (s, v) = call(&r.app, "POST", "/api/run", json!({ "plan_id": plan.id })).await;
            assert_eq!(s, StatusCode::OK, "{v}");
            let run_id = v["run_id"].as_str().unwrap().to_string();
            let at = until_state(&r, &["imaging"], 120).await;
            assert_eq!((at["panel"]["label"].as_str(), at["panel"]["of"].as_u64(), at["target_name"].as_str().is_some_and(|n| n.ends_with(" P1"))), (Some("P1"), Some(2), true), "{at}");
            let (s, v) = call(&r.app, "POST", &format!("/api/run/{run_id}/skip"), json!({ "confirm": true, "to": "sideways" })).await;
            assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
            let (s, v) = call(&r.app, "POST", &format!("/api/run/{run_id}/skip"), json!({ "confirm": true, "to": to })).await;
            assert_eq!(s, StatusCode::OK, "{v}");
            let last = until_state(&r, &["done", "ended", "stopped", "failed"], 240).await;
            assert_eq!(last["state"], "done", "{last}");
            let second = format!("{}-{}", plan.form.targets[0].id, panels(&plan.form.targets[0])[1].0.id);
            let taken = entries_of(&r, &run_id).iter().filter(|(k, e)| k == "frame_accepted" && e["node"].as_str().is_some_and(|n| n.starts_with(&second))).count();
            assert_eq!(taken, 3 * left, "{to}");
            until_unlocked(&r, &plan.id).await;
            let _ = std::fs::remove_dir_all(&r.dir);
        }
    }

    /// `round_each`: the run goes round the panels; skipping a panel gives up its later rounds as well.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_round_on_each_panel_runs_in_turn_and_a_skipped_panel_stays_skipped() {
        let _turn = crate::engine::real_time_turn().await;
        for skip in [false, true] {
            let (r, mut f) = run_rig(&format!("mosaic-round-{skip}")).await;
            f.targets[0].rounds = 2;
            f.targets[0].framing.mosaic.as_mut().unwrap().visit = "round_each".into();
            f.targets[0].blocks[0].count = if skip { 3 } else { 1 };
            f.targets[0].blocks[0].exposure_s = if skip { 2.0 } else { 0.5 };
            let plan = make_plan(&r, f);
            let cells: Vec<String> = panels(&plan.form.targets[0]).iter().map(|p| format!("{}-{}", plan.form.targets[0].id, p.0.id)).collect();
            let (s, v) = call(&r.app, "POST", "/api/run", json!({ "plan_id": plan.id })).await;
            assert_eq!((s, v["targets"].as_u64()), (StatusCode::OK, Some(4)), "{v}");
            let run_id = v["run_id"].as_str().unwrap().to_string();
            if skip {
                until_state(&r, &["imaging"], 120).await;
                let (s, v) = call(&r.app, "POST", &format!("/api/run/{run_id}/skip"), json!({ "confirm": true, "to": "next_panel" })).await;
                assert_eq!(s, StatusCode::OK, "{v}");
            }
            let last = until_state(&r, &["done", "ended", "stopped", "failed"], 240).await;
            assert_eq!(last["state"], "done", "{last}");
            let mut visits: Vec<String> = entries_of(&r, &run_id).iter().filter(|(k, _)| k == "frame_accepted").map(|(_, e)| e["node"].as_str().unwrap().split('.').next().unwrap().to_string()).collect();
            visits.dedup();
            if skip {
                assert!(visits.iter().filter(|v| v.starts_with(&cells[0])).count() <= 1 && !visits.contains(&format!("{}~2", cells[0])), "{visits:?}");
                assert!(visits.contains(&cells[1]) && visits.contains(&format!("{}~2", cells[1])), "{visits:?}");
            } else {
                assert_eq!(visits, [cells[0].clone(), cells[1].clone(), format!("{}~2", cells[0]), format!("{}~2", cells[1])]);
            }
            until_unlocked(&r, &plan.id).await;
            let _ = std::fs::remove_dir_all(&r.dir);
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_framing_route_gives_the_panels() {
        let r = rig("mosaic-framing").await;
        r.h.call(crate::engine::Command::SetOptics { focal_length_mm: Some(500.0), focal_multiplier: 1.0, pixel_size_um: Some(3.76), binning: 1 }).await.unwrap();
        let (s, v) = call(&r.app, "GET", "/api/sky/framing?ra_hours=0.7&dec_deg=41&angle=0&columns=3&rows=2", json!({})).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let m = &v["mosaic"];
        assert_eq!((m["panels"].as_array().map(Vec::len), m["panels"][0]["seq"].as_u64(), m["panels"][0]["col"].as_u64(), m["panels"][0]["corners"].as_array().map(Vec::len)), (Some(6), Some(1), Some(2), Some(4)), "{v}");
        assert!(m["smallest_overlap_pct"].as_f64().is_some_and(|o| o > 10.0 && o < 15.5) && m["covered"]["width_deg"].as_f64().is_some_and(|w| w > v["field"]["width_deg"].as_f64().unwrap() * 2.0), "{v}");
        let (s, v) = call(&r.app, "GET", "/api/sky/framing?ra_hours=0.7&dec_deg=41", json!({})).await;
        assert!(s == StatusCode::OK && v.get("mosaic").is_none(), "{v}");
        for q in ["columns=9&rows=1", "columns=2&overlap_pct=90", "columns=2&order=spiral"] {
            let (s, v) = call(&r.app, "GET", &format!("/api/sky/framing?ra_hours=0.7&dec_deg=41&{q}"), json!({})).await;
            assert_eq!(s, StatusCode::BAD_REQUEST, "{q}: {v}");
        }
        let _ = std::fs::remove_dir_all(&r.dir);
    }
}
