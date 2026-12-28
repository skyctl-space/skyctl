//! Collimation aid (issue #562, design docs/project/collimation-aid-design-2026-12-28.md): the engine owns the camera's video while it runs.
//!
//! The session lives on the engine thread like the focus assist: every frame of the video goes through [`Engine::step_collim`], which crops a 400 px
//! window round the star, recentres each frame on the disc and averages 0.5 s blocks (the last three make a rolling 1.5 s average, which has no seeing
//! left). Each new average is measured (`skyctl_tracking::collim`): never act on a single measurement, so a turn is judged only after the shadow has
//! moved and then stayed still for 1.5 s. The screw learning is `skyctl_tracking::collimlearn`. The page reads `status.collimation`.

use super::*;
use crate::collim_status::*;
use skyctl_tracking::collim::{self, Accum, Fail, RingFit, Size, BAND_MAX_PX, BAND_MIN_PX, ON_AXIS_PX};
use skyctl_tracking::collimlearn::{direction_words, Kind, Learning, Turn, LETTERS};
use std::collections::VecDeque;

/// The window round the star, pixels (a smaller frame has a smaller one).
pub(super) const WIN: usize = 400;
const BLOCK: Duration = Duration::from_millis(500);
const BLOCKS: usize = 3;
/// At most this many frames a second go through the measure.
const MIN_GAP: Duration = Duration::from_millis(15);
/// The shadow must stay still this long after it moved before a turn counts as finished.
const STEADY: Duration = Duration::from_millis(1500);
/// No star for this long and the window looks for it again.
const LOST_AFTER: Duration = Duration::from_secs(1);
/// The disc this far from the window's centre moves the window.
const RECENTRE_PX: f64 = 40.0;
/// Rings above this softness are not trusted.
const SOFT: f64 = 0.12;
const TRAIL: usize = 40;
/// A Newtonian's ring may differ this much from the size the readings started at.
const RING_SIZE_TOL: f64 = 0.12;

#[derive(Copy, Clone, PartialEq, Debug)]
enum Flow { Measure, Teach, Live, MeasureOnly, Check, Done }

#[derive(Clone, Debug)]
enum Teach {
    None,
    Mark,
    Turn { screw: usize, quarters: f64, before: (f64, f64), moved: bool, small: bool, trail: Vec<[f64; 2]> },
    Learned,
}

/// A Newtonian's check on the other side of focus: the first reading (raw, in per cent of the radius), the second and their average.
struct Side { stage: &'static str, first: (f64, f64), second: Option<(f64, f64)>, avg: Option<(f64, f64)> }

struct Live {
    before: (f64, f64),
    moved: bool,
    next: Option<Turn>,
}

pub(super) struct Session {
    kind: Kind,
    setup: Option<String>,
    flow: Flow,
    started: Instant,
    started_unix: f64,
    dims: (usize, usize),
    size: usize,
    win: Option<(usize, usize)>,
    star: Option<(f64, f64)>,
    last_frame: Instant,
    last_seen: Instant,
    cur: Accum,
    cur_since: Instant,
    blocks: VecDeque<Accum>,
    mean: Vec<f32>,
    ring_seq: u64,
    frames: u32,
    windows: u32,
    fit: Option<RingFit>,
    disc_px: Option<f64>,
    warn: Option<&'static str>,
    recent: Vec<(f64, f64)>,
    prev_off: Option<(f64, f64)>,
    last_off: Option<(f64, f64)>,
    noise: f64,
    stable_since: Instant,
    under: u32,
    collimated: bool,
    off_axis: bool,
    learning: Learning,
    reused: bool,
    teach: Teach,
    live: Live,
    last_turn: Option<LastTurn>,
    history: Vec<HistoryPoint>,
    turns: u32,
    before: Option<SavedRing>,
    after: Option<SavedRing>,
    notice: Option<NoticeStatus>,
    sky_pa: Option<f64>,
    /// Where the offset is measured from: zero, until a two-side check says the one side's goal is not zero (the secondary's own offset).
    target: (f64, f64),
    ref_disc: Option<f64>,
    side: Option<Side>,
}

fn dist(a: (f64, f64), b: (f64, f64)) -> f64 { (a.0 - b.0).hypot(a.1 - b.1) }
fn unix_now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) }
fn letter(i: usize) -> String { LETTERS[i].to_string() }

/// The luminance (0 to 1, a fraction of full scale) of a `size` square of a frame whose top-left is (`x0`, `y0`); a colour mosaic is averaged over
/// 2 x 2 so its pattern does not ride on the ring.
fn window_f32(frame: &Frame, x0: usize, y0: usize, size: usize) -> Vec<f32> {
    let (fw, bpp) = (frame.width as usize, frame.format.bytes_per_pixel());
    let scale = 1.0 / frame.format.full_scale() as f32;
    let px = |x: usize, y: usize| -> f32 {
        let i = (y * fw + x) * bpp;
        if bpp == 2 { u16::from_le_bytes([frame.data[i], frame.data[i + 1]]) as f32 * scale } else { frame.data[i] as f32 * scale }
    };
    let mut out = vec![0f32; size * size];
    for y in 0..size { for x in 0..size { out[y * size + x] = px(x0 + x, y0 + y); } }
    if frame.bayer.is_some() {
        let src = out.clone();
        for y in 0..size { for x in 0..size {
            let (x1, y1) = ((x + 1).min(size - 1), (y + 1).min(size - 1));
            out[y * size + x] = 0.25 * (src[y * size + x] + src[y * size + x1] + src[y1 * size + x] + src[y1 * size + x1]);
        } }
    }
    out
}

