//! What happened here (slice 4 of docs/project/mockups-guide-log-2027-01-02/README.md): the findings of a stretch of a guide log, from five rules.
//!
//! Pure: the parsed stretches in, findings out; no file, no clock, no text (the server words a finding from its `key` and `params`, ADR 0053).
//! A finding is **advice**: nothing in the app changes a setting because of one. Every threshold below is a FIRST GUESS, written from the
//! design's rule table and a few synthetic logs, to be tuned on real logs; the numbers are named so that a tuning is one line.
//!
//! Conservative on purpose ("never act on a single measurement", in spirit): a finding needs evidence that is **sustained** (a window of
//! minutes, a share of the frames, several frames in a row), the frames of a settle are left out of what judges the guiding, and the wording
//! says "may" where the evidence is indirect (the log has no HFD, no clouds, no wind): a wrong diagnosis is worse than none.
//!
//! The rules, each at most once per stretch (the longest or worst episode, with how many there were):
//! * `polar_alignment` (Warn): in a window of at least [`PA_WINDOW_S`] at least [`PA_ONE_WAY`] of the Dec pulses go the same way, there are at
//!   least [`PA_MIN_PULSES`] of them, the drift the pulses made up for (pulse time times the calibration's Dec rate, over the window) is at
//!   least [`PA_MIN_DRIFT`] arcseconds a minute, and Dec is guided both ways (a one-way Dec mode pulses one way by design). Needs the
//!   calibration's Dec rate and the pixel scale in the log. The pole error is the drift's usual drift-alignment estimate, said as "about".
//! * `ra_oscillation` (Warn): in a window of at least [`OSC_WINDOW_S`] the RA error changes side on at least [`OSC_FLIPS`] of consecutive
//!   frames, consecutive errors are anti-correlated (lag-1 correlation at most [`OSC_AUTOCORR`]) and the RMS is at least [`OSC_MIN_RMS_PX`]
//!   (white noise changes side half the time; this is more, and big enough to matter).
//! * `star_faded` (Warn): at least [`FADE_MIN_FRAMES`] frames in a row (gaps of up to [`FADE_GAP_FRAMES`] good frames are bridged) that are lost
//!   or have an SNR under [`FADE_RATIO`] of the stretch's median SNR. The log has no HFD, so it says "cloud?" as a question.
//! * `dither_not_settled` (Warn): at least one dither ended as `Settling failed` (the guider's own word, not ours).
//! * `seeing_limited` (Info, only when nothing else was found for the stretch): at least [`SEEING_MIN_S`] of guiding with at least
//!   [`SEEING_MIN_FRAMES`] measured frames, most of the error changing from one frame to the next (the frame-to-frame share of the RMS is at
//!   least [`SEEING_SHARE`]) with no anti-correlation, and an RMS of at least [`SEEING_MIN_RMS_ARCSEC`] (or [`SEEING_MIN_RMS_PX`] pixels
//!   without a pixel scale): a guiding that is already excellent is not called limited by anything.

use crate::guideanalysis::{dither_rows, is_measured_pt, median, r3, Guiding, Pt};
use serde::Serialize;
use std::collections::BTreeMap;

pub const PA_WINDOW_S: f64 = 15.0 * 60.0;
pub const PA_STEP_S: f64 = 5.0 * 60.0;
pub const PA_ONE_WAY: f64 = 0.85;
pub const PA_MIN_PULSES: usize = 30;
/// Arcseconds a minute.
pub const PA_MIN_DRIFT: f64 = 0.5;
/// Beyond this declination the pole-error estimate divides by almost nothing: it is left out.
pub const PA_MAX_DEC_FOR_POLE: f64 = 80.0;

pub const OSC_WINDOW_S: f64 = 120.0;
pub const OSC_STEP_S: f64 = 60.0;
pub const OSC_FLIPS: f64 = 0.70;
pub const OSC_AUTOCORR: f64 = -0.35;
pub const OSC_MIN_FRAMES: usize = 30;
pub const OSC_MIN_RMS_PX: f64 = 0.3;

pub const FADE_RATIO: f64 = 0.5;
pub const FADE_MIN_FRAMES: usize = 3;
pub const FADE_GAP_FRAMES: usize = 2;
/// A stretch needs this many measured frames for its median SNR to mean anything.
pub const FADE_MIN_BASELINE: usize = 30;

