//! Turning a guide log from a real session into a test fixture (plan `docs/project/phd2-parity-plan-2027-01-01.md`, sections 4.2 and 4.4, PR 1.4).
//!
//! A guide log is text in PHD2's format ([`crate::guidelog`]). Before one is committed it is cut to a window that starts at a reset point, the
//! equipment names are replaced when the owner asks (`anon_names`), the dates become 2000-01-01 with the time of day kept, and **every line is
//! checked against an allow-list**: a header line this module does not know is refused, never copied. So a log with a site line (latitude,
//! longitude, a site name), a serial number, a host name, an address or a token cannot become a fixture by accident, whatever wrote it.
//!
//! Pure: text in, text out. The command line is `skyctl-guidelog` (`src/bin/skyctl-guidelog.rs`).

use std::fmt;

/// Words that never belong in a fixture, wherever they stand (compared as whole words, in any case).
const DENIED_WORDS: &[&str] = &[
    "site", "latitude", "longitude", "lat", "lon", "long", "gps", "location", "host", "hostname", "serial", "sn", "token", "address", "password", "ssid", "mac",
    "imei", "username", "user", "email", "ip",
];

#[derive(Clone, Debug, PartialEq)]
pub enum FixtureError {
    /// A line outside the allow-list, or with a denied word, a URL, an address or an `@`.
    Refused { line_no: usize, line: String, reason: &'static str },
    /// The log has no guiding section (or no frame in the window).
    NoFrames,
    /// `from_frame` is not a reset point (the first frame of a section, or the frame after an `INFO:` line).
    NotAResetPoint(u32),
    /// The fixture is bigger than `max_bytes`.
    TooBig(usize),
}

impl fmt::Display for FixtureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FixtureError::Refused { line_no, line, reason } => {
                let shown: String = line.chars().take(60).collect();
                write!(f, "line {line_no} refused ({reason}): {shown}")
            }
            FixtureError::NoFrames => write!(f, "no guiding frames in the window"),
            FixtureError::NotAResetPoint(n) => write!(f, "frame {n} is not a reset point (the first frame of a section, or the frame after an INFO line)"),
            FixtureError::TooBig(n) => write!(f, "the fixture is {n} bytes, over the limit"),
        }
    }
}
impl std::error::Error for FixtureError {}

#[derive(Clone, Debug)]
pub struct FixtureOptions {
    /// Replace the equipment profile, camera and mount names.
    pub anon_names: bool,
    /// Start at this frame number (of the first guiding section); it must be a reset point. `None`: the first frame.
    pub from_frame: Option<u32>,
    /// At most this many frames. `None`: to the end of the section.
    pub frames: Option<usize>,
    pub max_bytes: usize,
}

impl Default for FixtureOptions {
    fn default() -> Self {
        FixtureOptions { anon_names: false, from_frame: None, frames: None, max_bytes: 200_000 }
    }
}

const FRAME_HEADER: &str = "Frame,Time,mount,dx,dy,RARawDistance,DECRawDistance,RAGuideDistance,DECGuideDistance,RADuration,RADirection,DECDuration,DECDirection,XStep,YStep,StarMass,SNR,ErrorCode";
const CAL_HEADER: &str = "Direction,Step,dx,dy,x,y,Dist";

fn words(s: &str) -> impl Iterator<Item = String> + '_ {
    s.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).map(|w| w.to_ascii_lowercase())
}

/// Four numbers 0 to 255 joined by dots, or six pairs of hex digits joined by colons.
fn looks_like_an_address(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() && (i == 0 || !(b[i - 1].is_ascii_digit() || b[i - 1] == b'.')) {
            let mut j = i;
            while j < b.len() && (b[j].is_ascii_digit() || b[j] == b'.') {
                j += 1;
            }
            let parts: Vec<&str> = s[i..j].split('.').collect();
            if parts.len() == 4 && parts.iter().all(|p| !p.is_empty() && p.len() <= 3 && p.parse::<u16>().map(|v| v <= 255).unwrap_or(false)) {
                return true;
            }
            i = j;
        } else {
            i += 1;
        }
    }
    let colons: Vec<&str> = s.split(|c: char| !(c.is_ascii_hexdigit() || c == ':')).collect();
    colons.iter().any(|t| {
        let p: Vec<&str> = t.split(':').collect();
        p.len() >= 6 && p.iter().all(|x| x.len() == 2)
    })
}

