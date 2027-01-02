//! A reader for PHD2's guide log (text format, log version 2.5 and the older logs that ship with PHD2's own test data).
//!
//! It reads what a replay needs and nothing else: the header of each `Guiding Begins` section (pixel scale, calibration angles and
//! rates, the two guide algorithms with their parameters, the Dec guide mode, the pier side and declination), the `INFO:` lines that
//! matter for replay (settling, lock position, dither, pause and resume, `Guiding parameter change`) and every row of the table
//! (`RARawDistance` and `DECRawDistance` in; `RAGuideDistance`, `DECGuideDistance` and the pulses out; `DROP` rows apart).
//!
//! The reader never fails and never panics: a line it does not understand is kept as a note or reported in
//! [`ImportedLog::problems`], and everything else is still read (a fuzz corpus made from the fixtures checks that, weekly).
//! Pure text in, data out: no file, no clock. The format is described by PHD2's published logs; this file is SkyCtl's own and
//! holds no PHD2 code.

/// A line the reader could not use (1-based line number).
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub line: usize,
    pub what: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionKind {
    Guiding,
    Calibration,
}

/// A whole log.
#[derive(Clone, Debug, Default)]
pub struct ImportedLog {
    /// The first line when it is PHD2's version line (`PHD2 version ..., Log version 2.5. ...`).
    pub version_line: Option<String>,
    pub sections: Vec<Section>,
    pub problems: Vec<Problem>,
}

impl ImportedLog {
    /// The guiding sections.
    pub fn guiding(&self) -> impl Iterator<Item = &Section> {
        self.sections.iter().filter(|s| s.kind == SectionKind::Guiding)
    }
    /// Every mount step of every guiding section.
    pub fn steps(&self) -> impl Iterator<Item = &Step> {
        self.guiding().flat_map(|s| s.items.iter()).filter_map(|i| if let Item::Step(s) = i { Some(s) } else { None })
    }
}

#[derive(Clone, Debug)]
pub struct Section {
    pub kind: SectionKind,
    /// The text after `Guiding Begins at` / `Calibration Begins at` (PHD2 writes local time; nothing here parses it).
    pub begins_at: Option<String>,
    pub ends_at: Option<String>,
    /// False when the table starts without a header (a file cut from the middle of a log).
    pub has_header: bool,
    pub header: Header,
    pub items: Vec<Item>,
    /// Lines of a calibration section (the step table and the closing line), kept as text.
    pub calibration_lines: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Header {
    pub profile: Option<String>,
    pub camera: Option<String>,
    pub mount: Option<String>,
    pub pixel_scale_arcsec: Option<f64>,
    pub binning: Option<u32>,
    pub focal_mm: Option<f64>,
    pub exposure_ms: Option<f64>,
    /// The calibration, as the header prints it: angles in degrees, rates in pixels per second.
    pub x_angle_deg: Option<f64>,
    pub x_rate: Option<f64>,
    pub y_angle_deg: Option<f64>,
    pub y_rate: Option<f64>,
    pub parity: Option<String>,
    pub ra_algo: Option<AlgoSpec>,
    pub dec_algo: Option<AlgoSpec>,
    pub max_ra_ms: Option<f64>,
    pub max_dec_ms: Option<f64>,
    pub dec_mode: Option<String>,
    pub backlash_enabled: Option<bool>,
    pub backlash_ms: Option<f64>,
    pub dec_deg: Option<f64>,
    pub hour_angle_h: Option<f64>,
    pub pier_side: Option<String>,
    pub lock: Option<(f64, f64)>,
}

/// One guide algorithm as the header names it, with its `key = value` pairs in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AlgoSpec {
    pub name: String,
    pub params: Vec<(String, String)>,
}

impl AlgoSpec {
    /// A parameter by name (case does not matter). A value printed with a percent sign is returned as a fraction
    /// (`90%` is 0.9); any other value as printed.
    pub fn num(&self, key: &str) -> Option<f64> {
        let (_, v) = self.params.iter().find(|(k, _)| k.eq_ignore_ascii_case(key))?;
        parse_value(v)
    }