/// The brightest blob of a frame: block means over the whole picture, then the centroid of the bright blocks round the brightest. None when nothing stands out.
fn find_star(frame: &Frame) -> Option<(f64, f64)> {
    let (w, h, bpp) = (frame.width as usize, frame.height as usize, frame.format.bytes_per_pixel());
    let scale = 1.0 / frame.format.full_scale();
    const B: usize = 8;
    let (bw, bh) = (w / B, h / B);
    if bw < 8 || bh < 8 { return None }
    let mut blocks = vec![0f64; bw * bh];
    for by in 0..bh { for bx in 0..bw {
        let mut sum = 0.0;
        for j in 0..4 { for i in 0..4 {
            let (x, y) = (bx * B + 2 * i, by * B + 2 * j);
            let k = (y * w + x) * bpp;
            sum += if bpp == 2 { u16::from_le_bytes([frame.data[k], frame.data[k + 1]]) as f64 } else { frame.data[k] as f64 };
        } }
        blocks[by * bw + bx] = sum / 16.0 * scale;
    } }
    let mut sorted = blocks.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let median = sorted[sorted.len() / 2];
    let (mi, max) = blocks.iter().copied().enumerate().fold((0, f64::MIN), |a, (i, v)| if v > a.1 { (i, v) } else { a });
    if max - median < 0.03 { return None }
    let (mx, my) = ((mi % bw) as i64, (mi / bw) as i64);
    let level = median + 0.5 * (max - median);
    let (mut sx, mut sy, mut n) = (0.0, 0.0, 0.0);
    for by in 0..bh as i64 { for bx in 0..bw as i64 {
        if (bx - mx).abs() <= 24 && (by - my).abs() <= 24 && blocks[by as usize * bw + bx as usize] >= level {
            sx += bx as f64 + 0.5; sy += by as f64 + 0.5; n += 1.0;
        }
    } }
    (n > 0.0).then(|| (sx / n * B as f64, sy / n * B as f64))
}

impl Session {
    fn new(kind: Kind, setup: Option<String>, dims: (usize, usize), learning: Option<Learning>, reused: bool) -> Session {
        let now = Instant::now();
        let size = WIN.min(dims.0).min(dims.1);
        Session {
            kind, setup, flow: Flow::Measure, started: now, started_unix: unix_now(), dims, size, win: None, star: None, last_frame: now - Duration::from_secs(1), last_seen: now,
            cur: Accum::new(size, size), cur_since: now, blocks: VecDeque::new(), mean: vec![], ring_seq: 0, frames: 0, windows: 0, fit: None, disc_px: None, warn: Some("no_star"),
            recent: vec![], prev_off: None, last_off: None, noise: 0.3, stable_since: now, under: 0, collimated: false, off_axis: false,
            learning: learning.unwrap_or_else(|| Learning::new(kind)), reused, teach: Teach::None, live: Live { before: (0.0, 0.0), moved: false, next: None },
            last_turn: None, history: vec![], turns: 0, before: None, after: None, notice: None, sky_pa: None, target: (0.0, 0.0), ref_disc: None, side: None,
        }
    }

    fn origin(&self, x: f64, y: f64) -> (usize, usize) {
        let half = self.size as f64 / 2.0;
        (((x - half).round().max(0.0) as usize).min(self.dims.0 - self.size), ((y - half).round().max(0.0) as usize).min(self.dims.1 - self.size))
    }

    fn say(&mut self, key: &'static str, screw: Option<usize>) {
        let n = self.notice.as_ref().map_or(0, |n| n.n) + 1;
        self.notice = Some(NoticeStatus { key, screw: screw.map(letter), n });
    }

    fn off_axis_px(&self) -> Option<f64> {
        self.star.map(|(x, y)| (x - self.dims.0 as f64 / 2.0).hypot(y - self.dims.1 as f64 / 2.0))
    }

    /// One frame: find the star, crop, recentre on its disc, add to the block; a finished block measures the rolling average.
    fn frame(&mut self, frame: &Frame) -> Vec<(&'static str, Value)> {
        let now = Instant::now();
        if now.duration_since(self.last_frame) < MIN_GAP { return vec![] }
        self.last_frame = now;
        let dims = (frame.width as usize, frame.height as usize);
        if dims != self.dims {
            // a region was chosen or the binning changed: the window starts again
            self.dims = dims;
            self.size = WIN.min(dims.0).min(dims.1);
            self.win = None;
            self.star = None;
            self.fit = None;
            self.mean.clear();
            self.cur = Accum::new(self.size, self.size);
            self.blocks.clear();
        }
        let win = match self.win {
            Some(w) => w,
            None => match find_star(frame) {
                Some((x, y)) => { let w = self.origin(x, y); self.win = Some(w); self.last_seen = now; w }
                None => { self.no_star(); return vec![] }
            },
        };
        let img = window_f32(frame, win.0, win.1, self.size);
        match collim::disc_centroid(&img, self.size, self.size) {
            None => {
                if now.duration_since(self.last_seen) > LOST_AFTER { self.win = None; self.no_star(); }
            }
            Some((cx, cy)) => {
                self.last_seen = now;
                let half = self.size as f64 / 2.0;
                self.cur.add_shifted(&img, half - cx, half - cy);
                let here = (win.0 as f64 + cx, win.1 as f64 + cy);
                self.star = Some(match self.star { Some(s) => (0.8 * s.0 + 0.2 * here.0, 0.8 * s.1 + 0.2 * here.1), None => here });
                if (cx - half).hypot(cy - half) > RECENTRE_PX { self.win = Some(self.origin(here.0, here.1)); }
            }
        }
        if now.duration_since(self.cur_since) >= BLOCK && self.cur.n > 0 {
            let done = std::mem::replace(&mut self.cur, Accum::new(self.size, self.size));
            self.cur_since = now;
            self.blocks.push_back(done);
            while self.blocks.len() > BLOCKS { self.blocks.pop_front(); }
            return self.window(now);
        }
        vec![]
    }

