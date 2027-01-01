//! PHD2 parity, stage 1.4 (docs/project/phd2-parity-plan-2027-01-01.md, sections 4.3 and 4.4): the closed-loop comparison.
//!
//! Two worlds, for two questions.
//!
//! * **The lockstep world** (equivalence of the loop). A pixel-space mount model written twice, in C++ (`tools/phd2-golden/world.cpp`, driving
//!   PHD2's own algorithm code) and here. Every disturbance and noise value is in the scenario text this file writes, so no random generator
//!   has to agree between the languages. Driven by PHD2's Identity algorithm, the Rust world's trace is **byte-identical** to the C++ one
//!   (`the_rust_world_is_the_cpp_world`); driven by today's guider (`legacy`, our `AxisCorrector`) it is not, and
//!   `legacy_against_phd2_shows_the_expected_differences` says where and why, from PHD2's Hysteresis (RA) and Resist Switch (Dec) run on the same
//!   scenarios. Regenerate the PHD2 side with `tools/phd2-golden/world.sh` (needs the harness build).
//! * **The image world** (performance of our whole path). `SimGuideCamera` at PHD2's simulator defaults, the scenario table of
//!   `simguide::phd2_scenarios`, pulses that take effect over their length, the tracker and the guider as they are. Report mode: it measures
//!   and prints, and asserts only sanity. The full table is `image_world_baseline` (`--ignored --nocapture`, a minute or two in release);
//!   its numbers are the stage-1 baseline that every later stage improves on.
//!
//! Nothing here changes the guider.

use sha2::{Digest, Sha256};
use skyctl_core::Vec2;
use skyctl_tracking::simguide::{phd2_scenarios, Phd2Scenario, Rng, SimGuideCamera};
use skyctl_tracking::starguide::{AxisCorrector, AxisParams, GuideParams, Settle, SettleTracker, StarGuide, StarTracker, TrackParams};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------------------------------------------------------------
// The lockstep world
// ---------------------------------------------------------------------------------------------------------------------------------

/// Pixels a millisecond of guide pulse moves the star: a power of two, so every position is exact in binary.
const RATE: f64 = 1.0 / 1024.0;
const FRAMES: usize = 600;
const SEEDS: u64 = 5;

/// The twelve kinds of scenario (times five seeds = the plan's sixty).
const KINDS: [&str; 12] = ["calm", "pe", "seeing", "gusts", "backlash", "backlash-big", "cloud", "flip-ra", "flip-both", "wrong-sign", "stiction", "asymmetric"];

/// Bhaskara's sine (+ - * / only), phase in cycles: the same function as the C++ harness uses.
fn psin(ph: f64) -> f64 {
    let ph = ph - ph.floor();
    let pi = std::f64::consts::PI;
    let (mut x, mut sgn) = (2.0 * pi * ph, 1.0);
    if x > pi {
        x -= pi;
        sgn = -1.0;
    }
    sgn * 16.0 * x * (pi - x) / (5.0 * pi * pi - 4.0 * x * (pi - x))
}

fn gauss12(r: &mut Rng) -> f64 {
    (0..12).map(|_| r.uniform()).sum::<f64>() - 6.0
}

fn scenario_name(kind: &str, seed: u64) -> String {
    format!("{kind}-{seed}")
}

