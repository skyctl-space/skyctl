//! Open-loop replay of a PHD2 log through an axis law, and the transform check (plan section 4.2).
//!
//! The law sees only the logged raw distances, in order; its answers are compared with the logged guide distances (three decimals, so a
//! tolerance of 0.0015 px) and the pulse it would send with the logged duration. A log is a regression and plausibility oracle, never the
//! exact one: that is the golden vectors of `tools/phd2-golden`.

use skyctl_tracking::phd2::log::{AlgoKind, Axis, Event, ImportedLog, Item, SectionKind};

pub trait AxisLaw {
    fn result(&mut self, input: f64) -> f64;
    fn reset(&mut self);
    /// A `Guiding parameter change` (`aggression`, `hysteresis`: fractions; `minimum move`: pixels).
    fn set(&mut self, param: &str, value: f64);
    fn min_move(&self) -> f64;
    fn trace(&self) -> Vec<(&'static str, f64)>;
}

pub type Make<'a> = &'a dyn Fn(&AlgoKind) -> Option<Box<dyn AxisLaw>>;

#[derive(Clone, Copy, Debug)]
pub struct Policy {
    pub reset_on_resume: bool,
    pub reset_on_dither: bool,
    /// The step after a `DITHER` event is PHD2's direct move of the mount, not a guide step (default; the stage 1 baseline replayed it).
    pub dither_is_direct: bool,
    /// Do not judge the steps right after a `Guiding parameter change` (see `replay_axis`).
    pub skip_after_param_change: bool,
    /// Pixels: the log prints three decimals.
    pub tol: f64,
}

impl Default for Policy {
    fn default() -> Self {
        Policy { reset_on_resume: true, reset_on_dither: false, dither_is_direct: true, skip_after_param_change: true, tol: 0.0015 }
    }
}

#[derive(Clone, Debug)]
pub struct StepOut {
    pub frame: u32,
    pub raw: f64,
    pub logged: f64,
    pub ours: f64,
    pub ms_logged: u32,
    pub ms_ours: Option<u32>,
    pub trace: Vec<(&'static str, f64)>,
    pub decision_ok: bool,
    pub value_ok: bool,
    pub pulse_ok: bool,
    /// Why a disagreeing step disagrees, as far as it can be told.
    pub cause: Option<&'static str>,
}

impl StepOut {
    pub fn agrees(&self) -> bool {
        self.decision_ok && self.value_ok
    }
}

#[derive(Clone, Debug)]
pub struct AxisReplay {
    pub axis: Axis,
    pub algo: String,
    pub replayable: bool,
    pub steps: Vec<StepOut>,
    /// Frames the log dropped (no guide call), and how many of them our replay would have pulsed on (always 0: it does not run them).
    pub drops: usize,
    pub drop_pulses: usize,
    /// Step rows that were a dither's direct move (not run through the law, not compared).
    pub direct_moves: usize,
    /// Step rows of a lost frame that PHD2 did not run through its algorithms.
    pub not_guided: usize,
    /// Steps run through the law but not judged (the three after a change of a setting).
    pub unjudged: usize,
}

impl AxisReplay {
    fn frac(&self, f: impl Fn(&StepOut) -> bool) -> f64 {
        if self.steps.is_empty() {
            return 0.0;
        }
        self.steps.iter().filter(|s| f(s)).count() as f64 / self.steps.len() as f64
    }
    /// Steps where the decision and the value (within the tolerance) agree.
    pub fn agreement(&self) -> f64 {
        self.frac(|s| s.agrees())
    }
    pub fn decision_agreement(&self) -> f64 {
        self.frac(|s| s.decision_ok)
    }
    pub fn value_agreement(&self) -> f64 {
        self.frac(|s| s.value_ok)
    }
    pub fn pulse_agreement(&self) -> f64 {
        self.frac(|s| s.pulse_ok)
    }
    pub fn max_abs_error(&self) -> f64 {
        self.steps.iter().map(|s| (s.ours - s.logged).abs()).fold(0.0, f64::max)
    }
    pub fn by_cause(&self) -> Vec<(&'static str, usize)> {
        let mut out: Vec<(&'static str, usize)> = Vec::new();
        for s in self.steps.iter().filter(|s| !s.agrees()) {
            let c = s.cause.unwrap_or("other");
            match out.iter_mut().find(|(n, _)| *n == c) {
                Some((_, k)) => *k += 1,
                None => out.push((c, 1)),
            }
        }
        out
    }
    pub fn step_at(&self, frame: u32) -> Option<&StepOut> {
        self.steps.iter().find(|s| s.frame == frame)
    }
}

fn class(x: f64) -> i8 {
    if x.abs() < 0.0005 {
        0
    } else if x > 0.0 {
        1
    } else {
        -1
    }
}

fn kind_of(h: &skyctl_tracking::phd2::log::Header, axis: Axis) -> Option<AlgoKind> {
    // PHD2 calls the RA algorithm "X" and the Dec algorithm "Y"
    let spec = match axis {
        Axis::Ra => h.ra_algo.as_ref(),
        Axis::Dec => h.dec_algo.as_ref(),
    }?;
    Some(spec.kind())
}

pub fn replay_axis(log: &ImportedLog, axis: Axis, make: Make, policy: Policy) -> AxisReplay {
    let mut out = AxisReplay { axis, algo: String::new(), replayable: true, steps: Vec::new(), drops: 0, drop_pulses: 0, direct_moves: 0, not_guided: 0, unjudged: 0 };
    let mut any = false;
    for sec in log.sections.iter().filter(|s| s.kind == SectionKind::Guiding) {
        let Some(kind) = kind_of(&sec.header, axis) else {
            out.replayable = false;
            continue;
        };
        if out.algo.is_empty() {
            out.algo = match &kind {
                AlgoKind::Unsupported(n) => n.clone(),
                other => format!("{other:?}").split(|c: char| !c.is_alphanumeric()).next().unwrap_or("").to_string(),
            };
        }
        let Some(mut law) = make(&kind) else {
            out.replayable = false;
            continue;
        };
        any = true;
        let (rate, cap) = match axis {
            Axis::Ra => (sec.header.x_rate, sec.header.max_ra_ms),
            Axis::Dec => (sec.header.y_rate, sec.header.max_dec_ms),
        };
        let rate_ms = rate.filter(|r| *r > 0.0).map(|r| r / 1000.0);
        let algo_name = match &kind {
            AlgoKind::Hysteresis { .. } => "hysteresis",
            AlgoKind::ResistSwitch { .. } => "resist switch",
            AlgoKind::LowPass { .. } => "lowpass",
            AlgoKind::LowPass2 { .. } => "lowpass2",
            AlgoKind::ZFilter { .. } => "zfilter",
            _ => "",
        };
        let mut since_change = 99usize;
        let mut prev_bad = false;
        // PHD2 applies a dither as a direct move of the mount (no guide algorithm): the next step row is that move, its guide distance is the
        // raw distance and the algorithms do not see it (so their memory is not touched). It is not an algorithm decision: not compared.
        // Which row that is the log does not say: it is the first of the next few whose two guide distances equal their raw distances.
        let mut dither_window = 0usize;
        for item in &sec.items {
            match item {
                Item::Event(Event::Dither { .. }) if policy.dither_is_direct => {
                    dither_window = 4;
                }
                // a row of a frame PHD2 lost and re-used (no star displacement, an error code): no guide call, the guide distance is the raw one
                Item::Step(s) if s.error_code != 0 && s.dx == 0.0 && s.dy == 0.0 => {
                    out.not_guided += 1;
                }
                Item::Step(s) if dither_window > 0 && {
                    dither_window -= 1;
                    let same = |a: f64, b: f64| (a - b).abs() < 1e-9;
                    same(s.guide(Axis::Ra), s.raw(Axis::Ra)) && same(s.guide(Axis::Dec), s.raw(Axis::Dec)) && (s.raw(Axis::Ra).abs() >= 0.05 || s.raw(Axis::Dec).abs() >= 0.05)
                } =>
                {
                    dither_window = 0;
                    out.direct_moves += 1;
                    // the lock position changed while guiding: PHD2 resets both algorithms (`Mount::NotifyGuidingDithered`), which the
                    // log shows as taking effect after the frame that follows the event and before the direct move
                    law.reset();
                    prev_bad = false;
                }
                Item::Event(Event::Resume) if policy.reset_on_resume => {
                    law.reset();
                    prev_bad = false;
                }
                Item::Event(Event::Dither { .. }) if policy.reset_on_dither => law.reset(),
                Item::Event(Event::ParamChange { axis: Some(a), algo, param, value }) if *a == axis && algo.to_ascii_lowercase() == algo_name => {
                    law.set(param, *value);
                    since_change = 0;
                }
                Item::Drop(_) => out.drops += 1,
                Item::Step(s) => {
                    let raw = s.raw(axis);
                    let ours = law.result(raw);
                    let logged = s.guide(axis);
                    let ms_logged = s.ms(axis);
                    let ms_ours = rate_ms.map(|r| {
                        let ms = (ours.abs() / r + 0.5).floor();
                        let ms = if let Some(c) = cap { ms.min(c) } else { ms };
                        ms as u32
                    });
                    let decision_ok = class(ours) == class(logged);
                    let value_ok = (ours - logged).abs() <= policy.tol + 1e-9;
                    let pulse_ok = match (ms_ours, rate_ms) {
                        (Some(m), Some(r)) => (m as f64 - ms_logged as f64).abs() <= 1.0 + 0.001 / r,
                        _ => true,
                    };
                    // The log says when a setting was changed in the window, not when PHD2's guide thread took it (a slider sends a burst, and
                    // the frame being processed may have seen some of it): the three steps after a change are run but not judged.
                    if since_change < 3 && policy.skip_after_param_change {
                        out.unjudged += 1;
                        since_change += 1;
                        prev_bad = false;
                        continue;
                    }
                    let bad = !(decision_ok && value_ok);
                    let cause = if !bad {
                        None
                    } else if since_change < 3 {
                        Some("parameter change")
                    } else if prev_bad {
                        Some("follows a disagreeing step")
                    } else if (raw.abs() - law.min_move()).abs() <= policy.tol {
                        Some("rounding at min move")
                    } else {
                        Some("other")
                    };
                    since_change = since_change.saturating_add(1);
                    prev_bad = bad;
                    out.steps.push(StepOut { frame: s.frame, raw, logged, ours, ms_logged, ms_ours, trace: law.trace(), decision_ok, value_ok, pulse_ok, cause });
                }
                _ => {}
            }
        }
    }
    if !any {
        out.replayable = false;
    }
    out
}

#[derive(Clone, Debug)]
pub struct TransformReplay {
    pub steps: usize,
    pub agree: usize,
    pub max_abs_error: f64,
    /// Frames that disagree, with the two answers.
    pub bad: Vec<(u32, (f64, f64), (f64, f64))>,
}

impl TransformReplay {
    pub fn agreement(&self) -> f64 {
        if self.steps == 0 {
            0.0
        } else {
            self.agree as f64 / self.steps as f64
        }
    }
}

/// The logged `dx, dy` through a camera-to-mount transform against the logged raw distances.
pub fn replay_transform(log: &ImportedLog, f: &dyn Fn(f64, f64, f64, f64) -> (f64, f64), tol: f64) -> TransformReplay {
    let mut t = TransformReplay { steps: 0, agree: 0, max_abs_error: 0.0, bad: Vec::new() };
    for sec in log.sections.iter().filter(|s| s.kind == SectionKind::Guiding) {
        let (Some(xa), Some(ya)) = (sec.header.x_angle_deg, sec.header.y_angle_deg) else { continue };
        for item in &sec.items {
            if let Item::Step(s) = item {
                let (ra, dec) = f(s.dx, s.dy, xa, ya);
                let e = (ra - s.ra_raw).abs().max((dec - s.dec_raw).abs());
                t.steps += 1;
                t.max_abs_error = t.max_abs_error.max(e);
                if e <= tol + 1e-9 {
                    t.agree += 1;
                } else {
                    t.bad.push((s.frame, (ra, dec), (s.ra_raw, s.dec_raw)));
                }
            }
        }
    }
    t
}

/// Root mean square of the raw distances of one axis over frames `from..=to`.
pub fn rms_raw(log: &ImportedLog, axis: Axis, from: u32, to: u32) -> Option<f64> {
    let v: Vec<f64> = log.steps().filter(|s| s.frame >= from && s.frame <= to).map(|s| s.raw(axis)).collect();
    if v.is_empty() {
        None
    } else {
        Some((v.iter().map(|x| x * x).sum::<f64>() / v.len() as f64).sqrt())
    }
}