pub const SEEING_MIN_S: f64 = 10.0 * 60.0;
pub const SEEING_MIN_FRAMES: usize = 100;
pub const SEEING_SHARE: f64 = 0.7;
pub const SEEING_MIN_RMS_ARCSEC: f64 = 0.5;
pub const SEEING_MIN_RMS_PX: f64 = 0.25;

/// Every message a finding may carry and the parameters each one is given (the server's catalog must have them all: a server test renders
/// each; a test here checks that a finding's keys and parameters are in this list).
pub const MESSAGE_KEYS: &[(&str, &[&str])] = &[
    ("finding.polar_alignment.north", &["minutes"]),
    ("finding.polar_alignment.south", &["minutes"]),
    ("finding.polar_alignment.evidence", &["pulses", "total", "drift", "pole", "dec"]),
    ("finding.polar_alignment.evidence_no_dec", &["pulses", "total", "drift"]),
    ("finding.polar_alignment.action", &[]),
    ("finding.ra_oscillation", &["minutes"]),
    ("finding.ra_oscillation.evidence", &["share", "rms"]),
    ("finding.ra_oscillation.evidence_px", &["share", "rms"]),
    ("finding.ra_oscillation.action", &[]),
    ("finding.star_faded", &["seconds"]),
    ("finding.star_faded.evidence", &["baseline", "low", "lost"]),
    ("finding.star_faded.action", &[]),
    ("finding.dither_not_settled", &["count", "total"]),
    ("finding.dither_not_settled.evidence", &["longest", "timeout"]),
    ("finding.dither_not_settled.evidence_no_rule", &["longest"]),
    ("finding.dither_not_settled.action", &[]),
    ("finding.seeing_limited", &[]),
    ("finding.seeing_limited.evidence", &["percent"]),
    ("finding.seeing_limited.action", &[]),
];

impl Finding {
    /// Does every key of this finding exist in [`MESSAGE_KEYS`], with its parameters given? (For the tests.)
    pub fn is_well_formed(&self) -> bool {
        [&self.key, &self.evidence_key, &self.action_key].iter().all(|k| MESSAGE_KEYS.iter().any(|(m, ps)| m == &k.as_str() && ps.iter().all(|p| self.params.contains_key(*p))))
    }
}

/// One finding of one stretch.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Finding {
    /// `polar_alignment`, `ra_oscillation`, `star_faded`, `dither_not_settled`, `seeing_limited`.
    pub rule: &'static str,
    /// `warn` or `info`.
    pub severity: &'static str,
    /// The stretch it belongs to (`g1` ...).
    pub stretch: String,
    /// The moment to link to, Unix ms UTC (a point in time has `from_ms == to_ms`).
    pub from_ms: i64,
    pub to_ms: i64,
    /// Which view shows it best: `time` or `dithers`.
    pub view: &'static str,
    /// The catalog key of the sentence (`finding.<rule>` or a variant of it) and of its evidence and advice lines; `params` are the named
    /// parameters of all three, as strings.
    pub key: String,
    pub evidence_key: String,
    pub action_key: String,
    pub params: BTreeMap<String, String>,
    /// The numbers the rule judged, for an agent and for the tests.
    pub evidence: BTreeMap<&'static str, f64>,
}

fn tstr(v: f64, places: usize) -> String {
    format!("{v:.places$}")
}

/// Minutes, whole (at least 1), for a sentence.
fn minutes(ms: i64) -> String {
    (((ms as f64) / 60_000.0).round().max(1.0) as i64).to_string()
}

/// Windows `[start, end]` (ms) of `pts` of `window_s`, stepping `step_s`, for which `ok` holds; overlapping or touching ones are merged.
fn sustained(pts: &[&Pt], window_s: f64, step_s: f64, mut ok: impl FnMut(&[&Pt]) -> bool) -> Vec<(i64, i64)> {
    let mut out: Vec<(i64, i64)> = Vec::new();
    let (Some(first), Some(last)) = (pts.first(), pts.last()) else { return out };
    let (w, st) = ((window_s * 1000.0) as i64, (step_s * 1000.0) as i64);
    let mut a = first.t_ms;
    let mut lo = 0usize;
    while a + w <= last.t_ms + 1 {
        let b = a + w;
        while lo < pts.len() && pts[lo].t_ms < a {
            lo += 1;
        }
        let hi = lo + pts[lo..].iter().take_while(|p| p.t_ms < b).count();
        if hi > lo && ok(&pts[lo..hi]) {
            match out.last_mut() {
                Some(l) if a <= l.1 => l.1 = b,
                _ => out.push((a, b)),
            }
        }
        a += st;
    }
    out
}