/// The scenario text the C++ world reads and the Rust world runs.
fn scenario_text(kind: &str, seed: u64) -> String {
    let mut r = Rng::new(0x5EED_0000 + seed * 101 + KINDS.iter().position(|k| *k == kind).unwrap() as u64);
    let calm = kind == "calm";
    let amp = if kind == "seeing" || calm { 0.3 } else { 0.5 + 6.0 * r.uniform() };
    let period = 200.0 + 400.0 * r.uniform();
    let ph0 = r.uniform();
    let sigma = if kind == "seeing" { 0.6 + 0.3 * r.uniform() } else if calm { 0.05 } else { 0.05 + 0.3 * r.uniform() };
    let drift = if calm { 0.0005 } else { (r.uniform() - 0.5) * 0.01 };
    let lash = match kind {
        "backlash" => 1.5,
        "backlash-big" => 4.0,
        _ => 0.0,
    };
    let mut t = String::new();
    let (east, south, stiction, sign_ra) = match kind {
        "asymmetric" => ("1.3", "0.8", 0, 1),
        "stiction" => ("1", "1", 50, 1),
        "wrong-sign" => ("1", "1", 0, -1),
        _ => ("1", "1", 0, 1),
    };
    let _ = writeln!(t, "# {} seed {seed}", kind);
    let _ = writeln!(t, "WORLD east={east} south={south} lash_ra=0 lash_dec={lash} stiction={stiction} sign_ra={sign_ra} sign_dec=1 maxms=2500");
    let (mut gra, mut gdec) = (0.0f64, 0.0f64);
    let mut cloud_left = 0;
    for f in 0..FRAMES {
        if f > 0 && f % 400 == 0 {
            let _ = writeln!(t, "RESET");
        }
        if kind == "flip-ra" && f == 300 {
            let _ = writeln!(t, "FLIP ra\nRESET");
        }
        if kind == "flip-both" && f == 300 {
            let _ = writeln!(t, "FLIP both\nRESET");
        }
        let (mut ga, mut gd) = (0.0, 0.0);
        if kind == "gusts" && r.uniform() < 0.01 {
            let v = if r.uniform() < 0.5 { -8.0 } else { 8.0 };
            if r.uniform() < 0.5 { ga = v } else { gd = v }
        }
        gra = gra * 0.9 + ga;
        gdec = gdec * 0.9 + gd;
        if kind == "cloud" {
            if cloud_left == 0 && r.uniform() < 0.01 {
                cloud_left = 3 + (r.uniform() * 12.0) as i32;
            }
            if cloud_left > 0 {
                cloud_left -= 1;
                let _ = writeln!(t, "DROP");
                continue;
            }
        }
        let d_ra = amp * psin(f as f64 / period + ph0) + drift * f as f64 + gra;
        let d_dec = 0.6 * amp * psin(f as f64 / (period * 1.7) + ph0 * 0.5) - 0.5 * drift * f as f64 + gdec;
        let (n_ra, n_dec) = (sigma * gauss12(&mut r), sigma * gauss12(&mut r));
        let _ = writeln!(t, "F {d_ra:.6} {n_ra:.6} {d_dec:.6} {n_dec:.6}");
    }
    t
}

/// One axis's correction law as the world sees it: the error in, the move out (the sign of the error), pixels.
trait Law {
    fn result(&mut self, e: f64) -> f64;
    fn reset(&mut self);
}

/// PHD2's Identity algorithm: returns its input.
struct Identity;
impl Law for Identity {
    fn result(&mut self, e: f64) -> f64 {
        e
    }
    fn reset(&mut self) {}
}

/// Today's guider (`legacy` until stage 5): our `AxisCorrector`, RA with hysteresis, Dec with the simplified Resist Switch.
struct Legacy(AxisCorrector);
impl Law for Legacy {
    fn result(&mut self, e: f64) -> f64 {
        self.0.correct(e)
    }
    fn reset(&mut self) {
        self.0.reset()
    }
}

struct Axis {
    law: Box<dyn Law>,
    p: f64,
    q: f64,
    sign: f64,
    neg: f64,
    lash: f64,
}

impl Axis {
    fn new(law: Box<dyn Law>) -> Axis {
        Axis { law, p: 0.0, q: 0.0, sign: 1.0, neg: 1.0, lash: 0.0 }
    }
    /// One frame: returns (error, move, signed milliseconds). The output stage is PHD2's (`floor(|x| / rate + 0.5)`, capped per axis; the C++ world runs PHD2's own `Mount::MoveOffset` and `Scope::MoveAxis`); the pulse moves the
    /// position through a dead band (`lash` pixels), a negative pulse counts `neg` times.
    fn frame(&mut self, e: f64, maxms: i64, stiction: i64) -> (f64, f64, i64) {
        let out = self.law.result(e);
        let mut ms = (out.abs() / RATE + 0.5).floor() as i64;
        if ms > maxms {
            ms = maxms;
        }
        let s = if out > 0.0 { 1.0 } else { -1.0 };
        let signed = if out > 0.0 { ms } else { -ms };
        // a mount that ignores a short pulse: PHD2's output stage still sent it, it moves nothing
        if ms < stiction {
            ms = 0;
        }
        let px = ms as f64 * RATE * (if s > 0.0 { 1.0 } else { self.neg });
        self.q += -s * px * self.sign;
        let h = self.lash / 2.0;
        if self.q - self.p > h {
            self.p = self.q - h;
        } else if self.p - self.q > h {
            self.p = self.q + h;
        }
        (e, out, signed)
    }
}