/// Why a line may not be copied at all, whatever its class.
fn denied(line: &str) -> Option<&'static str> {
    if line.contains('@') {
        return Some("an @ (an address or a login)");
    }
    let low = line.to_ascii_lowercase();
    if low.contains("http") || low.contains("://") || low.contains("www.") {
        return Some("a URL");
    }
    if looks_like_an_address(line) {
        return Some("a network address");
    }
    if words(line).any(|w| DENIED_WORDS.contains(&w.as_str())) {
        return Some("a site, serial, host, address or token word");
    }
    None
}

fn is_ts(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 19
        && b.iter().enumerate().all(|(i, &c)| match i {
            4 | 7 => c == b'-',
            10 => c == b' ',
            13 | 16 => c == b':',
            _ => c.is_ascii_digit(),
        })
}

fn numeric_cell(s: &str) -> bool {
    let t = s.trim();
    t.is_empty() || t.parse::<f64>().is_ok()
}

fn split_fields(line: &str) -> Vec<String> {
    let (mut out, mut cur, mut quoted) = (Vec::new(), String::new(), false);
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

/// A frame row: 18 cells, numbers where numbers belong, a direction letter or nothing, and the mount name in the third.
fn is_frame_row(line: &str) -> bool {
    let f = split_fields(line);
    if f.len() != 18 {
        return false;
    }
    let dirs = |s: &str, ok: &[&str]| ok.contains(&s.trim());
    f[0].trim().parse::<u32>().is_ok()
        && f[1].trim().parse::<f64>().is_ok()
        && [3, 4, 5, 6, 7, 8, 9, 11, 13, 14, 15, 16, 17].iter().all(|&i| numeric_cell(&f[i]))
        && dirs(&f[10], &["", "W", "E"])
        && dirs(&f[12], &["", "N", "S"])
}

fn is_cal_row(line: &str) -> bool {
    let f: Vec<&str> = line.split(',').collect();
    f.len() == 7 && ["West", "East", "Backlash", "North", "South"].contains(&f[0]) && f[1].parse::<u32>().is_ok() && f[2..].iter().all(|c| numeric_cell(c))
}

/// The classes of lines a fixture may hold. Anything else is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    First,
    Name,
    Blank,
    Begin,
    End,
    CalibrationBegin,
    Plain,
    FrameHeader,
    Frame,
    Info,
}

const PLAIN_PREFIXES: &[&str] = &[
    "Guide source = ",
    "Pixel scale = ",
    "Exposure = ",
    "Dec = ",
    "West calibration complete. Angle = ",
    "North calibration complete. Angle = ",
    "Calibration failed: ",
];
const INFO_PREFIXES: &[&str] = &[
    "INFO: Guide stars lost",
    "INFO: Guide star replaced, stars = ",
    "INFO: Guide stars back, stars = ",
    "INFO: SETTLING STATE CHANGE, Settling started",
    "INFO: SETTLING STATE CHANGE, Settling complete",
    "INFO: SETTLING STATE CHANGE, Settling failed",
    "INFO: DITHER by ",
    "INFO: Guide camera lost",
    "INFO: Guide camera back",
    "INFO: Calibration declination = ",
];

fn classify(line_no: usize, line: &str) -> Result<Class, &'static str> {
    if line_no == 1 {
        return if line.starts_with("PHD2 version ") && line.contains("Log version ") && line.contains(" Log enabled at ") { Ok(Class::First) } else { Err("not a PHD2 log's first line") };
    }
    if line.is_empty() {
        return Ok(Class::Blank);
    }
    if let Some(d) = denied(line) {
        // the equipment names are the one place a name may hold such a word (a camera called "... Host"): they are replaced or checked on their own
        if !["Equipment Profile = ", "Camera = ", "Mount = "].iter().any(|p| line.starts_with(p)) {
            return Err(d);
        }
    }
    if ["Equipment Profile = ", "Camera = ", "Mount = "].iter().any(|p| line.starts_with(p)) {
        return Ok(Class::Name);
    }
    if let Some(t) = line.strip_prefix("Calibration Begins at ") {
        return if is_ts(t) { Ok(Class::CalibrationBegin) } else { Err("a bad time") };
    }
    if let Some(t) = line.strip_prefix("Guiding Begins at ") {
        return if is_ts(t) { Ok(Class::Begin) } else { Err("a bad time") };
    }
    if let Some(t) = line.strip_prefix("Guiding Ends at ") {
        return if is_ts(t) { Ok(Class::End) } else { Err("a bad time") };
    }
    if line.starts_with("Calibration complete, mount = ") {
        return Ok(Class::Name);
    }
    if line == FRAME_HEADER {
        return Ok(Class::FrameHeader);
    }
    if line == CAL_HEADER || is_cal_row(line) || PLAIN_PREFIXES.iter().any(|p| line.starts_with(p)) {
        return Ok(Class::Plain);
    }
    if line.starts_with("INFO: ") {
        return if INFO_PREFIXES.iter().any(|p| line.starts_with(p)) { Ok(Class::Info) } else { Err("an INFO line that is not on the list") };
    }
    if is_frame_row(line) {
        return Ok(Class::Frame);
    }
    Err("a line that is not on the allow-list")
}