    /// The algorithm as far as a replay can run it.
    pub fn kind(&self) -> AlgoKind {
        let n = self.name.to_ascii_lowercase();
        let n = n.trim();
        match n {
            "hysteresis" => match (self.num("hysteresis"), self.num("aggression"), self.num("minimum move")) {
                (Some(hysteresis), Some(aggression), Some(min_move)) => AlgoKind::Hysteresis { hysteresis, aggression, min_move },
                _ => AlgoKind::Unsupported(self.name.clone()),
            },
            "resist switch" => match (self.num("aggression"), self.num("minimum move")) {
                (Some(aggression), Some(min_move)) => {
                    let fast_switch = self.params.iter().find(|(k, _)| k.eq_ignore_ascii_case("FastSwitch")).map(|(_, v)| v.eq_ignore_ascii_case("enabled")).unwrap_or(true);
                    AlgoKind::ResistSwitch { aggression, min_move, fast_switch }
                }
                _ => AlgoKind::Unsupported(self.name.clone()),
            },
            // PHD2's class names, and what `GetSettingsSummary` prints: `Slope weight = 5.000, Minimum move = 0.200`, `Aggressiveness = 80.000, ...`
            "lowpass" => match (self.num("slope weight"), self.num("minimum move")) {
                (Some(slope_weight), Some(min_move)) => AlgoKind::LowPass { slope_weight, min_move },
                _ => AlgoKind::Unsupported(self.name.clone()),
            },
            "lowpass2" => match (self.num("aggressiveness"), self.num("minimum move")) {
                (Some(aggressiveness), Some(min_move)) => AlgoKind::LowPass2 { aggressiveness, min_move },
                _ => AlgoKind::Unsupported(self.name.clone()),
            },
            // `Type=Bessel-4, Exp-factor=2.0, Minimum move = 0.200` (the exposure factor is printed with one decimal)
            "zfilter" => match (self.num("exp-factor"), self.num("minimum move")) {
                (Some(exp_factor), Some(min_move)) => AlgoKind::ZFilter { exp_factor, min_move },
                _ => AlgoKind::Unsupported(self.name.clone()),
            },
            "identity" => AlgoKind::Identity,
            _ => AlgoKind::Unsupported(self.name.clone()),
        }
    }
}

/// The algorithms a replay can run today, with their parameters in PHD2's units (fractions, pixels).
#[derive(Clone, Debug, PartialEq)]
pub enum AlgoKind {
    Identity,
    Hysteresis { hysteresis: f64, aggression: f64, min_move: f64 },
    ResistSwitch { aggression: f64, min_move: f64, fast_switch: bool },
    /// `slope_weight` as printed, `aggressiveness` in percent as printed (80 is 80 %).
    LowPass { slope_weight: f64, min_move: f64 },
    LowPass2 { aggressiveness: f64, min_move: f64 },
    ZFilter { exp_factor: f64, min_move: f64 },
    /// Predictive PEC and anything unknown: the log cannot be replayed on this axis yet.
    Unsupported(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Ra,
    Dec,
}

impl Axis {
    pub fn name(self) -> &'static str {
        match self {
            Axis::Ra => "ra",
            Axis::Dec => "dec",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Step(Step),
    Drop(Drop),
    Event(Event),
}

/// One row of the table for a frame that was guided.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub line: usize,
    pub frame: u32,
    pub time_s: f64,
    /// The star's offset from the lock position, camera pixels.
    pub dx: f64,
    pub dy: f64,
    /// The same offset along the mount's axes (what the algorithms get).
    pub ra_raw: f64,
    pub dec_raw: f64,
    /// What the algorithms answered, pixels.
    pub ra_guide: f64,
    pub dec_guide: f64,
    pub ra_ms: u32,
    pub ra_dir: Option<char>,
    pub dec_ms: u32,
    pub dec_dir: Option<char>,
    pub star_mass: f64,
    pub snr: f64,
    pub error_code: i32,
}

impl Step {
    pub fn raw(&self, axis: Axis) -> f64 {
        match axis {
            Axis::Ra => self.ra_raw,
            Axis::Dec => self.dec_raw,
        }
    }
    pub fn guide(&self, axis: Axis) -> f64 {
        match axis {
            Axis::Ra => self.ra_guide,
            Axis::Dec => self.dec_guide,
        }
    }
    pub fn ms(&self, axis: Axis) -> u32 {
        match axis {
            Axis::Ra => self.ra_ms,
            Axis::Dec => self.dec_ms,
        }
    }
}

/// A frame that was not guided (`DROP` row): the star was lost, its mass changed, and so on.
#[derive(Clone, Debug, PartialEq)]
pub struct Drop {
    pub line: usize,
    pub frame: u32,
    pub time_s: f64,
    pub error_code: i32,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    SettlingStarted,
    SettlingComplete,
    SetLockPosition { x: f64, y: f64 },
    Dither { dx: f64, dy: f64, x: f64, y: f64 },
    Pause,
    Resume,
    /// `Guiding parameter change, <axis> <algorithm> <parameter> = <value>`. `value` is in PHD2's units: the log prints
    /// aggression and hysteresis as percent, and they are divided by 100 here; other values are as printed.
    ParamChange { axis: Option<Axis>, algo: String, param: String, value: f64 },
    /// SkyCtl's `Settle rule, 1.50 px for 10 s, timeout 60 s` (PHD2's logs do not print the rule).
    SettleRule { tolerance_px: f64, settle_s: f64, timeout_s: f64 },
    /// SkyCtl's `Meridian flip, calibration turned over, pier side = East`.
    Flip { pier: Option<String> },
    /// SkyCtl's `Calibration in force, <how>, declination = 12.0 deg` (`how`: made in this run, restored from a saved one, turned over for the pier side).
    CalibrationInForce { how: String },
    /// Any other `INFO:` line, without the prefix.
    Other(String),
}

// ---------------------------------------------------------------------------------------------------------------------------------

fn parse_value(v: &str) -> Option<f64> {
    let v = v.trim();
    if let Some(p) = v.strip_suffix('%') {
        return p.trim().parse::<f64>().ok().filter(|x| x.is_finite()).map(|x| x / 100.0);
    }
    // a value may carry a unit after a space ("240 mm", "7.5 a-s/s"): the number is the first word
    v.split_whitespace().next()?.parse::<f64>().ok().filter(|x| x.is_finite())
}

fn num(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|x| x.is_finite())
}