/// Runs a scenario text through the world with one law per axis; returns the trace text (the C++ world's format, doubles as raw bits).
fn run_world(text: &str, ra: Box<dyn Law>, dec: Box<dyn Law>) -> String {
    let (mut ra, mut dec) = (Axis::new(ra), Axis::new(dec));
    let (mut maxms, mut stiction) = (2500i64, 0i64);
    let (mut out, mut t) = (String::new(), 0usize);
    for line in text.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("WORLD ") {
            for kv in rest.split_whitespace() {
                let (k, v) = kv.split_once('=').unwrap();
                let v: f64 = v.parse().unwrap();
                match k {
                    "east" => ra.neg = v,
                    "south" => dec.neg = v,
                    "lash_ra" => ra.lash = v,
                    "lash_dec" => dec.lash = v,
                    "stiction" => stiction = v as i64,
                    "sign_ra" => ra.sign = v,
                    "sign_dec" => dec.sign = v,
                    "maxms" => maxms = v as i64,
                    _ => panic!("unknown world key {k}"),
                }
            }
        } else if line == "RESET" {
            ra.law.reset();
            dec.law.reset();
            out.push_str("RESET\n");
        } else if let Some(w) = line.strip_prefix("FLIP ") {
            if w == "ra" || w == "both" {
                ra.sign = -ra.sign;
            }
            if w == "dec" || w == "both" {
                dec.sign = -dec.sign;
            }
            let _ = writeln!(out, "FLIP {w}");
        } else if line == "DROP" {
            let _ = writeln!(out, "{t},DROP");
            t += 1;
        } else if let Some(v) = line.strip_prefix("F ") {
            let n: Vec<f64> = v.split_whitespace().map(|x| x.parse().unwrap()).collect();
            let (ri, ro, rm) = ra.frame(n[0] + n[1] + ra.p, maxms, stiction);
            let (di, dout, dm) = dec.frame(n[2] + n[3] + dec.p, maxms, stiction);
            let _ = writeln!(out, "{t},{:016x},{:016x},{rm},{:016x},{:016x},{dm}", ri.to_bits(), ro.to_bits(), di.to_bits(), dout.to_bits());
            t += 1;
        } else {
            panic!("bad scenario line {line:?}");
        }
    }
    out
}

fn identity_trace(text: &str) -> String {
    run_world(text, Box::new(Identity), Box::new(Identity))
}
fn legacy_trace(text: &str) -> String {
    run_world(text, Box::new(Legacy(AxisCorrector::new(AxisParams::ra()))), Box::new(Legacy(AxisCorrector::new(AxisParams::dec()))))
}

fn sha(s: &str) -> String {
    let mut h = Sha256::new();
    h.update(s.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn all_scenarios() -> Vec<(String, String, u64)> {
    let mut v = Vec::new();
    for k in KINDS {
        for s in 0..SEEDS {
            v.push((scenario_name(k, s), k.to_string(), s));
        }
    }
    v
}

fn world_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/phd2/world")
}

/// What the committed file says about one scenario.
#[derive(Debug, Clone, Default)]
struct Expected {
    identity: String,
    legacy: String,
    phd2: String,
    diff_ra: usize,
    first_ra: i64,
    diff_dec: usize,
    first_dec: i64,
    frames: usize,
}

fn read_expected() -> std::collections::BTreeMap<String, Expected> {
    let text = std::fs::read_to_string(world_dir().join("expected.txt")).expect("tests/phd2/world/expected.txt");
    let mut m = std::collections::BTreeMap::new();
    for l in text.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let f: Vec<&str> = l.split_whitespace().collect();
        assert_eq!(f.len(), 9, "{l}");
        m.insert(
            f[0].to_string(),
            Expected { identity: f[1].into(), legacy: f[2].into(), phd2: f[3].into(), diff_ra: f[4].parse().unwrap(), first_ra: f[5].parse().unwrap(), diff_dec: f[6].parse().unwrap(), first_dec: f[7].parse().unwrap(), frames: f[8].parse().unwrap() },
        );
    }
    m
}

