//! The guide log in PHD2's text format (slice G1b of docs/project/deep-sky/guiding-sources.md, section 5.4), written into a `String`.
//!
//! The layout is the one PHD2's log files have (log version 2.5, as far as it is known from PHD2's published logs and its Log Viewer
//! documentation): a header, then `Calibration Begins at` with the step table, then `Guiding Begins at` with one line per frame and `INFO:`
//! lines for the events (stars lost or replaced, settle start and end, dither), then `Guiding Ends at`. The first line says
//! "PHD2 version ... Log version 2.5" because that is what PHD2 Log Viewer looks for; the text after the version marks the writer as ours.
//! Whether the Viewer reads these files is **unchecked** (nobody has opened one in it yet).
//!
//! Pure: no clock and no file. Times are passed in already formatted (the log's own contents are UTC, ADR 0031; the file's NAME is local,
//! and is the caller's business). The caller drains the text with [`GuideLogWriter::take`] and appends it to the file.
//!
//! What it does not write, on purpose: the site, coordinates of the mount, serial numbers, addresses, a user name. The only places that
//! carry text from outside are the equipment names, which pass through [`clean`] (no quotes, commas or line breaks) and are the caller's
//! display names. A declination (the target's, needed to judge the RA rate) and the side of the pier are the only sky numbers.

use crate::starcal::{CalDirection, CalStepRecord, GuideSource, PierSide, StarCalResult};
use crate::starguide::{GuideStep, Measurement};
use std::fmt::Write as _;

/// The version the first line claims (PHD2's), and the log format's version.
pub const LOG_FORMAT: &str = "2.5";

/// Text for a name: control characters, quotes and commas become spaces, and it is cut at 80 characters.
pub fn clean(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_control() || c == '"' || c == ',' { ' ' } else { c }).collect();
    t.trim().chars().take(80).collect()
}

#[derive(Clone, Debug)]
pub struct LogHeader {
    /// Our version, for the first line.
    pub app_version: String,
    /// "YYYY-MM-DD HH:MM:SS", UTC.
    pub enabled_at: String,
    pub profile: String,
    pub camera: String,
    pub mount: String,
    pub source: GuideSource,
}

#[derive(Clone, Debug)]
pub struct GuidingStart {
    pub begins_at: String,
    pub exposure_ms: f64,
    pub pixel_scale_arcsec: f64,
    pub binning: u32,
    pub focal_mm: f64,
    pub dec_deg: Option<f64>,
    pub pier: Option<PierSide>,
}

/// One frame of the guiding table. Distances are pixels of the source camera; a pulse is signed milliseconds (positive RA+ is W, Dec+ is N).
#[derive(Clone, Debug, PartialEq)]
pub struct FrameRecord {
    pub frame: u32,
    /// Seconds since guiding began.
    pub time_s: f64,
    pub dx: Option<f64>,
    pub dy: Option<f64>,
    pub ra_raw: Option<f64>,
    pub dec_raw: Option<f64>,
    pub ra_guide: Option<f64>,
    pub dec_guide: Option<f64>,
    pub ra_ms: f64,
    pub dec_ms: f64,
    pub mass: f64,
    pub snr: f64,
    /// 0 fine, 1 saturated, 2 low SNR, 4 mass change, 5 star lost (PHD2's numbering as far as known).
    pub error_code: u8,
}

impl FrameRecord {
    /// From the tracker's measurement and the correction made for it (`None`: none was made, for a lost frame).
    pub fn from_measurement(frame: u32, time_s: f64, m: &Measurement, step: Option<&GuideStep>) -> FrameRecord {
        let code = if m.quality.lost || m.offset.is_none() { 5 } else if m.quality.mass_jump { 4 } else if m.quality.low_snr { 2 } else if m.quality.saturated { 1 } else { 0 };
        let (ra_raw, dec_raw, ra_guide, dec_guide, ra_ms, dec_ms) = match step {
            Some(s) => (Some(s.ra_error_px), Some(s.dec_error_px), Some(s.ra_move_px), Some(s.dec_move_px), s.ra_ms.round(), s.dec_ms.round()),
            None => (None, None, None, None, 0.0, 0.0),
        };
        FrameRecord { frame, time_s, dx: m.offset.map(|o| o.x), dy: m.offset.map(|o| o.y), ra_raw, dec_raw, ra_guide, dec_guide, ra_ms, dec_ms, mass: m.mass, snr: m.snr, error_code: code }
    }
}

