//! The analysis of a guide log (slices 1 and 3 of docs/project/mockups-guide-log-2027-01-02/README.md): the stretches of a log, and for the
//! views "Over time", "Scatter" and "Dithers" the RMS, the decimated series (time), the points, the RMS ellipse and the histograms (scatter),
//! each dither with its settle (dithers) and the events of a range.
//!
//! Pure: text in, numbers out; no file, no clock (the caller says what time it is). The log is the one [`crate::guidelog`] writes (PHD2's
//! text format); a stretch is one `Guiding Begins` section (a calibration is a stretch of its own kind), so a calibration, a flip or a stop
//! ends one.
//!
//! What the numbers mean:
//! * The error of a frame is `RARawDistance` and `DECRawDistance` of the table, pixels of the guide camera on the mount's axes (PHD2's
//!   sign); a frame with no measurement (`ErrorCode` 5, the star lost) has none and is counted in `lost`. Arcseconds are the pixels times the
//!   section's `Pixel scale` (`null` when the log has none).
//! * RMS is `sqrt(mean(e^2))` per axis and `sqrt(mean(ra^2 + dec^2))` in total, over the measured frames of the range.
//! * **Settling**: after `SETTLING STATE CHANGE, Settling started` (logged right after frame N) every frame from N+1 up to and including the
//!   frame after which `Settling complete` or `Settling failed` is logged (a settle that never ends in the stretch runs to its last frame)
//!   is a settling frame. With `exclude_settling` (the default of the design) these frames are left out of the RMS and the peak; they
//!   stay in the series, marked, so the plot can hatch them.
//! * **Scatter**: the points are the counted frames (settling left out when asked); with more than `points` of them every n-th is kept
//!   (and the frame of the peak always), and `decimation` says so. The RMS ellipse is the second-moment matrix about the origin
//!   (`[[sum ra^2, sum ra*dec], [sum ra*dec, sum dec^2]] / n`, the same sum as the RMS): its eigenvalues are the squares of the semi-axes,
//!   the angle is that of the long axis from the RA axis (degrees, -90 to 90, counter-clockwise towards +Dec) and the elongation is long over
//!   short. The histograms of the two axes share one range and bin width; the bell is a zero-mean Gaussian with the axis's own RMS, as the
//!   count each bin would hold.
//! * **Dithers**: a dither pairs with the first `Settling complete|failed` after it and before the next dither; the rule is the last
//!   `Settle rule` line before it. It met the rule when the guider logged it complete, it did so within the timeout (one frame of slack),
//!   and every measured frame of the last `settle` seconds before that is inside the tolerance. The curve is the distance from the lock
//!   (`hypot(ra, dec)`, the error after the move) of the frames after the dither.
//! * **The series is decimated by column, never averaged**: the range is cut into at most `columns` columns of equal time; each column
//!   keeps the smallest and the largest error of each axis, so a spike of one frame is always drawn. With as many columns as frames
//!   (or more) nothing is decimated and every column is one frame.

use crate::guidelog::{parse, FrameRecord, ParsedLog};
use crate::phd2::log::{import, Header};
use serde::Serialize;

/// The most columns a series may have (the caller's `columns` is clamped to it) and its default.
pub const MAX_COLUMNS: usize = 2000;
pub const DEFAULT_COLUMNS: usize = 600;
/// The most points a scatter draws (the caller's `points` is clamped to it) and its default.
pub const MAX_POINTS: usize = 5000;
pub const DEFAULT_POINTS: usize = 1500;
/// Bins of each histogram (odd, so one bin is centred on zero).
pub const BINS: usize = 31;
/// The histogram's range, in RMS of the wider axis.
const HIST_SIGMAS: f64 = 4.0;
/// The most points of one dither's curve.
pub const CURVE_POINTS: usize = 150;
/// The most events an answer lists (`events_truncated` says when more were left out).
pub const MAX_EVENTS: usize = 1000;
/// A log is not read past this size (a night of 1 s frames is a few megabytes, the writer stops at 20 MiB).
pub const MAX_LOG_BYTES: usize = 32 * 1024 * 1024;
/// A stretch with no end line whose last frame is younger than this is still being written.
const OPEN_WITHIN_MS: i64 = 120_000;

// ---------------------------------------------------------------------------------------------------------------------------------
// Times
// ---------------------------------------------------------------------------------------------------------------------------------

/// "YYYY-MM-DD HH:MM:SS" (the log's UTC) to Unix milliseconds.
pub fn parse_utc_ms(s: &str) -> Option<i64> {
    let s = s.trim();
    let (d, t) = s.split_once(|c: char| c == ' ' || c == 'T')?;
    let mut dp = d.split('-');
    let (y, m, day): (i64, i64, i64) = (dp.next()?.parse().ok()?, dp.next()?.parse().ok()?, dp.next()?.parse().ok()?);
    let mut tp = t.trim_end_matches('Z').split(':');
    let (h, mi, se): (i64, i64, i64) = (tp.next()?.parse().ok()?, tp.next()?.parse().ok()?, tp.next()?.parse().ok()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&day) || !(0..24).contains(&h) || !(0..60).contains(&mi) || !(0..61).contains(&se) {
        return None;
    }
    // days from civil (Howard Hinnant's algorithm)
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(((days * 24 + h) * 60 + mi) * 60_000 + se * 1000)
}

/// Unix milliseconds to "YYYY-MM-DDTHH:MM:SSZ".
pub fn iso_utc(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

pub(crate) fn r3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The answers
// ---------------------------------------------------------------------------------------------------------------------------------

/// One stretch of a log: a calibration or a run of guiding.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Stretch {
    /// `g1`, `g2` ... for guiding and `c1` ... for calibrations, in the order of the file.
    pub id: String,
    /// `guiding` or `calibration`.
    pub kind: &'static str,
    pub start_utc: String,
    pub start_ms: i64,
    /// `null` for a calibration (the log keeps no end time for it) and for a stretch still being written.
    pub end_utc: Option<String>,
    pub end_ms: Option<i64>,
    /// Still being written: no end line and the last frame is recent.
    pub open: bool,
    /// Guiding: the frames of the table. Calibration: its steps.
    pub frames: u32,
    /// Frames with no measurement (guiding only).
    pub lost: u32,
    pub dithers: u32,
    /// `East` or `West`, when the log says.
    pub pier: Option<String>,
    pub pixel_scale_arcsec: Option<f64>,
    /// RMS of the whole stretch, settling left out (`null` with no measured frame); the arcsecond one needs the pixel scale.
    pub rms_px: Option<f64>,
    pub rms_arcsec: Option<f64>,
    /// Calibration: did it end as complete (`true`) or failed.
    pub ok: Option<bool>,
}