/// The signed pulse milliseconds of a trace, per frame row (RA, Dec); `None` for a DROP row.
fn ms_rows(trace: &str) -> Vec<Option<(i64, i64)>> {
    trace
        .lines()
        .filter(|l| !l.starts_with("RESET") && !l.starts_with("FLIP"))
        .map(|l| {
            let f: Vec<&str> = l.split(',').collect();
            if f[1] == "DROP" { None } else { Some((f[3].parse().unwrap(), f[6].parse().unwrap())) }
        })
        .collect()
}

/// How many frames differ on each axis, and the first frame that does (-1: none).
fn differences(a: &[Option<(i64, i64)>], b: &[Option<(i64, i64)>]) -> (usize, i64, usize, i64) {
    let (mut nr, mut fr, mut nd, mut fd) = (0, -1i64, 0, -1i64);
    assert_eq!(a.len(), b.len());
    for (k, (x, y)) in a.iter().zip(b).enumerate() {
        if let (Some(x), Some(y)) = (x, y) {
            if x.0 != y.0 {
                nr += 1;
                if fr < 0 {
                    fr = k as i64;
                }
            }
            if x.1 != y.1 {
                nd += 1;
                if fd < 0 {
                    fd = k as i64;
                }
            }
        }
    }
    (nr, fr, nd, fd)
}

#[test]
fn there_are_sixty_scenarios_and_they_are_reproducible() {
    let all = all_scenarios();
    assert_eq!(all.len(), 60);
    for (_, kind, seed) in &all {
        assert_eq!(scenario_text(kind, *seed), scenario_text(kind, *seed));
    }
    assert_ne!(scenario_text("pe", 0), scenario_text("pe", 1));
    // the kinds do what they say
    assert!(scenario_text("cloud", 0).contains("DROP") || scenario_text("cloud", 1).contains("DROP") || scenario_text("cloud", 2).contains("DROP"));
    assert!(scenario_text("flip-both", 0).contains("FLIP both") && scenario_text("flip-ra", 0).contains("FLIP ra"));
    assert!(scenario_text("stiction", 0).contains("stiction=50") && scenario_text("wrong-sign", 0).contains("sign_ra=-1"));
}

/// The Rust world, driven by PHD2's Identity algorithm, writes the C++ world's trace to the last bit.
#[test]
fn the_rust_world_is_the_cpp_world() {
    let exp = read_expected();
    assert_eq!(exp.len(), 60);
    for (name, kind, seed) in all_scenarios() {
        let tr = identity_trace(&scenario_text(&kind, seed));
        let e = &exp[&name];
        assert_eq!(sha(&tr), e.identity, "{name}: the Rust world's Identity trace differs from PHD2's harness (first lines: {})", tr.lines().take(3).collect::<Vec<_>>().join(" | "));
        assert_eq!(tr.lines().count(), e.frames + tr.lines().filter(|l| l.starts_with("RESET") || l.starts_with("FLIP")).count());
    }
}