/// The events of the guiding section, written as `INFO:` lines.
#[derive(Clone, Debug, PartialEq)]
pub enum LogEvent {
    StarsLost,
    StarReplaced { stars: usize },
    StarsBack { stars: usize },
    SettleStart,
    SettleEnd { settled: bool },
    /// A dither: the move in pixels of the source camera and the new lock position.
    Dither { dx: f64, dy: f64, lock_x: f64, lock_y: f64 },
    CameraLost,
    CameraBack,
    /// Free text from the program (cleaned).
    Note(String),
}

#[derive(Debug, Default)]
pub struct GuideLogWriter {
    buf: String,
    in_guiding: bool,
    mount: String,
}

fn opt(v: Option<f64>) -> String {
    v.map(|x| format!("{x:.3}")).unwrap_or_default()
}

fn dir_ra(ms: f64) -> (&'static str, String) {
    if ms > 0.0 { ("W", format!("{}", ms as i64)) } else if ms < 0.0 { ("E", format!("{}", (-ms) as i64)) } else { ("", "0".to_string()) }
}
fn dir_dec(ms: f64) -> (&'static str, String) {
    if ms > 0.0 { ("N", format!("{}", ms as i64)) } else if ms < 0.0 { ("S", format!("{}", (-ms) as i64)) } else { ("", "0".to_string()) }
}

impl GuideLogWriter {
    /// A new log with its header written.
    pub fn new(h: &LogHeader) -> GuideLogWriter {
        let mut w = GuideLogWriter::default();
        let _ = writeln!(w.buf, "PHD2 version 2.6.11 (written by SkyCtl {}), Log version {LOG_FORMAT}. Log enabled at {}", clean(&h.app_version), h.enabled_at);
        let _ = writeln!(w.buf, "Equipment Profile = {}", clean(&h.profile));
        let _ = writeln!(w.buf, "Camera = {}", clean(&h.camera));
        let _ = writeln!(w.buf, "Mount = {}", clean(&h.mount));
        let _ = writeln!(w.buf, "Guide source = {}", match h.source { GuideSource::GuideCamera => "guide camera", GuideSource::MainCamera => "main camera" });
        w.buf.push('\n');
        w
    }

    /// The text written since the last call (the caller appends it to the file).
    pub fn take(&mut self) -> String {
        std::mem::take(&mut self.buf)
    }

    /// Everything not yet taken, without taking it.
    pub fn pending(&self) -> &str {
        &self.buf
    }

    /// A finished calibration: its table and the two axes' results.
    pub fn calibration(&mut self, begins_at: &str, mount: &str, r: &StarCalResult) {
        self.calibration_table(begins_at, &r.steps);
        let c = &r.calibration;
        let _ = writeln!(self.buf, "West calibration complete. Angle = {:.1} deg, Rate = {:.3} px/sec", r.ra_angle_deg, c.ra_rate);
        let _ = writeln!(self.buf, "North calibration complete. Angle = {:.1} deg, Rate = {:.3} px/sec, Parity = {}", r.dec_angle_deg, c.dec_rate, if r.mirrored { "Mirrored" } else { "Normal" });
        let _ = writeln!(self.buf, "INFO: Calibration declination = {:.1} deg, Dec backlash = {:.2} px ({:.0} ms)", c.dec_deg, r.backlash_px, r.backlash_ms);
        let _ = writeln!(self.buf, "Calibration complete, mount = {}.\n", clean(mount));
    }

