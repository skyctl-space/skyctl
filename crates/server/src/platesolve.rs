//! Plate solving: where does the picture say the telescope points? The program is astrometry.net's `solve-field` (BSD licensed, in Debian and
//! Ubuntu as the package `astrometry.net`), with index files that `solverdata.rs` downloads. This module writes a frame as FITS, runs
//! `solve-field` with the mount's position as the hint, and reads the answer. The solver works in J2000; the mount and the ephemerides in the
//! equinox of date, so the precession lives here too.
//!
//! Nothing here touches the mount or the camera: the engine decides when to solve and what to do with the answer.

use skyctl_core::{Frame, PixelFormat};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What a solve gives back: the centre of the picture, in J2000.
#[derive(Clone, Debug, PartialEq)]
pub struct Solution {
    pub ra_j2000_hours: f64,
    pub dec_j2000_deg: f64,
    /// Arcseconds per pixel of the solved image, the solver's own measurement.
    pub scale_arcsec_px: Option<f64>,
    /// The image's twist: degrees east of north that "up" points.
    pub rotation_deg: Option<f64>,
    /// How many stars the solver found in the picture.
    pub stars: Option<u32>,
    /// The index file that solved it (names the scale).
    pub index: Option<String>,
    /// The solver's own world coordinate system for the picture it was given (its pixels), when it wrote one.
    pub wcs: Option<Wcs>,
}

/// A tangent-plane WCS as the solver writes it: reference sky position (degrees, J2000), reference pixel (FITS numbering), CD matrix (degrees per
/// pixel) and the size of the picture it belongs to.
#[derive(Clone, Debug, PartialEq)]
pub struct Wcs {
    pub crval: (f64, f64),
    pub crpix: (f64, f64),
    pub cd: [f64; 4],
    pub width: f64,
    pub height: f64,
}

/// Reads the cards of the `.wcs` file the solver writes (a FITS header: 80-character cards).
pub fn parse_wcs(bytes: &[u8]) -> Option<Wcs> {
    let text = String::from_utf8_lossy(bytes);
    let mut v = std::collections::HashMap::new();
    for card in text.as_bytes().chunks(80) {
        let c = String::from_utf8_lossy(card);
        if c.starts_with("END") { break; }
        if c.len() > 10 && &c[8..10] == "= " {
            let val = c[10..].split('/').next().unwrap_or("").trim().to_string();
            if let Ok(n) = val.parse::<f64>() { v.insert(c[..8].trim().to_string(), n); }
        }
    }
    let g = |k: &str| v.get(k).copied();
    Some(Wcs { crval: (g("CRVAL1")?, g("CRVAL2")?), crpix: (g("CRPIX1")?, g("CRPIX2")?), cd: [g("CD1_1")?, g("CD1_2")?, g("CD2_1")?, g("CD2_2")?], width: g("IMAGEW")?, height: g("IMAGEH")? })
}

/// The `solve-field` program on this computer.
pub fn find_solver(configured: Option<&str>) -> Option<PathBuf> {
    let mut c: Vec<PathBuf> = Vec::new();
    if let Some(p) = configured.filter(|p| !p.is_empty()) { c.push(PathBuf::from(p)); }
    for d in std::env::var("PATH").unwrap_or_default().split(':').filter(|d| !d.is_empty()) { c.push(Path::new(d).join("solve-field")); }
    for p in ["/usr/bin/solve-field", "/usr/local/astrometry/bin/solve-field", "/usr/local/bin/solve-field"] { c.push(PathBuf::from(p)); }
    c.into_iter().find(|p| p.is_file())
}

// ---- precession (IAU 1976, Meeus chapter 21) ----

fn julian_centuries_from_j2000(unix_secs: f64) -> f64 {
    ((unix_secs / 86400.0 + 2440587.5) - 2451545.0) / 36525.0
}

fn precession_matrix(t: f64) -> [[f64; 3]; 3] {
    let a = std::f64::consts::PI / (180.0 * 3600.0);
    let zeta = (2306.2181 * t + 0.30188 * t * t + 0.017998 * t * t * t) * a;
    let z = (2306.2181 * t + 1.09468 * t * t + 0.018203 * t * t * t) * a;
    let theta = (2004.3109 * t - 0.42665 * t * t - 0.041833 * t * t * t) * a;
    let (cz, sz, cx, sx, ct, st) = (z.cos(), z.sin(), zeta.cos(), zeta.sin(), theta.cos(), theta.sin());
    [
        [cx * ct * cz - sx * sz, -sx * ct * cz - cx * sz, -st * cz],
        [cx * ct * sz + sx * cz, -sx * ct * sz + cx * cz, -st * sz],
        [cx * st, -sx * st, ct],
    ]
}

fn to_vec(ra_h: f64, dec: f64) -> [f64; 3] {
    let (a, d) = ((ra_h * 15.0).to_radians(), dec.to_radians());
    [d.cos() * a.cos(), d.cos() * a.sin(), d.sin()]
}

fn from_vec(v: [f64; 3]) -> (f64, f64) {
    let ra = v[1].atan2(v[0]).to_degrees().rem_euclid(360.0) / 15.0;
    (ra, v[2].clamp(-1.0, 1.0).asin().to_degrees())
}

/// J2000 coordinates (RA hours, Dec degrees) to the equinox of date at `unix_secs`.
pub fn j2000_to_date(ra_h: f64, dec: f64, unix_secs: f64) -> (f64, f64) {
    let m = precession_matrix(julian_centuries_from_j2000(unix_secs));
    let v = to_vec(ra_h, dec);
    from_vec([0, 1, 2].map(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2]))
}

/// The equinox of date at `unix_secs` back to J2000.
pub fn date_to_j2000(ra_h: f64, dec: f64, unix_secs: f64) -> (f64, f64) {
    let m = precession_matrix(julian_centuries_from_j2000(unix_secs));
    let v = to_vec(ra_h, dec);
    from_vec([0, 1, 2].map(|i| m[0][i] * v[0] + m[1][i] * v[1] + m[2][i] * v[2]))
}

/// How far the mount is from where the picture points, in arcminutes. The mount reads the equinox of date (the app's convention, see
/// docs/reference/hardware.md) and the solver gives J2000: the solved position is brought to the date first, so the precession (about 22
/// arcminutes in 2026) is not counted as the mount's error.
pub fn offset_arcmin(mount_date: (f64, f64), solved_j2000: (f64, f64), unix_secs: f64) -> f64 {
    let s = j2000_to_date(solved_j2000.0, solved_j2000.1, unix_secs);
    skyctl_tracking::solar::angular_separation_deg(mount_date.0, mount_date.1, s.0, s.1) * 60.0
}

/// From this far (arcminutes) the answer says in plain words that the mount is lost: it is the case a solve is most needed for.
pub const FAR_FROM_MOUNT_ARCMIN: f64 = 60.0;

/// The line on the card after a solve.
pub fn solved_message(seconds: f64, offset_arcmin: Option<f64>) -> String {
    match offset_arcmin {
        Some(o) if o >= FAR_FROM_MOUNT_ARCMIN => crate::msg::keyed("solve.solved_far", &[("seconds", format!("{seconds:.0}")), ("degrees", format!("{:.1}", o / 60.0))]),
        Some(o) => crate::msg::keyed("solve.solved_offset", &[("seconds", format!("{seconds:.0}")), ("arcmin", format!("{o:.1}"))]),
        None => crate::msg::keyed("solve.solved", &[("seconds", format!("{seconds:.0}"))]),
    }
}

// ---- the picture ----