/// Today's guider in the world is pinned (a change of `AxisCorrector` or of the world shows here), and against PHD2's Hysteresis and Resist
/// Switch it differs where its own rules differ from theirs.
#[test]
fn legacy_against_phd2_shows_the_expected_differences() {
    let exp = read_expected();
    let dir = world_dir().join("phd2-ms");
    let mut checked = 0;
    for (name, kind, seed) in all_scenarios() {
        let text = scenario_text(&kind, seed);
        let lt = legacy_trace(&text);
        let e = &exp[&name];
        assert_eq!(sha(&lt), e.legacy, "{name}: today's guider in the world changed");
        // the frame-by-frame comparison: the committed PHD2 pulses of the first seed of each kind
        let Ok(ph) = std::fs::read_to_string(dir.join(format!("{name}.txt"))) else { continue };
        assert_eq!(sha(&ph), e.phd2, "{name}: the committed PHD2 pulses changed");
        let phd2: Vec<Option<(i64, i64)>> = ph
            .lines()
            .filter(|l| !l.starts_with('#'))
            .map(|l| {
                let f: Vec<&str> = l.split(',').collect();
                if f[1] == "DROP" { None } else { Some((f[1].parse().unwrap(), f[2].parse().unwrap())) }
            })
            .collect();
        let legacy = ms_rows(&lt);
        let (nr, fr, nd, fd) = differences(&legacy, &phd2);
        assert_eq!((nr, fr, nd, fd), (e.diff_ra, e.first_ra, e.diff_dec, e.first_dec), "{name}");
        checked += 1;
        // Where the two differ on RA, it is because of what the old guider adds to PHD2's Hysteresis: its 5 px cap on one move (the gusts of 8 px); with none of that the RA pulses are the same. Dec: the simplified Resist Switch differs from PHD2's.
        match kind.as_str() {
            "calm" | "pe" | "seeing" | "backlash" | "backlash-big" | "flip-ra" | "flip-both" | "cloud" | "asymmetric" | "stiction" | "wrong-sign" => {
                assert_eq!(nr, 0, "{name}: RA should be PHD2's Hysteresis exactly ({nr} frames differ, first at {fr})")
            }
            "gusts" => {
                assert!(nr > 0, "{name}: a move over 5 px is cut by the old guider and not by PHD2");
                assert!(fr > 0, "{name}: the first difference is at a gust");
            }
            _ => unreachable!(),
        }
        if kind != "calm" {
            assert!(nd > 0, "{name}: the simplified Resist Switch should differ from PHD2's");
        }
    }
    assert!(checked >= 12, "the PHD2 pulses of one scenario per kind are committed ({checked})");
}