    /// A refused calibration: the table so far and the reason (cleaned).
    pub fn calibration_failed(&mut self, begins_at: &str, steps: &[CalStepRecord], reason: &str) {
        self.calibration_table(begins_at, steps);
        let _ = writeln!(self.buf, "Calibration failed: {}\n", clean(reason));
    }

    fn calibration_table(&mut self, begins_at: &str, steps: &[CalStepRecord]) {
        let _ = writeln!(self.buf, "Calibration Begins at {begins_at}");
        let _ = writeln!(self.buf, "Direction,Step,dx,dy,x,y,Dist");
        for s in steps {
            let _ = writeln!(self.buf, "{},{},{:.3},{:.3},{:.1},{:.1},{:.1}", s.direction.name(), s.step, s.dx, s.dy, s.x, s.y, s.dist);
        }
    }

    pub fn guiding_begins(&mut self, g: &GuidingStart, mount: &str) {
        let _ = writeln!(self.buf, "Guiding Begins at {}", g.begins_at);
        let _ = writeln!(self.buf, "Pixel scale = {:.2} arc-sec/px, Binning = {}, Focal length = {:.0} mm", g.pixel_scale_arcsec, g.binning, g.focal_mm);
        let _ = writeln!(self.buf, "Exposure = {:.0} ms", g.exposure_ms);
        let mut l = String::new();
        if let Some(d) = g.dec_deg {
            let _ = write!(l, "Dec = {d:.1} deg");
        }
        if let Some(p) = g.pier {
            let _ = write!(l, "{}Pier side = {}", if l.is_empty() { "" } else { ", " }, if p == PierSide::East { "East" } else { "West" });
        }
        if !l.is_empty() {
            let _ = writeln!(self.buf, "{l}");
        }
        let _ = writeln!(self.buf, "Frame,Time,mount,dx,dy,RARawDistance,DECRawDistance,RAGuideDistance,DECGuideDistance,RADuration,RADirection,DECDuration,DECDirection,XStep,YStep,StarMass,SNR,ErrorCode");
        self.in_guiding = true;
        self.mount = clean(mount);
    }

    pub fn frame(&mut self, f: &FrameRecord) {
        let (rd, rm) = dir_ra(f.ra_ms);
        let (dd, dm) = dir_dec(f.dec_ms);
        let _ = writeln!(
            self.buf,
            "{},{:.3},\"{}\",{},{},{},{},{},{},{},{},{},{},,,{:.0},{:.2},{}",
            f.frame, f.time_s, self.mount, opt(f.dx), opt(f.dy), opt(f.ra_raw), opt(f.dec_raw), opt(f.ra_guide), opt(f.dec_guide), rm, rd, dm, dd, f.mass, f.snr, f.error_code
        );
    }

    pub fn event(&mut self, e: &LogEvent) {
        let line = match e {
            LogEvent::StarsLost => "INFO: Guide stars lost".to_string(),
            LogEvent::StarReplaced { stars } => format!("INFO: Guide star replaced, stars = {stars}"),
            LogEvent::StarsBack { stars } => format!("INFO: Guide stars back, stars = {stars}"),
            LogEvent::SettleStart => "INFO: SETTLING STATE CHANGE, Settling started".to_string(),
            LogEvent::SettleEnd { settled: true } => "INFO: SETTLING STATE CHANGE, Settling complete".to_string(),
            LogEvent::SettleEnd { settled: false } => "INFO: SETTLING STATE CHANGE, Settling failed".to_string(),
            LogEvent::Dither { dx, dy, lock_x, lock_y } => format!("INFO: DITHER by {dx:.3}, {dy:.3}, new lock pos = {lock_x:.3}, {lock_y:.3}"),
            LogEvent::CameraLost => "INFO: Guide camera lost".to_string(),
            LogEvent::CameraBack => "INFO: Guide camera back".to_string(),
            LogEvent::Note(t) => format!("INFO: {}", clean(t)),
        };
        let _ = writeln!(self.buf, "{line}");
    }