    fn no_star(&mut self) {
        self.warn = Some("no_star");
        self.fit = None;
        self.disc_px = None;
        self.star = None;
    }

    /// A new rolling average: measure it, judge it, move the flow on.
    fn window(&mut self, now: Instant) -> Vec<(&'static str, Value)> {
        let mut total = Accum::new(self.size, self.size);
        for b in &self.blocks { total.add(b); }
        self.frames = total.n;
        self.mean = total.mean();
        self.ring_seq += 1;
        self.windows += 1;
        let mut events = vec![];
        match collim::measure(&self.mean, self.size, self.size) {
            Err(e) => {
                self.fit = None;
                self.disc_px = collim::disc_diameter(&self.mean, self.size, self.size);
                self.warn = Some(match (e, self.disc_px.map(collim::size_of)) {
                    (Fail::NoStar, _) => "no_star",
                    (Fail::NoShadow, Some(Size::Small)) => "defocus_more",
                    (Fail::NoShadow, Some(Size::Large)) => "defocus_less",
                    (Fail::NoShadow, _) => "no_shadow",
                });
                self.stable_since = now;
                self.prev_off = None;
            }
            Ok(fit) => {
                self.disc_px = Some(fit.disc_px);
                let soft = fit.softness > SOFT;
                self.warn = if fit.clipped { Some("clipped") } else if soft { Some("soft") } else { match collim::size_of(fit.disc_px) { Size::Small => Some("defocus_more"), Size::Large => Some("defocus_less"), Size::Good => None } };
                self.off_axis = self.off_axis_px().is_some_and(|d| d > ON_AXIS_PX);
                // a Newtonian's readings are only trusted at the size they started at (the shadow moves with the ring's size)
                let wrong_size = self.kind.two_side() && matches!(self.flow, Flow::Teach | Flow::Live | Flow::Check) && self.ref_disc.is_some_and(|r| (fit.disc_px - r).abs() / r > RING_SIZE_TOL);
                if wrong_size { self.warn = Some("ring_size"); }
                let o = (fit.dx_pct - self.target.0, fit.dy_pct - self.target.1);
                self.fit = Some(fit.clone());
                if self.off_axis || soft || wrong_size {
                    self.stable_since = now;
                    self.prev_off = None;
                } else {
                    // the noise is the scatter of the readings since the picture last changed (a moving shadow is not noise)
                    if let Some(p) = self.prev_off { if dist(o, p) > (2.0 * self.noise).max(0.4) { self.stable_since = now; self.recent.clear(); } }
                    self.recent.push(o);
                    if self.recent.len() > 6 { self.recent.remove(0); }
                    if self.recent.len() >= 3 { self.noise = collim::scatter(&self.recent).max(0.1); }
                    self.last_off = Some(o);
                    self.prev_off = Some(o);
                    if !self.kind.two_side() {
                        if fit.offset_pct < self.kind.goal_pct().max(self.noise) { self.under += 1 } else { self.under = 0 }
                        self.collimated = self.under >= 3;
                    }
                    events.extend(self.flow_step(o, now));
                }
            }
        }
        events
    }

    fn steady(&self, now: Instant) -> bool { now.duration_since(self.stable_since) >= STEADY }

    fn flow_step(&mut self, o: (f64, f64), now: Instant) -> Vec<(&'static str, Value)> {
        let mut ev = vec![];
        let trust = 3.0 * self.noise.max(0.1);
        match self.flow {
            Flow::Teach => {
                if let Teach::Turn { before, moved, trail, .. } = &mut self.teach {
                    if !*moved && dist(o, *before) > trust { *moved = true; self.stable_since = now; }
                    if *moved {
                        trail.push([o.0, o.1]);
                        if trail.len() > TRAIL { trail.remove(0); }
                        if now.duration_since(self.stable_since) >= STEADY { ev.extend(self.finish_teach_turn(o)); }
                    }
                }
            }
            Flow::Live => {
                if !self.live.moved && dist(o, self.live.before) > trust { self.live.moved = true; self.stable_since = now; }
                if self.live.moved && self.steady(now) { ev.extend(self.finish_live_turn(o)); }
                else if !self.live.moved && self.live.next.is_none() && self.steady(now) && !self.collimated && self.side.as_ref().map_or(true, |s| s.stage != "back") {
                    self.live.before = o;
                    self.live.next = self.learning.next_turn(o);
                }
                if self.collimated && !self.live.moved && self.flow == Flow::Live {
                    self.flow = Flow::Done;
                    self.say("collimated", None);
                    ev.push(("collimation_done", json!({ "pct": round2(dist(o, (0.0, 0.0))), "turns": self.turns })));
                }
            }
            _ => {}
        }
        ev
    }

    fn finish_teach_turn(&mut self, after: (f64, f64)) -> Vec<(&'static str, Value)> {
        let Teach::Turn { screw, quarters, before, .. } = self.teach.clone() else { return vec![] };
        match self.learning.learn(screw, quarters, before, after, self.noise) {
            Ok(v) => {
                let next = self.learning.next_to_teach();
                self.teach = match next {
                    Some(i) if self.learning.kind.has_screws() && !(self.kind == Kind::Newtonian && i >= 2) => Teach::Turn { screw: i, quarters: 1.0, before: after, moved: false, small: false, trail: vec![] },
                    _ => Teach::Learned,
                };
                self.learning.learned_unix = Some(unix_now());
                self.reused = false;
                self.stable_since = Instant::now();
                self.live = Live { before: after, moved: false, next: None };
                vec![("collimation_learned", json!({ "screw": letter(screw), "quarters": quarters, "vector": [round2(v.0), round2(v.1)] }))]
            }
            Err(moved) => {
                self.teach = Teach::Turn { screw, quarters: 2.0, before: after, moved: false, small: true, trail: vec![] };
                self.stable_since = Instant::now();
                vec![("collimation_turn_small", json!({ "screw": letter(screw), "moved_pct": round2(moved) }))]
            }
        }
    }