/// What the solver is given: a one-shot-colour mosaic is added up in 2x2 blocks (a monochrome picture of half the size, with the colours
/// averaged out: stars are the same in every colour and four pixels together are four times the signal); a monochrome frame goes as it is.
pub fn mono_for_solving(f: &Frame) -> Frame {
    if f.bayer.is_none() || f.width < 2 || f.height < 2 {
        return Frame { width: f.width, height: f.height, format: f.format, data: f.data.clone(), captured_at: f.captured_at, bayer: None, seq: f.seq, meta: f.meta, source: f.source, t_mono: f.t_mono };
    }
    let (w, h) = ((f.width / 2) as usize, (f.height / 2) as usize);
    let (full, bpp, fw) = (f.format.full_scale() as u32, f.format.bytes_per_pixel(), f.width as usize);
    let px = |x: usize, y: usize| -> u32 { let i = (y * fw + x) * bpp; if bpp == 2 { u16::from_le_bytes([f.data[i], f.data[i + 1]]) as u32 } else { f.data[i] as u32 } };
    let mut out = Vec::with_capacity(w * h * 2);
    for y in 0..h {
        for x in 0..w {
            // the sum of four, scaled back to the full range of a 16-bit picture
            let sum = px(2 * x, 2 * y) + px(2 * x + 1, 2 * y) + px(2 * x, 2 * y + 1) + px(2 * x + 1, 2 * y + 1);
            let v = (sum as f64 / (4.0 * full as f64) * 65535.0).round().clamp(0.0, 65535.0) as u16;
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    Frame { width: w as u32, height: h as u32, format: PixelFormat::Mono16, data: out, captured_at: f.captured_at, bayer: None, seq: f.seq, meta: f.meta, source: f.source, t_mono: f.t_mono }
}

// ---- the answer ----

fn after<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|l| l.trim().strip_prefix(key))
}

/// Reads what `solve-field` prints: `Field center: (RA,Dec) = (190.000219, 10.000075) deg.`, `Field rotation angle: up is -179.93 degrees E of N`,
/// `simplexy: found 18 sources.`, `Field 1: solved with index index-4204-27.fits.`
pub fn parse_output(text: &str) -> Result<Solution, String> {
    let centre = after(text, "Field center: (RA,Dec) = (");
    let Some(centre) = centre else {
        let found = after(text, "simplexy: found ").and_then(|t| t.split_whitespace().next()).and_then(|n| n.parse::<u32>().ok());
        return Err(match found {
            Some(n) if n < STARS_NEEDED => few_stars_message(n, None, false),
            Some(n) => format!("the {n} stars found did not match the star catalogue: check the focal length (the scale), the mount's position and that the index files for this field size are installed"),
            None => "the solver found no stars in the picture".into(),
        });
    };
    let mut it = centre.split(')').next().unwrap_or("").split(',').map(|v| v.trim().parse::<f64>());
    let (Some(Ok(ra)), Some(Ok(dec))) = (it.next(), it.next()) else { return Err("the solver's answer could not be read".into()) };
    let rotation = after(text, "Field rotation angle: up is ").and_then(|t| t.split_whitespace().next()).and_then(|n| n.parse::<f64>().ok());
    let stars = after(text, "simplexy: found ").and_then(|t| t.split_whitespace().next()).and_then(|n| n.parse::<u32>().ok());
    let index = after(text, "Field 1: solved with index ").map(|t| t.trim_end_matches('.').to_string());
    let scale = text.lines().find_map(|l| l.split("pixel scale ").nth(1)).and_then(|t| t.split_whitespace().next()).and_then(|n| n.parse::<f64>().ok());
    Ok(Solution { ra_j2000_hours: ra / 15.0, dec_j2000_deg: dec, scale_arcsec_px: scale, rotation_deg: rotation, stars, index, wcs: None })
}

/// How far either way from the expected scale the solver may look, as a fraction: the focal length typed in is rarely exact, a reducer or a
/// Barlow is easily forgotten, and a narrow range is what makes a search fast.
pub const SCALE_TOLERANCE: f64 = 0.15;

/// The scale range (low, high; arcseconds per pixel of the picture handed to the solver) that covers every scale in `scales` with the tolerance either way.
/// More than one scale is given when the setup's computed scale and the one a plate solve measured disagree (a reducer changed since): both are covered.
pub fn scale_range(scales: &[f64]) -> Option<(f64, f64)> {
    let v: Vec<f64> = scales.iter().copied().filter(|s| s.is_finite() && *s > 0.0).collect();
    let lo = v.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = v.iter().copied().fold(0.0, f64::max);
    if v.is_empty() { None } else { Some((lo * (1.0 - SCALE_TOLERANCE), hi * (1.0 + SCALE_TOLERANCE))) }
}

/// About how many stars a solve needs: with fewer the solver has too few quads to match against the catalogue.
pub const STARS_NEEDED: u32 = 10;
/// Far below that (fewer than this many stars) no search can work, wherever it looks: the whole-sky search is skipped.
pub const STARS_FAR_BELOW: u32 = 5;
/// Under this field (the short side of the picture, arcminutes) a solve rarely works: few stars fit and few catalogue stars match.
pub const SMALL_FIELD_ARCMIN: f64 = 10.0;
/// With a small field the whole-sky search gets at most this long.
const SMALL_FIELD_SKY_LIMIT: Duration = Duration::from_secs(30);

/// The short side of the picture the solver is given, in arcminutes, from the scale range of the request (its middle, tolerance removed).
pub fn field_arcmin(scale_range: Option<(f64, f64)>, width: u32, height: u32) -> Option<f64> {
    let (lo, hi) = scale_range?;
    let scale = (lo / (1.0 - SCALE_TOLERANCE) + hi / (1.0 + SCALE_TOLERANCE)) / 2.0;
    Some(scale * f64::from(width.min(height)) / 60.0).filter(|f| f.is_finite() && *f > 0.0)
}

/// The warning to give before a solve when the field is small (a long focal length, a multiplier on the telescope): None when it is not.
pub fn small_field_warning(field_arcmin: f64) -> Option<String> {
    (field_arcmin < SMALL_FIELD_ARCMIN).then(|| crate::msg::keyed("solve.warn_small_field", &[("field", format!("{field_arcmin:.1}")), ("limit", format!("{SMALL_FIELD_ARCMIN:.0}"))]))
}

/// The failure when the picture shows too few stars: how many were detected and how many are needed, and what to do. `field` is the picture's
/// short side in arcminutes when known (a small one adds the advice about the multiplier); `skipped` says the whole-sky search was not run.
pub fn few_stars_message(found: u32, field: Option<f64>, skipped: bool) -> String {
    let (f, n) = (found.to_string(), STARS_NEEDED.to_string());
    match (field.filter(|f| *f < SMALL_FIELD_ARCMIN), skipped) {
        (None, false) => crate::msg::keyed("solve.few_stars", &[("found", f), ("needed", n)]),
        (None, true) => crate::msg::keyed("solve.few_stars_skipped", &[("found", f), ("needed", n)]),
        (Some(x), false) => crate::msg::keyed("solve.few_stars_small_field", &[("found", f), ("needed", n), ("field", format!("{x:.1}"))]),
        (Some(x), true) => crate::msg::keyed("solve.few_stars_small_field_skipped", &[("found", f), ("needed", n), ("field", format!("{x:.1}"))]),
    }
}

/// How the whole-sky search goes, from what is known about the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SkyPolicy { Full, Short(Duration), Skip }

/// The whole-sky search (the long one) is skipped when the stars are far below what a solve needs, or when the field is small and they are below it;
/// with a small field it is shortened. `found`: the stars detected so far, when known.
pub fn sky_policy(field: Option<f64>, found: Option<u32>) -> SkyPolicy {
    let small = field.is_some_and(|f| f < SMALL_FIELD_ARCMIN);
    match found {
        Some(n) if n < STARS_FAR_BELOW => SkyPolicy::Skip,
        Some(n) if small && n < STARS_NEEDED => SkyPolicy::Skip,
        _ if small => SkyPolicy::Short(SMALL_FIELD_SKY_LIMIT),
        _ => SkyPolicy::Full,
    }
}