/// Splits `Key = v Other key = w` into pairs: the first key is before the first `=`, every later key is what follows the
/// first word of the text between two `=` (PHD2 prints `Minimum move = 0.100 Aggression = 60% FastSwitch = enabled`).
fn pairs(segment: &str) -> Vec<(String, String)> {
    let parts: Vec<&str> = segment.split('=').collect();
    if parts.len() < 2 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut key = parts[0].trim().to_string();
    for (i, part) in parts.iter().enumerate().skip(1) {
        let part = part.trim();
        if i + 1 == parts.len() {
            out.push((key.clone(), part.to_string()));
        } else {
            let (value, next) = match part.split_once(char::is_whitespace) {
                Some((v, k)) => (v.trim(), k.trim()),
                None => (part, ""),
            };
            out.push((key.clone(), value.to_string()));
            key = next.to_string();
        }
    }
    out
}

/// `Key = value` pairs of a line whose parts are separated by commas.
fn comma_pairs(text: &str) -> Vec<(String, String)> {
    text.split(',').flat_map(pairs).collect()
}

fn find<'a>(p: &'a [(String, String)], key: &str) -> Option<&'a str> {
    p.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.as_str())
}

/// A comma-separated line of `Key = value` pairs to the header; true when it was a line the header knows.
fn header_line(h: &mut Header, line: &str) -> bool {
    let t = line.trim();
    if let Some(v) = t.strip_prefix("Equipment Profile =") {
        h.profile = Some(v.trim().to_string());
        return true;
    }
    if let Some(v) = t.strip_prefix("Camera =") {
        // the camera's own name may hold commas: the name is what comes before `, gain =` (or the whole text)
        let name = v.split(", gain =").next().unwrap_or(v).trim();
        h.camera = Some(name.to_string());
        return true;
    }
    if let Some(v) = t.strip_prefix("Mount =") {
        let name = v.split("connected").next().unwrap_or(v).split("xAngle").next().unwrap_or(v).trim().trim_end_matches(',').trim();
        h.mount = Some(name.to_string());
        let p = comma_pairs(v);
        h.x_angle_deg = find(&p, "xAngle").and_then(parse_value);
        h.x_rate = find(&p, "xRate").and_then(parse_value);
        h.y_angle_deg = find(&p, "yAngle").and_then(parse_value);
        h.y_rate = find(&p, "yRate").and_then(parse_value);
        h.parity = find(&p, "parity").map(|s| s.trim().to_string());
        return true;
    }
    if t.starts_with("Pixel scale =") {
        let p = comma_pairs(t);
        h.pixel_scale_arcsec = find(&p, "Pixel scale").and_then(parse_value);
        h.binning = find(&p, "Binning").and_then(|v| v.trim().parse().ok());
        h.focal_mm = find(&p, "Focal length").and_then(parse_value);
        return true;
    }
    if let Some(v) = t.strip_prefix("Exposure =") {
        h.exposure_ms = parse_value(v);
        return true;
    }
    if t.starts_with("Backlash comp =") {
        let p = comma_pairs(t);
        h.backlash_enabled = find(&p, "Backlash comp").map(|v| v.eq_ignore_ascii_case("enabled"));
        h.backlash_ms = find(&p, "pulse").and_then(parse_value);
        return true;
    }
    if t.starts_with("Calibration step =") {
        let p = comma_pairs(t);
        h.max_ra_ms = find(&p, "Max RA duration").and_then(parse_value);
        h.max_dec_ms = find(&p, "Max DEC duration").and_then(parse_value);
        h.dec_mode = find(&p, "DEC guide mode").map(|s| s.to_string());
        return true;
    }
    if t.starts_with("Dec =") && (t.contains("Hour angle") || t.contains("Pier side")) {
        let p = comma_pairs(t);
        h.dec_deg = find(&p, "Dec").and_then(parse_value);
        h.hour_angle_h = find(&p, "Hour angle").and_then(parse_value);
        h.pier_side = find(&p, "Pier side").map(|s| s.to_string());
        return true;
    }
    if let Some(v) = t.strip_prefix("Lock position =") {
        // "631.655, 509.721, Star position = 631.655, 509.721, HFD = 2.92 px"
        let head = v.split("Star position").next().unwrap_or(v);
        let mut it = head.split(',').map(num);
        if let (Some(Some(x)), Some(Some(y))) = (it.next(), it.next()) {
            h.lock = Some((x, y));
        }
        return true;
    }
    false
}