    fn finish_live_turn(&mut self, after: (f64, f64)) -> Vec<(&'static str, Value)> {
        let before = self.live.before;
        let mut ev = vec![];
        if self.history.is_empty() { self.history.push(HistoryPoint { pct: round2(dist(before, (0.0, 0.0))), worse: false }); }
        let worse = dist(after, (0.0, 0.0)) > dist(before, (0.0, 0.0)) + 0.05;
        if let Some(turn) = self.live.next.take() {
            let c = self.learning.check(&turn, before, after, self.noise);
            self.turns += 1;
            self.reused = false;
            self.last_turn = Some(LastTurn {
                screw: letter(turn.screw), quarters: turn.quarters, before_pct: round2(dist(before, (0.0, 0.0))), after_pct: round2(dist(after, (0.0, 0.0))), expected_pct: round2(turn.expect_pct),
                verdict: if c.flipped || !c.agreed { "missed" } else if c.first_use { "first_use" } else { "as_learned" }, worse,
            });
            if c.flipped { self.say("flipped", None); }
            else if let Some(i) = c.teach_again { self.say("teach_again", Some(i)); }
            ev.push(("collimation_turn", json!({ "screw": letter(turn.screw), "quarters": turn.quarters, "before_pct": round2(dist(before, (0.0, 0.0))), "after_pct": round2(dist(after, (0.0, 0.0))),
                "expected_pct": round2(turn.expect_pct), "agreed": c.agreed, "flipped": c.flipped, "confidence": self.learning.confidence() })));
        }
        self.history.push(HistoryPoint { pct: round2(dist(after, (0.0, 0.0))), worse });
        if self.history.len() > 40 { self.history.remove(0); }
        self.live.before = after;
        self.live.moved = false;
        self.live.next = self.learning.next_turn(after);
        ev
    }

    fn adjusts(&self) -> &'static str {
        match self.kind { Kind::Newtonian => "primary", Kind::Sct => "secondary", _ => "none" }
    }

    fn status(&self) -> CollimationStatus {
        let ring = self.fit.as_ref().map(|f| RingStatus { disc: f.disc, shadow: f.shadow, disc_px: round1(f.disc_px), shadow_px: round1(f.shadow_px), size: collim::size_of(f.disc_px), band: [BAND_MIN_PX, BAND_MAX_PX], softness: round2(f.softness), clipped: f.clipped });
        let star = self.star.zip(self.off_axis_px()).map(|((x, y), d)| StarStatus { x: x.round(), y: y.round(), off_px: d.round(), limit_px: ON_AXIS_PX, on_axis: d <= ON_AXIS_PX });
        let greyed = self.off_axis || self.fit.as_ref().is_some_and(|f| f.softness > SOFT);
        let offset = self.fit.as_ref().map(|f| { let (dx, dy) = (f.dx_pct - self.target.0, f.dy_pct - self.target.1); OffsetStatus { pct: round2(dx.hypot(dy)), dx_pct: round2(dx), dy_pct: round2(dy), greyed } });
        let offset = match (self.flow, self.side.as_ref().and_then(|s| s.avg)) { (Flow::Done, Some(a)) => Some(OffsetStatus { pct: round2(a.0.hypot(a.1)), dx_pct: round2(a.0), dy_pct: round2(a.1), greyed: false }), _ => offset };
        let teach = match (&self.flow, &self.teach) {
            (Flow::Teach, Teach::Mark) => Some(TeachStatus { step: 1, of: 4, kind: "mark", screw: None, quarters: 0.0, watching: false, moved_pct: 0.0, small: false, before: None, trail: vec![] }),
            (Flow::Teach, Teach::Turn { screw, quarters, before, moved, small, trail }) => Some(TeachStatus {
                step: 2 + *screw as u32, of: 4, kind: "turn", screw: Some(letter(*screw)), quarters: *quarters, watching: *moved,
                moved_pct: self.last_off.map_or(0.0, |o| round2(dist(o, *before))), small: *small, before: Some([before.0, before.1]), trail: trail.clone(),
            }),
            (Flow::Teach, Teach::Learned) | (Flow::Measure, Teach::Learned) => Some(TeachStatus { step: 4, of: 4, kind: "learned", screw: None, quarters: 0.0, watching: false, moved_pct: 0.0, small: false, before: None, trail: vec![] }),
            _ => None,
        };
        let letters = (0..3).map(|i| {
            let v = self.learning.vectors[i];
            Letter {
                id: letter(i), vector: v.map(|v| [round2(v[0]), round2(v[1])]), mag_pct: v.map_or(0.0, |v| round2(v[0].hypot(v[1]))),
                dir: v.map(|v| { let (a, b) = direction_words((v[0], v[1])); let mut d = vec![a]; d.extend(b); d }).unwrap_or_default(),
                learned: v.is_some() && !self.learning.predicted[i], predicted: self.learning.predicted[i], turns: self.learning.turns[i],
            }
        }).collect();
        let next = (self.flow == Flow::Live && !self.off_axis).then(|| self.live.next.as_ref()).flatten().map(|t| NextTurn {
            screw: letter(t.screw), quarters: t.quarters, clockwise: t.clockwise(), tighten: t.tighten(), from_pct: round2(t.from_pct), expect_pct: round2(t.expect_pct),
        });
        let phase = if self.fit.is_none() && self.warn == Some("no_star") { "finding" }
            else if self.off_axis { "off_axis" }
            else { match self.flow {
                Flow::Measure => if self.warn.is_some_and(|w| w.starts_with("defocus") || w == "no_shadow") || self.fit.is_none() { "defocus" } else { "measuring" },
                Flow::Teach => "teaching", Flow::Live => "live", Flow::MeasureOnly => "measure_only", Flow::Check => "side_check", Flow::Done => "done",
            } };
        CollimationStatus {
            flow: match self.flow { Flow::Measure => "measure", Flow::Teach => "teach", Flow::Live => "live", Flow::MeasureOnly => "measure_only", Flow::Check => "check", Flow::Done => "done" },
            phase, telescope: match self.kind { Kind::Newtonian => "newtonian", Kind::Sct => "sct", Kind::Refractor => "refractor", Kind::Maksutov => "maksutov", Kind::Rc => "rc", Kind::Other => "other" }.into(),
            setup: self.setup.clone(), adjusts: self.adjusts(), has_screws: self.kind.has_screws(), windows: self.windows, frames: self.frames, warn: self.warn,
            ring, disc_px: self.disc_px.map(round1), star, offset, noise_pct: round2(self.noise), goal_pct: self.kind.goal_pct(), collimated: self.collimated, teach,
            learning: LearningStatus { letters, confidence: self.learning.confidence(), reused: self.reused, learned_unix: self.learning.learned_unix },
            next, last_turn: self.last_turn.clone(), history: self.history.clone(), turns: self.turns, before: self.before.clone(), after: self.after.clone(),
            ring_seq: self.ring_seq, window_px: self.size as u32, started_unix: self.started_unix, notice: self.notice.clone(),
            two_side: self.kind.two_side(), ref_disc_px: self.ref_disc.map(round1),
            side_check: self.side.as_ref().map(|s| SideCheckStatus { stage: s.stage, first: [round2(s.first.0), round2(s.first.1)], second: s.second.map(|v| [round2(v.0), round2(v.1)]), avg_pct: s.avg.map(|a| round2(a.0.hypot(a.1))), goal_pct: self.kind.two_side_goal_pct() }),
        }
    }
}