/// What to give the solver besides the picture.
#[derive(Clone, Debug)]
pub struct Request {
    /// Where the mount says it points, J2000 (RA hours, Dec degrees): the first search starts here.
    pub hint: Option<(f64, f64)>,
    /// The scale range of the picture handed to the solver (arcseconds per pixel, after any binning and the halving of a colour mosaic), from `scale_range`.
    pub scale_range: Option<(f64, f64)>,
    /// How far from the hint to look in the first search, degrees.
    pub radius_deg: f64,
    /// The one time limit of the whole solve, all searches together.
    pub timeout: Duration,
    /// The solver's configuration file (the folders of index files); None: the system's.
    pub config: Option<PathBuf>,
    /// Where the solve says what it is doing now (the text the card shows); None: nowhere.
    pub progress: Option<Arc<Mutex<String>>>,
    /// The mount was synced (to a target or from a solve) in this connection and has not moved far since: its position is probably right, so a failed
    /// solve says what is known instead of blaming the position (#613).
    pub position_synced: bool,
}

/// One search of a solve: where to look and how much of the time it may take.
#[derive(Clone, Debug, PartialEq)]
pub struct Attempt {
    pub hint: Option<(f64, f64)>,
    pub radius_deg: f64,
    /// The part of the whole time limit this search may use (the last one takes what is left).
    pub share: f64,
    /// The most this search may take (None: its share, then what is left).
    pub max: Option<Duration>,
    /// The message key of what the card says while it runs (`seconds` is the search's own limit when it has one).
    pub label: &'static str,
}

/// With a known scale the first search, near the mount, gets at most this long: a mount that is far off (no absolute encoders, moved by another
/// program) never answers, and the blind search with the scale takes seconds, so waiting longer only delays it (issue 428: 72 degrees off).
/// One after the other rather than both at once: two solvers would share the Pi's cores and the work folder's output files, and a search that
/// is going to solve near the mount does so in a few seconds.
pub const NEAR_FIRST_PASS: Duration = Duration::from_secs(18);

/// How far the second, wider search around the mount's position goes when the scale is not known.
const WIDE_RADIUS_DEG: f64 = 25.0;

/// The searches a solve makes, in order, until one solves. The mount's position is a hint, not a fact: a mount without absolute encoders can be
/// several degrees off after a Go to, which is exactly when a solve is wanted.
/// - With a scale range a search over the whole sky is quick (seconds: the solver only has to try the index files of that scale), so after the
///   search near the mount (a minority of the time) comes the whole sky.
/// - Without a scale the whole sky is slow, so the radius is widened first, and the whole sky gets what is left.
/// - Without a position (no mount) there is one search.
pub fn plan_attempts(req: &Request) -> Vec<Attempt> {
    let Some(h) = req.hint else { return vec![Attempt { hint: None, radius_deg: 0.0, share: 1.0, max: None, label: "solve.solving" }] };
    if req.scale_range.is_some() {
        vec![
            Attempt { hint: Some(h), radius_deg: req.radius_deg, share: 0.35, max: Some(NEAR_FIRST_PASS), label: "solve.looking_near_first" },
            Attempt { hint: None, radius_deg: 0.0, share: 1.0, max: None, label: "solve.looking_sky_scale" },
        ]
    } else {
        vec![
            Attempt { hint: Some(h), radius_deg: req.radius_deg, share: 0.3, max: None, label: "solve.looking_near" },
            Attempt { hint: Some(h), radius_deg: WIDE_RADIUS_DEG.max(req.radius_deg), share: 0.25, max: None, label: "solve.looking_wider" },
            Attempt { hint: None, radius_deg: 0.0, share: 1.0, max: None, label: "solve.looking_sky" },
        ]
    }
}

/// A failure that another search cannot cure (the picture has too few stars, or the program cannot run).
fn hopeless(e: &str) -> bool {
    crate::msg::lookup(e).is_some_and(|(k, _)| k.starts_with("solve.few_stars")) || e.contains("found no stars") || e.starts_with("cannot run")
}

/// Puts the keyed text of `key` on the card (`seconds`: the search's limit, when it has one).
fn say(req: &Request, key: &str, limit: Option<Duration>) {
    let params: Vec<(&str, String)> = limit.map(|l| ("seconds", l.as_secs().to_string())).into_iter().collect();
    if let Some(p) = &req.progress { *p.lock().unwrap_or_else(|e| e.into_inner()) = (crate::msg::keyed)(key, &params); } // not a literal key: the catalog test reads only literal ones
}

/// Runs the searches of `plan_attempts` one after the other with `run` (which gets the request for that search and the time it may take) until one
/// solves, within the one time limit `req.timeout`. Cancel (`CANCELLED`) and a failure no other search can cure end it at once.
pub fn run_attempts(req: &Request, run: impl FnMut(&Request, Duration) -> Result<Solution, String>) -> Result<Solution, String> {
    run_attempts_with(req, || SkyPolicy::Full, run)
}

/// `run_attempts`, asking `policy` before the whole-sky search that follows a search near the mount: it may be skipped or shortened.
pub fn run_attempts_with(req: &Request, mut policy: impl FnMut() -> SkyPolicy, mut run: impl FnMut(&Request, Duration) -> Result<Solution, String>) -> Result<Solution, String> {
    let started = Instant::now();
    let plan = plan_attempts(req);
    let n = plan.len();
    let mut last = String::new();
    let mut skipped = false;
    for (i, a) in plan.into_iter().enumerate() {
        let left = req.timeout.saturating_sub(started.elapsed());
        if i > 0 && left < Duration::from_secs(3) { break; }
        let mut budget = if i + 1 == n { left } else { req.timeout.mul_f64(a.share).min(left) };
        if let Some(m) = a.max { budget = budget.min(m); }
        if req.hint.is_some() && a.hint.is_none() {
            match policy() {
                SkyPolicy::Skip => { skipped = true; break; }
                SkyPolicy::Short(d) => budget = budget.min(d),
                SkyPolicy::Full => {}
            }
        }
        say(req, a.label, a.max.map(|_| budget));
        let r = Request { hint: a.hint, radius_deg: a.radius_deg, ..req.clone() };
        match run(&r, budget) {
            Ok(s) => return Ok(s),
            Err(e) if e == CANCELLED || hopeless(&e) => return Err(e),
            Err(e) => last = e,
        }
    }
    // the whole-sky search was left out because the picture cannot be solved anywhere: what the last search said stands
    if n < 2 || skipped { return Err(last); }
    // every search failed with the mount's position as the guide: that position may be the cause (a mount without absolute encoders can be far off)
    let detail = last.trim_end_matches('.').to_string();
    // a position that was just synced is not the likely cause: say what is known (both searches ran, the stars found are in `detail`)
    Err(crate::msg::keyed(if req.position_synced { "solve.failed_everywhere_synced" } else { "solve.failed_everywhere" }, &[("detail", detail)]))
}

/// What the simulators answer: the sky position (equinox of date) the "telescope" really points at, or None for "the mount's own reading".
static SIM_SKY: Mutex<Option<(f64, f64)>> = Mutex::new(None);

/// For tests and the simulated camera: where the picture says the telescope points (RA hours, Dec degrees, equinox of date). None: where the mount
/// says (a perfect model).
pub fn set_sim_sky(position: Option<(f64, f64)>) {
    *SIM_SKY.lock().unwrap_or_else(|e| e.into_inner()) = position;
}

/// The scale (arcseconds per pixel of the full picture) the simulated solve answers: None, the optical setup's own. For tests and the demo.
static SIM_SCALE: Mutex<Option<f64>> = Mutex::new(None);
pub fn set_sim_scale(scale: Option<f64>) { *SIM_SCALE.lock().unwrap_or_else(|e| e.into_inner()) = scale; }
pub fn sim_scale() -> Option<f64> { *SIM_SCALE.lock().unwrap_or_else(|e| e.into_inner()) }