/// Checks every line of `text` against the allow-list and the denied words. The equipment names of an unchanged log are checked too.
pub fn check_allow_list(text: &str) -> Result<(), FixtureError> {
    for (i, line) in text.lines().enumerate() {
        let line = line.trim_end();
        let class = classify(i + 1, line).map_err(|reason| FixtureError::Refused { line_no: i + 1, line: line.to_string(), reason })?;
        // names from the log are text somebody else wrote: no address, URL or @ in them either
        if matches!(class, Class::Name | Class::Frame) {
            let bad = if line.contains('@') { Some("an @") } else if looks_like_an_address(line) { Some("a network address") } else if line.to_ascii_lowercase().contains("http") { Some("a URL") } else { None };
            if let Some(reason) = bad {
                return Err(FixtureError::Refused { line_no: i + 1, line: line.to_string(), reason });
            }
            if class == Class::Name {
                let val = line.split_once(" = ").map(|x| x.1).unwrap_or("");
                if words(val).any(|w| ["latitude", "longitude", "serial", "token", "password", "ssid", "sn", "address", "hostname"].contains(&w.as_str())) {
                    return Err(FixtureError::Refused { line_no: i + 1, line: line.to_string(), reason: "a serial, site or token word in a name" });
                }
            }
        }
    }
    Ok(())
}

/// A time stamp with its date replaced by 2000-01-01 and `plus_secs` added to its time of day (wrapping at 24 h).
fn shift_ts(ts: &str, plus_secs: f64) -> String {
    let n = |a: usize, b: usize| ts[a..b].parse::<i64>().unwrap_or(0);
    let secs = (n(11, 13) * 3600 + n(14, 16) * 60 + n(17, 19) + plus_secs.round() as i64).rem_euclid(86_400);
    format!("2000-01-01 {:02}:{:02}:{:02}", secs / 3600, secs % 3600 / 60, secs % 60)
}