fn round1(v: f64) -> f64 { (v * 10.0).round() / 10.0 }
fn round2(v: f64) -> f64 { (v * 100.0).round() / 100.0 }

/// The averaged ring as an 8-bit grey PNG (the sky level to the ring's own brightness).
fn ring_png(mean: &[f32], size: usize) -> Vec<u8> {
    let mut v = mean.to_vec();
    let lo = { let mut b: Vec<f32> = mean.iter().step_by(11).copied().collect(); b.sort_by(|a, b| a.total_cmp(b)); b[b.len() / 4] };
    let hi = { let mut b: Vec<f32> = mean.iter().step_by(11).copied().collect(); b.sort_by(|a, b| a.total_cmp(b)); b[b.len() * 995 / 1000] };
    let k = 1.0 / (hi - lo).max(1e-4);
    let px: Vec<u8> = v.drain(..).map(|x| (((x - lo) * k).clamp(0.0, 1.0) * 255.0).round() as u8).collect();
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, size as u32, size as u32);
        enc.set_color(png::ColorType::Grayscale);
        enc.set_depth(png::BitDepth::Eight);
        if let Ok(mut w) = enc.write_header() { let _ = w.write_image_data(&px); }
    }
    out
}

fn telescope_kind(s: &str) -> Option<Kind> { Kind::parse(s) }

impl Engine {
    /// The setup's key in the saved learnings.
    fn collim_key(&self) -> String {
        self.out.status.optics.setup.active.clone().unwrap_or_else(|| "_none".to_string())
    }

    fn load_learning(&self, kind: Kind) -> Option<Learning> {
        let all = crate::config::read(self.storage.config_file());
        let l: Learning = serde_json::from_value(all.get("collimation")?.get(self.collim_key())?.get("learning")?.clone()).ok()?;
        (l.kind == kind && l.ready()).then_some(l)
    }

    fn save_learning(&mut self) {
        let Some(s) = self.collim.as_ref() else { return };
        if s.learning.known() == 0 { return }
        let key = self.collim_key();
        let mut all = crate::config::read(self.storage.config_file()).get("collimation").and_then(|v| v.as_object().cloned()).unwrap_or_default();
        all.insert(key, json!({ "learning": s.learning, "rotator_pa": s.sky_pa, "saved_unix": unix_now(), "last_pct": s.last_off.map(|o| round2(dist(o, (0.0, 0.0)))) }));
        if let Err(e) = crate::config::set(self.storage.config_file(), "collimation", Value::Object(all)) { log::warn!("collimation learning not saved: {e}"); }
        self.collim_saved_cache = None;
    }

    /// What the Focus tab's row says when nothing runs: the active optical setup's learning, if it has one.
    pub(super) fn collim_saved(&self) -> Option<CollimationSaved> {
        let all = crate::config::read(self.storage.config_file());
        let e = all.get("collimation")?.get(self.collim_key())?;
        let l: Learning = serde_json::from_value(e.get("learning")?.clone()).ok()?;
        Some(CollimationSaved { setup: self.out.status.optics.setup.active.clone(), telescope: format!("{:?}", l.kind).to_lowercase(), learned_unix: l.learned_unix, last_pct: e.get("last_pct").and_then(|v| v.as_f64()) })
    }