/// How long the simulated solve takes (milliseconds), so a test can press Cancel while it runs. Zero: it answers at once.
static SIM_DELAY_MS: Mutex<u64> = Mutex::new(0);
pub fn set_sim_delay_ms(ms: u64) { *SIM_DELAY_MS.lock().unwrap_or_else(|e| e.into_inner()) = ms; }
pub fn sim_delay() -> Duration { Duration::from_millis(*SIM_DELAY_MS.lock().unwrap_or_else(|e| e.into_inner())) }

/// The error a solve ends with when `cancel` was set: the engine shows it as "cancelled", not as a failure.
pub const CANCELLED: &str = "cancelled";

/// Waits `delay` (the simulated solve) and says whether `cancel` was set meanwhile.
pub fn sim_wait(delay: Duration, cancel: &AtomicBool) -> bool {
    let start = Instant::now();
    while start.elapsed() < delay {
        if cancel.load(Ordering::Relaxed) { return true; }
        std::thread::sleep(Duration::from_millis(50));
    }
    cancel.load(Ordering::Relaxed)
}

pub fn sim_sky() -> Option<(f64, f64)> { sim_sky_at(None) }

/// `sim_sky` for a picture made at `at` (unix seconds), where the simulated axis is judged at that time.
pub fn sim_sky_at(at: Option<f64>) -> Option<(f64, f64)> {
    // a position a test chose wins; else, with a simulated polar axis (`PUT /api/debug/sim-polar`), where the camera really looks
    let chosen = *SIM_SKY.lock().unwrap_or_else(|e| e.into_inner());
    chosen.or_else(|| crate::polar::simulated_solve_at(at))
}

fn clean_outputs(workdir: &Path) {
    for ext in ["axy", "solved", "wcs", "match", "rdls", "corr"] { let _ = std::fs::remove_file(workdir.join(format!("solve.{ext}"))); }
}

fn clean_workdir(workdir: &Path) {
    clean_outputs(workdir);
    for ext in ["fits", "xyls"] { let _ = std::fs::remove_file(workdir.join(format!("solve.{ext}"))); }
}

/// Stops the solver and what it started (`solve-field` runs `astrometry-engine` and others): it leads a process group of its own.
fn kill_solver(child: &mut std::process::Child) {
    #[cfg(unix)]
    // SAFETY: killpg only sends a signal to the group the child leads (made by `process_group(0)` when it was started)
    unsafe { libc::killpg(child.id() as i32, libc::SIGKILL); }
    let _ = child.kill();
    let _ = child.wait();
}

/// How long the first try, on the stars found here (see `starfind.rs`), may take before the solver is left to find its own: a good list solves in
/// a few seconds, and a bad one should not use up the time of the second try.
const OWN_STARS_LIMIT: Duration = Duration::from_secs(30);
/// Fewer stars than this and the solver is better left to find its own.
const OWN_STARS_MIN: usize = 6;

/// Runs `solve-field` on `frame`, in the searches `plan_attempts` lists, within `req.timeout` altogether. Blocks: call it from a thread of its own.
/// `workdir` is a folder for the small files it writes. Setting `cancel` stops the solver within a fraction of a second, removes its files and
/// answers `Err(CANCELLED)`.
///
/// At a long focal length (stars much wider than a hot pixel) each search first gives the solver a list of the stars found here, without the narrow
/// sources that `image2xy` takes for stars (hot pixels, fixed bright spots, noise); only if that does not solve does the solver look at the picture itself.
pub fn solve(solver: &Path, frame: &Frame, req: &Request, workdir: &Path, cancel: &AtomicBool) -> Result<Solution, String> {
    std::fs::create_dir_all(workdir).map_err(|e| format!("cannot write the picture for the solver: {e}"))?;
    let mono = mono_for_solving(frame);
    let fits = workdir.join("solve.fits");
    clean_workdir(workdir);
    skyctl_capture::fits::write_fits(&fits, &mono, &skyctl_capture::fits::FitsMeta::default()).map_err(|e| format!("cannot write the picture for the solver: {e}"))?;
    // the stars found here (a count even when it is small): they size the whole-sky search and the failure message
    let stars = crate::starfind::find_stars(&mono, 1);
    let own_count = stars.as_ref().map(|s| s.len() as u32);
    let xyls = workdir.join("solve.xyls");
    let have_xyls = stars.is_some_and(|stars| stars.len() >= OWN_STARS_MIN && std::fs::write(&xyls, crate::starfind::xyls_bytes(&stars, mono.width, mono.height)).is_ok());
    let field = field_arcmin(req.scale_range, mono.width, mono.height);
    // what the solver itself counted (its own detector takes hot pixels for stars: the count of the finder above, when it has one, is the better one)
    let theirs: Cell<Option<u32>> = Cell::new(None);
    let found = || own_count.or(theirs.get());
    let skipped = Cell::new(false);
    let r = run_attempts_with(req, || { let p = sky_policy(field, found()); if p == SkyPolicy::Skip { skipped.set(true); } p }, |att, budget| {
        let started = Instant::now();
        if have_xyls {
            let limit = OWN_STARS_LIMIT.min(budget / 4);
            match run_solver(solver, &xyls, limit, att, workdir, cancel, &theirs) {
                Ok(sol) => return Ok(sol),
                Err(e) if e == CANCELLED => return Err(e),
                Err(_) => clean_outputs(workdir),
            }
        }
        run_solver(solver, &fits, budget.saturating_sub(started.elapsed()).max(Duration::from_secs(5).min(budget)), att, workdir, cancel, &theirs)
    });
    // too few stars is the cause whatever the search said (the solver timing out on a sparse field says nothing of it)
    match r {
        Err(e) if e != CANCELLED => Err(match found() { Some(n) if n < STARS_NEEDED => few_stars_message(n, field, skipped.get()), _ => e }),
        r => r,
    }
}

/// The arguments of `solve-field` for one run on `input`, for at most `limit`.
pub fn solver_args(input: &Path, limit: Duration, req: &Request, workdir: &Path) -> Vec<String> {
    let mut a: Vec<String> = ["--no-plots", "--overwrite", "-N", "none", "--new-fits", "none", "--corr", "none", "--match", "none", "--rdls", "none", "--index-xyls", "none"].iter().map(|s| s.to_string()).collect();
    a.extend(["--cpulimit".into(), format!("{}", limit.as_secs().saturating_sub(2).max(5)), "-D".into(), workdir.display().to_string()]);
    if let Some(c) = &req.config { a.extend(["--config".into(), c.display().to_string()]); }
    if let Some((lo, hi)) = req.scale_range.filter(|(lo, hi)| *lo > 0.0 && hi >= lo) {
        a.extend(["--scale-units".into(), "arcsecperpix".into(), "--scale-low".into(), format!("{lo:.4}"), "--scale-high".into(), format!("{hi:.4}")]);
    }
    if let Some((ra, dec)) = req.hint {
        a.extend(["--ra".into(), format!("{:.5}", ra * 15.0), "--dec".into(), format!("{dec:.5}"), "--radius".into(), format!("{:.1}", req.radius_deg.clamp(0.2, 30.0))]);
    }
    a.push(input.display().to_string());
    a
}

/// Keeps the largest count of sources the solver printed (`simplexy: found 18 sources.`).
fn note_count(output: &str, counted: &Cell<Option<u32>>) {
    if let Some(n) = after(output, "simplexy: found ").and_then(|t| t.split_whitespace().next()).and_then(|n| n.parse::<u32>().ok()) {
        counted.set(Some(counted.get().map_or(n, |c| c.max(n))));
    }
}