fn longest(ranges: &[(i64, i64)]) -> Option<(i64, i64)> {
    ranges.iter().copied().max_by_key(|r| r.1 - r.0)
}

/// Frames that judge the guiding: measured, and not part of a settle.
fn counted(g: &Guiding) -> Vec<&Pt> {
    g.pts.iter().filter(|p| !p.settling && is_measured_pt(p)).collect()
}

/// The findings of one stretch, worst first (Warn before Info, then the longer).
pub(crate) fn findings_of(g: &Guiding) -> Vec<Finding> {
    let mut out: Vec<Finding> = Vec::new();
    out.extend(polar_alignment(g));
    out.extend(ra_oscillation(g));
    out.extend(star_faded(g));
    out.extend(dither_not_settled(g));
    if out.is_empty() {
        out.extend(seeing_limited(g));
    }
    out.sort_by_key(|f| (f.severity != "warn", -(f.to_ms - f.from_ms)));
    out
}

fn base(g: &Guiding, rule: &'static str, severity: &'static str, from_ms: i64, to_ms: i64, view: &'static str) -> Finding {
    Finding {
        rule,
        severity,
        stretch: g.id.clone(),
        from_ms,
        to_ms,
        view,
        key: format!("finding.{rule}"),
        evidence_key: format!("finding.{rule}.evidence"),
        action_key: format!("finding.{rule}.action"),
        params: BTreeMap::new(),
        evidence: BTreeMap::new(),
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------

fn polar_alignment(g: &Guiding) -> Option<Finding> {
    let rate = g.dec_rate_px_s?.abs();
    let scale = g.scale?;
    if g.dec_mode.as_deref().is_some_and(|m| !m.eq_ignore_ascii_case("auto")) {
        return None;
    }
    let pts = counted(g);
    // what a window's pulses say: (drift in arcseconds a minute, pulses one way, pulses, net pulse ms); the thresholds are judged apart
    let stats = |w: &[&Pt]| -> Option<(f64, usize, usize, f64)> {
        let pulses: Vec<f64> = w.iter().map(|p| p.dec_ms).filter(|m| *m != 0.0).collect();
        if pulses.is_empty() {
            return None;
        }
        let north = pulses.iter().filter(|m| **m > 0.0).count();
        let minutes = (w.last()?.t_ms - w.first()?.t_ms) as f64 / 60_000.0;
        if minutes <= 0.0 {
            return None;
        }
        let net_ms: f64 = pulses.iter().sum();
        Some((net_ms.abs() / 1000.0 * rate * scale / minutes, north.max(pulses.len() - north), pulses.len(), net_ms))
    };
    let passes = |w: &[&Pt]| stats(w).is_some_and(|(drift, one_way, total, _)| total >= PA_MIN_PULSES && one_way as f64 >= PA_ONE_WAY * total as f64 && drift >= PA_MIN_DRIFT);
    let ranges = sustained(&pts, PA_WINDOW_S, PA_STEP_S, |w| passes(w));
    let (a, b) = longest(&ranges)?;
    let span: Vec<&Pt> = pts.iter().copied().filter(|p| p.t_ms >= a && p.t_ms <= b).collect();
    let (drift, one_way, total, net_ms) = stats(&span)?;
    let dir = if net_ms > 0.0 { "north" } else { "south" };
    let mut f = base(g, "polar_alignment", "warn", a, b, "time");
    f.key = format!("finding.polar_alignment.{dir}");
    f.params.insert("minutes".into(), minutes(b - a));
    f.params.insert("pulses".into(), one_way.to_string());
    f.params.insert("total".into(), total.to_string());
    f.params.insert("drift".into(), tstr(drift, 1));
    f.evidence.extend([("one_way_share", r3(one_way as f64 / total as f64)), ("drift_arcsec_min", r3(drift)), ("pulses", total as f64), ("windows_merged", ranges.len() as f64)]);
    match g.dec_deg.filter(|d| d.abs() <= PA_MAX_DEC_FOR_POLE) {
        Some(dec) => {
            // the drift-alignment estimate: 3.82 arcminutes of pole error per arcsecond a minute of Dec drift, over cos(declination)
            let pole = 3.8197 * drift / dec.to_radians().cos();
            f.params.insert("pole".into(), tstr(pole, 0));
            f.params.insert("dec".into(), tstr(dec, 0));
            f.evidence.insert("pole_arcmin", r3(pole));
        }
        None => f.evidence_key = "finding.polar_alignment.evidence_no_dec".into(),
    }
    Some(f)
}

// ---------------------------------------------------------------------------------------------------------------------------------

/// `(share of consecutive frames that change side, lag-1 correlation, RMS, frames)` of the RA error of consecutive measured frames.
fn ra_wobble(w: &[&Pt]) -> Option<(f64, f64, f64, usize)> {
    let e: Vec<(u32, f64)> = w.iter().filter_map(|p| p.err.map(|(ra, _)| (p.frame, ra))).collect();
    if e.len() < OSC_MIN_FRAMES {
        return None;
    }
    let (mut pairs, mut flips, mut cross, mut sq) = (0usize, 0usize, 0.0f64, 0.0f64);
    for i in 0..e.len() - 1 {
        if e[i + 1].0 != e[i].0 + 1 {
            continue;
        }
        pairs += 1;
        if e[i].1 * e[i + 1].1 < 0.0 {
            flips += 1;
        }
        cross += e[i].1 * e[i + 1].1;
        sq += e[i].1 * e[i].1;
    }
    if pairs < OSC_MIN_FRAMES - 1 || sq <= 0.0 {
        return None;
    }
    let rms = (e.iter().map(|x| x.1 * x.1).sum::<f64>() / e.len() as f64).sqrt();
    Some((flips as f64 / pairs as f64, cross / sq, rms, e.len()))
}

fn ra_oscillation(g: &Guiding) -> Option<Finding> {
    let pts = counted(g);
    let judge = |w: &[&Pt]| ra_wobble(w).filter(|(flips, ac, rms, _)| *flips >= OSC_FLIPS && *ac <= OSC_AUTOCORR && *rms >= OSC_MIN_RMS_PX);
    let ranges = sustained(&pts, OSC_WINDOW_S, OSC_STEP_S, |w| judge(w).is_some());
    let (a, b) = longest(&ranges)?;
    let span: Vec<&Pt> = pts.iter().copied().filter(|p| p.t_ms >= a && p.t_ms <= b).collect();
    let (flips, ac, rms, frames) = ra_wobble(&span)?;
    let mut f = base(g, "ra_oscillation", "warn", a, b, "time");
    f.params.insert("minutes".into(), minutes(b - a));
    f.params.insert("share".into(), tstr(flips * 100.0, 0));
    match g.scale {
        Some(s) => {
            f.params.insert("rms".into(), tstr(rms * s, 2));
        }
        None => {
            f.params.insert("rms".into(), tstr(rms, 2));
            f.evidence_key = "finding.ra_oscillation.evidence_px".into();
        }
    }
    f.evidence.extend([("flip_share", r3(flips)), ("lag1_correlation", r3(ac)), ("rms_px", r3(rms)), ("frames", frames as f64), ("episodes", ranges.len() as f64)]);
    Some(f)
}

// ---------------------------------------------------------------------------------------------------------------------------------

fn star_faded(g: &Guiding) -> Option<Finding> {
    let snrs: Vec<f64> = g.pts.iter().filter(|p| is_measured_pt(p)).map(|p| p.snr).collect();
    if snrs.len() < FADE_MIN_BASELINE {
        return None;
    }
    let baseline = median(snrs)?;
    if baseline <= 0.0 {
        return None;
    }
    let bad = |p: &Pt| !is_measured_pt(p) || p.snr < FADE_RATIO * baseline;
    // runs of bad frames, bridged over up to FADE_GAP_FRAMES good ones
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for (i, p) in g.pts.iter().enumerate() {
        if !bad(p) {
            continue;
        }
        match runs.last_mut() {
            Some(l) if i - l.1 <= FADE_GAP_FRAMES + 1 => l.1 = i,
            _ => runs.push((i, i)),
        }
    }
    let runs: Vec<(usize, usize)> = runs.into_iter().filter(|(a, b)| g.pts[*a..=*b].iter().filter(|p| bad(p)).count() >= FADE_MIN_FRAMES).collect();
    let (a, b) = *runs.iter().max_by_key(|(a, b)| g.pts[*b].t_ms - g.pts[*a].t_ms)?;
    let span = &g.pts[a..=b];
    let (t0, t1) = (span[0].t_ms, span[span.len() - 1].t_ms);
    let lost = span.iter().filter(|p| !is_measured_pt(p)).count();
    let low = span.iter().filter(|p| is_measured_pt(p)).map(|p| p.snr).fold(None::<f64>, |m, v| Some(m.map_or(v, |m| m.min(v))));
    let seconds = ((t1 - t0) as f64 / 1000.0).round().max(1.0);
    let mut f = base(g, "star_faded", "warn", t0, t1, "time");
    f.params.insert("seconds".into(), tstr(seconds, 0));
    f.params.insert("baseline".into(), tstr(baseline, 0));
    f.params.insert("low".into(), tstr(low.unwrap_or(0.0), 0));
    f.params.insert("lost".into(), lost.to_string());
    f.evidence.extend([("baseline_snr", r3(baseline)), ("lowest_snr", r3(low.unwrap_or(0.0))), ("lost_frames", lost as f64), ("seconds", seconds), ("episodes", runs.len() as f64)]);
    Some(f)
}

// ---------------------------------------------------------------------------------------------------------------------------------

fn dither_not_settled(g: &Guiding) -> Option<Finding> {
    let rows = dither_rows(g);
    let failed: Vec<_> = rows.iter().filter(|d| d.outcome == "gave_up").collect();
    let first = failed.first()?;
    let last = failed.last()?;
    let mut f = base(g, "dither_not_settled", "warn", first.t_ms, last.t_ms, "dithers");
    f.params.insert("count".into(), failed.len().to_string());
    f.params.insert("total".into(), rows.len().to_string());
    let timeout = failed.iter().find_map(|d| d.rule).map(|r| r.timeout_s);
    let longest = failed.iter().filter_map(|d| d.settle_s).fold(0.0f64, f64::max);
    f.params.insert("longest".into(), tstr(longest, 0));
    match timeout {
        Some(t) => {
            f.params.insert("timeout".into(), tstr(t, 0));
        }
        None => f.evidence_key = "finding.dither_not_settled.evidence_no_rule".into(),
    }
    f.evidence.extend([("gave_up", failed.len() as f64), ("dithers", rows.len() as f64), ("longest_s", r3(longest))]);
    Some(f)
}

// ---------------------------------------------------------------------------------------------------------------------------------

fn seeing_limited(g: &Guiding) -> Option<Finding> {
    let pts = counted(g);
    if pts.len() < SEEING_MIN_FRAMES {
        return None;
    }
    let (first, last) = (pts.first()?, pts.last()?);
    if ((last.t_ms - first.t_ms) as f64) < SEEING_MIN_S * 1000.0 {
        return None;
    }
    // both axes, adjacent measured frames only
    let (mut n, mut sq, mut dsq, mut cross) = (0usize, 0.0f64, 0.0f64, 0.0f64);
    for w in pts.windows(2) {
        if w[1].frame != w[0].frame + 1 {
            continue;
        }
        let ((a0, d0), (a1, d1)) = (w[0].err?, w[1].err?);
        n += 1;
        sq += a0 * a0 + d0 * d0;
        cross += a0 * a1 + d0 * d1;
        dsq += (a1 - a0).powi(2) + (d1 - d0).powi(2);
    }
    if n < SEEING_MIN_FRAMES - 1 || sq <= 0.0 {
        return None;
    }
    let rms = (pts.iter().filter_map(|p| p.err).map(|(a, d)| a * a + d * d).sum::<f64>() / pts.len() as f64).sqrt();
    let big_enough = match g.scale {
        Some(s) => rms * s >= SEEING_MIN_RMS_ARCSEC,
        None => rms >= SEEING_MIN_RMS_PX,
    };
    let share = (dsq / (2.0 * sq)).sqrt();
    let autocorr = cross / sq;
    if !big_enough || share < SEEING_SHARE || autocorr < OSC_AUTOCORR {
        return None;
    }
    let mut f = base(g, "seeing_limited", "info", first.t_ms, last.t_ms, "time");
    f.params.insert("percent".into(), tstr((share * 100.0).min(100.0), 0));
    f.evidence.extend([("frame_to_frame_share", r3(share)), ("lag1_correlation", r3(autocorr)), ("rms_px", r3(rms)), ("frames", pts.len() as f64)]);
    Some(f)
}