/// Makes a fixture from a guide log. See the module text for what it does; it refuses with a [`FixtureError`] rather than copy a line it does not know.
pub fn make_fixture(text: &str, o: &FixtureOptions) -> Result<String, FixtureError> {
    check_allow_list(text)?;
    let lines: Vec<&str> = text.lines().map(|l| l.trim_end()).collect();
    // the window: frames of the first guiding section
    let begin = lines.iter().position(|l| l.starts_with("Guiding Begins at ")).ok_or(FixtureError::NoFrames)?;
    let header_end = lines.iter().position(|l| l.starts_with("Calibration Begins at ") || l.starts_with("Guiding Begins at ")).unwrap_or(begin);
    let mut end = lines.len();
    for (k, l) in lines.iter().enumerate().skip(begin + 1) {
        if l.starts_with("Guiding Ends at ") || l.starts_with("Guiding Begins at ") || l.starts_with("Calibration Begins at ") {
            end = k;
            break;
        }
    }
    let frame_header = lines[begin..end].iter().position(|l| *l == FRAME_HEADER).map(|p| begin + p).ok_or(FixtureError::NoFrames)?;
    // the section's entries after the frame header: frames (with their numbers) and INFO lines; a frame is a reset point when it is the
    // first one or the entry before it is an INFO line
    let mut entries: Vec<(usize, Option<u32>, bool)> = Vec::new();
    for k in frame_header + 1..end {
        let l = lines[k];
        if l.starts_with("INFO: ") {
            entries.push((k, None, false));
        } else if classify(k + 1, l) == Ok(Class::Frame) {
            let n: u32 = split_fields(l)[0].trim().parse().unwrap_or(0);
            let reset = entries.last().map(|e| e.1.is_none()).unwrap_or(true);
            entries.push((k, Some(n), reset));
        }
    }
    let start = match o.from_frame {
        None => entries.iter().position(|e| e.1.is_some()),
        Some(n) => match entries.iter().position(|e| e.1 == Some(n)) {
            Some(p) if entries[p].2 => Some(p),
            Some(_) => return Err(FixtureError::NotAResetPoint(n)),
            None => None,
        },
    }
    .ok_or(FixtureError::NoFrames)?;
    let first = entries[start].0;
    let window: Vec<usize> = entries[start..].iter().map(|e| e.0).collect();
    // the frames of the window (INFO lines kept in between), at most `frames` of them
    let mut picked: Vec<usize> = Vec::new();
    let mut nframes = 0usize;
    for &k in &window {
        let is_frame = !lines[k].starts_with("INFO: ");
        if is_frame {
            if o.frames.map(|m| nframes >= m).unwrap_or(false) {
                break;
            }
            nframes += 1;
        }
        picked.push(k);
    }
    if nframes == 0 {
        return Err(FixtureError::NoFrames);
    }
    let t0 = split_fields(lines[first])[1].trim().parse::<f64>().unwrap_or(0.0);
    let mut out = String::new();
    // the header: the first line, the names, the source (the lines before the first section)
    for (k, l) in lines[..header_end].iter().enumerate() {
        if k == 0 {
            let (head, ts) = l.rsplit_once(" Log enabled at ").unwrap_or((l, ""));
            let ts = if is_ts(ts) { shift_ts(ts, 0.0) } else { "2000-01-01 00:00:00".to_string() };
            out.push_str(&format!("{head} Log enabled at {ts}\n"));
        } else if o.anon_names && l.starts_with("Equipment Profile = ") {
            out.push_str("Equipment Profile = profile\n");
        } else if o.anon_names && l.starts_with("Camera = ") {
            out.push_str("Camera = camera\n");
        } else if o.anon_names && l.starts_with("Mount = ") {
            out.push_str("Mount = mount\n");
        } else {
            out.push_str(l);
            out.push('\n');
        }
    }
    let begun = lines[begin].strip_prefix("Guiding Begins at ").unwrap_or("");
    out.push_str(&format!("Guiding Begins at {}\n", shift_ts(begun, t0)));
    for l in &lines[begin + 1..=frame_header] {
        out.push_str(l);
        out.push('\n');
    }
    let mut n = 0u32;
    for &k in &picked {
        let l = lines[k];
        if l.starts_with("INFO: ") {
            out.push_str(l);
            out.push('\n');
            continue;
        }
        n += 1;
        let mut f = split_fields(l);
        f[0] = n.to_string();
        f[1] = format!("{:.3}", f[1].trim().parse::<f64>().unwrap_or(0.0) - t0);
        let mount = if o.anon_names { "mount".to_string() } else { f[2].clone() };
        let rest: Vec<String> = f.iter().enumerate().filter(|(i, _)| *i != 2 && *i > 1).map(|(_, c)| c.clone()).collect();
        out.push_str(&format!("{},{},\"{}\",{}\n", f[0], f[1], mount, rest.join(",")));
    }
    out.push_str(&format!("Guiding Ends at {}\n\n", shift_ts(begun, t0 + lines_time(&out))));
    check_allow_list(&out)?;
    if out.len() > o.max_bytes {
        return Err(FixtureError::TooBig(out.len()));
    }
    Ok(out)
}