    pub fn guiding_ends(&mut self, ends_at: &str) {
        let _ = writeln!(self.buf, "Guiding Ends at {ends_at}\n");
        self.in_guiding = false;
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Reading it back (for the Logs panel and the tests)
// ---------------------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct ParsedCalibration {
    pub begins_at: String,
    pub steps: Vec<CalStepRecord>,
    /// The lines after the table (the axes' results, the declination and backlash, "Calibration complete" or "Calibration failed").
    pub summary: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParsedSection {
    pub begins_at: String,
    pub ends_at: Option<String>,
    pub settings: Vec<String>,
    pub frames: Vec<FrameRecord>,
    /// The `INFO:` lines, each with the number of the last frame before it (0 before the first).
    pub infos: Vec<(u32, String)>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct ParsedLog {
    pub first_line: String,
    pub header: Vec<(String, String)>,
    pub calibrations: Vec<ParsedCalibration>,
    pub sections: Vec<ParsedSection>,
}

fn split_fields(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for c in line.chars() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    out.push(cur);
    out
}

fn num(s: &str) -> Option<f64> {
    s.trim().parse().ok()
}

fn dir_from_name(s: &str) -> Option<CalDirection> {
    [CalDirection::West, CalDirection::East, CalDirection::Backlash, CalDirection::North, CalDirection::South].into_iter().find(|d| d.name() == s)
}

fn parse_frame(line: &str) -> Option<FrameRecord> {
    let f = split_fields(line);
    if f.len() < 18 {
        return None;
    }
    let ms = |dur: &str, dir: &str, pos: &str| -> f64 {
        let v = num(dur).unwrap_or(0.0);
        if dir == pos { v } else if dir.is_empty() { 0.0 } else { -v }
    };
    Some(FrameRecord {
        frame: f[0].trim().parse().ok()?,
        time_s: num(&f[1])?,
        dx: num(&f[3]),
        dy: num(&f[4]),
        ra_raw: num(&f[5]),
        dec_raw: num(&f[6]),
        ra_guide: num(&f[7]),
        dec_guide: num(&f[8]),
        ra_ms: ms(&f[9], f[10].trim(), "W"),
        dec_ms: ms(&f[11], f[12].trim(), "N"),
        mass: num(&f[15])?,
        snr: num(&f[16])?,
        error_code: f[17].trim().parse().ok()?,
    })
}

/// Reads a log written by [`GuideLogWriter`] (and, as far as the layout agrees, PHD2's own).
pub fn parse(text: &str) -> ParsedLog {
    let mut log = ParsedLog::default();
    enum S {
        Head,
        Cal,
        CalTail,
        Guide,
    }
    let mut s = S::Head;
    for (i, line) in text.lines().enumerate() {
        let line = line.trim_end();
        if i == 0 {
            log.first_line = line.to_string();
            continue;
        }
        if let Some(t) = line.strip_prefix("Calibration Begins at ") {
            log.calibrations.push(ParsedCalibration { begins_at: t.to_string(), steps: Vec::new(), summary: Vec::new() });
            s = S::Cal;
            continue;
        }
        if let Some(t) = line.strip_prefix("Guiding Begins at ") {
            log.sections.push(ParsedSection { begins_at: t.to_string(), ends_at: None, settings: Vec::new(), frames: Vec::new(), infos: Vec::new() });
            s = S::Guide;
            continue;
        }
        if let Some(t) = line.strip_prefix("Guiding Ends at ") {
            if let Some(sec) = log.sections.last_mut() {
                sec.ends_at = Some(t.to_string());
            }
            s = S::Head;
            continue;
        }
        if line.is_empty() {
            if matches!(s, S::Cal | S::CalTail) {
                s = S::Head;
            }
            continue;
        }
        match s {
            S::Head => {
                if let Some((k, v)) = line.split_once(" = ") {
                    log.header.push((k.to_string(), v.to_string()));
                }
            }
            S::Cal => {
                if line.starts_with("Direction,") {
                    continue;
                }
                let f = split_fields(line);
                let step = (|| {
                    if f.len() < 7 {
                        return None;
                    }
                    Some(CalStepRecord { direction: dir_from_name(&f[0])?, step: f[1].parse().ok()?, dx: num(&f[2])?, dy: num(&f[3])?, x: num(&f[4])?, y: num(&f[5])?, dist: num(&f[6])? })
                })();
                match (step, log.calibrations.last_mut()) {
                    (Some(st), Some(c)) => c.steps.push(st),
                    (None, Some(c)) => {
                        c.summary.push(line.to_string());
                        s = S::CalTail;
                    }
                    _ => {}
                }
            }
            S::CalTail => {
                if let Some(c) = log.calibrations.last_mut() {
                    c.summary.push(line.to_string());
                }
            }
            S::Guide => {
                let Some(sec) = log.sections.last_mut() else { continue };
                if let Some(info) = line.strip_prefix("INFO: ") {
                    sec.infos.push((sec.frames.last().map(|f| f.frame).unwrap_or(0), info.to_string()));
                } else if line.starts_with("Frame,") {
                } else if let Some(fr) = parse_frame(line) {
                    sec.frames.push(fr);
                } else {
                    sec.settings.push(line.to_string());
                }
            }
        }
    }
    log
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simguide::{SimGuideCamera, SimGuideConfig};
    use crate::starcal::tests::drive;
    use crate::starcal::CalParams;
    use crate::starguide::{GuideParams, StarGuide, StarTracker, TrackParams};

    /// The log's distances are PHD2's numbers: the raw distance along the mount axis in PHD2's sign (positive is where the star has to go West or South) and
    /// the algorithm's output, unclipped by the Dec mode or the cap, and the direction letters follow the pulse.
    #[test]
    fn the_log_writes_phd2s_raw_and_guide_distances() {
        use crate::starguide::{AxisParams, Measurement, StarCalibration};
        use skyctl_core::Vec2;
        let cal = StarCalibration { ra_dir: Vec2::new(1.0, 0.0), dec_dir: Vec2::new(0.0, 1.0), ra_rate: 1.0, dec_rate: 1.0, dec_deg: 0.0 };
        let ra = AxisParams { aggression: 0.5, hysteresis: 0.0, min_move_px: 0.1, ..AxisParams::ra() };
        let mut g = StarGuide::new(cal, GuideParams { ra, max_ra_ms: 300.0, ..GuideParams::default() });
        // the star is 2 px along RA+: PHD2's offset is -2 (where it has to go), the move -1, a pulse of 1000 ms cut to the cap of 300 ms, East
        let step = g.step(Vec2::new(2.0, 0.0), 0.0);
        let m = Measurement { offset: Some(Vec2::new(2.0, 0.0)), primary: None, snr: 20.0, mass: 1000.0, hfd: 2.0, used: 1, tracked: 1, quality: Default::default(), lost_frames: 0 };
        let fr = FrameRecord::from_measurement(1, 2.0, &m, Some(&step));
        assert_eq!((fr.ra_raw, fr.ra_guide, fr.ra_ms), (Some(-2.0), Some(-1.0), -300.0));
        assert_eq!(dir_ra(fr.ra_ms), ("E", "300".to_string()));
    }

    fn header() -> LogHeader {
        LogHeader { app_version: "0.26.0".into(), enabled_at: "2026-12-20 21:00:00".into(), profile: "Deep sky, \"C11\"".into(), camera: "Guide cam, mono".into(), mount: "Sim mount".into(), source: GuideSource::GuideCamera }
    }

    fn start() -> GuidingStart {
        GuidingStart { begins_at: "2026-12-20 21:05:00".into(), exposure_ms: 2000.0, pixel_scale_arcsec: 3.2, binning: 1, focal_mm: 240.0, dec_deg: Some(30.0), pier: Some(PierSide::West) }
    }

    #[test]
    fn the_header_has_the_phd2_first_line_and_no_commas_or_quotes_from_names() {
        let mut w = GuideLogWriter::new(&header());
        let t = w.take();
        assert!(t.starts_with("PHD2 version 2.6.11 (written by SkyCtl 0.26.0), Log version 2.5. Log enabled at 2026-12-20 21:00:00\n"));
        assert!(t.contains("Equipment Profile = Deep sky   C11"));
        assert!(t.contains("Camera = Guide cam  mono"));
        assert_eq!(w.take(), "");
        assert_eq!(clean("a\nb\"c,d"), "a b c d");
        assert_eq!(clean(&"x".repeat(200)).len(), 80);
    }

    #[test]
    fn a_whole_log_round_trips() {
        let mut sim = SimGuideCamera::new(SimGuideConfig::default());
        let p = CalParams::for_optics(sim.config().scale(), 0.5, 30.0, true);
        let res = drive(&mut sim, p).0.expect("cal");
        let mut w = GuideLogWriter::new(&header());
        w.calibration("2026-12-20 21:01:00", "Sim mount", &res);

        let (wd, ht) = (sim.width(), sim.height());
        let f0 = sim.expose(2.0);
        let mut tr = StarTracker::lock_on(wd, ht, &f0, TrackParams::default()).unwrap();
        let mut guide = StarGuide::new(res.calibration, GuideParams::default());
        w.guiding_begins(&start(), "Sim \"mount\", one");
        w.event(&LogEvent::SettleStart);
        let mut frames = Vec::new();
        for n in 1..=12u32 {
            let m = tr.measure(wd, ht, &sim.expose(2.0));
            let step = m.offset.map(|o| guide.step(o, 30.0));
            if let Some(s) = &step {
                sim.pulse_ra(s.ra_ms);
                sim.pulse_dec(s.dec_ms);
            }
            let fr = FrameRecord::from_measurement(n, n as f64 * 2.0, &m, step.as_ref());
            w.frame(&fr);
            frames.push(fr);
            if n == 4 {
                w.event(&LogEvent::SettleEnd { settled: true });
                w.event(&LogEvent::Dither { dx: 1.5, dy: -2.25, lock_x: 100.0, lock_y: 200.5 });
            }
        }
        // A lost frame.
        let lost = FrameRecord { frame: 13, time_s: 26.0, dx: None, dy: None, ra_raw: None, dec_raw: None, ra_guide: None, dec_guide: None, ra_ms: 0.0, dec_ms: 0.0, mass: 0.0, snr: 0.0, error_code: 5 };
        w.frame(&lost);
        w.event(&LogEvent::StarsLost);
        w.guiding_ends("2026-12-20 21:06:00");
        let text = w.take();

        let log = parse(&text);
        assert_eq!(log.calibrations.len(), 1);
        let c = &log.calibrations[0];
        assert_eq!(c.begins_at, "2026-12-20 21:01:00");
        assert_eq!(c.steps.len(), res.steps.len());
        for (a, b) in c.steps.iter().zip(&res.steps) {
            assert_eq!(a.direction, b.direction);
            assert_eq!(a.step, b.step);
            assert!((a.dx - b.dx).abs() < 1e-3 && (a.dist - b.dist).abs() < 0.06);
        }
        assert!(c.summary.iter().any(|l| l.starts_with("West calibration complete. Angle = ")));
        assert!(c.summary.iter().any(|l| l.contains("Parity = Normal")));
        assert!(c.summary.last().unwrap().starts_with("Calibration complete, mount = Sim mount."));
        assert_eq!(log.sections.len(), 1);
        let s = &log.sections[0];
        assert_eq!(s.ends_at.as_deref(), Some("2026-12-20 21:06:00"));
        assert!(s.settings.iter().any(|l| l.contains("Pixel scale = 3.20 arc-sec/px")));
        assert!(s.settings.iter().any(|l| l == "Dec = 30.0 deg, Pier side = West"));
        assert_eq!(s.frames.len(), 13);
        for (a, b) in s.frames.iter().zip(frames.iter().chain(std::iter::once(&lost))) {
            assert_eq!(a.frame, b.frame);
            assert_eq!(a.error_code, b.error_code);
            assert_eq!(a.dx.is_some(), b.dx.is_some());
            if let (Some(x), Some(y)) = (a.dx, b.dx) {
                assert!((x - y).abs() < 1e-3);
            }
            assert_eq!(a.ra_ms, b.ra_ms, "ra pulse signs and lengths survive");
            assert_eq!(a.dec_ms, b.dec_ms);
        }
        assert!(s.frames[12].dx.is_none() && s.frames[12].error_code == 5);
        let infos: Vec<&str> = s.infos.iter().map(|(_, t)| t.as_str()).collect();
        assert_eq!(infos[0], "SETTLING STATE CHANGE, Settling started");
        assert!(infos.contains(&"SETTLING STATE CHANGE, Settling complete"));
        assert!(infos.contains(&"DITHER by 1.500, -2.250, new lock pos = 100.000, 200.500"));
        assert_eq!(s.infos.iter().find(|(_, t)| t.starts_with("DITHER")).unwrap().0, 4, "the dither follows frame 4");
        assert_eq!(*infos.last().unwrap(), "Guide stars lost");
        // The mount name in the frame lines is quoted and had its quote and comma taken out.
        assert!(text.contains("\"Sim  mount   one\""));
    }

    #[test]
    fn a_failed_calibration_keeps_its_table_and_reason() {
        let mut w = GuideLogWriter::new(&header());
        let rows = vec![CalStepRecord { direction: CalDirection::West, step: 0, dx: 0.0, dy: 0.0, x: 10.0, y: 20.0, dist: 0.0 }, CalStepRecord { direction: CalDirection::West, step: 1, dx: 0.5, dy: 0.1, x: 10.5, y: 20.1, dist: 0.5 }];
        w.calibration_failed("2026-12-20 21:01:00", &rows, "too little motion");
        let log = parse(&w.take());
        assert_eq!(log.calibrations[0].steps.len(), 2);
        assert_eq!(log.calibrations[0].summary, vec!["Calibration failed: too little motion".to_string()]);
        assert!(log.sections.is_empty());
    }

    #[test]
    fn every_event_has_its_line() {
        let mut w = GuideLogWriter::new(&header());
        w.take();
        w.guiding_begins(&GuidingStart { dec_deg: None, pier: None, ..start() }, "m");
        w.take();
        for (e, want) in [
            (LogEvent::StarReplaced { stars: 4 }, "INFO: Guide star replaced, stars = 4"),
            (LogEvent::StarsBack { stars: 5 }, "INFO: Guide stars back, stars = 5"),
            (LogEvent::SettleEnd { settled: false }, "INFO: SETTLING STATE CHANGE, Settling failed"),
            (LogEvent::CameraLost, "INFO: Guide camera lost"),
            (LogEvent::CameraBack, "INFO: Guide camera back"),
            (LogEvent::Note("a\nb".into()), "INFO: a b"),
        ] {
            w.event(&e);
            assert_eq!(w.take().trim_end(), want);
        }
    }

    #[test]
    fn the_log_carries_no_site_serial_or_address() {
        let mut w = GuideLogWriter::new(&header());
        w.guiding_begins(&start(), "Sim mount");
        w.frame(&FrameRecord { frame: 1, time_s: 0.5, dx: Some(0.1), dy: Some(0.2), ra_raw: Some(0.1), dec_raw: Some(0.2), ra_guide: Some(0.1), dec_guide: Some(0.2), ra_ms: 100.0, dec_ms: -50.0, mass: 1000.0, snr: 20.0, error_code: 0 });
        let t = w.take();
        let lower = t.to_lowercase();
        for bad in ["latitude", "longitude", "serial", "bluetooth", "token", "mac "] {
            assert!(!lower.contains(bad), "{bad}");
        }
        assert!(t.contains("1,0.500,\"Sim mount\",0.100,0.200,0.100,0.200,0.100,0.200,100,W,50,S,,,1000,20.00,0"));
    }
}