    pub(super) fn publish_collimation(&mut self) {
        let sp = self.out.status.rotator.as_ref().map(|r| r.sky_pa_deg);
        // a rotator moved since the screws were learned: the vectors turn with it, and the first turn checks them
        let mut turned = None;
        if let Some(s) = self.collim.as_mut() {
            if let (Some(now), Some(then)) = (sp, s.sky_pa) {
                let d = ((now - then + 540.0).rem_euclid(360.0)) - 180.0;
                if d.abs() >= 1.0 && s.learning.known() > 0 { s.learning.rotate(d); s.sky_pa = Some(now); s.say("rotated", None); s.reused = true; turned = Some(d); }
            } else if s.sky_pa.is_none() { s.sky_pa = sp; }
        }
        if let Some(d) = turned { self.event("collimation_rotated", json!({ "deg": d })); self.save_learning(); }
        self.out.status.collimation = self.collim.as_ref().map(|s| s.status());
        self.out.status.collimation_saved = if self.collim.is_some() { None } else {
            // the config file is read once per optical setup, not on every publish
            let key = self.collim_key();
            if self.collim_saved_cache.as_ref().map(|c| &c.0) != Some(&key) { self.collim_saved_cache = Some((key, self.collim_saved())); }
            self.collim_saved_cache.as_ref().and_then(|c| c.1.clone())
        };
    }

    /// Every frame of the video, while a session runs.
    pub(super) fn step_collim(&mut self, frame: &Frame) {
        let Some(s) = self.collim.as_mut() else { return };
        let seq = s.ring_seq;
        let events = s.frame(frame);
        let new_window = s.ring_seq != seq;
        let changed = !events.is_empty();
        for (k, d) in events { self.event(k, d); }
        if changed { self.save_learning(); }
        // reaching the goal keeps the ring after (the "before" was kept when the person chose a way)
        let keep_after = self.collim.as_ref().is_some_and(|s| s.flow == Flow::Done && s.after.is_none() && !s.mean.is_empty());
        if keep_after {
            if let Err(e) = self.collim_keep("after") { log::warn!("collimation: the last ring was not kept: {e}"); }
        }
        if changed || new_window || keep_after { self.publish(); }
    }

    pub(super) fn collim_close(&mut self) {
        if self.collim.is_some() {
            self.save_learning();
            self.collim = None;
            self.event("collimation_end", json!({}));
        }
    }

    /// Keeps the averaged ring as a FITS and a PNG: `collimation/<local date>/<local time> <what>.fits`. Returns the name and the offset.
    fn collim_keep(&mut self, what: &str) -> Result<SavedRing, String> {
        let Some(s) = self.collim.as_ref() else { return Err(crate::msg::keyed("error.collimation_not_running", &[])) };
        if s.mean.is_empty() { return Err(crate::msg::keyed("error.collimation_nothing_to_save", &[])) }
        let dir = self.storage.ensure_ready()?;
        let (date, time) = crate::layout::local_stamp_now();
        let folder = dir.join("collimation").join(&date);
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let stem = format!("{time} {what}");
        let avg = s.side.as_ref().and_then(|x| x.avg).filter(|_| s.flow == Flow::Done).map(|a| a.0.hypot(a.1));
        let (pct, extra) = match &s.fit {
            Some(f) => (avg.unwrap_or(f.offset_pct), vec![
                ("OFFSETPC".to_string(), format!("{:.3}", f.offset_pct), "shadow centre minus disc centre, per cent of the disc radius".to_string()),
                ("OFFDXPC".to_string(), format!("{:.3}", f.dx_pct), "x (right), per cent of the radius".to_string()),
                ("OFFDYPC".to_string(), format!("{:.3}", f.dy_pct), "y (down), per cent of the radius".to_string()),
                ("DISCR".to_string(), format!("{:.2}", f.disc.r), "fitted disc radius, pixels".to_string()),
                ("SHADOWR".to_string(), format!("{:.2}", f.shadow.r), "fitted shadow radius, pixels".to_string()),
            ]),
            None => (0.0, vec![]),
        };
        let mut extra = extra;
        extra.push(("DATE-OBS".to_string(), skyctl_stack::fits::quoted(&skyctl_capture::fits::iso8601(std::time::SystemTime::now())), "UTC".to_string()));
        extra.push(("TELESC".to_string(), skyctl_stack::fits::quoted(&format!("{:?}", s.kind).to_lowercase()), "type of telescope".to_string()));
        if let Some(name) = &s.setup { extra.push(("SETUP".to_string(), skyctl_stack::fits::quoted(&crate::layout::slug(name, 40)), "optical setup".to_string())); }
        let screws: Vec<String> = (0..3).filter_map(|i| s.learning.vectors[i].map(|v| format!("{}={:.2},{:.2}", LETTERS[i], v[0], v[1]))).collect();
        if !screws.is_empty() { extra.push(("SCREWS".to_string(), skyctl_stack::fits::quoted(&screws.join(";")), "shadow move per quarter turn clockwise, per cent".to_string())); }
        skyctl_stack::fits::write(&folder.join(format!("{stem}.fits")), s.size, s.size, &s.mean, true, &extra).map_err(|e| e.to_string())?;
        std::fs::write(folder.join(format!("{stem}.png")), ring_png(&s.mean, s.size)).map_err(|e| e.to_string())?;
        let saved = SavedRing { name: format!("collimation/{date}/{stem}.fits"), pct: round2(pct), at_unix: unix_now() };
        if let Some(s) = self.collim.as_mut() {
            match what { "before" => s.before = Some(saved.clone()), "after" => s.after = Some(saved.clone()), _ => {} }
        }
        self.event("collimation_ring_saved", json!({ "file": saved.name, "pct": saved.pct }));
        Ok(saved)
    }