/// The time of the last frame row of `text` (seconds).
fn lines_time(text: &str) -> f64 {
    text.lines().rev().find(|l| is_frame_row(l)).and_then(|l| split_fields(l)[1].trim().parse().ok()).unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guidelog::*;
    use crate::starcal::GuideSource;

    fn sample(profile: &str) -> String {
        let mut w = GuideLogWriter::new(&LogHeader {
            app_version: "0.1".into(),
            enabled_at: "2026-12-29 22:31:07".into(),
            profile: profile.into(),
            camera: "Some Guide Camera".into(),
            mount: "Some Mount".into(),
            source: GuideSource::GuideCamera,
        });
        w.guiding_begins(
            &GuidingStart { begins_at: "2026-12-29 22:40:00".into(), exposure_ms: 2000.0, pixel_scale_arcsec: 2.5, binning: 1, focal_mm: 240.0, dec_deg: Some(12.5), pier: None, setup: None },
            "Some Mount",
        );
        for k in 1..=12u32 {
            if k == 7 {
                w.event(&LogEvent::StarsBack { stars: 4 });
            }
            w.frame(&FrameRecord { frame: k, time_s: k as f64 * 2.0, dx: Some(0.1 * k as f64), dy: Some(-0.2), ra_raw: Some(0.3), dec_raw: Some(-0.1), ra_guide: Some(0.2), dec_guide: Some(0.0), ra_ms: 120.0, dec_ms: -40.0, mass: 5000.0, snr: 30.0, error_code: 0 });
        }
        w.guiding_ends("2026-12-29 22:40:24");
        w.take()
    }

    #[test]
    fn a_log_of_ours_passes_the_allow_list_and_becomes_a_fixture() {
        let text = sample("My Profile");
        assert_eq!(check_allow_list(&text), Ok(()));
        let fx = make_fixture(&text, &FixtureOptions { anon_names: true, ..Default::default() }).unwrap();
        assert!(fx.contains("Equipment Profile = profile") && fx.contains("Camera = camera") && fx.contains("Mount = mount"));
        assert!(!fx.contains("My Profile") && !fx.contains("Some Guide Camera") && !fx.contains("Some Mount"));
        assert!(fx.contains("Log enabled at 2000-01-01 22:31:07"), "the date goes, the time of day stays: {fx}");
        assert!(!fx.contains("2026"));
        let parsed = parse(&fx);
        assert_eq!(parsed.sections.len(), 1);
        assert_eq!(parsed.sections[0].frames.len(), 12);
        assert_eq!(parsed.sections[0].frames[0].frame, 1);
        assert!((parsed.sections[0].frames[0].time_s - 0.0).abs() < 1e-9, "times start at zero");
    }

    #[test]
    fn a_window_starts_at_a_reset_point_only() {
        let text = sample("p");
        // frame 7 follows the "stars back" line: a reset point
        let fx = make_fixture(&text, &FixtureOptions { from_frame: Some(7), frames: Some(4), ..Default::default() }).unwrap();
        let p = parse(&fx);
        assert_eq!(p.sections[0].frames.len(), 4);
        assert_eq!(p.sections[0].frames[0].frame, 1);
        assert_eq!(make_fixture(&text, &FixtureOptions { from_frame: Some(5), ..Default::default() }), Err(FixtureError::NotAResetPoint(5)));
    }

    #[test]
    fn the_anonymiser_refuses_a_header_with_a_site_line() {
        let text = sample("p");
        for bad in [
            "Site = Somewhere",
            "Latitude = 40.1",
            "Longitude = -3.2 deg",
            "Hostname = observatory-pi",
            "Camera serial = 1234ABCD",
            "Server address = 192.168.1.20",
            "Contact = someone@example.org",
            "API token = abc123",
            "Lat 40.1 Lon -3.2",
        ] {
            let with = text.replacen("Guide source = ", &format!("{bad}\nGuide source = "), 1);
            for opts in [FixtureOptions::default(), FixtureOptions { anon_names: true, ..Default::default() }] {
                match make_fixture(&with, &opts) {
                    Err(FixtureError::Refused { line_no: 5, .. }) => {}
                    other => panic!("{bad:?} should be refused at line 5, got {other:?}"),
                }
            }
            assert!(check_allow_list(&with).is_err());
        }
    }

    #[test]
    fn a_name_with_a_serial_or_an_address_is_refused_even_without_anon_names() {
        assert!(matches!(make_fixture(&sample("Rig serial 12345"), &FixtureOptions::default()), Err(FixtureError::Refused { line_no: 2, .. })));
        assert!(matches!(make_fixture(&sample("pi at 10.0.0.7"), &FixtureOptions::default()), Err(FixtureError::Refused { line_no: 2, .. })));
        // with anon_names the name is never copied, but the log is still refused: the check is on the input
        assert!(make_fixture(&sample("Rig serial 12345"), &FixtureOptions { anon_names: true, ..Default::default() }).is_err());
    }

    #[test]
    fn an_unknown_line_or_info_note_is_refused() {
        let text = sample("p");
        let with = text.replacen("Guide source = ", "Rotator pos = 12.0\nGuide source = ", 1);
        assert!(matches!(make_fixture(&with, &FixtureOptions::default()), Err(FixtureError::Refused { reason: "a line that is not on the allow-list", .. })));
        let note = text.replacen("INFO: Guide stars back, stars = 4", "INFO: the owner's note about Tuesday", 1);
        assert!(matches!(make_fixture(&note, &FixtureOptions::default()), Err(FixtureError::Refused { .. })));
    }

    #[test]
    fn the_size_limit_is_enforced() {
        assert!(matches!(make_fixture(&sample("p"), &FixtureOptions { max_bytes: 100, ..Default::default() }), Err(FixtureError::TooBig(_))));
    }
}