/// The stretches of a log (`GET /api/guide/logs` lists them per file).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LogStretches {
    pub stretches: Vec<Stretch>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Rms {
    pub total: f64,
    pub ra: f64,
    pub dec: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Peak {
    pub total_px: f64,
    pub ra_px: f64,
    pub dec_px: f64,
    pub t_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Summary {
    /// Rows of the table in the range.
    pub frames: u32,
    /// Frames with an error (the ones the RMS is made of, with settling left out when asked).
    pub measured: u32,
    pub lost: u32,
    pub dithers: u32,
    /// Frames that are settling (left out of `rms` and `peak` when `settling` is `exclude`).
    pub settling_frames: u32,
    pub duration_s: f64,
    pub rms_px: Option<Rms>,
    pub rms_arcsec: Option<Rms>,
    pub peak: Option<Peak>,
    /// The mean SNR of the measured frames.
    pub snr_mean: Option<f64>,
}

/// One column of the series: the range of each axis's error in its slice of time, pixels of the guide camera.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Column {
    pub t_ms: i64,
    /// Frames in the column (measured or not).
    pub n: u32,
    pub ra_min: f64,
    pub ra_max: f64,
    pub dec_min: f64,
    pub dec_max: f64,
    /// At least one frame of the column is settling.
    pub settling: bool,
    /// Frames of the column with no measurement.
    pub lost: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Decimation {
    /// What a column keeps: `min_max_per_column` (the smallest and the largest error of each axis), never a mean.
    pub method: &'static str,
    pub columns: usize,
    /// Frames of the range (the plot's points before decimation).
    pub frames: usize,
    pub decimated: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Series {
    /// The unit of the columns' errors.
    pub unit: &'static str,
    pub decimation: Decimation,
    pub columns: Vec<Column>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Event {
    pub t_ms: i64,
    /// The frame the event follows (0: before the first).
    pub frame: u32,
    /// `dither`, `settle_start`, `settle_end`, `settle_rule`, `stars_lost`, `star_replaced`, `stars_back`, `camera_lost`, `camera_back`,
    /// `calibration_in_force`, `flip`, `pause`, `resume`, `param_change`, `note`.
    pub kind: &'static str,
    /// The log's own words.
    pub text: String,
    /// `settle_end`: did it settle.
    pub settled: Option<bool>,
    /// `dither`: the move, pixels of the guide camera.
    pub dx: Option<f64>,
    pub dy: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Selection {
    pub stretch: Option<String>,
    pub from_ms: Option<i64>,
    pub to_ms: Option<i64>,
}

/// A settle rule as the log states it (`INFO: Settle rule, 1.50 px for 10 s, timeout 60 s`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Rule {
    pub tolerance_px: f64,
    pub settle_s: f64,
    pub timeout_s: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Ellipse {
    /// Semi-axes (RMS along the principal axes), pixels.
    pub major_px: f64,
    pub minor_px: f64,
    /// The long axis from the RA axis, degrees, -90 to 90 (counter-clockwise towards +Dec).
    pub angle_deg: f64,
    /// Long over short (`null` when the short axis is nil).
    pub elongation: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Histogram {
    /// Counts per bin, bins of `bin_px` from `-limit_px`.
    pub counts: Vec<u32>,
    /// What a zero-mean Gaussian of this axis's RMS would put in each bin.
    pub gauss: Vec<f64>,
    pub rms_px: f64,
    pub mean_px: f64,
    /// Frames beyond the range (counted in the end bins).
    pub outside: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Scatter {
    /// `[ra, dec]` pixels of the drawn frames.
    pub points: Vec<[f64; 2]>,
    /// Counted frames (the points before decimation).
    pub frames: u32,
    pub decimated: bool,
    /// What is kept: `every_nth` (and the peak frame).
    pub method: &'static str,
    pub ellipse: Option<Ellipse>,
    pub limit_px: f64,
    pub bin_px: f64,
    pub ra: Option<Histogram>,
    pub dec: Option<Histogram>,
}

/// One dither and its settle.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DitherRow {
    pub t_ms: i64,
    pub frame: u32,
    /// The move, pixels of the guide camera (`null` when the line could not be read).
    pub dx_px: Option<f64>,
    pub dy_px: Option<f64>,
    pub amount_px: Option<f64>,
    /// `settled`, `gave_up` (the guider logged `Settling failed`), or `unfinished` (nothing logged before the next dither or the end).
    pub outcome: &'static str,
    /// From the dither to the frame the end was logged after, seconds (`null` when unfinished).
    pub settle_s: Option<f64>,
    /// Frames from the dither to that one.
    pub frames_to_settle: u32,
    /// The largest distance from the lock of those frames, pixels.
    pub peak_px: Option<f64>,
    pub rule: Option<Rule>,
    /// Settled, within the timeout, and held inside the tolerance for the rule's time; `null` with no rule or no settle.
    pub met_rule: Option<bool>,
    /// `[seconds after the dither, distance from the lock in pixels]` of the frames after it (at most `CURVE_POINTS`).
    pub curve: Vec<[f64; 2]>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DitherSummary {
    pub count: u32,
    pub settled: u32,
    pub gave_up: u32,
    pub unfinished: u32,
    /// Dithers that met their rule.
    pub met_rule: u32,
    pub median_settle_s: Option<f64>,
    pub longest_settle_s: Option<f64>,
    /// The seconds spent settling (the sum of the settles that ended) and the range's length.
    pub time_spent_s: f64,
    pub duration_s: f64,
    pub median_amount_px: Option<f64>,
    /// The rule of the last dither (`null` for none).
    pub rule: Option<Rule>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Dithers {
    pub summary: DitherSummary,
    pub list: Vec<DitherRow>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Time,
    Scatter,
    Dithers,
    Periodic,
}

impl View {
    fn name(self) -> &'static str {
        match self {
            View::Time => "time",
            View::Scatter => "scatter",
            View::Dithers => "dithers",
            View::Periodic => "periodic",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Analysis {
    pub view: &'static str,
    /// `exclude` or `include`.
    pub settling: &'static str,
    pub stretches: Vec<Stretch>,
    pub selection: Selection,
    pub pixel_scale_arcsec: Option<f64>,
    pub summary: Summary,
    /// The view `time` only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series: Option<Series>,
    /// The view `scatter` only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scatter: Option<Scatter>,
    /// The view `dithers` only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dithers: Option<Dithers>,
    /// The view `periodic` only: the RA with the corrections undone and its periodogram (`guideperiodic`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub periodic: Option<crate::guideperiodic::Periodic>,
    pub events: Vec<Event>,
    pub events_truncated: bool,
    /// What happened here: the findings of the chosen stretches (every guiding stretch when none is chosen), whole stretches: neither the
    /// range nor the settling choice narrows them. Worst first per stretch.
    pub findings: Vec<crate::guidefindings::Finding>,
}

/// What to compute.
#[derive(Clone, Debug)]
pub struct Query {
    /// A stretch id (`g1`); `None`: every guiding stretch of the log.
    pub stretch: Option<String>,
    pub from_ms: Option<i64>,
    pub to_ms: Option<i64>,
    pub exclude_settling: bool,
    pub columns: usize,
    /// Scatter: the most points drawn.
    pub points: usize,
    /// The time now, to tell a stretch still being written from one that was cut off.
    pub now_ms: i64,
}

impl Default for Query {
    fn default() -> Self {
        Query { stretch: None, from_ms: None, to_ms: None, exclude_settling: true, columns: DEFAULT_COLUMNS, points: DEFAULT_POINTS, now_ms: 0 }
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Reading the frames
// ---------------------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub(crate) struct Pt {
    pub(crate) t_ms: i64,
    pub(crate) frame: u32,
    /// Error in pixels on the mount's axes; `None` for a frame with no measurement.
    pub(crate) err: Option<(f64, f64)>,
    pub(crate) snr: f64,
    pub(crate) settling: bool,
    /// The Dec pulse sent after the frame, signed milliseconds (Dec+ is N).
    pub(crate) dec_ms: f64,
    /// The RA pulse sent after the frame, signed milliseconds (RA+ is W).
    pub(crate) ra_ms: f64,
}

pub(crate) struct Guiding {
    pub(crate) id: String,
    pub(crate) start_ms: i64,
    pub(crate) end_ms: Option<i64>,
    pub(crate) open: bool,
    pub(crate) pts: Vec<Pt>,
    pub(crate) events: Vec<Event>,
    pub(crate) scale: Option<f64>,
    pier: Option<String>,
    dithers: u32,
    /// The Dec rate of the calibration in force (pixels per second, as the header prints it), the declination and the Dec guide mode of the stretch.
    pub(crate) dec_rate_px_s: Option<f64>,
    /// The RA rate of the calibration in force (pixels per second, the header's `xRate`).
    pub(crate) ra_rate_px_s: Option<f64>,
    pub(crate) dec_deg: Option<f64>,
    pub(crate) dec_mode: Option<String>,
    /// The mount's name in the log's header.
    pub(crate) mount: Option<String>,
}

pub(crate) fn is_measured_pt(p: &Pt) -> bool {
    p.err.is_some()
}

fn is_measured(f: &FrameRecord) -> bool {
    f.error_code != 5 && f.ra_raw.is_some() && f.dec_raw.is_some()
}

/// The frame numbers that are settling: `(after frame N, up to and including frame M)` pairs, from the `INFO:` lines.
fn settling_spans(infos: &[(u32, String)]) -> Vec<(u32, u32)> {
    let mut spans = Vec::new();
    let mut open: Option<u32> = None;
    for (n, t) in infos {
        if t.starts_with("SETTLING STATE CHANGE, Settling started") {
            open.get_or_insert(*n);
        } else if t.starts_with("SETTLING STATE CHANGE, Settling complete") || t.starts_with("SETTLING STATE CHANGE, Settling failed") {
            if let Some(a) = open.take() {
                spans.push((a, *n));
            }
        }
    }
    if let Some(a) = open {
        spans.push((a, u32::MAX));
    }
    spans
}

fn event_of(t_ms: i64, frame: u32, text: &str) -> Event {
    let mk = |kind: &'static str| Event { t_ms, frame, kind, text: text.to_string(), settled: None, dx: None, dy: None };
    if let Some(r) = text.strip_prefix("SETTLING STATE CHANGE,") {
        let r = r.trim().to_ascii_lowercase();
        return if r.contains("started") {
            mk("settle_start")
        } else {
            Event { settled: Some(r.contains("complete")), ..mk("settle_end") }
        };
    }
    if let Some(r) = text.strip_prefix("DITHER by") {
        let mut it = r.split(|c| c == ',').map(|x| x.trim().split(' ').next().unwrap_or("").parse::<f64>().ok());
        let (dx, dy) = (it.next().flatten(), it.next().flatten());
        return Event { dx, dy, ..mk("dither") };
    }
    let kind = if text.starts_with("Guide stars lost") {
        "stars_lost"
    } else if text.starts_with("Guide star replaced") {
        "star_replaced"
    } else if text.starts_with("Guide stars back") {
        "stars_back"
    } else if text.starts_with("Guide camera lost") {
        "camera_lost"
    } else if text.starts_with("Guide camera back") {
        "camera_back"
    } else if text.starts_with("Settle rule") {
        "settle_rule"
    } else if text.starts_with("Calibration in force") {
        "calibration_in_force"
    } else if text.starts_with("Meridian flip") {
        "flip"
    } else if text.eq_ignore_ascii_case("Server received PAUSE") {
        "pause"
    } else if text.eq_ignore_ascii_case("Server received RESUME") {
        "resume"
    } else if text.starts_with("Guiding parameter change") {
        "param_change"
    } else {
        "note"
    };
    mk(kind)
}

fn pixel_scale(settings: &[String], header: Option<&Header>) -> Option<f64> {
    header.and_then(|h| h.pixel_scale_arcsec).or_else(|| {
        settings.iter().find_map(|l| {
            let v = l.strip_prefix("Pixel scale =")?;
            v.split_whitespace().next()?.parse::<f64>().ok()
        })
    }).filter(|s| s.is_finite() && *s > 0.0)
}

pub(crate) fn read_guiding(log: &ParsedLog, headers: &[&Header], now_ms: i64) -> Vec<Guiding> {
    let mut out = Vec::new();
    for (i, sec) in log.sections.iter().enumerate() {
        let Some(start_ms) = parse_utc_ms(&sec.begins_at) else { continue };
        let spans = settling_spans(&sec.infos);
        let mut pts = Vec::with_capacity(sec.frames.len());
        for f in &sec.frames {
            let t_ms = start_ms + (f.time_s * 1000.0).round() as i64;
            let settling = spans.iter().any(|(a, b)| f.frame > *a && f.frame <= *b);
            let err = if is_measured(f) { Some((f.ra_raw.unwrap_or(0.0), f.dec_raw.unwrap_or(0.0))) } else { None };
            pts.push(Pt { t_ms, frame: f.frame, err, snr: f.snr, settling, dec_ms: f.dec_ms, ra_ms: f.ra_ms });
        }
        let time_of = |n: u32| -> i64 {
            if n == 0 {
                return start_ms;
            }
            pts.iter().find(|p| p.frame == n).map(|p| p.t_ms).unwrap_or(start_ms)
        };
        let mut events: Vec<Event> = Vec::new();
        // a flip logged between two sections belongs at the start of the one that follows
        for (after, t) in &log.notes {
            if *after == i {
                events.push(event_of(start_ms, 0, t));
            }
        }
        for (n, t) in &sec.infos {
            events.push(event_of(time_of(*n), *n, t));
        }
        let dithers = events.iter().filter(|e| e.kind == "dither").count() as u32;
        let last_ms = pts.last().map(|p| p.t_ms).unwrap_or(start_ms);
        let end_ms = sec.ends_at.as_deref().and_then(parse_utc_ms);
        let is_last = i + 1 == log.sections.len();
        let open = sec.ends_at.is_none() && is_last && now_ms > 0 && now_ms - last_ms <= OPEN_WITHIN_MS;
        let end_ms = if open { None } else { end_ms.or(Some(last_ms)) };
        let h = headers.get(i).copied();
        out.push(Guiding {
            id: format!("g{}", out.len() + 1),
            start_ms,
            end_ms,
            open,
            pts,
            events,
            scale: pixel_scale(&sec.settings, h),
            pier: h.and_then(|h| h.pier_side.clone()),
            dithers,
            dec_rate_px_s: h.and_then(|h| h.y_rate).filter(|r| r.is_finite() && *r != 0.0),
            ra_rate_px_s: h.and_then(|h| h.x_rate).filter(|r| r.is_finite() && *r != 0.0),
            dec_deg: h.and_then(|h| h.dec_deg),
            dec_mode: h.and_then(|h| h.dec_mode.clone()),
            mount: h.and_then(|h| h.mount.clone()).filter(|m| !m.is_empty()),
        });
    }
    out
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Numbers
// ---------------------------------------------------------------------------------------------------------------------------------

fn rms_of<'a>(pts: impl Iterator<Item = &'a Pt>) -> Option<Rms> {
    let (mut n, mut sa, mut sd) = (0u32, 0.0f64, 0.0f64);
    for p in pts {
        if let Some((a, d)) = p.err {
            n += 1;
            sa += a * a;
            sd += d * d;
        }
    }
    (n > 0).then(|| {
        let n = n as f64;
        Rms { total: ((sa + sd) / n).sqrt(), ra: (sa / n).sqrt(), dec: (sd / n).sqrt() }
    })
}

fn scaled(r: Rms, s: f64) -> Rms {
    Rms { total: r3(r.total * s), ra: r3(r.ra * s), dec: r3(r.dec * s) }
}

fn rounded(r: Rms) -> Rms {
    scaled(r, 1.0)
}

/// The columns of a series: at most `columns`, each the smallest and the largest error of each axis in its slice of time.
fn decimate(pts: &[&Pt], columns: usize) -> Series {
    let columns = columns.clamp(1, MAX_COLUMNS);
    let mut out: Vec<Column> = Vec::new();
    if pts.len() <= columns {
        for p in pts {
            let (a, d) = p.err.unwrap_or((0.0, 0.0));
            out.push(Column { t_ms: p.t_ms, n: 1, ra_min: r3(a), ra_max: r3(a), dec_min: r3(d), dec_max: r3(d), settling: p.settling, lost: u32::from(p.err.is_none()) });
        }
        // a frame with no measurement is a gap, not a zero (the summary counts it)
        out.retain(|c| c.lost == 0);
        return Series { unit: "px", decimation: Decimation { method: "min_max_per_column", columns: out.len(), frames: pts.len(), decimated: false }, columns: out };
    }
    let (t0, t1) = (pts.first().map(|p| p.t_ms).unwrap_or(0), pts.last().map(|p| p.t_ms).unwrap_or(0));
    let span = (t1 - t0).max(1) as f64;
    let mut cols: Vec<Option<Column>> = vec![None; columns];
    for p in pts {
        let k = (((p.t_ms - t0) as f64 / span) * columns as f64) as usize;
        let k = k.min(columns - 1);
        match (&mut cols[k], p.err) {
            (slot @ None, Some((a, d))) => *slot = Some(Column { t_ms: p.t_ms, n: 1, ra_min: a, ra_max: a, dec_min: d, dec_max: d, settling: p.settling, lost: 0 }),
            (slot @ None, None) => *slot = Some(Column { t_ms: p.t_ms, n: 1, ra_min: f64::INFINITY, ra_max: f64::NEG_INFINITY, dec_min: f64::INFINITY, dec_max: f64::NEG_INFINITY, settling: p.settling, lost: 1 }),
            (Some(c), e) => {
                c.n += 1;
                c.settling |= p.settling;
                match e {
                    Some((a, d)) => {
                        c.ra_min = c.ra_min.min(a);
                        c.ra_max = c.ra_max.max(a);
                        c.dec_min = c.dec_min.min(d);
                        c.dec_max = c.dec_max.max(d);
                    }
                    None => c.lost += 1,
                }
            }
        }
    }
    for c in cols.into_iter().flatten() {
        if c.ra_min.is_finite() {
            out.push(Column { ra_min: r3(c.ra_min), ra_max: r3(c.ra_max), dec_min: r3(c.dec_min), dec_max: r3(c.dec_max), ..c });
        }
    }
    Series { unit: "px", decimation: Decimation { method: "min_max_per_column", columns: out.len(), frames: pts.len(), decimated: true }, columns: out }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The two entry points
// ---------------------------------------------------------------------------------------------------------------------------------

fn stretches_of(log: &ParsedLog, guiding: &[Guiding]) -> Vec<Stretch> {
    let mut v: Vec<Stretch> = Vec::new();
    for g in guiding {
        let measured = || g.pts.iter().filter(|p| !p.settling);
        let rms = rms_of(measured());
        v.push(Stretch {
            id: g.id.clone(),
            kind: "guiding",
            start_utc: iso_utc(g.start_ms),
            start_ms: g.start_ms,
            end_utc: g.end_ms.map(iso_utc),
            end_ms: g.end_ms,
            open: g.open,
            frames: g.pts.len() as u32,
            lost: g.pts.iter().filter(|p| p.err.is_none()).count() as u32,
            dithers: g.dithers,
            pier: g.pier.clone(),
            pixel_scale_arcsec: g.scale.map(r3),
            rms_px: rms.map(|r| r3(r.total)),
            rms_arcsec: rms.zip(g.scale).map(|(r, s)| r3(r.total * s)),
            ok: None,
        });
    }
    for (i, c) in log.calibrations.iter().enumerate() {
        let Some(start_ms) = parse_utc_ms(&c.begins_at) else { continue };
        v.push(Stretch {
            id: format!("c{}", i + 1),
            kind: "calibration",
            start_utc: iso_utc(start_ms),
            start_ms,
            end_utc: None,
            end_ms: None,
            open: false,
            frames: c.steps.len() as u32,
            lost: 0,
            dithers: 0,
            pier: None,
            pixel_scale_arcsec: None,
            rms_px: None,
            rms_arcsec: None,
            ok: Some(c.summary.iter().any(|l| l.starts_with("Calibration complete"))),
        });
    }
    v.sort_by_key(|s| s.start_ms);
    v
}

/// The stretches of a log.
pub fn stretches(text: &str, now_ms: i64) -> LogStretches {
    let (log, imported) = (parse(text), import(text));
    let headers: Vec<&Header> = imported.guiding().map(|s| &s.header).collect();
    let guiding = read_guiding(&log, &headers, now_ms);
    LogStretches { stretches: stretches_of(&log, &guiding) }
}

/// The view "Over time" for a range of a log: the stretches, the numbers of the range, the decimated series and the events.
pub fn analyse_time(text: &str, q: &Query) -> Analysis {
    analyse(text, q, View::Time)
}

/// One view of a range of a log: the stretches, the numbers of the range (the same on every view), the events, and what the view adds.
pub fn analyse(text: &str, q: &Query, view: View) -> Analysis {
    let (log, imported) = (parse(text), import(text));
    let headers: Vec<&Header> = imported.guiding().map(|s| &s.header).collect();
    let guiding = read_guiding(&log, &headers, q.now_ms);
    let all = stretches_of(&log, &guiding);
    let chosen: Vec<&Guiding> = guiding.iter().filter(|g| q.stretch.as_ref().is_none_or(|id| *id == g.id)).collect();
    let in_range = |t: i64| q.from_ms.is_none_or(|f| t >= f) && q.to_ms.is_none_or(|e| t <= e);
    let pts: Vec<&Pt> = chosen.iter().flat_map(|g| g.pts.iter()).filter(|p| in_range(p.t_ms)).collect();

    let counted = || pts.iter().copied().filter(|p| !(q.exclude_settling && p.settling));
    let rms = rms_of(counted());
    let scale = chosen.iter().find_map(|g| g.scale);
    let peak = counted().filter_map(|p| p.err.map(|(a, d)| (a, d, p.t_ms))).map(|(a, d, t)| (a.hypot(d), a, d, t)).fold(None::<(f64, f64, f64, i64)>, |m, x| match m {
        Some(b) if b.0 >= x.0 => Some(b),
        _ => Some(x),
    });
    let snrs: Vec<f64> = counted().filter(|p| p.err.is_some()).map(|p| p.snr).collect();
    let mut events: Vec<Event> = chosen.iter().flat_map(|g| g.events.iter()).filter(|e| in_range(e.t_ms)).cloned().collect();
    events.sort_by_key(|e| e.t_ms);
    let events_truncated = events.len() > MAX_EVENTS;
    events.truncate(MAX_EVENTS);
    let dithers = events.iter().filter(|e| e.kind == "dither").count() as u32;
    let summary = Summary {
        frames: pts.len() as u32,
        measured: counted().filter(|p| p.err.is_some()).count() as u32,
        lost: pts.iter().filter(|p| p.err.is_none()).count() as u32,
        dithers,
        settling_frames: pts.iter().filter(|p| p.settling).count() as u32,
        duration_s: match (pts.first(), pts.last()) {
            (Some(a), Some(b)) => r3((b.t_ms - a.t_ms) as f64 / 1000.0),
            _ => 0.0,
        },
        rms_px: rms.map(rounded),
        rms_arcsec: rms.zip(scale).map(|(r, s)| scaled(r, s)),
        peak: peak.map(|(t, a, d, ms)| Peak { total_px: r3(t), ra_px: r3(a), dec_px: r3(d), t_ms: ms }),
        snr_mean: (!snrs.is_empty()).then(|| r3(snrs.iter().sum::<f64>() / snrs.len() as f64)),
    };
    let series = (view == View::Time).then(|| decimate(&pts, q.columns));
    let scatter = (view == View::Scatter).then(|| scatter_of(counted(), q.points));
    let dithers = (view == View::Dithers).then(|| {
        let mut rows: Vec<DitherRow> = Vec::new();
        for g in &chosen {
            rows.extend(dither_rows(g).into_iter().filter(|d| in_range(d.t_ms)));
        }
        rows.sort_by_key(|d| d.t_ms);
        let duration_s = summary.duration_s;
        Dithers { summary: dither_summary(&rows, duration_s), list: rows }
    });
    let periodic = (view == View::Periodic).then(|| periodic_of(&chosen, &in_range, q.exclude_settling, scale, q.columns));
    Analysis {
        view: view.name(),
        settling: if q.exclude_settling { "exclude" } else { "include" },
        stretches: all,
        selection: Selection { stretch: q.stretch.clone(), from_ms: q.from_ms, to_ms: q.to_ms },
        pixel_scale_arcsec: scale.map(r3),
        summary,
        series,
        scatter,
        dithers,
        periodic,
        events,
        events_truncated,
        findings: chosen.iter().flat_map(|g| crate::guidefindings::findings_of(g)).collect(),
    }
}

/// The periodic error of the chosen stretches in the range: each stretch's RA is rebuilt with its own calibration's rate; a stretch whose
/// log has none is left out, and with none at all the view says so (a rate is never guessed).
fn periodic_of(chosen: &[&Guiding], in_range: &dyn Fn(i64) -> bool, exclude_settling: bool, scale: Option<f64>, columns: usize) -> crate::guideperiodic::Periodic {
    use crate::guideperiodic as gp;
    let mut segs: Vec<gp::Segment> = Vec::new();
    let mut rates: Vec<f64> = Vec::new();
    for g in chosen {
        let Some(rate) = g.ra_rate_px_s.map(f64::abs) else { continue };
        rates.push(rate);
        let frames: Vec<gp::Frame> = g.pts.iter().filter(|p| in_range(p.t_ms)).map(|p| gp::Frame { t_ms: p.t_ms, ra_px: p.err.map(|e| e.0), ra_ms: p.ra_ms, settling: p.settling }).collect();
        segs.extend(gp::reconstruct(&frames, rate, exclude_settling));
    }
    let mount = chosen.iter().find_map(|g| g.mount.clone());
    let Some(rate) = rates.first().copied() else { return gp::Periodic { mount, ..gp::Periodic::unavailable("no_rate", None) } };
    segs.sort_by_key(|s| s.t_ms.first().copied().unwrap_or(0));
    gp::Periodic { mount, ..gp::analyse(&segs, rate, scale, columns) }
}

/// The findings of every guiding stretch of a log that has closed (`open` ones are left out: a stretch still being written is not judged).
pub fn closed_findings(text: &str, now_ms: i64) -> Vec<crate::guidefindings::Finding> {
    let (log, imported) = (parse(text), import(text));
    let headers: Vec<&Header> = imported.guiding().map(|s| &s.header).collect();
    read_guiding(&log, &headers, now_ms).iter().filter(|g| !g.open).flat_map(crate::guidefindings::findings_of).collect()
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Scatter
// ---------------------------------------------------------------------------------------------------------------------------------

/// The error function (Abramowitz and Stegun 7.1.26, error under 1.5e-7: the bell of a histogram needs no more).
fn erf(x: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.327_591_1 * x.abs());
    let y = 1.0 - (((((1.061_405_429 * t - 1.453_152_027) * t) + 1.421_413_741) * t - 0.284_496_736) * t + 0.254_829_592) * t * (-x * x).exp();
    y.copysign(x)
}

/// The share of a zero-mean normal of `sigma` that falls in `[a, b]`.
fn normal_share(a: f64, b: f64, sigma: f64) -> f64 {
    if sigma <= 0.0 {
        return if a <= 0.0 && 0.0 < b { 1.0 } else { 0.0 };
    }
    let cdf = |x: f64| 0.5 * (1.0 + erf(x / (sigma * std::f64::consts::SQRT_2)));
    cdf(b) - cdf(a)
}

/// The RMS ellipse of errors about the origin: see the header.
pub fn ellipse_of(errs: &[(f64, f64)]) -> Option<Ellipse> {
    if errs.is_empty() {
        return None;
    }
    let n = errs.len() as f64;
    let (mut saa, mut sad, mut sdd) = (0.0, 0.0, 0.0);
    for (a, d) in errs {
        saa += a * a;
        sad += a * d;
        sdd += d * d;
    }
    let (m11, m12, m22) = (saa / n, sad / n, sdd / n);
    let mean = (m11 + m22) / 2.0;
    let half = (((m11 - m22) / 2.0).powi(2) + m12 * m12).sqrt();
    let (l1, l2) = (mean + half, (mean - half).max(0.0));
    let mut angle = 0.5 * (2.0 * m12).atan2(m11 - m22).to_degrees();
    if half < 1e-12 {
        angle = 0.0;
    }
    if angle > 90.0 {
        angle -= 180.0;
    }
    if angle <= -90.0 {
        angle += 180.0;
    }
    let (major, minor) = (l1.sqrt(), l2.sqrt());
    Some(Ellipse { major_px: r3(major), minor_px: r3(minor), angle_deg: (angle * 10.0).round() / 10.0, elongation: (minor > 1e-9).then(|| r3(major / minor)) })
}

fn histogram(vals: &[f64], limit: f64, bin: f64) -> Histogram {
    let n = vals.len() as f64;
    let mean = vals.iter().sum::<f64>() / n;
    let rms = (vals.iter().map(|v| v * v).sum::<f64>() / n).sqrt();
    let mut counts = vec![0u32; BINS];
    let mut outside = 0;
    for v in vals {
        let k = ((v + limit) / bin).floor();
        if k < 0.0 || k >= BINS as f64 {
            outside += 1;
        }
        counts[(k.max(0.0) as usize).min(BINS - 1)] += 1;
    }
    let gauss = (0..BINS).map(|i| r3(n * normal_share(-limit + i as f64 * bin, -limit + (i + 1) as f64 * bin, rms))).collect();
    Histogram { counts, gauss, rms_px: r3(rms), mean_px: r3(mean), outside }
}

fn scatter_of<'a>(counted: impl Iterator<Item = &'a Pt>, max_points: usize) -> Scatter {
    let max_points = max_points.clamp(1, MAX_POINTS);
    let errs: Vec<(f64, f64)> = counted.filter_map(|p| p.err).collect();
    let frames = errs.len();
    let mut keep: Vec<usize> = if frames <= max_points { (0..frames).collect() } else { (0..max_points).map(|i| i * frames / max_points).collect() };
    if frames > max_points {
        // the worst frame is always drawn
        if let Some(pk) = errs.iter().enumerate().max_by(|a, b| (a.1 .0.hypot(a.1 .1)).total_cmp(&b.1 .0.hypot(b.1 .1))).map(|x| x.0) {
            if !keep.contains(&pk) {
                keep.push(pk);
            }
        }
    }
    let points: Vec<[f64; 2]> = keep.iter().map(|&i| [r3(errs[i].0), r3(errs[i].1)]).collect();
    let rms_max = if frames == 0 {
        0.0
    } else {
        let n = frames as f64;
        let (sa, sd) = errs.iter().fold((0.0, 0.0), |(a, d), e| (a + e.0 * e.0, d + e.1 * e.1));
        (sa / n).sqrt().max((sd / n).sqrt())
    };
    let limit = if rms_max > 0.0 { HIST_SIGMAS * rms_max } else { 1.0 };
    let bin = 2.0 * limit / BINS as f64;
    let (ra, dec): (Vec<f64>, Vec<f64>) = errs.iter().copied().unzip();
    Scatter {
        points,
        frames: frames as u32,
        decimated: frames > max_points,
        method: "every_nth",
        ellipse: ellipse_of(&errs),
        limit_px: r3(limit),
        bin_px: (bin * 1e6).round() / 1e6,
        ra: (frames > 0).then(|| histogram(&ra, limit, bin)),
        dec: (frames > 0).then(|| histogram(&dec, limit, bin)),
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Dithers
// ---------------------------------------------------------------------------------------------------------------------------------

/// `Settle rule, 1.50 px for 10 s, timeout 60 s`.
fn parse_rule(text: &str) -> Option<Rule> {
    let r = text.strip_prefix("Settle rule,")?;
    let mut w = r.split_whitespace();
    let tol: f64 = w.next()?.parse().ok()?;
    (w.next()? == "px" && w.next()? == "for").then_some(())?;
    let settle: f64 = w.next()?.parse().ok()?;
    (w.next()? == "s," && w.next()? == "timeout").then_some(())?;
    let timeout: f64 = w.next()?.parse().ok()?;
    Some(Rule { tolerance_px: tol, settle_s: settle, timeout_s: timeout })
}

pub(crate) fn median(mut v: Vec<f64>) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    let m = v.len() / 2;
    Some(if v.len() % 2 == 1 { v[m] } else { (v[m - 1] + v[m]) / 2.0 })
}

/// The dithers of one stretch with their settles (see the header).
pub(crate) fn dither_rows(g: &Guiding) -> Vec<DitherRow> {
    let frame_dt_s = median(g.pts.windows(2).map(|w| (w[1].t_ms - w[0].t_ms) as f64 / 1000.0).filter(|d| *d > 0.0).collect()).unwrap_or(0.0);
    let mut rows = Vec::new();
    let mut rule: Option<Rule> = None;
    for (i, e) in g.events.iter().enumerate() {
        if e.kind == "settle_rule" {
            rule = parse_rule(&e.text).or(rule);
            continue;
        }
        if e.kind != "dither" {
            continue;
        }
        // the end of this settle: the first end after the dither, unless another dither comes first
        let mut end: Option<&Event> = None;
        for n in &g.events[i + 1..] {
            if n.kind == "dither" {
                break;
            }
            if n.kind == "settle_end" {
                end = Some(n);
                break;
            }
        }
        let last = end.map(|n| n.frame).unwrap_or_else(|| {
            let next_dither = g.events[i + 1..].iter().find(|n| n.kind == "dither").map(|n| n.frame);
            next_dither.unwrap_or(u32::MAX)
        });
        let span: Vec<&Pt> = g.pts.iter().filter(|p| p.frame > e.frame && p.frame <= last).collect();
        let dist = |p: &&Pt| p.err.map(|(a, d)| a.hypot(d));
        let peak = span.iter().filter_map(dist).fold(None::<f64>, |m, v| Some(m.map_or(v, |m| m.max(v))));
        let settle_s = end.map(|n| (n.t_ms - e.t_ms) as f64 / 1000.0);
        let outcome = match end.and_then(|n| n.settled) {
            Some(true) => "settled",
            Some(false) => "gave_up",
            None => "unfinished",
        };
        let met_rule = match (outcome, rule, settle_s) {
            ("settled", Some(r), Some(s)) => {
                let within = s <= r.timeout_s + frame_dt_s;
                let tail_from = end.map(|n| n.t_ms).unwrap_or(0) - (r.settle_s * 1000.0) as i64;
                let held = span.iter().filter(|p| p.t_ms >= tail_from).all(|p| dist(p).is_none_or(|d| d <= r.tolerance_px));
                Some(within && held)
            }
            _ => None,
        };
        let mut curve: Vec<[f64; 2]> = span.iter().filter_map(|p| dist(p).map(|d| [r3((p.t_ms - e.t_ms) as f64 / 1000.0), r3(d)])).collect();
        if curve.len() > CURVE_POINTS {
            let n = curve.len();
            curve = (0..CURVE_POINTS).map(|k| curve[k * (n - 1) / (CURVE_POINTS - 1)]).collect();
        }
        rows.push(DitherRow {
            t_ms: e.t_ms,
            frame: e.frame,
            dx_px: e.dx.map(r3),
            dy_px: e.dy.map(r3),
            amount_px: e.dx.zip(e.dy).map(|(x, y)| r3(x.hypot(y))),
            outcome,
            settle_s: settle_s.map(r3),
            frames_to_settle: span.len() as u32,
            peak_px: peak.map(r3),
            rule,
            met_rule,
            curve,
        });
    }
    rows
}

fn dither_summary(rows: &[DitherRow], duration_s: f64) -> DitherSummary {
    let ended: Vec<f64> = rows.iter().filter_map(|d| d.settle_s).collect();
    DitherSummary {
        count: rows.len() as u32,
        settled: rows.iter().filter(|d| d.outcome == "settled").count() as u32,
        gave_up: rows.iter().filter(|d| d.outcome == "gave_up").count() as u32,
        unfinished: rows.iter().filter(|d| d.outcome == "unfinished").count() as u32,
        met_rule: rows.iter().filter(|d| d.met_rule == Some(true)).count() as u32,
        median_settle_s: median(ended.clone()).map(r3),
        longest_settle_s: ended.iter().copied().fold(None::<f64>, |m, v| Some(m.map_or(v, |m| m.max(v)))).map(r3),
        time_spent_s: r3(ended.iter().sum()),
        duration_s,
        median_amount_px: median(rows.iter().filter_map(|d| d.amount_px).collect()).map(r3),
        rule: rows.iter().rev().find_map(|d| d.rule),
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guidelog::{GuideLogWriter, GuidingStart, LogEvent, LogHeader};
    use crate::starcal::GuideSource;

    impl Analysis {
        fn series(&self) -> &Series {
            self.series.as_ref().expect("the time view")
        }
    }

    fn writer() -> GuideLogWriter {
        GuideLogWriter::new(&LogHeader { app_version: "t".into(), enabled_at: "2027-01-01 20:00:00".into(), profile: "p".into(), camera: "c".into(), mount: "m".into(), source: GuideSource::GuideCamera })
    }

    fn begins(w: &mut GuideLogWriter, at: &str, scale: f64) {
        w.guiding_begins(&GuidingStart { begins_at: at.into(), exposure_ms: 1000.0, pixel_scale_arcsec: scale, binning: 1, focal_mm: 240.0, dec_deg: Some(20.0), pier: Some(crate::starcal::PierSide::West), setup: None }, "m");
    }

    fn frame(w: &mut GuideLogWriter, n: u32, ra: f64, dec: f64) {
        w.frame(&FrameRecord { frame: n, time_s: n as f64, dx: Some(ra), dy: Some(dec), ra_raw: Some(ra), dec_raw: Some(dec), ra_guide: Some(0.0), dec_guide: Some(0.0), ra_ms: 0.0, dec_ms: 0.0, mass: 1000.0, snr: 20.0, error_code: 0 });
    }

    fn lost(w: &mut GuideLogWriter, n: u32) {
        w.frame(&FrameRecord { frame: n, time_s: n as f64, dx: None, dy: None, ra_raw: None, dec_raw: None, ra_guide: None, dec_guide: None, ra_ms: 0.0, dec_ms: 0.0, mass: 0.0, snr: 0.0, error_code: 5 });
    }

    /// 12 frames at 2"/px: frames 1 to 4 are (0.5, 0.0), a dither after 4 makes frames 5 to 7 large (3.0, 4.0) and settle complete after 7,
    /// frames 8 to 11 are (0.0, 0.5), frame 12 is lost.
    fn sample() -> String {
        let mut w = writer();
        begins(&mut w, "2027-01-01 21:00:00", 2.0);
        for n in 1..=4 { frame(&mut w, n, 0.5, 0.0); }
        w.event(&LogEvent::SettleStart);
        w.event(&LogEvent::Dither { dx: 1.5, dy: -2.0, lock_x: 10.0, lock_y: 20.0 });
        for n in 5..=7 { frame(&mut w, n, 3.0, 4.0); }
        w.event(&LogEvent::SettleEnd { settled: true });
        for n in 8..=11 { frame(&mut w, n, 0.0, 0.5); }
        lost(&mut w, 12);
        w.event(&LogEvent::StarsLost);
        w.guiding_ends("2027-01-01 21:00:13");
        w.take()
    }

    fn q() -> Query {
        Query { now_ms: parse_utc_ms("2027-01-01 22:00:00").unwrap(), ..Query::default() }
    }

    #[test]
    fn times_round_trip() {
        let ms = parse_utc_ms("2027-01-01 21:00:05").unwrap();
        assert_eq!(iso_utc(ms), "2027-01-01T21:00:05Z");
        assert_eq!(iso_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(parse_utc_ms("2000-03-01 00:00:00"), Some(951_868_800_000));
        assert_eq!(parse_utc_ms("nonsense"), None);
        assert_eq!(parse_utc_ms("2027-13-01 00:00:00"), None);
    }

    #[test]
    fn rms_leaves_settling_out_as_the_design_says() {
        let a = analyse_time(&sample(), &q());
        // measured frames: 1-4 (0.5,0), 8-11 (0,0.5); frames 5-7 settle (after frame 4 up to and including frame 7)
        assert_eq!(a.settling, "exclude");
        assert_eq!((a.summary.frames, a.summary.measured, a.summary.lost, a.summary.settling_frames), (12, 8, 1, 3));
        let px = a.summary.rms_px.unwrap();
        assert!((px.ra - (4.0f64 * 0.25 / 8.0).sqrt()).abs() < 1e-3, "{px:?}");
        assert!((px.dec - (4.0f64 * 0.25 / 8.0).sqrt()).abs() < 1e-3);
        assert!((px.total - 0.5).abs() < 1e-3);
        let arc = a.summary.rms_arcsec.unwrap();
        assert!((arc.total - 1.0).abs() < 1e-3, "2 arcsec per pixel: {arc:?}");
        assert_eq!(a.pixel_scale_arcsec, Some(2.0));
        assert_eq!(a.summary.dithers, 1);
        let p = a.summary.peak.unwrap();
        assert!((p.total_px - 0.5).abs() < 1e-3, "the settling frames are not the peak");
    }

    #[test]
    fn counting_the_settling_brings_the_dither_back_in() {
        let a = analyse_time(&sample(), &Query { exclude_settling: false, ..q() });
        assert_eq!(a.settling, "include");
        assert_eq!(a.summary.measured, 11);
        // sum of squares: 4 * 0.25 (RA) + 3 * 9 + 4 * 0.25 (Dec) + 3 * 16 over 11 frames
        let want = ((4.0 * 0.25 + 3.0 * 9.0 + 4.0 * 0.25 + 3.0 * 16.0) / 11.0f64).sqrt();
        assert!((a.summary.rms_px.unwrap().total - want).abs() < 2e-3);
        assert!((a.summary.peak.unwrap().total_px - 5.0).abs() < 1e-3);
    }

    #[test]
    fn a_settle_that_never_ends_runs_to_the_last_frame() {
        let mut w = writer();
        begins(&mut w, "2027-01-01 21:00:00", 2.0);
        frame(&mut w, 1, 0.1, 0.1);
        w.event(&LogEvent::SettleStart);
        frame(&mut w, 2, 9.0, 9.0);
        frame(&mut w, 3, 9.0, 9.0);
        let a = analyse_time(&w.take(), &q());
        assert_eq!((a.summary.settling_frames, a.summary.measured), (2, 1));
    }

    #[test]
    fn a_failed_settle_also_ends_the_settling() {
        let mut w = writer();
        begins(&mut w, "2027-01-01 21:00:00", 2.0);
        frame(&mut w, 1, 0.1, 0.1);
        w.event(&LogEvent::SettleStart);
        frame(&mut w, 2, 9.0, 9.0);
        w.event(&LogEvent::SettleEnd { settled: false });
        frame(&mut w, 3, 0.2, 0.2);
        let a = analyse_time(&w.take(), &q());
        assert_eq!(a.summary.settling_frames, 1);
        let end = a.events.iter().find(|e| e.kind == "settle_end").unwrap();
        assert_eq!(end.settled, Some(false));
    }

    #[test]
    fn the_stretches_have_their_times_frames_and_kind() {
        let mut w = writer();
        w.calibration_failed("2027-01-01 20:50:00", &[], "too little motion");
        begins(&mut w, "2027-01-01 21:00:00", 2.0);
        frame(&mut w, 1, 0.5, 0.5);
        w.guiding_ends("2027-01-01 21:05:00");
        begins(&mut w, "2027-01-01 21:10:00", 2.0);
        frame(&mut w, 1, 1.0, 0.0);
        let text = w.take();
        let s = stretches(&text, parse_utc_ms("2027-01-01 21:10:30").unwrap()).stretches;
        assert_eq!(s.iter().map(|x| (x.id.as_str(), x.kind)).collect::<Vec<_>>(), vec![("c1", "calibration"), ("g1", "guiding"), ("g2", "guiding")]);
        assert_eq!(s[0].ok, Some(false));
        assert_eq!(s[1].start_utc, "2027-01-01T21:00:00Z");
        assert_eq!(s[1].end_utc.as_deref(), Some("2027-01-01T21:05:00Z"));
        assert!(!s[1].open);
        assert_eq!(s[1].pier.as_deref(), Some("West"));
        assert!(s[2].open && s[2].end_utc.is_none(), "no end line and a frame 30 s ago: still being written");
        // the same log read much later: cut off, ends at its last frame
        let later = stretches(&text, parse_utc_ms("2027-01-02 00:00:00").unwrap()).stretches;
        assert!(!later[2].open);
        assert_eq!(later[2].end_utc.as_deref(), Some("2027-01-01T21:10:01Z"));
        assert_eq!(s[2].rms_arcsec, Some(2.0));
    }

    #[test]
    fn a_stretch_and_a_range_narrow_the_numbers() {
        let mut w = writer();
        begins(&mut w, "2027-01-01 21:00:00", 1.0);
        for n in 1..=4 { frame(&mut w, n, 1.0, 0.0); }
        w.guiding_ends("2027-01-01 21:00:10");
        begins(&mut w, "2027-01-01 21:10:00", 1.0);
        for n in 1..=4 { frame(&mut w, n, 3.0, 0.0); }
        w.guiding_ends("2027-01-01 21:10:10");
        let t = w.take();
        assert!((analyse_time(&t, &Query { stretch: Some("g1".into()), ..q() }).summary.rms_px.unwrap().total - 1.0).abs() < 1e-9);
        assert!((analyse_time(&t, &Query { stretch: Some("g2".into()), ..q() }).summary.rms_px.unwrap().total - 3.0).abs() < 1e-9);
        let from = parse_utc_ms("2027-01-01 21:10:02").unwrap();
        let r = analyse_time(&t, &Query { from_ms: Some(from), ..q() });
        assert_eq!(r.summary.frames, 3);
        assert!(analyse_time(&t, &Query { stretch: Some("g9".into()), ..q() }).summary.rms_px.is_none());
    }

    #[test]
    fn decimation_keeps_the_peak_of_every_column() {
        let mut w = writer();
        begins(&mut w, "2027-01-01 21:00:00", 1.0);
        for n in 1..=10_000u32 {
            // a quiet night with one spike of one frame, and one negative spike on Dec
            let (ra, dec) = match n { 7_345 => (9.5, 0.0), 3_001 => (0.0, -7.25), _ => (0.1 * ((n % 7) as f64 - 3.0) / 3.0, 0.05) };
            frame(&mut w, n, ra, dec);
        }
        let a = analyse_time(&w.take(), &Query { columns: 100, ..q() });
        assert!(a.series().decimation.decimated);
        assert_eq!((a.series().decimation.columns, a.series().decimation.frames), (100, 10_000));
        assert_eq!(a.series().columns.len(), 100);
        assert!(a.series().columns.iter().any(|c| c.ra_max == 9.5), "the RA spike is in a column's maximum, not averaged away");
        assert!(a.series().columns.iter().any(|c| c.dec_min == -7.25), "and the Dec spike in a minimum");
        assert_eq!(a.series().columns.iter().map(|c| c.n).sum::<u32>(), 10_000);
        assert!(a.series().columns.windows(2).all(|p| p[0].t_ms <= p[1].t_ms));
    }

    #[test]
    fn a_short_range_is_not_decimated_and_a_lost_frame_is_a_gap() {
        let a = analyse_time(&sample(), &q());
        assert!(!a.series().decimation.decimated);
        assert_eq!(a.series().columns.len(), 11, "12 frames, the lost one is not drawn");
        assert_eq!((a.series().decimation.frames, a.summary.lost), (12, 1));
        assert!(a.series().columns[4].settling && !a.series().columns[0].settling);
        let big = analyse_time(&sample(), &Query { columns: 5_000_000, ..q() });
        assert!(big.series().decimation.columns <= MAX_COLUMNS);
    }

    #[test]
    fn events_carry_their_time_and_meaning() {
        let a = analyse_time(&sample(), &q());
        let kinds: Vec<&str> = a.events.iter().map(|e| e.kind).collect();
        assert_eq!(kinds, vec!["settle_start", "dither", "settle_end", "stars_lost"]);
        let d = &a.events[1];
        assert_eq!((d.dx, d.dy, d.frame), (Some(1.5), Some(-2.0), 4));
        assert_eq!(d.t_ms, parse_utc_ms("2027-01-01 21:00:04").unwrap());
        assert_eq!(a.events[2].settled, Some(true));
    }

    #[test]
    fn a_flip_note_lands_at_the_start_of_the_next_stretch() {
        let mut w = writer();
        begins(&mut w, "2027-01-01 21:00:00", 1.0);
        frame(&mut w, 1, 0.1, 0.1);
        w.guiding_ends("2027-01-01 21:00:05");
        w.event(&LogEvent::Flip { pier: Some("East") });
        begins(&mut w, "2027-01-01 21:10:00", 1.0);
        frame(&mut w, 1, 0.1, 0.1);
        let a = analyse_time(&w.take(), &q());
        let f = a.events.iter().find(|e| e.kind == "flip").unwrap();
        assert_eq!(f.t_ms, parse_utc_ms("2027-01-01 21:10:00").unwrap());
    }

    #[test]
    fn a_log_with_no_scale_has_pixels_only_and_garbage_gives_an_empty_answer() {
        let mut w = writer();
        begins(&mut w, "2027-01-01 21:00:00", 0.0);
        frame(&mut w, 1, 1.0, 0.0);
        let a = analyse_time(&w.take(), &q());
        assert!(a.summary.rms_px.is_some() && a.summary.rms_arcsec.is_none() && a.pixel_scale_arcsec.is_none());
        for junk in ["", "hello\nworld", "Guiding Begins at nonsense\n1,2,3"] {
            let a = analyse_time(junk, &q());
            assert_eq!(a.summary.frames, 0);
            assert!(a.series().columns.is_empty() && a.summary.rms_px.is_none());
        }
    }

    #[test]
    fn the_answer_has_no_site_serial_or_name() {
        let mut w = writer();
        begins(&mut w, "2027-01-01 21:00:00", 2.0);
        frame(&mut w, 1, 1.0, 0.0);
        let json = serde_json_like(&analyse_time(&w.take(), &q()));
        for bad in ["latitude", "longitude", "serial", "profile", "camera", "\"m\""] {
            assert!(!json.to_lowercase().contains(bad), "{bad} in {json}");
        }
    }

    /// The answer's `Debug` text (the crate has no JSON writer outside its tests): every field name and value the route would send.
    fn serde_json_like(a: &Analysis) -> String {
        format!("{a:?}")
    }

    // ---- scatter -----------------------------------------------------------------------------------------------------------------

    #[test]
    fn the_ellipse_of_known_errors() {
        // all on the RA axis: a line, long axis along RA, no short axis
        let e = ellipse_of(&[(1.0, 0.0), (-1.0, 0.0), (2.0, 0.0), (-2.0, 0.0)]).unwrap();
        assert!((e.major_px - (2.5f64).sqrt()).abs() < 1e-3 && e.minor_px == 0.0 && e.angle_deg == 0.0 && e.elongation.is_none(), "{e:?}");
        // RA twice Dec: the RMS along RA is sqrt 2 and along Dec sqrt 0.5, elongation 2, angle 0
        let e = ellipse_of(&[(2.0, 0.0), (-2.0, 0.0), (0.0, 1.0), (0.0, -1.0)]).unwrap();
        assert!((e.major_px - 2.0f64.sqrt()).abs() < 1e-3 && (e.minor_px - 0.5f64.sqrt()).abs() < 1e-3, "{e:?}");
        assert_eq!(e.angle_deg, 0.0);
        assert!((e.elongation.unwrap() - 2.0).abs() < 1e-3, "{e:?}");
        // the same turned to 45 degrees: the long axis is the diagonal
        let k = std::f64::consts::FRAC_1_SQRT_2;
        let diag: Vec<(f64, f64)> = [(2.0, 0.0), (-2.0, 0.0), (0.0, 1.0), (0.0, -1.0)].iter().map(|(a, d)| (k * (a - d), k * (a + d))).collect();
        let e = ellipse_of(&diag).unwrap();
        assert!((e.angle_deg - 45.0).abs() < 0.1 && (e.elongation.unwrap() - 2.0).abs() < 1e-3, "{e:?}");
        // the long axis along Dec is +90 degrees, not -90
        assert_eq!(ellipse_of(&[(0.0, 2.0), (0.0, -2.0), (1.0, 0.0), (-1.0, 0.0)]).unwrap().angle_deg, 90.0);
        // a round cloud: elongation 1
        let e = ellipse_of(&[(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)]).unwrap();
        assert_eq!(e.elongation, Some(1.0));
        assert!(ellipse_of(&[]).is_none());
    }

    #[test]
    fn the_bell_has_the_rms_of_the_axis_and_the_same_total() {
        // 1000 frames of +-1 on RA (RMS 1), Dec nil: the RA bell is a normal of sigma 1 and holds as many frames as the histogram
        let mut w = writer();
        begins(&mut w, "2027-01-01 21:00:00", 2.0);
        for n in 1..=1000u32 { frame(&mut w, n, if n % 2 == 0 { 1.0 } else { -1.0 }, 0.0); }
        let a = analyse(&w.take(), &q(), View::Scatter);
        let s = a.scatter.as_ref().unwrap();
        assert!(a.series.is_none() && a.dithers.is_none());
        let ra = s.ra.as_ref().unwrap();
        assert_eq!(ra.rms_px, 1.0);
        assert_eq!(ra.counts.iter().sum::<u32>(), 1000);
        let total: f64 = ra.gauss.iter().sum();
        assert!((total - 1000.0).abs() < 1.0, "a bell over +-4 sigma holds nearly everything: {total}");
        let mid = BINS / 2;
        assert!(ra.gauss[mid] > ra.gauss[mid - 5] && (ra.gauss[mid - 3] - ra.gauss[mid + 3]).abs() < 1e-3, "symmetric about zero");
        // Dec has no spread: a single bin holds everything
        let dec = s.dec.as_ref().unwrap();
        assert_eq!((dec.rms_px, dec.counts[mid]), (0.0, 1000));
        assert_eq!(s.ellipse.as_ref().unwrap().angle_deg, 0.0);
        assert!((erf(0.0)).abs() < 1e-7 && (erf(1.0) - 0.842_700_79).abs() < 1e-6 && (erf(-1.0) + 0.842_700_79).abs() < 1e-6);
    }

    #[test]
    fn scatter_follows_the_settling_switch_and_is_decimated_as_it_says() {
        let a = analyse(&sample(), &q(), View::Scatter);
        let s = a.scatter.as_ref().unwrap();
        assert_eq!((s.frames, s.points.len(), s.decimated), (8, 8, false), "the 3 settling frames and the lost one are not drawn");
        let b = analyse(&sample(), &Query { exclude_settling: false, ..q() }, View::Scatter);
        let sb = b.scatter.as_ref().unwrap();
        assert_eq!((sb.frames, sb.points.len()), (11, 11));
        assert!(sb.points.contains(&[3.0, 4.0]));
        // many frames: every n-th, and the worst one is always drawn
        let mut w = writer();
        begins(&mut w, "2027-01-01 21:00:00", 1.0);
        for n in 1..=1000u32 { frame(&mut w, n, 0.1, 0.1); }
        frame(&mut w, 1001, 8.0, 6.0);
        for n in 1002..=2000u32 { frame(&mut w, n, 0.1, 0.1); }
        let c = analyse(&w.take(), &Query { points: 100, ..q() }, View::Scatter);
        let sc = c.scatter.unwrap();
        assert!(sc.decimated && sc.frames == 2000 && sc.points.len() <= 101, "{}", sc.points.len());
        assert!(sc.points.contains(&[8.0, 6.0]), "the peak is kept");
    }

    #[test]
    fn every_number_of_the_scatter_is_the_summary_of_the_same_selection() {
        // a made-up stretch with settling in it, read with the settling left out and counted
        let mut w = writer();
        begins(&mut w, "2027-01-01 21:00:00", 2.0);
        for n in 1..=40u32 { frame(&mut w, n, 0.3 * ((n % 5) as f64 - 2.0), 0.2 * ((n % 3) as f64 - 1.0)); }
        w.event(&LogEvent::SettleStart);
        w.event(&LogEvent::Dither { dx: 3.0, dy: 4.0, lock_x: 1.0, lock_y: 1.0 });
        for n in 41..=50u32 { frame(&mut w, n, 3.0 - 0.3 * (n - 41) as f64, 2.0); }
        w.event(&LogEvent::SettleEnd { settled: true });
        for n in 51..=90u32 { frame(&mut w, n, 0.25 * ((n % 4) as f64 - 1.5), 0.15 * ((n % 6) as f64 - 2.5)); }
        let text = w.take();
        for exclude in [true, false] {
            let a = analyse(&text, &Query { exclude_settling: exclude, ..q() }, View::Scatter);
            let (sm, sc) = (a.summary.rms_px.unwrap(), a.scatter.unwrap());
            let (ra, dec) = (sc.ra.unwrap(), sc.dec.unwrap());
            assert!((ra.rms_px - sm.ra).abs() < 1.5e-3 && (dec.rms_px - sm.dec).abs() < 1.5e-3, "exclude={exclude}: histograms {} {} against the summary {sm:?}", ra.rms_px, dec.rms_px);
            let e = sc.ellipse.unwrap();
            assert!(((e.major_px.powi(2) + e.minor_px.powi(2)).sqrt() - sm.total).abs() < 2e-3, "the ellipse's axes hold the same total RMS");
            assert_eq!(sc.frames, a.summary.measured, "the same frames");
        }
    }

    // ---- dithers -----------------------------------------------------------------------------------------------------------------

    /// Three dithers 1 s per frame, rule 1.5 px for 2 s, timeout 5 s: the first settles in 3 s and holds, the second gives up at 5 s, the third never ends.
    fn dithered() -> String {
        let mut w = writer();
        begins(&mut w, "2027-01-01 21:00:00", 2.0);
        let rule = LogEvent::SettleRule { tolerance_px: 1.5, settle_s: 2.0, timeout_s: 5.0 };
        frame(&mut w, 1, 0.1, 0.1);
        w.event(&rule);
        w.event(&LogEvent::SettleStart);
        w.event(&LogEvent::Dither { dx: 3.0, dy: 4.0, lock_x: 1.0, lock_y: 1.0 });
        frame(&mut w, 2, 5.0, 0.0);
        frame(&mut w, 3, 2.0, 0.0);
        frame(&mut w, 4, 0.5, 0.0);
        w.event(&LogEvent::SettleEnd { settled: true });
        frame(&mut w, 5, 0.1, 0.1);
        w.event(&rule);
        w.event(&LogEvent::SettleStart);
        w.event(&LogEvent::Dither { dx: 3.0, dy: 4.0, lock_x: 1.0, lock_y: 1.0 });
        for n in 6..=10u32 { frame(&mut w, n, 4.0, 3.0); }
        w.event(&LogEvent::SettleEnd { settled: false });
        frame(&mut w, 11, 0.1, 0.1);
        w.event(&rule);
        w.event(&LogEvent::SettleStart);
        w.event(&LogEvent::Dither { dx: 0.0, dy: 2.0, lock_x: 1.0, lock_y: 1.0 });
        frame(&mut w, 12, 0.0, 2.0);
        frame(&mut w, 13, 0.0, 1.0);
        w.take()
    }

    #[test]
    fn each_dither_has_its_settle_rule_and_verdict() {
        let a = analyse(&dithered(), &q(), View::Dithers);
        let d = a.dithers.as_ref().unwrap();
        assert!(a.series.is_none() && a.scatter.is_none());
        assert_eq!(d.list.len(), 3);
        let (x, y, z) = (&d.list[0], &d.list[1], &d.list[2]);
        assert_eq!((x.outcome, x.settle_s, x.frames_to_settle, x.peak_px, x.amount_px), ("settled", Some(3.0), 3, Some(5.0), Some(5.0)));
        assert_eq!(x.rule, Some(Rule { tolerance_px: 1.5, settle_s: 2.0, timeout_s: 5.0 }));
        assert_eq!(x.met_rule, Some(false), "frame 3 (2 px) is inside the last 2 s and over the tolerance: the guider said settled, the data does not hold it");
        assert_eq!(x.curve, vec![[1.0, 5.0], [2.0, 2.0], [3.0, 0.5]]);
        assert_eq!((y.outcome, y.settle_s, y.frames_to_settle, y.met_rule), ("gave_up", Some(5.0), 5, None));
        assert_eq!((z.outcome, z.settle_s, z.met_rule, z.frames_to_settle, z.peak_px), ("unfinished", None, None, 2, Some(2.0)));
        assert_eq!(d.summary.count, 3);
        assert_eq!((d.summary.settled, d.summary.gave_up, d.summary.unfinished, d.summary.met_rule), (1, 1, 1, 0));
        assert_eq!((d.summary.median_settle_s, d.summary.longest_settle_s, d.summary.time_spent_s), (Some(4.0), Some(5.0), 8.0));
        assert_eq!(d.summary.median_amount_px, Some(5.0));
        assert_eq!(d.summary.rule.map(|r| r.timeout_s), Some(5.0));
    }

    #[test]
    fn a_dither_that_settles_and_holds_met_its_rule() {
        let mut w = writer();
        begins(&mut w, "2027-01-01 21:00:00", 2.0);
        w.event(&LogEvent::SettleRule { tolerance_px: 1.5, settle_s: 2.0, timeout_s: 5.0 });
        frame(&mut w, 1, 0.1, 0.1);
        w.event(&LogEvent::SettleStart);
        w.event(&LogEvent::Dither { dx: 3.0, dy: 0.0, lock_x: 1.0, lock_y: 1.0 });
        for (n, e) in [(2, 3.0), (3, 1.0), (4, 0.4), (5, 0.3)] { frame(&mut w, n, e, 0.0); }
        w.event(&LogEvent::SettleEnd { settled: true });
        let d = analyse(&w.take(), &q(), View::Dithers).dithers.unwrap();
        assert_eq!((d.list[0].met_rule, d.summary.met_rule, d.list[0].settle_s), (Some(true), 1, Some(4.0)));
        // a range with no dither in it, and the rule line read back
        assert_eq!(parse_rule("Settle rule, 1.50 px for 10 s, timeout 60 s"), Some(Rule { tolerance_px: 1.5, settle_s: 10.0, timeout_s: 60.0 }));
        assert_eq!(parse_rule("Settle rule, nonsense"), None);
    }

    #[test]
    fn a_range_narrows_the_dithers_and_a_log_without_any_has_an_empty_list() {
        let t = dithered();
        let from = parse_utc_ms("2027-01-01 21:00:10").unwrap();
        let d = analyse(&t, &Query { from_ms: Some(from), ..q() }, View::Dithers).dithers.unwrap();
        assert_eq!(d.list.len(), 1);
        let none = analyse(&sample().replace("DITHER by", "NOTE by"), &q(), View::Dithers).dithers.unwrap();
        assert!(none.list.is_empty() && none.summary.count == 0 && none.summary.median_settle_s.is_none());
        // the summary's numbers of the page are those of the time view
        assert_eq!(analyse(&t, &q(), View::Dithers).summary, analyse(&t, &q(), View::Time).summary);
    }

    /// PHD2's own logs (their test data, a different writer and a different time format) are read without a panic and give numbers.
    #[test]
    fn a_phd2_log_is_analysed_too() {
        use std::io::Read;
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/phd2/logs");
        let gz = std::fs::read(dir.join("performance_dataset01.txt.gz")).unwrap();
        let mut text = String::new();
        flate2::read::GzDecoder::new(&gz[..]).read_to_string(&mut text).unwrap();
        let a = analyse_time(&format!("PHD2 version 2.6.5, Log version 2.5\n{text}"), &Query { now_ms: 0, ..Query::default() });
        assert!(a.summary.frames > 100, "{}", a.summary.frames);
        let rms = a.summary.rms_px.expect("rms");
        assert!(rms.total > 0.05 && rms.total < 3.0, "{rms:?}");
        assert!(a.pixel_scale_arcsec.is_some());
        assert!(a.series().columns.len() <= DEFAULT_COLUMNS);
    }
}