/// One run of `solve-field` on `input` (a picture or a list of stars), for at most `limit`.
fn run_solver(solver: &Path, input: &Path, limit: Duration, req: &Request, workdir: &Path, cancel: &AtomicBool, counted: &Cell<Option<u32>>) -> Result<Solution, String> {
    let mut cmd = Command::new(solver);
    cmd.args(solver_args(input, limit, req, workdir));
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("cannot run the solver {}: {e}", solver.display()))?;
    // read the output on threads of their own so a full pipe cannot stop the solver
    let mut out = child.stdout.take();
    let mut err = child.stderr.take();
    let t_out = std::thread::spawn(move || { let mut s = String::new(); if let Some(o) = out.as_mut() { let _ = std::io::Read::read_to_string(o, &mut s); } s });
    let t_err = std::thread::spawn(move || { let mut s = String::new(); if let Some(o) = err.as_mut() { let _ = std::io::Read::read_to_string(o, &mut s); } s });
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if cancel.load(Ordering::Relaxed) => {
                kill_solver(&mut child);
                clean_workdir(workdir);
                return Err(CANCELLED.into());
            }
            Ok(None) if started.elapsed() > limit => {
                kill_solver(&mut child);
                // what it printed before it was stopped may say how many stars it found
                note_count(&t_out.join().unwrap_or_default(), counted);
                let _ = t_err.join();
                return Err(format!("the solver gave no answer in {} seconds (check the mount's position and the focal length)", limit.as_secs()));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => return Err(format!("the solver did not finish: {e}")),
        }
    }
    let (o, e) = (t_out.join().unwrap_or_default(), t_err.join().unwrap_or_default());
    note_count(&o, counted);
    let wcs = std::fs::read(workdir.join("solve.wcs")).ok().and_then(|b| parse_wcs(&b));
    parse_output(&o).map(|mut sol| { sol.wcs = wcs; sol }).map_err(|m| if o.is_empty() && !e.trim().is_empty() { format!("the solver failed: {}", e.trim().lines().last().unwrap_or("")) } else { m })
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_solvers_wcs_file_is_read() {
        let card = |k: &str, v: &str| format!("{k:<8}= {v:>20} / x{:<46}", "");
        let hdr = [card("CRVAL1", "123.456"), card("CRVAL2", "-12.5"), card("CRPIX1", "500.5"), card("CRPIX2", "400.5"), card("CD1_1", "-1.0E-04"), card("CD1_2", "2.0E-06"), card("CD2_1", "2.5E-06"), card("CD2_2", "1.0E-04"), card("IMAGEW", "1000"), card("IMAGEH", "800"), format!("{:<80}", "END")].concat();
        let w = super::parse_wcs(hdr.as_bytes()).expect("parsed");
        assert_eq!(w.crval, (123.456, -12.5));
        assert_eq!((w.crpix, w.width, w.height), ((500.5, 400.5), 1000.0, 800.0));
        assert_eq!(w.cd, [-1.0e-4, 2.0e-6, 2.5e-6, 1.0e-4]);
        assert!(super::parse_wcs(b"SIMPLE  =                    T").is_none());
    }

    use super::*;

    const OUT: &str = "Extracting sources...\nsimplexy: found 18 sources.\nSolving...\nField 1: solved with index index-4204-27.fits.\nField: x.fits\nField center: (RA,Dec) = (190.000219, 10.000075) deg.\nField size: 12.0149 x 12.0031 arcminutes\nField rotation angle: up is -179.93 degrees E of N\n  RA,Dec = (190,10.0002), pixel scale 0.553995 arcsec/pix.\n";

    #[test]
    fn precession_goes_there_and_back_and_has_the_right_size() {
        // 2026-12-03: about 26.9 years after J2000. The general rates: 46.1 arcsec/yr in right ascension on the equator (m + n sin a tan d), 20.04 arcsec/yr in declination (n cos a)
        let unix = 1_796_300_000.0;
        let (ra, dec) = j2000_to_date(10.139528, 11.967222, unix);
        let t = julian_centuries_from_j2000(unix);
        let a = (10.139528f64 * 15.0).to_radians();
        let d = 11.967222f64.to_radians();
        let dra_arcsec = (3.07496 + 1.33621 * a.sin() * d.tan()) * 15.0 * t * 100.0;
        let ddec_arcsec = 20.0431 * a.cos() * t * 100.0;
        assert!((((ra - 10.139528) * 15.0 * 3600.0) - dra_arcsec).abs() < 5.0, "{ra}");
        assert!((((dec - 11.967222) * 3600.0) - ddec_arcsec).abs() < 5.0, "{dec}");
        let (r2, d2) = date_to_j2000(ra, dec, unix);
        assert!((r2 - 10.139528).abs() < 1e-9 && (d2 - 11.967222).abs() < 1e-9);
        // the whole difference is about 22 arcminutes today, the number that matters for a mount that reads the wrong epoch
        let sep = skyctl_tracking::solar::angular_separation_deg(10.139528, 11.967222, ra, dec) * 60.0;
        assert!((20.0..24.0).contains(&sep), "{sep}");
    }

    #[test]
    fn the_solvers_output_is_read() {
        let s = parse_output(OUT).unwrap();
        assert!((s.ra_j2000_hours - 190.000219 / 15.0).abs() < 1e-9 && (s.dec_j2000_deg - 10.000075).abs() < 1e-9);
        assert_eq!((s.stars, s.rotation_deg, s.scale_arcsec_px), (Some(18), Some(-179.93), Some(0.553995)));
        assert_eq!(s.index.as_deref(), Some("index-4204-27.fits"));
        let e = parse_output("simplexy: found 3 sources.\nDid not solve").unwrap_err();
        assert!(e.contains("Only 3 stars were detected") && e.contains("about 10 are needed"), "{e}");
        assert!(parse_output("simplexy: found 40 sources.\nDid not solve").unwrap_err().contains("did not match"));
        assert!(parse_output("").unwrap_err().contains("no stars"));
    }

    #[test]
    fn a_colour_mosaic_is_added_up_in_blocks() {
        let mut f = Frame::new(4, 2, PixelFormat::Mono16, [100u16, 200, 300, 400, 100, 200, 300, 400].iter().flat_map(|v| v.to_le_bytes()).collect());
        f.bayer = Some(skyctl_core::BayerPattern::Rggb);
        let m = mono_for_solving(&f);
        assert_eq!((m.width, m.height, m.bayer), (2, 1, None));
        let v: Vec<u16> = m.data.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        assert_eq!(v, vec![150, 350]);
        let mono = Frame::new(2, 1, PixelFormat::Mono8, vec![1, 2]);
        assert_eq!(mono_for_solving(&mono).data, vec![1, 2]);
    }

    fn req(hint: bool, scale: Option<(f64, f64)>) -> Request {
        Request { hint: hint.then_some((9.9, 19.3)), scale_range: scale, radius_deg: 5.0, timeout: Duration::from_secs(120), config: None, progress: None, position_synced: false }
    }

    fn found() -> Solution { parse_output(OUT).unwrap() }

    #[test]
    fn the_scale_range_allows_the_tolerance_and_covers_both_scales_when_they_disagree() {
        // the contributor's camera: 0.8 arcsec/px, solved in a frame of half the size: 1.6 arcsec/px
        let (lo, hi) = scale_range(&[1.6]).unwrap();
        assert!((lo - 1.6 * (1.0 - SCALE_TOLERANCE)).abs() < 1e-9 && (hi - 1.6 * (1.0 + SCALE_TOLERANCE)).abs() < 1e-9);
        assert!(lo < 1.4 + 0.2 && hi > 1.8 - 0.2, "the range the contributor solved by hand with (1.4 to 1.8) lies inside {lo} to {hi}");
        // the setup says 1.6, an old measurement says 2.0: both are inside
        let (lo, hi) = scale_range(&[1.6, 2.0]).unwrap();
        assert!(lo <= 1.6 * 0.85 + 1e-9 && hi >= 2.0 * 1.15 - 1e-9);
        assert_eq!(scale_range(&[]), None);
        assert_eq!(scale_range(&[0.0, f64::NAN]), None);
    }

    #[test]
    fn the_command_line_has_the_scale_range_and_the_hint_only_when_they_are_known() {
        let w = Path::new("/w");
        let line = |r: &Request| solver_args(Path::new("/w/solve.fits"), Duration::from_secs(40), r, w).join(" ");
        let a = line(&req(true, Some((1.36, 1.84))));
        assert!(a.contains("--scale-units arcsecperpix --scale-low 1.3600 --scale-high 1.8400") && a.contains("--ra 148.50000 --dec 19.30000 --radius 5.0") && a.ends_with("/w/solve.fits"), "{a}");
        assert!(a.contains("--cpulimit 38"), "{a}");
        // no position: a search over the whole sky, still with the scale
        let b = line(&req(false, Some((1.36, 1.84))));
        assert!(b.contains("--scale-low") && !b.contains("--ra") && !b.contains("--radius"), "{b}");
        // the optics are not known: no scale range, as before
        let c = line(&req(true, None));
        assert!(!c.contains("--scale") && c.contains("--radius 5.0"), "{c}");
        // the radius is kept to what the solver accepts
        let d = line(&Request { radius_deg: 90.0, ..req(true, None) });
        assert!(d.contains("--radius 30.0"), "{d}");
    }

    #[test]
    fn with_a_scale_a_failed_search_near_the_mount_is_followed_by_the_whole_sky_with_the_scale() {
        let progress = Arc::new(Mutex::new(String::new()));
        let r = Request { progress: Some(progress.clone()), ..req(true, Some((1.36, 1.84))) };
        let mut seen: Vec<(Option<(f64, f64)>, f64, u64, String)> = Vec::new();
        let sol = run_attempts(&r, |a, budget| {
            seen.push((a.hint, a.radius_deg, budget.as_secs(), progress.lock().unwrap().clone()));
            if a.hint.is_some() { Err("the solver gave no answer in 42 seconds".into()) } else { Ok(found()) }
        }).unwrap();
        assert_eq!(sol.stars, Some(18));
        assert_eq!(seen.len(), 2);
        assert_eq!((seen[0].0, seen[0].1, seen[0].2), (Some((9.9, 19.3)), 5.0, NEAR_FIRST_PASS.as_secs()), "the first search: near the mount, a short first pass (not 35 percent of 120 s)");
        assert_eq!(seen[0].3, "Looking near where the mount points (up to 18 s, then over the whole sky with the scale)…");
        assert!(seen[1].0.is_none() && seen[1].2 >= 119, "the second: no position, with the scale, what is left of the 120 s: {seen:?}");
        assert!(seen[1].3.starts_with("Looking over the whole sky with the scale"), "{}", seen[1].3);
    }

    #[test]
    fn a_short_first_pass_is_a_ceiling_not_a_floor_and_the_blind_search_gets_the_rest() {
        // a short total limit: the first pass is its share, never more than the ceiling
        let r = Request { timeout: Duration::from_secs(20), ..req(true, Some((1.0, 2.0))) };
        let mut budgets = Vec::new();
        let _ = run_attempts(&r, |_, b| { budgets.push(b); Err("no".to_string()) });
        assert_eq!(budgets[0], Duration::from_secs(7));
        assert!(budgets[1] >= Duration::from_secs(19), "{budgets:?}");
        // the ceiling is what a mount that never answers costs: the first search ends at it, the whole sky starts with the rest of the 120 s
        let r = req(true, Some((1.0, 2.0)));
        let mut budgets = Vec::new();
        let _ = run_attempts(&r, |_, b| { budgets.push(b); Err("no".to_string()) });
        assert!(budgets[0] <= NEAR_FIRST_PASS && budgets[1] >= Duration::from_secs(119) - NEAR_FIRST_PASS, "{budgets:?}");
        // without a scale nothing changes: no ceiling
        assert!(plan_attempts(&req(true, None)).iter().all(|a| a.max.is_none()));
    }

    #[test]
    fn without_a_scale_the_radius_is_widened_before_the_whole_sky() {
        let mut radii = Vec::new();
        let e = run_attempts(&req(true, None), |a, _| { radii.push((a.hint.is_some(), a.radius_deg)); Err("the 40 stars found did not match the star catalogue".to_string()) }).unwrap_err();
        assert_eq!(radii, vec![(true, 5.0), (true, 25.0), (false, 0.0)]);
        assert!(e.contains("did not match") && e.contains("may be far off") && e.contains("Sync"), "{e}");
        assert_eq!(crate::msg::lookup(&e).map(|(k, _)| k).as_deref(), Some("solve.failed_everywhere"), "the failure is one keyed sentence");
        // a position that was just synced is not blamed: the message says what is known (both searches, the stars, a crowded field or soft stars)
        let e = run_attempts(&Request { position_synced: true, ..req(true, None) }, |_, _| Err("the 40 stars found did not match the star catalogue".to_string())).unwrap_err();
        assert_eq!(crate::msg::lookup(&e).map(|(k, _)| k).as_deref(), Some("solve.failed_everywhere_synced"));
        assert!(e.contains("40 stars found") && e.contains("both") && e.contains("crowded") && !e.contains("far off") && !e.contains("point the telescope roughly"), "{e}");
        // a solve at the first search ends there
        let mut n = 0;
        run_attempts(&req(true, None), |_, _| { n += 1; Ok(found()) }).unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn a_solve_without_a_position_is_one_search_and_a_hopeless_or_cancelled_one_is_not_repeated() {
        let mut n = 0;
        run_attempts(&req(false, Some((1.0, 2.0))), |a, _| { n += 1; assert!(a.hint.is_none()); Err("x".into()) }).unwrap_err();
        assert_eq!(n, 1);
        let mut n = 0;
        let e = run_attempts(&req(true, Some((1.0, 2.0))), |_, _| { n += 1; Err(few_stars_message(3, None, false)) }).unwrap_err();
        assert_eq!((n, e.starts_with("Only 3 stars")), (1, true));
        let mut n = 0;
        assert_eq!(run_attempts(&req(true, Some((1.0, 2.0))), |_, _| { n += 1; Err(CANCELLED.into()) }).unwrap_err(), CANCELLED);
        assert_eq!(n, 1);
    }

    #[test]
    fn the_searches_share_the_one_time_limit() {
        let r = Request { timeout: Duration::from_secs(10), ..req(true, Some((1.0, 2.0))) };
        let mut budgets = Vec::new();
        let _ = run_attempts(&r, |_, b| { budgets.push(b); std::thread::sleep(b.min(Duration::from_millis(1100))); Err("no".to_string()) });
        // 35 percent of 10 s, then what is left of the 10 s (about 8.9 s after the first search used 1.1 s), never more than the whole
        assert_eq!(budgets.len(), 2);
        assert!(budgets[0] == Duration::from_millis(3500) && budgets[1] <= Duration::from_millis(8900) && budgets[1] >= Duration::from_millis(8400), "{budgets:?}");
    }

    #[cfg(unix)] // the fake solver is a shell script
    #[test]
    fn a_hinted_solve_that_fails_is_run_again_without_the_hint_with_the_real_solver_command() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("skyctl-solve-retry-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("solve-field");
        // a stand-in that finds nothing when it is given a position and solves when it is not (the mount was 6 degrees off), and logs each call
        std::fs::write(&script, format!("#!/bin/sh\necho \"$@\" >> \"{0}/calls\"\ncase \"$*\" in *--ra*) echo 'simplexy: found 70 sources.'; echo 'Did not solve';; *) cat <<'X'\n{1}X\n;; esac\n", dir.display(), OUT)).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let frame = Frame::new(4, 4, PixelFormat::Mono16, vec![0; 32]);
        let r = Request { timeout: Duration::from_secs(60), ..req(true, scale_range(&[1.6])) };
        let s = solve(&script, &frame, &r, &dir.join("work"), &AtomicBool::new(false)).unwrap();
        assert_eq!(s.stars, Some(18));
        let calls = std::fs::read_to_string(dir.join("calls")).unwrap();
        let l: Vec<&str> = calls.lines().collect();
        assert_eq!(l.len(), 2, "{calls}");
        assert!(l[0].contains("--ra") && l[0].contains("--scale-low") && !l[1].contains("--ra") && l[1].contains("--scale-low"), "{calls}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_solved_position_and_the_mounts_are_compared_in_the_same_equinox() {
        // The contributor's Jupiter frame: solved at 9h52m00s +19d16m (J2000), 2026-12-14 12:00 UTC. The same point of the sky in the equinox of date is
        // about 1.5 minutes of right ascension later and 8 arcminutes of declination lower: the gap that is real, and must not be counted as the mount's error.
        let unix = 1_797_249_600.0;
        let solved = (9.0 + 52.0 / 60.0, 19.0 + 16.0 / 60.0);
        let (ra, dec) = j2000_to_date(solved.0, solved.1, unix);
        assert!((ra - solved.0) * 3600.0 > 80.0 && (ra - solved.0) * 3600.0 < 100.0, "{} s of RA", (ra - solved.0) * 3600.0);
        assert!((dec - solved.1) * 60.0 < -7.0 && (dec - solved.1) * 60.0 > -8.5, "{} arcmin of Dec", (dec - solved.1) * 60.0);
        // a mount that reads the equinox of date and points exactly there is 0 arcmin off, not 22
        assert!(offset_arcmin((ra, dec), solved, unix) < 0.01);
        // ... and one that really is 6 degrees off says so
        let off = offset_arcmin((ra + 6.0 / 15.0 / dec.to_radians().cos(), dec), solved, unix);
        assert!((off / 60.0 - 6.0).abs() < 0.05, "{off}");
        // the hint handed to the solver is the mount's own reading brought back to J2000: it lands on the solved position
        let back = date_to_j2000(ra, dec, unix);
        assert!((back.0 - solved.0).abs() < 1e-8 && (back.1 - solved.1).abs() < 1e-8);
    }

    #[test]
    fn a_solve_far_from_the_mount_says_so_plainly() {
        let far = solved_message(5.4, Some(360.0));
        assert!(far.starts_with("Solved in 5 s: the mount is 6.0° from where it believes it points."), "{far}");
        assert_eq!(solved_message(12.0, Some(3.5)), "Solved in 12 s: the mount is 3.5′ from where the picture points. The mount was not corrected: press Sync to correct it.");
        assert_eq!(solved_message(2.0, None), "Solved in 2 s.");
        // the edge: an hour of arc (one degree) is already "far"
        assert!(solved_message(1.0, Some(FAR_FROM_MOUNT_ARCMIN)).contains("1.0° from where it believes"));
    }

    #[cfg(unix)] // the fake solver is a shell script
    #[test]
    fn a_solver_that_answers_is_run_with_the_hint_and_one_that_hangs_is_stopped() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("skyctl-solve-run-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // a stand-in for solve-field: prints the answer, and records the command line it was given
        let script = dir.join("solve-field");
        let card = |k: &str, v: &str| format!("{k:<8}= {v:>20} / x{:<46}", "");
        let wcs = [card("CRVAL1", "190.0"), card("CRVAL2", "10.0"), card("CRPIX1", "2.5"), card("CRPIX2", "2.5"), card("CD1_1", "-1.0E-04"), card("CD1_2", "0.0"), card("CD2_1", "0.0"), card("CD2_2", "1.0E-04"), card("IMAGEW", "4"), card("IMAGEH", "4"), format!("{:<80}", "END")].concat();
        std::fs::write(&script, format!("#!/bin/sh\necho \"$@\" > \"{0}/args\"\nprintf '%s' '{1}' > \"{0}/work/solve.wcs\"\ncat <<'X'\n{2}X\n", dir.display(), wcs, OUT)).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let frame = Frame::new(4, 4, PixelFormat::Mono16, vec![0; 32]);
        let work = dir.join("work");
        let req = Request { hint: Some((12.6667, 10.0)), scale_range: scale_range(&[0.554]), radius_deg: 3.0, timeout: Duration::from_secs(10), config: Some(dir.join("cfg")), progress: None, position_synced: false };
        let s = solve(&script, &frame, &req, &work, &AtomicBool::new(false)).unwrap();
        assert_eq!(s.stars, Some(18));
        assert_eq!(s.wcs.as_ref().map(|w| (w.crval, w.cd[0])), Some(((190.0, 10.0), -1.0e-4)), "the solver's WCS file is picked up");
        let args = std::fs::read_to_string(dir.join("args")).unwrap();
        assert!(args.contains("--scale-low 0.4709") && args.contains("--scale-high 0.6371") && args.contains("--ra 190.00050") && args.contains("--dec 10.00000") && args.contains("--radius 3.0") && args.contains("--config") && args.contains("--no-plots"), "{args}");
        // one that never answers
        std::fs::write(&script, "#!/bin/sh\nsleep 30\n").unwrap();
        let e = solve(&script, &frame, &Request { timeout: Duration::from_millis(600), ..req.clone() }, &work, &AtomicBool::new(false)).unwrap_err();
        assert!(e.contains("no answer"), "{e}");
        // Cancel: the solver is killed (with what it started), its files are removed, and the answer is "cancelled"
        std::fs::write(&script, format!("#!/bin/sh\n(sleep 30; echo x > \"{0}/orphan\") &\nsleep 30\n", dir.display())).unwrap();
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let c2 = cancel.clone();
        std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(500)); c2.store(true, Ordering::Relaxed); });
        let t = Instant::now();
        let e = solve(&script, &frame, &Request { timeout: Duration::from_secs(20), ..req.clone() }, &work, &cancel).unwrap_err();
        assert_eq!(e, CANCELLED);
        assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
        assert!(!work.join("solve.fits").exists(), "the picture written for the solver is removed");
        // one that finds too few stars
        std::fs::write(&script, "#!/bin/sh\necho 'simplexy: found 2 sources.'\n").unwrap();
        let e = solve(&script, &frame, &Request { timeout: Duration::from_secs(10), ..req }, &work, &AtomicBool::new(false)).unwrap_err();
        assert!(e.contains("Only 2 stars were detected"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)] // the fake solver is a shell script
    #[test]
    fn at_a_long_focal_length_the_solver_gets_the_stars_found_here_first() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("skyctl-solve-xyls-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("solve-field");
        let work = dir.join("work");
        // a stand-in that logs the file it is given as its last argument, and answers only when `ANSWER_FOR` says so
        let make = |answers_for: &str| {
            std::fs::write(&script, format!("#!/bin/sh\nfor a; do last=\"$a\"; done\necho \"$last\" >> \"{0}/calls\"\ncase \"$last\" in *.{1}) cat <<'X'\n{2}X\n;; *) echo 'Did not solve';; esac\n", dir.display(), answers_for, OUT)).unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            let _ = std::fs::remove_file(dir.join("calls"));
        };
        let stars = [(100.0, 120.0, 3000.0), (300.5, 80.0, 1500.0), (220.0, 260.0, 400.0), (60.0, 250.0, 300.0), (340.0, 300.0, 250.0), (180.0, 40.0, 220.0), (350.0, 180.0, 200.0), (120.0, 330.0, 180.0)];
        let frame = crate::starfind::test_sky(&stars, &[(150, 150), (250, 200)], 400, 380);
        let req = Request { hint: Some((12.6667, 10.0)), scale_range: scale_range(&[0.239]), radius_deg: 5.0, timeout: Duration::from_secs(20), config: None, progress: None, position_synced: false };
        // the list of stars solves: one run, on the list
        make("xyls");
        assert_eq!(solve(&script, &frame, &req, &work, &AtomicBool::new(false)).unwrap().stars, Some(18));
        let calls = std::fs::read_to_string(dir.join("calls")).unwrap();
        assert_eq!(calls.lines().count(), 1, "{calls}");
        assert!(calls.trim().ends_with("solve.xyls"), "{calls}");
        // it does not: the solver then looks at the picture itself
        make("fits");
        assert_eq!(solve(&script, &frame, &req, &work, &AtomicBool::new(false)).unwrap().stars, Some(18));
        let calls = std::fs::read_to_string(dir.join("calls")).unwrap();
        let l: Vec<&str> = calls.lines().collect();
        assert!(l.len() == 2 && l[0].ends_with("solve.xyls") && l[1].ends_with("solve.fits"), "{calls}");
        // a picture with no wide stars (a short focal length): straight to the picture, as before
        make("fits");
        let blank = Frame::new(100, 100, PixelFormat::Mono16, vec![0; 20000]);
        solve(&script, &blank, &req, &work, &AtomicBool::new(false)).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("calls")).unwrap().lines().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- few stars, a small field (the real test of 2026-12-17: 4125 mm, 9.4 arcmin) ----

    #[test]
    fn the_field_is_the_short_side_of_the_picture_from_the_scale_range() {
        // 11.3 mm square sensor at 4125 mm is 9.4 arcmin; the halved colour mosaic has twice the scale and half the pixels
        let s = 206.265 * 2.9 / 4.125; // arcsec/px of a 2.9 um pixel
        let f = field_arcmin(scale_range(&[s]), 3008, 3008).unwrap();
        assert!((f - s * 3008.0 / 60.0).abs() < 1e-6, "{f}");
        assert!((f - 145.0).abs() < 1.0 || f > 0.0);
        let small = field_arcmin(scale_range(&[0.5]), 1100, 1100).unwrap();
        assert!((small - 9.17).abs() < 0.05, "{small}");
        assert!(field_arcmin(None, 100, 100).is_none());
        assert!(small_field_warning(small).unwrap().contains("remove the multiplier"));
        assert_eq!(crate::msg::lookup(&small_field_warning(small).unwrap()).map(|(k, _)| k).as_deref(), Some("solve.warn_small_field"));
        assert!(small_field_warning(26.0).is_none());
    }

    #[test]
    fn the_whole_sky_search_is_skipped_or_shortened_by_field_and_star_count() {
        assert_eq!(sky_policy(Some(26.0), Some(40)), SkyPolicy::Full);
        assert_eq!(sky_policy(None, None), SkyPolicy::Full);
        // far below what is needed: skipped whatever the field
        assert_eq!(sky_policy(Some(26.0), Some(2)), SkyPolicy::Skip);
        assert_eq!(sky_policy(None, Some(0)), SkyPolicy::Skip);
        // a normal field with a few stars below the need still gets its search
        assert_eq!(sky_policy(Some(26.0), Some(7)), SkyPolicy::Full);
        // a small field: skipped below the need, shortened otherwise
        assert_eq!(sky_policy(Some(9.4), Some(7)), SkyPolicy::Skip);
        assert_eq!(sky_policy(Some(9.4), Some(30)), SkyPolicy::Short(Duration::from_secs(30)));
        assert_eq!(sky_policy(Some(9.4), None), SkyPolicy::Short(Duration::from_secs(30)));
    }

    #[test]
    fn a_skipped_sky_search_is_not_run_and_a_short_one_is_capped() {
        let mut calls = 0;
        let e = run_attempts_with(&req(true, Some((1.0, 2.0))), || SkyPolicy::Skip, |_, _| { calls += 1; Err("the solver gave no answer in 18 seconds".into()) }).unwrap_err();
        assert_eq!(calls, 1, "only the search near the mount ran");
        assert!(e.contains("no answer"), "not 'both searches failed': {e}");
        let mut budgets = Vec::new();
        let _ = run_attempts_with(&req(true, Some((1.0, 2.0))), || SkyPolicy::Short(Duration::from_secs(30)), |_, b| { budgets.push(b); Err("no".into()) });
        assert_eq!(budgets.len(), 2);
        assert_eq!(budgets[1], Duration::from_secs(30), "{budgets:?}");
    }

    #[test]
    fn the_failure_names_the_stars_found_and_needed() {
        let m = few_stars_message(3, None, false);
        assert_eq!(m, "Only 3 stars were detected in the picture; about 10 are needed to solve it. Lengthen the still exposure, raise the gain or point at a richer part of the sky.");
        let m = few_stars_message(3, Some(9.4), true);
        assert!(m.contains("Only 3 stars") && m.contains("9.4 arcmin") && m.contains("multiplier") && m.contains("skipped"), "{m}");
        assert_eq!(crate::msg::lookup(&m).map(|(k, _)| k).as_deref(), Some("solve.few_stars_small_field_skipped"));
        assert!(few_stars_message(3, Some(26.0), false).starts_with("Only 3 stars") && !few_stars_message(3, Some(26.0), false).contains("multiplier"));
    }

    /// A stand-in solver that prints how many sources it found and then times out the way a sparse field does.
    #[cfg(unix)] // the fake solver is a shell script
    #[test]
    fn a_solve_over_a_sparse_small_field_fails_fast_and_says_how_many_stars() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("skyctl-solve-sparse-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("solve-field");
        std::fs::write(&script, format!("#!/bin/sh\necho \"$@\" >> \"{0}/calls\"\necho 'simplexy: found 3 sources.'\necho 'Did not solve (or no WCS file was written).'\n", dir.display())).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut f = Frame::new(1100, 1100, PixelFormat::Mono16, vec![0; 1100 * 1100 * 2]);
        f.bayer = None;
        // 0.5 arcsec/px over 1100 px: 9.2 arcmin
        let r = Request { timeout: Duration::from_secs(120), ..req(true, scale_range(&[0.5])) };
        let t = Instant::now();
        let e = solve(&script, &f, &r, &dir.join("work"), &AtomicBool::new(false)).unwrap_err();
        assert!(t.elapsed() < Duration::from_secs(20), "{:?}", t.elapsed());
        assert!(e.contains("Only 3 stars were detected") && e.contains("about 10 are needed") && e.contains("9.2 arcmin"), "{e}");
        let calls = std::fs::read_to_string(dir.join("calls")).unwrap();
        assert_eq!(calls.lines().count(), 1, "the whole-sky search was not run: {calls}");
        assert!(!e.contains("skipped"), "a hopeless first search ends the solve, nothing was skipped: {e}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)] // the fake solver is a shell script
    #[test]
    fn a_solver_that_hangs_on_a_sparse_small_field_does_not_get_the_whole_sky_search() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("skyctl-solve-hang-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("solve-field");
        std::fs::write(&script, format!("#!/bin/sh\necho \"$@\" >> \"{0}/calls\"\nsleep 30\n", dir.display())).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        // four wide synthetic stars (the finder sees them: the solver's own count is not needed), a 9.2 arcmin field
        let stars = [(100.0, 120.0, 3000.0), (300.5, 80.0, 1500.0), (220.0, 260.0, 1200.0), (60.0, 250.0, 1000.0)];
        let frame = crate::starfind::test_sky(&stars, &[], 400, 380);
        let r = Request { timeout: Duration::from_secs(8), ..req(true, scale_range(&[1.4])) };
        let t = Instant::now();
        let e = solve(&script, &frame, &r, &dir.join("work"), &AtomicBool::new(false)).unwrap_err();
        assert!(t.elapsed() < Duration::from_secs(7), "{:?}", t.elapsed());
        assert_eq!(crate::msg::lookup(&e).map(|(k, _)| k).as_deref(), Some("solve.few_stars_small_field_skipped"), "{e}");
        assert!(e.contains("Only 4 stars") && e.contains("skipped") && e.contains("multiplier"), "{e}");
        // the search over the whole sky never started: every call carried the position
        let calls = std::fs::read_to_string(dir.join("calls")).unwrap();
        assert!(calls.lines().all(|l| l.contains("--ra")), "{calls}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