/// `X guide algorithm = Hysteresis, Hysteresis = 0.300, Aggression = 0.600, Minimum move = 0.100` to (is X, spec).
fn algo_line(line: &str) -> Option<(bool, AlgoSpec)> {
    let t = line.trim();
    let (is_x, rest) = match t.strip_prefix("X guide algorithm =") {
        Some(r) => (true, r),
        None => (false, t.strip_prefix("Y guide algorithm =")?),
    };
    let mut parts = rest.splitn(2, ',');
    let name = parts.next()?.trim().to_string();
    let params = parts.next().map(comma_pairs).unwrap_or_default();
    Some((is_x, AlgoSpec { name, params }))
}

/// Splits a CSV row at commas outside double quotes; the quotes are removed.
fn csv_fields(line: &str) -> Vec<String> {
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

fn dir_char(s: &str) -> Option<char> {
    s.trim().chars().next()
}

fn axis_of(word: &str) -> Option<Axis> {
    match word.to_ascii_uppercase().as_str() {
        "RA" => Some(Axis::Ra),
        "DEC" => Some(Axis::Dec),
        _ => None,
    }
}

/// `Guiding parameter change, RA Hysteresis aggression = 70.00` and `..., DEC Resist switch aggression = 85.00`.
fn param_change(rest: &str) -> Event {
    let Some((lhs, rhs)) = rest.rsplit_once('=') else { return Event::Other(format!("Guiding parameter change, {rest}")) };
    let Some(value) = num(rhs) else { return Event::Other(format!("Guiding parameter change, {rest}")) };
    let words: Vec<&str> = lhs.split_whitespace().collect();
    let (axis, words) = match words.first().and_then(|w| axis_of(w)) {
        Some(a) => (Some(a), &words[1..]),
        None => (None, &words[..]),
    };
    // the parameter is the last word (or the last two for "minimum move"), the algorithm is what is before it
    let (algo, param) = match words {
        [] => (String::new(), String::new()),
        [only] => (String::new(), (*only).to_string()),
        _ => {
            let n = words.len();
            let two = words[n - 2..].join(" ").to_ascii_lowercase();
            if two == "minimum move" || two == "control gain" || two == "prediction gain" {
                (words[..n - 2].join(" "), two)
            } else {
                (words[..n - 1].join(" "), words[n - 1].to_ascii_lowercase())
            }
        }
    };
    let percent = param == "aggression" || param == "hysteresis";
    Event::ParamChange { axis, algo, param, value: if percent { value / 100.0 } else { value } }
}

fn event(text: &str) -> Event {
    let t = text.trim();
    if let Some(r) = t.strip_prefix("SETTLING STATE CHANGE,") {
        let r = r.trim().to_ascii_lowercase();
        if r.contains("started") {
            return Event::SettlingStarted;
        }
        if r.contains("complete") {
            return Event::SettlingComplete;
        }
    }
    if let Some(r) = t.strip_prefix("SET LOCK POSITION,") {
        if let Some((_, pos)) = r.split_once('=') {
            let mut it = pos.split(',').map(num);
            if let (Some(Some(x)), Some(Some(y))) = (it.next(), it.next()) {
                return Event::SetLockPosition { x, y };
            }
        }
    }
    if let Some(r) = t.strip_prefix("DITHER by") {
        // "-4.987, 0.636, new lock pos = 636.680, 509.874"
        if let Some((by, pos)) = r.split_once("new lock pos =") {
            let b: Vec<Option<f64>> = by.split(',').map(num).collect();
            let p: Vec<Option<f64>> = pos.split(',').map(num).collect();
            if let (Some(Some(dx)), Some(Some(dy)), Some(Some(x)), Some(Some(y))) = (b.first().copied(), b.get(1).copied(), p.first().copied(), p.get(1).copied()) {
                return Event::Dither { dx, dy, x, y };
            }
        }
    }
    if t.eq_ignore_ascii_case("Server received PAUSE") {
        return Event::Pause;
    }
    if t.eq_ignore_ascii_case("Server received RESUME") {
        return Event::Resume;
    }
    if let Some(r) = t.strip_prefix("Settle rule,") {
        // "1.50 px for 10 s, timeout 60 s"
        let w: Vec<&str> = r.split(|c: char| c == ',' || c.is_whitespace()).filter(|x| !x.is_empty()).collect();
        if let [tol, "px", "for", secs, "s", "timeout", to, "s"] = w.as_slice() {
            if let (Some(tolerance_px), Some(settle_s), Some(timeout_s)) = (num(tol), num(secs), num(to)) {
                return Event::SettleRule { tolerance_px, settle_s, timeout_s };
            }
        }
    }
    if let Some(r) = t.strip_prefix("Meridian flip,") {
        let pier = r.split_once("pier side =").map(|(_, p)| p.trim().to_string()).filter(|p| !p.is_empty());
        return Event::Flip { pier };
    }
    if let Some(r) = t.strip_prefix("Calibration in force,") {
        let how = r.split(", declination").next().unwrap_or(r).trim().to_string();
        return Event::CalibrationInForce { how };
    }
    if let Some(r) = t.strip_prefix("Guiding parameter change,") {
        return param_change(r);
    }
    Event::Other(t.to_string())
}

fn row(line_no: usize, line: &str) -> Result<Item, String> {
    let f = csv_fields(line);
    if f.len() < 3 {
        return Err("a table row with fewer than three fields".into());
    }
    let frame: u32 = f[0].trim().parse().map_err(|_| "the frame number is not a number".to_string())?;
    let time_s = num(&f[1]).ok_or("the time is not a number")?;
    let kind = f[2].trim();
    let get = |i: usize| f.get(i).map(|s| s.trim()).unwrap_or("");
    let err: i32 = get(17).parse().unwrap_or(0);
    if kind.eq_ignore_ascii_case("DROP") {
        return Ok(Item::Drop(Drop { line: line_no, frame, time_s, error_code: err, reason: get(18).to_string() }));
    }
    if f.len() < 18 {
        return Err("a table row with fewer than 18 fields".into());
    }
    let n = |i: usize, what: &str| num(get(i)).ok_or_else(|| format!("{what} is not a number"));
    let ms = |i: usize| -> u32 { num(get(i)).filter(|v| *v >= 0.0 && *v < 1.0e9).map(|v| v as u32).unwrap_or(0) };
    Ok(Item::Step(Step {
        line: line_no,
        frame,
        time_s,
        dx: n(3, "dx")?,
        dy: n(4, "dy")?,
        ra_raw: n(5, "RARawDistance")?,
        dec_raw: n(6, "DECRawDistance")?,
        ra_guide: n(7, "RAGuideDistance")?,
        dec_guide: n(8, "DECGuideDistance")?,
        ra_ms: ms(9),
        ra_dir: dir_char(get(10)),
        dec_ms: ms(11),
        dec_dir: dir_char(get(12)),
        star_mass: num(get(15)).unwrap_or(0.0),
        snr: num(get(16)).unwrap_or(0.0),
        error_code: err,
    }))
}

fn new_section(kind: SectionKind, begins_at: Option<String>, has_header: bool) -> Section {
    Section { kind, begins_at, ends_at: None, has_header, header: Header::default(), items: Vec::new(), calibration_lines: Vec::new() }
}

/// Reads a PHD2 guide log. Never fails; what could not be read is in [`ImportedLog::problems`].
pub fn import(text: &str) -> ImportedLog {
    let mut log = ImportedLog::default();
    let mut cur: Option<Section> = None;
    // after an algorithm line, lines that are not a known header line and look like `Key = value` belong to it (Predictive PEC's gains)
    let mut last_algo: Option<bool> = None;
    let mut in_table = false;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    for (i, raw) in text.lines().enumerate() {
        let no = i + 1;
        let line = raw.trim_end_matches('\r');
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if let Some(r) = t.strip_prefix("Guiding Begins at") {
            if let Some(s) = cur.take() {
                log.sections.push(s);
            }
            cur = Some(new_section(SectionKind::Guiding, Some(r.trim().to_string()), true));
            last_algo = None;
            in_table = false;
            continue;
        }
        if let Some(r) = t.strip_prefix("Calibration Begins at") {
            if let Some(s) = cur.take() {
                log.sections.push(s);
            }
            cur = Some(new_section(SectionKind::Calibration, Some(r.trim().to_string()), true));
            last_algo = None;
            in_table = false;
            continue;
        }
        if let Some(r) = t.strip_prefix("Guiding Ends at").or_else(|| t.strip_prefix("Calibration Ends at")) {
            if let Some(s) = cur.as_mut() {
                s.ends_at = Some(r.trim().to_string());
            }
            continue;
        }
        if t.starts_with("Frame,Time,") {
            if cur.is_none() {
                // a table without any header (a file cut from the middle of a log)
                cur = Some(new_section(SectionKind::Guiding, None, false));
            }
            in_table = true;
            continue;
        }
        if t.starts_with("PHD2 version") && log.version_line.is_none() && cur.is_none() {
            log.version_line = Some(t.to_string());
            continue;
        }
        if let Some(r) = t.strip_prefix("INFO:") {
            if let Some(s) = cur.as_mut() {
                s.items.push(Item::Event(event(r)));
            }
            continue;
        }
        let looks_like_row = t.as_bytes().first().map_or(false, |b| b.is_ascii_digit()) && t.contains(',') && t.contains("\"");
        if looks_like_row || (in_table && t.as_bytes().first().map_or(false, |b| b.is_ascii_digit())) {
            if cur.is_none() {
                cur = Some(new_section(SectionKind::Guiding, None, false));
            }
            let s = cur.as_mut().unwrap();
            if s.kind == SectionKind::Calibration {
                s.calibration_lines.push(t.to_string());
                continue;
            }
            match row(no, t) {
                Ok(item) => s.items.push(item),
                Err(what) => log.problems.push(Problem { line: no, what }),
            }
            continue;
        }
        match cur.as_mut() {
            None => {
                // before any section: the log's own preamble (equipment lines of a version 2.5 log)
            }
            Some(s) if s.kind == SectionKind::Calibration => s.calibration_lines.push(t.to_string()),
            Some(s) => {
                if let Some((is_x, spec)) = algo_line(t) {
                    if is_x {
                        s.header.ra_algo = Some(spec);
                    } else {
                        s.header.dec_algo = Some(spec);
                    }
                    last_algo = Some(is_x);
                } else if header_line(&mut s.header, t) {
                    last_algo = None;
                } else if t.contains('=') && !in_table {
                    // a parameter line of the algorithm named above it (Predictive PEC's gains and hyperparameters)
                    if let Some(is_x) = last_algo {
                        let spec = if is_x { s.header.ra_algo.as_mut() } else { s.header.dec_algo.as_mut() };
                        if let Some(spec) = spec {
                            spec.params.extend(pairs(t));
                        }
                    }
                } else if t.contains(',') || t.contains('=') {
                    // unknown, kept out of the way
                }
            }
        }
    }
    if let Some(s) = cur.take() {
        log.sections.push(s);
    }
    if log.sections.is_empty() && !text.trim().is_empty() {
        log.problems.push(Problem { line: 1, what: "no guiding section and no table: this is not a PHD2 guide log".into() });
    }
    log
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "Guiding Begins at 2017-02-18 20:31:15\n\
Dither = both axes, Dither scale = 1.000\n\
Pixel scale = 3.82 arc-sec/px, Binning = 1, Focal length = 400 mm\n\
Equipment Profile = test profile\n\
Camera = Some Camera, gain = 95, full size = 648 x 486\n\
Exposure = 3000 ms\n\
Mount = Some Mount,  connected, guiding enabled, xAngle = 169.6, xRate = 3.961, yAngle = -100.8, yRate = 3.924, parity = +/+,\n\
X guide algorithm = Hysteresis, Hysteresis = 0.300, Aggression = 0.600, Minimum move = 0.100\n\
Y guide algorithm = Resist Switch, Minimum move = 0.100 Aggression = 60% FastSwitch = enabled\n\
Backlash comp = enabled, pulse = 106 ms\n\
Calibration step = x, Max RA duration = 2000, Max DEC duration = 2000, DEC guide mode = Auto\n\
Dec = 5.2 deg, Hour angle = -1.39 hr, Pier side = West, Rotator pos = N/A\n\
Lock position = 444.003, 198.480, Star position = 444.003, 198.480, HFD = 3.94 px\n\
Frame,Time,mount,dx,dy,RARawDistance,DECRawDistance,RAGuideDistance,DECGuideDistance,RADuration,RADirection,DECDuration,DECDirection,XStep,YStep,StarMass,SNR,ErrorCode\n\
1,3.311,\"Mount\",-0.192,0.063,0.201,-0.029,0.084,0.000,21,W,0,,,,26543,89.69,0\n\
INFO: Guiding parameter change, RA Hysteresis aggression = 70.00\n\
2,6.597,\"Mount\",-0.162,0.119,0.181,-0.090,0.091,0.000,23,W,0,,,,26095,90.08,0\n\
3,9.0,\"DROP\",,,,,,,,,,,,,0,0.00,3,\"Star lost - low mass\"\n\
INFO: DITHER by -4.987, 0.636, new lock pos = 636.680, 509.874\n\
Guiding Ends at 2017-02-18 21:07:41\n";

    #[test]
    fn reads_the_header_the_rows_and_the_events() {
        let log = import(SAMPLE);
        assert!(log.problems.is_empty(), "{:?}", log.problems);
        let s = &log.sections[0];
        assert_eq!(s.begins_at.as_deref(), Some("2017-02-18 20:31:15"));
        assert_eq!(s.ends_at.as_deref(), Some("2017-02-18 21:07:41"));
        let h = &s.header;
        assert_eq!((h.x_angle_deg, h.x_rate, h.y_angle_deg, h.y_rate), (Some(169.6), Some(3.961), Some(-100.8), Some(3.924)));
        assert_eq!(h.camera.as_deref(), Some("Some Camera"));
        assert_eq!(h.mount.as_deref(), Some("Some Mount"));
        assert_eq!(h.dec_deg, Some(5.2));
        assert_eq!(h.pier_side.as_deref(), Some("West"));
        assert_eq!(h.lock, Some((444.003, 198.480)));
        assert_eq!(h.max_ra_ms, Some(2000.0));
        assert_eq!(h.backlash_ms, Some(106.0));
        assert_eq!(h.ra_algo.as_ref().unwrap().kind(), AlgoKind::Hysteresis { hysteresis: 0.3, aggression: 0.6, min_move: 0.1 });
        assert_eq!(h.dec_algo.as_ref().unwrap().kind(), AlgoKind::ResistSwitch { aggression: 0.6, min_move: 0.1, fast_switch: true });
        assert_eq!(s.items.len(), 5);
        let Item::Step(first) = &s.items[0] else { panic!() };
        assert_eq!((first.frame, first.ra_raw, first.ra_guide, first.ra_ms, first.ra_dir), (1, 0.201, 0.084, 21, Some('W')));
        assert_eq!(s.items[1], Item::Event(Event::ParamChange { axis: Some(Axis::Ra), algo: "Hysteresis".into(), param: "aggression".into(), value: 0.7 }));
        let Item::Drop(d) = &s.items[3] else { panic!() };
        assert_eq!((d.frame, d.error_code, d.reason.as_str()), (3, 3, "Star lost - low mass"));
        assert!(matches!(s.items[4], Item::Event(Event::Dither { .. })));
    }

    #[test]
    fn lowpass_and_lowpass2_are_read_from_the_header_lines() {
        let lp = AlgoSpec { name: "Lowpass".into(), params: vec![("Slope weight".into(), "5.000".into()), ("Minimum move".into(), "0.200".into())] };
        assert_eq!(lp.kind(), AlgoKind::LowPass { slope_weight: 5.0, min_move: 0.2 });
        let lp2 = AlgoSpec { name: "Lowpass2".into(), params: vec![("Aggressiveness".into(), "80.000".into()), ("Minimum move".into(), "0.200".into())] };
        assert_eq!(lp2.kind(), AlgoKind::LowPass2 { aggressiveness: 80.0, min_move: 0.2 });
        assert!(matches!(AlgoSpec { name: "Lowpass2".into(), params: vec![] }.kind(), AlgoKind::Unsupported(_)));
    }

    #[test]
    fn zfilter_is_read_from_the_header_line() {
        let (is_x, spec) = algo_line("X guide algorithm = ZFilter, Type=Bessel-4, Exp-factor=2.0, Minimum move = 0.200").unwrap();
        assert!(is_x);
        assert_eq!(spec.kind(), AlgoKind::ZFilter { exp_factor: 2.0, min_move: 0.2 });
        let (_, butter) = algo_line("Y guide algorithm = ZFilter, Type=Butterworth-4, Exp-factor=1.0, Minimum move = 0.100").unwrap();
        assert_eq!(butter.kind(), AlgoKind::ZFilter { exp_factor: 1.0, min_move: 0.1 });
    }

    #[test]
    fn a_table_without_a_header_is_read_and_marked() {
        let log = import("Frame,Time,mount,dx,dy,RARawDistance,DECRawDistance,RAGuideDistance,DECGuideDistance,RADuration,RADirection,DECDuration,DECDirection,XStep,YStep,StarMass,SNR,ErrorCode\n1,3.666,\"Mount\",0.108,-0.621,0.108,-0.621,0.000,-0.391,0,,70,N,,,39563,73.73,0\n");
        assert_eq!(log.sections.len(), 1);
        assert!(!log.sections[0].has_header);
        assert_eq!(log.steps().count(), 1);
    }

    #[test]
    fn garbage_is_reported_never_a_panic() {
        for s in ["", "\n\n", "hello", "1,2,3", "1,x,\"Mount\"", "Guiding Begins at", "INFO: ", "\u{feff}Frame,Time,", "1,2.0,\"Mount\",a,b\n", "Guiding Ends at"] {
            let _ = import(s);
        }
        assert!(!import("hello world\nnothing here\n").problems.is_empty());
        let bad = import("Guiding Begins at x\nFrame,Time\n1,2.0,\"Mount\",a,b,c,d,e,f,g,h,i,j,k,l,m,n,o\n");
        assert_eq!(bad.problems.len(), 1);
    }

    #[test]
    fn a_percent_is_a_fraction() {
        assert_eq!(parse_value("90%"), Some(0.9));
        assert_eq!(parse_value("240 mm"), Some(240.0));
        assert_eq!(parse_value("nan"), None);
        assert_eq!(pairs("Minimum move = 0.100 Aggression = 60% FastSwitch = enabled").len(), 3);
    }
}