    fn collim_session(&mut self) -> Result<&mut Session, String> {
        self.collim.as_mut().ok_or_else(|| crate::msg::keyed("error.collimation_not_running", &[]))
    }

    pub(super) fn cmd_collimation(&mut self, c: CollimCmd) -> Reply {
        match c {
            CollimCmd::Start { telescope } => {
                if self.collim.is_some() { return Err(crate::msg::keyed("error.collimation_running", &[])) }
                let kind = telescope_kind(&telescope).ok_or_else(|| crate::msg::keyed("error.collimation_unknown_telescope", &[("telescope", telescope.clone())]))?;
                if !self.cam.camera.is_open() { return Err(crate::msg::keyed("error.no_camera_open", &[])) }
                if !matches!(self.capture.job, Job::Idle) || self.out.status.capture.state != "idle" { return Err(crate::msg::keyed("error.a_recording_is_running", &[])) }
                if self.cam.manual_exposure { return Err(crate::msg::keyed("error.collimation_needs_video", &[])) }
                if self.focus.autofocus.is_some() { return Err(crate::msg::keyed("error.collimation_focus_busy", &[])) }
                let dims = self.out.status.camera.as_ref().map(|c| (c.width as usize, c.height as usize)).filter(|d| d.0 >= 64 && d.1 >= 64).ok_or_else(|| crate::msg::keyed("error.no_camera_open", &[]))?;
                let kept = self.load_learning(kind);
                let reused = kept.is_some();
                self.collim = Some(Session::new(kind, self.out.status.optics.setup.active.clone(), dims, kept, reused));
                self.event("collimation_start", json!({ "telescope": telescope, "kept": reused }));
            }
            CollimCmd::Stop => {
                if self.collim.is_none() { return Err(crate::msg::keyed("error.collimation_not_running", &[])) }
                self.collim_close();
            }
            CollimCmd::Teach { step } => {
                let has = self.collim_session()?.kind.has_screws();
                if !has { return Err(crate::msg::keyed("error.collimation_no_screws", &[])) }
                match step.as_str() {
                    "begin" | "again" => {
                        let s = self.collim_session()?;
                        if s.last_off.is_none() { return Err(crate::msg::keyed("error.collimation_no_measurement", &[])) }
                        if step == "again" || s.learning.known() > 0 { s.learning = Learning::new(s.kind); s.reused = false; }
                        s.flow = Flow::Teach;
                        s.teach = Teach::Mark;
                        s.ref_disc = s.disc_px;
                        s.target = (0.0, 0.0);
                        s.side = None;
                        self.collim_keep_before();
                    }
                    "marked" => {
                        let s = self.collim_session()?;
                        let o = s.last_off.ok_or_else(|| crate::msg::keyed("error.collimation_no_measurement", &[]))?;
                        if !matches!(s.teach, Teach::Mark) { return Err(crate::msg::keyed("error.collimation_not_teaching", &[])) }
                        let screw = s.learning.next_to_teach().unwrap_or(0);
                        s.teach = Teach::Turn { screw, quarters: 1.0, before: o, moved: false, small: false, trail: vec![] };
                        s.stable_since = Instant::now();
                    }
                    "turned" => {
                        let s = self.collim_session()?;
                        let o = s.last_off.ok_or_else(|| crate::msg::keyed("error.collimation_no_measurement", &[]))?;
                        if !matches!(s.teach, Teach::Turn { .. }) { return Err(crate::msg::keyed("error.collimation_not_teaching", &[])) }
                        let ev = s.finish_teach_turn(o);
                        for (k, d) in ev { self.event(k, d); }
                        self.save_learning();
                    }
                    "back" => {
                        let s = self.collim_session()?;
                        if matches!(s.teach, Teach::Turn { .. }) { s.teach = Teach::Mark; }
                    }
                    "cancel" => {
                        let s = self.collim_session()?;
                        s.flow = Flow::Measure;
                        s.teach = Teach::None;
                    }
                    "teach_c" => {
                        let s = self.collim_session()?;
                        let o = s.last_off.ok_or_else(|| crate::msg::keyed("error.collimation_no_measurement", &[]))?;
                        s.flow = Flow::Teach;
                        s.teach = Teach::Turn { screw: 2, quarters: 1.0, before: o, moved: false, small: false, trail: vec![] };
                        s.stable_since = Instant::now();
                    }
                    _ => return Err(crate::msg::keyed("error.collimation_bad_step", &[("step", step)])),
                }
            }
            CollimCmd::Live => {
                let s = self.collim_session()?;
                if !s.learning.ready() { return Err(crate::msg::keyed("error.collimation_not_taught", &[])) }
                let o = s.last_off.ok_or_else(|| crate::msg::keyed("error.collimation_no_measurement", &[]))?;
                s.flow = Flow::Live;
                s.teach = Teach::None;
                if s.ref_disc.is_none() { s.ref_disc = s.disc_px; }
                s.live = Live { before: o, moved: false, next: s.learning.next_turn(o) };
                s.history = vec![HistoryPoint { pct: round2(dist(o, (0.0, 0.0))), worse: false }];
                s.stable_since = Instant::now();
                s.under = 0;
                s.collimated = false;
                self.collim_keep_before();
                self.save_learning();
            }
            CollimCmd::MeasureOnly => {
                let s = self.collim_session()?;
                if s.last_off.is_none() { return Err(crate::msg::keyed("error.collimation_no_measurement", &[])) }
                s.flow = Flow::MeasureOnly;
                s.teach = Teach::None;
                s.ref_disc = s.disc_px;
                self.collim_keep_before();
            }
            CollimCmd::Again => {
                let s = self.collim_session()?;
                let o = s.last_off.unwrap_or((0.0, 0.0));
                s.flow = if s.learning.ready() { Flow::Live } else { Flow::Measure };
                s.side = None;
                s.live = Live { before: o, moved: false, next: s.learning.next_turn(o) };
                s.under = 0;
                s.collimated = false;
                s.after = None;
                s.stable_since = Instant::now();
            }
            CollimCmd::Side { step } => {
                let now = Instant::now();
                let s = self.collim_session()?;
                if !s.kind.two_side() { return Err(crate::msg::keyed("error.collimation_one_side", &[])) }
                match step.as_str() {
                    "begin" => {
                        if s.flow != Flow::Live { return Err(crate::msg::keyed("error.collimation_not_live", &[])) }
                        let o = s.last_off.ok_or_else(|| crate::msg::keyed("error.collimation_no_measurement", &[]))?;
                        s.side = Some(Side { stage: "other_side", first: (o.0 + s.target.0, o.1 + s.target.1), second: None, avg: None });
                        s.flow = Flow::Check;
                        s.stable_since = now;
                    }
                    "take" => {
                        if s.flow != Flow::Check { return Err(crate::msg::keyed("error.collimation_not_checking", &[])) }
                        if s.warn == Some("ring_size") || s.off_axis { return Err(crate::msg::keyed("error.collimation_ring_not_ready", &[])) }
                        let o = s.last_off.ok_or_else(|| crate::msg::keyed("error.collimation_no_measurement", &[]))?;
                        if !s.steady(now) { return Err(crate::msg::keyed("error.collimation_not_steady", &[])) }
                        let (second, first) = ((o.0 + s.target.0, o.1 + s.target.1), s.side.as_ref().map_or((0.0, 0.0), |x| x.first));
                        let avg = ((first.0 + second.0) / 2.0, (first.1 + second.1) / 2.0);
                        let goal = s.kind.two_side_goal_pct().max(s.noise);
                        if dist(avg, (0.0, 0.0)) < goal {
                            s.side = Some(Side { stage: "done", first, second: Some(second), avg: Some(avg) });
                            s.flow = Flow::Done;
                            s.collimated = true;
                            s.say("collimated", None);
                        } else {
                            // the first side should read what it read less the average: the secondary's own offset stays, the rest is the miscollimation
                            s.target = (first.0 - avg.0, first.1 - avg.1);
                            s.side = Some(Side { stage: "back", first, second: Some(second), avg: Some(avg) });
                            s.flow = Flow::Live;
                            s.live = Live { before: (0.0, 0.0), moved: false, next: None };
                        }
                    }
                    "back" => {
                        if s.side.as_ref().map(|x| x.stage) != Some("back") { return Err(crate::msg::keyed("error.collimation_not_checking", &[])) }
                        s.side = None;
                        s.live = Live { before: (0.0, 0.0), moved: false, next: None };
                        s.stable_since = now;
                    }
                    "cancel" => {
                        if s.flow == Flow::Check { s.flow = Flow::Live; s.live = Live { before: (0.0, 0.0), moved: false, next: None }; s.stable_since = now; }
                        s.side = None;
                    }
                    _ => return Err(crate::msg::keyed("error.collimation_bad_step", &[("step", step)])),
                }
            }
            CollimCmd::SaveRing => {
                let saved = self.collim_keep("ring")?;
                return Ok(json!({ "name": saved.name, "pct": saved.pct }));
            }
            CollimCmd::Ring => {
                let s = self.collim_session()?;
                if s.mean.is_empty() { return Err(crate::msg::keyed("error.collimation_nothing_to_save", &[])) }
                use base64::Engine as _;
                return Ok(json!({ "seq": s.ring_seq, "png": base64::engine::general_purpose::STANDARD.encode(ring_png(&s.mean, s.size)) }));
            }
            CollimCmd::SimTurn { screw, quarters, star_px, side, reset } => {
                if !self.simulated_camera() { return Err(crate::msg::keyed("error.this_hook_is_for_the_simulated", &[])) }
                self.cam.sky.set_collim(|c| {
                    if reset { *c = Default::default(); }
                    if let Some(i) = screw.filter(|i| *i < 3) { c.turns[i] += quarters; }
                    if let Some(p) = star_px { c.star = p; }
                    if let Some(sd) = side { c.side = if sd < 0.0 { -1.0 } else { 1.0 }; }
                });
            }
        }
        self.publish();
        Ok(json!({}))
    }

    /// The "before" ring is kept when the person first chooses a way (teach, collimate, measure only).
    fn collim_keep_before(&mut self) {
        if self.collim.as_ref().is_some_and(|s| s.before.is_none() && !s.mean.is_empty()) {
            if let Err(e) = self.collim_keep("before") { log::warn!("collimation: the first ring was not kept: {e}"); }
        }
    }
}

/// What the collimation routes ask of the engine.
#[derive(Debug, Clone)]
pub enum CollimCmd {
    Start { telescope: String },
    Stop,
    Teach { step: String },
    Live,
    /// The Newtonian's check on the other side of focus: `begin`, `take`, `back`, `cancel`.
    Side { step: String },
    MeasureOnly,
    Again,
    SaveRing,
    Ring,
    /// The simulator only: turn a screw of the made-up telescope (`screw` 0 to 2, quarter turns), put the star somewhere, or start again.
    SimTurn { screw: Option<usize>, quarters: f64, star_px: Option<(f64, f64)>, side: Option<f64>, reset: bool },
}