/// Regenerates or checks everything against PHD2's own code: needs `tools/phd2-golden/build.sh` (or run `tools/phd2-golden/world.sh`).
/// `PHD2_WORLD_UPDATE=1` rewrites `tests/phd2/world/expected.txt` and `phd2-ms/`.
#[test]
#[ignore = "needs the PHD2 harness build: tools/phd2-golden/world.sh"]
fn world_against_cpp() {
    let bin = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/phd2-golden/.cache/phd2-world");
    assert!(bin.exists(), "build the harness first: tools/phd2-golden/build.sh");
    let update = std::env::var("PHD2_WORLD_UPDATE").is_ok();
    let dir = world_dir();
    let old = if update { Default::default() } else { read_expected() };
    let mut out = String::from("# scenario identity-sha256 legacy-sha256 phd2-sha256 ra-diff first-ra dec-diff first-dec frames\n# identity: PHD2's Identity algorithm (C++ harness == Rust world); legacy: AxisCorrector in the Rust world; phd2: PHD2's Hysteresis (RA) and Resist Switch (Dec), C++.\n# ra-diff / dec-diff: frames where legacy's pulse in ms differs from PHD2's; first-*: the first such frame (-1 none). phd2-sha256 is of phd2-ms/<scenario>.txt.\n");
    std::fs::create_dir_all(dir.join("phd2-ms")).unwrap();
    for (name, kind, seed) in all_scenarios() {
        let text = scenario_text(&kind, seed);
        let run = |cfg: &str| -> String {
            use std::io::Write;
            let mut c = std::process::Command::new(&bin).arg(cfg).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
            c.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
            String::from_utf8(c.wait_with_output().unwrap().stdout).unwrap()
        };
        let (cid, cph) = (run("identity"), run("phd2"));
        let rid = identity_trace(&text);
        assert_eq!(cid, rid, "{name}: the Rust world differs from PHD2's harness with the Identity algorithm");
        let lt = legacy_trace(&text);
        let rows_ph = ms_rows(&cph);
        let (nr, fr, nd, fd) = differences(&ms_rows(&lt), &rows_ph);
        // the compact PHD2 pulses file: t,ra_ms,dec_ms (or DROP), the first seed of each kind
        let mut compact = String::from("# PHD2's pulses in the lockstep world: frame,ra_ms,dec_ms (positive RA+ / Dec+ as the world's sign)\n");
        for l in cph.lines().filter(|l| !l.starts_with("RESET") && !l.starts_with("FLIP")) {
            let f: Vec<&str> = l.split(',').collect();
            if f[1] == "DROP" { let _ = writeln!(compact, "{},DROP", f[0]); } else { let _ = writeln!(compact, "{},{},{}", f[0], f[3], f[6]); }
        }
        if seed == 0 {
            if update {
                std::fs::write(dir.join("phd2-ms").join(format!("{name}.txt")), &compact).unwrap();
            }
        }
        let line_phd2 = if seed == 0 { sha(&compact) } else { sha(&cph) };
        let _ = writeln!(out, "{name} {} {} {line_phd2} {nr} {fr} {nd} {fd} {}", sha(&rid), sha(&lt), rows_ph.len());
        if !update {
            let e = &old[&name];
            assert_eq!((e.diff_ra, e.first_ra, e.diff_dec, e.first_dec), (nr, fr, nd, fd), "{name}: legacy against PHD2");
            assert_eq!(e.phd2, line_phd2, "{name}: PHD2's trace changed");
        }
    }
    if update {
        std::fs::write(dir.join("expected.txt"), out).unwrap();
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The image world
// ---------------------------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct Metrics {
    ra_rms: f64,
    dec_rms: f64,
    total_rms: f64,
    peak: f64,
    pulses_per_min: f64,
    lost_frames: u32,
    /// Seconds to settle after the dither, `None` if it did not (or there was none).
    settle_s: Option<f64>,
}

/// Runs today's guider (`legacy`) on the image world: `start_s` seconds of start-up (not measured), then `measure_s` measured; a dither of 3 pixels
/// at `dither_at` seconds into the measured part when `dither` is set. Errors are the model's truth (no seeing), in arc seconds along the axes.
fn image_run(sc: &Phd2Scenario, seed: u64, measure_s: f64, dither: bool, guided: bool) -> Metrics {
    let cfg = sc.config(seed);
    let scale = cfg.scale();
    let dec = cfg.dec_deg;
    let mut cam = SimGuideCamera::new(cfg);
    let cal = cam.true_calibration();
    let exp = sc.exposure_s;
    let first = cam.expose(exp);
    let mut tracker = StarTracker::lock_on(cam.width(), cam.height(), &first, TrackParams::default()).expect("a star to lock on");
    let origin = cam.offset_at(cam.time() - exp / 2.0);
    let mut guide = StarGuide::new(cal, GuideParams::default());
    let start_s = 60.0;
    let (mut sa, mut sd, mut n) = (0.0, 0.0, 0usize);
    let mut peak: f64 = 0.0;
    let (mut pulses, mut lost) = (0usize, 0u32);
    let mut dithered_at: Option<f64> = None;
    let mut shift = Vec2::new(0.0, 0.0);
    let mut settle = SettleTracker::start(0.0, 1.0, 10.0, 120.0);
    let mut settle_s: Option<f64> = None;
    let t_end = start_s + measure_s;
    let mut t_measure_start = None;
    while cam.time() < t_end {
        // like PHD2: the next exposure starts when the pulses have ended
        if guided {
            let wait = cam.pulses_end_at() - cam.time();
            if wait > 0.0 {
                cam.advance(wait);
            }
        }
        let f = cam.expose(exp);
        let mid = cam.time() - exp / 2.0;
        let m = tracker.measure(cam.width(), cam.height(), &f);
        let (ea, ed) = cal.to_axes(cam.offset_at(mid) - origin - shift);
        if cam.time() >= start_s {
            t_measure_start.get_or_insert(cam.time());
            let (ea, ed) = (ea * scale, ed * scale);
            sa += ea * ea;
            sd += ed * ed;
            n += 1;
            peak = peak.max(ea.hypot(ed));
        }
        match m.offset {
            Some(o) => {
                if guided {
                    let s = guide.step(o, dec);
                    if s.ra_ms != 0.0 {
                        pulses += (cam.time() >= start_s) as usize;
                    }
                    if s.dec_ms != 0.0 {
                        pulses += (cam.time() >= start_s) as usize;
                    }
                    cam.queue_pulse_ra(s.ra_ms);
                    cam.queue_pulse_dec(s.dec_ms);
                }
                if dithered_at.is_some() && settle_s.is_none() {
                    if let Settle::Settled = settle.update(cam.time(), Some(o.len())) {
                        settle_s = Some(cam.time() - dithered_at.unwrap() - 10.0);
                    }
                }
            }
            None => {
                if cam.time() >= start_s {
                    lost += 1;
                }
            }
        }
        if dither && dithered_at.is_none() && cam.time() >= start_s + measure_s * 0.6 {
            shift = Vec2::new(3.0, 0.0);
            tracker.shift_lock(shift);
            guide.lock_moved();
            dithered_at = Some(cam.time());
            settle = SettleTracker::start(cam.time(), 1.0, 10.0, 120.0);
        }
    }
    let total_s = cam.time() - t_measure_start.unwrap_or(start_s);
    let n = n.max(1) as f64;
    Metrics {
        ra_rms: (sa / n).sqrt(),
        dec_rms: (sd / n).sqrt(),
        total_rms: ((sa + sd) / n).sqrt(),
        peak,
        pulses_per_min: pulses as f64 / (total_s / 60.0).max(1e-9),
        lost_frames: lost,
        settle_s,
    }
}

#[test]
fn the_image_world_is_deterministic_and_the_guider_beats_an_unguided_mount() {
    let sc = &phd2_scenarios()[0];
    assert_eq!(sc.name, "default");
    let a = image_run(sc, 5, 150.0, false, true);
    let b = image_run(sc, 5, 150.0, false, true);
    assert_eq!(format!("{a:?}"), format!("{b:?}"), "the same seed, the same numbers");
    let un = image_run(sc, 5, 150.0, false, false);
    eprintln!("default, 150 s: guided {:.2}\" (RA {:.2}, Dec {:.2}), unguided {:.2}\", {:.1} pulses/min", a.total_rms, a.ra_rms, a.dec_rms, un.total_rms, a.pulses_per_min);
    assert!(a.lost_frames == 0, "no star lost in the default scenario");
    assert!(a.total_rms < un.total_rms, "guiding helps: {} against {}", a.total_rms, un.total_rms);
    assert!(a.total_rms < 6.0, "a sane result: {}", a.total_rms);
}

/// The stage-1 baseline: today's guider on every scenario of the table, 10 minutes after a 60 s start, seed 1 (and a dither at 60 % of the run).
/// `cargo test --release -p skyctl-tracking --test phd2_closed_loop image_world_baseline -- --ignored --nocapture`
#[test]
#[ignore = "about a minute in release: the numbers for the PR body"]
fn image_world_baseline() {
    let mut table = String::from("| scenario | exposure s | scale \"/px | RA RMS \" | Dec RMS \" | total RMS \" | peak \" | pulses/min | lost | settle s | unguided total RMS \" |\n|---|---|---|---|---|---|---|---|---|---|---|\n");
    for sc in phd2_scenarios() {
        let m = image_run(&sc, 1, 600.0, true, true);
        let un = image_run(&sc, 1, 600.0, false, false);
        let settle = m.settle_s.map(|s| format!("{s:.0}")).unwrap_or_else(|| "none".into());
        let _ = writeln!(table, "| {} | {} | {} | {:.2} | {:.2} | {:.2} | {:.1} | {:.1} | {} | {} | {:.2} |", sc.name, sc.exposure_s, sc.scale_arcsec_px, m.ra_rms, m.dec_rms, m.total_rms, m.peak, m.pulses_per_min, m.lost_frames, settle, un.total_rms);
    }
    println!("{table}");
    if let Ok(p) = std::env::var("PHD2_BASELINE_OUT") {
        std::fs::write(p, &table).unwrap();
    }
}
