//! PHD2's own numbers as golden vectors (stage 1.2 of docs/project/phd2-parity-plan-2027-01-01.md, issue #1438).
//!
//! The vectors were made by `tools/phd2-golden/run.sh` from PHD2 commit 9174a180 (BSD-3-Clause) and are committed under
//! `tests/phd2/golden/9174a180/`: the seeds and parameter sets, the SHA-256 of every vector's text, the first lines of two
//! closed-loop scenarios per algorithm, the small boundary vectors whole (gzipped) and the small misc vectors. No PHD2 source is
//! here. This file is SkyCtl's own code.
//!
//! What it does:
//! * The seeded input generator of the harness is ported exactly (integer mixing, `+ - * /` only, the same Bhaskara sine, the same
//!   `%.17g` text), so Rust regenerates every closed-loop input from its seed. It is proven against the committed heads bit for bit
//!   (the outputs of PHD2 in the head are fed back, as they were) and, with PHD2's Identity algorithm (a pass-through, so it needs
//!   no PHD2 output), against all 200 full-length digests.
//! * A `Candidate` is an implementation of one algorithm. A candidate with `exact = true` must match PHD2 bit for bit: a broken
//!   digest fails. `ported` (the algorithms of `skyctl_tracking::phd2::algo`: Identity, Hysteresis, Resist Switch, Low-pass, Low-pass 2; ZFilter within a tolerance, see `zfilter_follows_phd2_within_tolerance`) is exact; the
//!   frozen `legacy` law runs in REPORT mode: it writes agreement numbers to `target/phd2/report.json` and asserts nothing. Stage 3 adds the
//!   other algorithms' exact candidates as they land.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use skyctl_tracking::phd2::algo::{AxisAlgorithm, Hysteresis, Identity, LowPass, LowPass2, ResistSwitch, ZFilter};
use skyctl_tracking::phd2::mutant::Mutant;

/// The star guider's axis law before stage 2, frozen (test code shared with the closed-loop test and the replay): the report candidate `legacy`.
#[path = "phd2/legacy_axis.rs"]
#[allow(dead_code)]
mod legacy_axis;
/// The output-stage vectors through the ported output stage.
#[path = "phd2/output_replay.rs"]
mod output_replay;
/// The spiral dither and the lock reflections (stage 6.1).
#[path = "phd2/dither_replay.rs"]
mod dither_replay;

// ---------------------------------------------------------------------------------------------------------------------------
// the files

const PIN: &str = "9174a180";
const ALGOS: [&str; 6] = ["identity", "hysteresis", "resistswitch", "lowpass", "lowpass2", "zfilter"];

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/phd2/golden").join(PIN)
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn sha_hex(text: &str) -> String {
    let mut h = Sha256::new();
    h.update(text.as_bytes());
    hex(&h.finalize())
}

fn hex(b: &[u8]) -> String {
    let mut s = String::with_capacity(64);
    for x in b {
        write!(s, "{x:02x}").unwrap();
    }
    s
}

/// `name sha256 lines` per line.
fn parse_digests(text: &str) -> BTreeMap<String, (String, usize)> {
    let mut m = BTreeMap::new();
    for l in text.lines().filter(|l| !l.trim().is_empty()) {
        let mut it = l.split_whitespace();
        let (name, sha, n) = (it.next().unwrap(), it.next().unwrap(), it.next().unwrap());
        m.insert(name.to_string(), (sha.to_string(), n.parse().unwrap()));
    }
    m
}

fn platform_zfilter_file() -> &'static str {
    if cfg!(target_os = "macos") { "digests-zfilter-macos.txt" } else { "digests-zfilter-linux.txt" }
}

/// Every committed digest. `zfilter_from`: the ZFilter digest file to use (the data files were made on macOS; a candidate is
/// compared against the file of the platform it runs on).
fn digests(zfilter_from: &str) -> BTreeMap<String, (String, usize)> {
    let d = golden_dir();
    let mut m = parse_digests(&read(&d.join("digests.txt")));
    m.extend(parse_digests(&read(&d.join(zfilter_from))));
    m
}

/// The message of a failed vector: the digest, and the first line that differs from the committed head.
fn check_digest(name: &str, text: &str, committed: &(String, usize), head: Option<&str>) -> Result<(), String> {
    let got = sha_hex(text);
    if got == committed.0 {
        return Ok(());
    }
    let mut msg = format!("{name}: digest {got} differs from the committed {}", committed.0);
    if let Some(h) = head {
        let mine: Vec<&str> = text.lines().collect();
        for (i, want) in h.lines().enumerate() {
            if mine.get(i).copied() != Some(want) {
                write!(msg, "\n  first difference at line {}:\n    committed: {want}\n    computed:  {}", i + 1, mine.get(i).copied().unwrap_or("<missing>")).unwrap();
                return Err(msg);
            }
        }
        msg.push_str("\n  the first lines agree with the committed head; the difference is later");
    }
    Err(msg)
}

fn boundary_files() -> BTreeMap<String, String> {
    bundle("boundary.txt.gz")
}

/// PR 1.1b's vectors: the output stage (transform, move, rounding, limit, lock reflections) and the Guiding Assistant's min move.
/// Stage 2 and 3 compare their ports with them (tolerance 1e-9, plan section 4.1); today they are data, checked by digest.
fn output_files() -> BTreeMap<String, String> {
    bundle("output.txt.gz")
}

fn bundle(file: &str) -> BTreeMap<String, String> {
    let gz = std::fs::read(golden_dir().join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
    let mut text = String::new();
    flate2::read::GzDecoder::new(&gz[..]).read_to_string(&mut text).expect("gunzip");
    split_bundle(&text)
}

/// `### name` starts a file.
fn split_bundle(text: &str) -> BTreeMap<String, String> {
    let mut m: BTreeMap<String, String> = BTreeMap::new();
    let mut cur: Option<String> = None;
    for l in text.split_inclusive('\n') {
        if let Some(n) = l.strip_prefix("### ") {
            cur = Some(n.trim_end().to_string());
            m.insert(cur.clone().unwrap(), String::new());
        } else if let Some(c) = &cur {
            m.get_mut(c).unwrap().push_str(l);
        }
    }
    m
}

// ---------------------------------------------------------------------------------------------------------------------------
// parameters

struct Params {
    seed_base: u64,
    scenarios: usize,
    frames: usize,
    reset_every: usize,
    sets: BTreeMap<String, Vec<String>>,
}

fn load_params() -> Params {
    let text = read(&golden_dir().join("params.txt"));
    let mut p = Params { seed_base: 0, scenarios: 0, frames: 0, reset_every: 0, sets: BTreeMap::new() };
    for l in text.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let mut it = l.splitn(2, ' ');
        let (k, rest) = (it.next().unwrap(), it.next().unwrap_or(""));
        match k {
            "seed_base" => p.seed_base = u64::from_str_radix(rest.trim_start_matches("0x"), 16).unwrap(),
            "scenarios" => p.scenarios = rest.parse().unwrap(),
            "frames" => p.frames = rest.parse().unwrap(),
            "reset_every" => p.reset_every = rest.parse().unwrap(),
            "set" => {
                let mut w = rest.splitn(3, ' ');
                let (algo, idx, set) = (w.next().unwrap(), w.next().unwrap().parse::<usize>().unwrap(), w.next().unwrap_or(""));
                let v = p.sets.entry(algo.to_string()).or_default();
                assert_eq!(v.len(), idx, "parameter sets are listed in order");
                v.push(set.to_string());
            }
            _ => {}
        }
    }
    p
}

// ---------------------------------------------------------------------------------------------------------------------------
// the harness's text: `%.17g`, and its generator

/// C's `%.17g`.
fn g17(v: f64) -> String {
    if v == 0.0 {
        return if v.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    let sci = format!("{v:.16e}");
    let (mant, exp) = sci.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    if !(-4..17).contains(&exp) {
        let m = if mant.contains('.') { mant.trim_end_matches('0').trim_end_matches('.') } else { mant };
        format!("{m}e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs())
    } else {
        let f = format!("{v:.*}", (16 - exp) as usize);
        if f.contains('.') { f.trim_end_matches('0').trim_end_matches('.').to_string() } else { f }
    }
}

/// SplitMix64, exactly the harness's `Rng`.
struct Rng {
    s: u64,
}
impl Rng {
    fn new(seed: u64) -> Rng {
        Rng { s: seed }
    }
    fn next(&mut self) -> u64 {
        self.s = self.s.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.s;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn uni(&mut self) -> f64 {
        (self.next() >> 11) as f64 * (1.0 / 9_007_199_254_740_992.0)
    }
    fn gauss(&mut self) -> f64 {
        let mut t = 0.0;
        for _ in 0..12 {
            t += self.uni();
        }
        t - 6.0
    }
}

/// The harness's sine from `+ - * /` (Bhaskara), the phase in cycles. The grouping is the C++ expression's, left to right.
fn psin(ph: f64) -> f64 {
    let ph = ph - ph.floor();
    const PI: f64 = std::f64::consts::PI;
    let mut x = 2.0 * PI * ph;
    let mut sgn = 1.0;
    if x > PI {
        x -= PI;
        sgn = -1.0;
    }
    sgn * 16.0 * x * (PI - x) / (5.0 * PI * PI - 4.0 * x * (PI - x))
}

// ---------------------------------------------------------------------------------------------------------------------------
// candidates

/// One implementation of one algorithm, as the harness drives it.
trait Candidate {
    /// A parameter by PHD2's name (`minMove`, `hysteresis`, `aggression`, `fastSwitch`, ...). Unknown names are ignored.
    fn set(&mut self, key: &str, value: f64);
    fn reset(&mut self);
    /// The output for one input (pixels).
    fn step(&mut self, input: f64) -> f64;
    /// The state column of the vector (`""` for none), in the harness's format.
    fn state(&self) -> String {
        String::new()
    }
}

/// PHD2's Identity: the output is the input. It is its own reference here (PHD2's code is the same single line), which is what
/// lets the generator be proven against all 200 full-length digests without a port of any other algorithm.
struct PassThrough;
impl Candidate for PassThrough {
    fn set(&mut self, _: &str, _: f64) {}
    fn reset(&mut self) {}
    fn step(&mut self, input: f64) -> f64 {
        input
    }
}

/// Outputs to return, for the head check (the harness's feedback is the output of PHD2, which the head holds).
struct Scripted {
    outs: Vec<f64>,
    states: Vec<String>,
    i: usize,
}
impl Candidate for Scripted {
    fn set(&mut self, _: &str, _: f64) {}
    fn reset(&mut self) {}
    fn step(&mut self, _input: f64) -> f64 {
        let o = self.outs[self.i.min(self.outs.len() - 1)];
        self.i += 1;
        o
    }
    fn state(&self) -> String {
        self.states[(self.i - 1).min(self.states.len() - 1)].clone()
    }
}

/// The guider's axis law before stage 2 (its 5 px cap included), with the PHD2 parameter names mapped onto it. For an algorithm it has no
/// equivalent of (LowPass, LowPass2, ZFilter) it is what the guider did instead: the RA law with that axis's minimum move.
struct Legacy {
    c: legacy_axis::Legacy,
    dropped: Vec<String>,
}
impl Legacy {
    fn new(algo: &str) -> Legacy {
        use legacy_axis::Params;
        let p = match algo {
            "identity" => Params { aggression: 1.0, hysteresis: 0.0, min_move_px: 0.0, ..Params::ra() },
            "resistswitch" => Params::dec(),
            _ => Params::ra(),
        };
        Legacy { c: legacy_axis::Legacy::new(p), dropped: vec![] }
    }
}
impl Candidate for Legacy {
    fn set(&mut self, key: &str, v: f64) {
        match key {
            "minMove" => self.c.p.min_move_px = v,
            "hysteresis" => self.c.p.hysteresis = v,
            "aggression" => self.c.p.aggression = v,
            // PHD2's fast switch is a flag (on: a change of direction is allowed at once above 3 px); off never allows it
            "fastSwitch" => self.c.p.fast_switch_px = if v != 0.0 { 3.0 } else { f64::INFINITY },
            other => {
                if !self.dropped.iter().any(|d| d == other) {
                    self.dropped.push(other.to_string());
                }
            }
        }
    }
    fn reset(&mut self) {
        self.c.reset();
    }
    fn step(&mut self, input: f64) -> f64 {
        self.c.correct(input)
    }
}

/// The ported algorithm (`skyctl_tracking::phd2::algo`), driven as the harness drives PHD2's: parameters by name, `reset`, one `result` per input.
/// `state` is the column of the vector: Hysteresis `m_lastMove` (`%.17g`), Resist Switch `m_currentSide`, LowPass the window's count, LowPass2 the
/// count and `m_rejects`, Identity none.
struct Ported {
    a: Box<dyn AxisAlgorithm>,
    kind: &'static str,
}
impl Ported {
    fn new(algo: &str, mutant: Option<Mutant>) -> Ported {
        let (a, kind): (Box<dyn AxisAlgorithm>, &'static str) = match algo {
            "hysteresis" => (Box::new(Hysteresis::new()), "hysteresis"),
            "resistswitch" => (Box::new(ResistSwitch::new()), "resistswitch"),
            "lowpass" => (Box::new(LowPass::new()), "lowpass"),
            "lowpass2" => (Box::new(LowPass2::new()), "lowpass2"),
            "zfilter" => (Box::new(ZFilter::new()), "zfilter"),
            _ => (Box::new(Identity), "identity"),
        };
        let mut p = Ported { a, kind };
        p.a.set_mutant(mutant);
        p
    }
}
impl Candidate for Ported {
    fn set(&mut self, key: &str, v: f64) {
        self.a.set_param(key, v);
    }
    fn reset(&mut self) {
        self.a.reset();
    }
    fn step(&mut self, input: f64) -> f64 {
        self.a.result(input)
    }
    fn state(&self) -> String {
        let t = self.a.trace();
        match self.kind {
            "hysteresis" => g17(t.last_move.unwrap_or(0.0)),
            "resistswitch" => t.side.unwrap_or(0).to_string(),
            "lowpass" => t.window.unwrap_or(0).to_string(),
            "lowpass2" => format!("{} {}", t.window.unwrap_or(0), t.rejects.unwrap_or(0)),
            "zfilter" => g17(t.sum_corr.unwrap_or(0.0)),
            _ => String::new(),
        }
    }
}

/// No correction at all: the error the guider has to beat.
struct Unguided;
impl Candidate for Unguided {
    fn set(&mut self, _: &str, _: f64) {}
    fn reset(&mut self) {}
    fn step(&mut self, _: f64) -> f64 {
        0.0
    }
}

struct Entry {
    name: &'static str,
    /// Must equal PHD2 bit for bit (a broken digest fails); false is report mode.
    exact: bool,
    make: fn(&str) -> Box<dyn Candidate>,
}

/// The candidates of an algorithm. Stage 2 adds an exact one per algorithm as each is ported.
fn candidates(algo: &str) -> Vec<Entry> {
    let mut v = vec![Entry { name: "legacy", exact: false, make: |a| Box::new(Legacy::new(a)) }];
    if algo == "identity" {
        v.push(Entry { name: "pass-through", exact: true, make: |_| Box::new(PassThrough) });
    }
    // the ported algorithms (stage 2): exact, or the digest fails
    if matches!(algo, "identity" | "hysteresis" | "resistswitch" | "lowpass" | "lowpass2") {
        v.push(Entry { name: "ported", exact: true, make: |a| Box::new(Ported::new(a, None)) });
    }
    v
}

fn apply_set(c: &mut dyn Candidate, set: &str) {
    for kv in set.split_whitespace() {
        if let Some((k, v)) = kv.split_once('=') {
            c.set(k, v.parse().unwrap());
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------------
// the closed-loop generator (harness.cpp `closed_loop`)

struct LoopSummary {
    rows: usize,
    sum_sq: f64,
    sum_sq_moves: f64,
}

/// One scenario. `emit` receives the text of the vector piece by piece (header, rows, `RESET` lines), which is what the digest
/// covers. The candidate must be fresh and already have its parameters.
fn closed_loop(algo: &str, s: usize, set: &str, frames: usize, reset_every: usize, seed_base: u64, c: &mut dyn Candidate, mut emit: Option<&mut dyn FnMut(&str)>) -> LoopSummary {
    let mut r = Rng::new(seed_base + s as u64);
    let amp = 0.5 + 6.0 * r.uni();
    let period = 200.0 + 400.0 * r.uni();
    let ph0 = r.uni();
    let sigma = 0.05 + 0.8 * r.uni();
    let drift = (r.uni() - 0.5) * 0.01;
    let backlash = if s % 4 == 3 { 0.5 + 2.0 * r.uni() } else { 0.0 };
    if let Some(e) = emit.as_mut() {
        e(&format!(
        "# {algo} scenario {s} params \"{set}\" amp {} period {} sigma {} drift {} backlash {}\n",
        g17(amp), g17(period), g17(sigma), g17(drift), g17(backlash)
        ));
    }
    let (mut q, mut p, mut gust) = (0.0f64, 0.0f64, 0.0f64);
    let h = backlash / 2.0;
    let mut sum = LoopSummary { rows: 0, sum_sq: 0.0, sum_sq_moves: 0.0 };
    for t in 0..frames {
        if t > 0 && t % reset_every == 0 {
            c.reset();
            if let Some(e) = emit.as_mut() {
                e("RESET\n");
            }
        }
        let mut g = 0.0;
        if r.uni() < 0.01 {
            g = if r.uni() < 0.5 { -8.0 } else { 8.0 };
        }
        gust = gust * 0.9 + g;
        let tf = t as f64;
        let mut input = ((amp * psin(tf / period + ph0) + drift * tf) + gust - p) + sigma * r.gauss();
        // the harness pins the input text to six decimals
        input = format!("{input:.6}").parse().unwrap();
        let o = c.step(input);
        if let Some(e) = emit.as_mut() {
            e(&format!("{},{},{}\n", g17(input), g17(o), c.state()));
        }
        sum.rows += 1;
        sum.sum_sq += input * input;
        sum.sum_sq_moves += o * o;
        // the mount cannot move further than 50 px a frame: an unstable set must not run to infinity (the harness's rule, 1.1b fix)
        let o = if o > 50.0 { 50.0 } else if o < -50.0 { -50.0 } else { o };
        q += o;
        if q - p > h {
            p = q - h;
        } else if p - q > h {
            p = q + h;
        }
    }
    sum
}

// ---------------------------------------------------------------------------------------------------------------------------
// reading vectors back: `in,out,state` rows and `RESET`

#[derive(Clone)]
enum Row {
    Reset,
    Step { input: f64, out: f64 },
}

fn parse_rows(text: &str) -> Vec<Row> {
    let mut v = vec![];
    for l in text.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        if l == "RESET" {
            v.push(Row::Reset);
        } else {
            let mut it = l.split(',');
            let input: f64 = it.next().unwrap().parse().unwrap();
            let out: f64 = it.next().unwrap().parse().unwrap();
            v.push(Row::Step { input, out });
        }
    }
    v
}

/// How a candidate's output compares with PHD2's over a list of open-loop steps.
#[derive(Default, Clone, Copy)]
struct Agreement {
    steps: usize,
    bit_exact: usize,
    /// Same decision: both zero, or both non-zero with the same sign.
    same_decision: usize,
    max_abs_diff: f64,
}
impl Agreement {
    fn add(&mut self, mine: f64, theirs: f64) {
        self.steps += 1;
        if mine.to_bits() == theirs.to_bits() || (mine == 0.0 && theirs == 0.0) {
            self.bit_exact += 1;
        }
        if (mine == 0.0) == (theirs == 0.0) && (mine == 0.0 || mine.signum() == theirs.signum()) {
            self.same_decision += 1;
        }
        self.max_abs_diff = self.max_abs_diff.max((mine - theirs).abs());
    }
    fn merge(&mut self, o: &Agreement) {
        self.steps += o.steps;
        self.bit_exact += o.bit_exact;
        self.same_decision += o.same_decision;
        self.max_abs_diff = self.max_abs_diff.max(o.max_abs_diff);
    }
    fn json(&self) -> String {
        let pct = |n: usize| if self.steps == 0 { 0.0 } else { 100.0 * n as f64 / self.steps as f64 };
        format!(
            "{{\"steps\": {}, \"bit_exact\": {}, \"bit_exact_pct\": {:.3}, \"same_decision\": {}, \"same_decision_pct\": {:.3}, \"max_abs_diff_px\": {:.6}}}",
            self.steps, self.bit_exact, pct(self.bit_exact), self.same_decision, pct(self.same_decision), self.max_abs_diff
        )
    }
}

/// Feed the recorded inputs of a boundary vector, open loop, and compare with PHD2's outputs.
fn open_loop(c: &mut dyn Candidate, rows: &[Row]) -> Agreement {
    let mut a = Agreement::default();
    for r in rows {
        match r {
            Row::Reset => c.reset(),
            Row::Step { input, out } => {
                let mine = c.step(*input);
                a.add(mine, *out);
            }
        }
    }
    a
}

fn boundary_algo_of(name: &str) -> &str {
    name.strip_prefix("boundary-").and_then(|r| ALGOS.iter().copied().find(|a| r.starts_with(&format!("{a}-")))).unwrap_or("")
}

// ---------------------------------------------------------------------------------------------------------------------------
// the tests

/// The committed data are what the harness wrote: every boundary and misc vector hashes to its committed digest, and the digest
/// files are the ones in `tools/phd2-golden/expected/`.
#[test]
fn the_committed_vectors_match_their_digests() {
    let d = golden_dir();
    // the data were made on macOS, so ZFilter is checked against the macOS digests on every platform
    let dg = digests("digests-zfilter-macos.txt");
    let files = boundary_files();
    assert_eq!(files.len(), 6 * 6 - 1 + 1 - 0, "six algorithms, six boundary vectors each");
    for (name, text) in &files {
        let committed = dg.get(name).unwrap_or_else(|| panic!("no committed digest for {name}"));
        check_digest(name, text, committed, None).unwrap();
        assert_eq!(text.lines().count(), committed.1, "{name}: line count");
    }
    for (file, name) in [
        ("smartmove.csv", "misc-smartmove"),
        ("smartmove-unknown-optics.csv", "misc-smartmove-unknown-optics"),
        ("calstep.csv", "misc-calstep"),
        ("spiral-both.csv", "misc-spiral-both"),
        ("spiral-ra-only.csv", "misc-spiral-ra-only"),
        ("calcheck.csv", "misc-calcheck"),
        ("zfilter-coeffs.csv", "misc-zfilter-coeffs"),
        ("zfilter-loops.csv", "misc-zfilter-loops"),
        ("hpf.csv", "misc-hpf"),
    ] {
        let text = read(&d.join("misc").join(file));
        check_digest(name, &text, dg.get(name).unwrap_or_else(|| panic!("no digest for {name}")), None).unwrap();
    }
    let outputs = output_files();
    for (name, text) in &outputs {
        check_digest(name, text, dg.get(name).unwrap_or_else(|| panic!("no committed digest for {name}")), None).unwrap();
    }
    for (prefix, n) in [("output-transform-", 200), ("output-move-", 200), ("output-lockreflect-", 200), ("misc-minmove-", 121), ("output-limit-", 16), ("output-rounding", 1)] {
        assert_eq!(outputs.keys().filter(|k| k.starts_with(prefix)).count(), n, "{prefix}");
    }
    // one digest per vector: the closed loops, the boundary files, the nine misc ones and PR 1.1b's
    assert_eq!(dg.len(), 1200 + files.len() + 9 + outputs.len());
    // the copies of the harness's expected files have not drifted (only when the tools directory is there)
    let tools = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/phd2-golden/expected");
    if tools.is_dir() {
        for f in ["digests.txt", "digests-zfilter-macos.txt", "digests-zfilter-linux.txt"] {
            assert_eq!(read(&d.join(f)), read(&tools.join(f)), "{f} differs from tools/phd2-golden/expected");
        }
    }
}

/// The Rust generator reproduces the harness's inputs bit for bit: the header and the first rows of two scenarios per algorithm
/// (PHD2's outputs in the head are fed back as the harness fed them), all 12 of them, every algorithm.
#[test]
fn the_generator_reproduces_the_committed_heads() {
    let p = load_params();
    let mut n = 0;
    for algo in ALGOS {
        for s in 0..2 {
            let name = format!("loop-{algo}-{s:03}");
            let head = read(&golden_dir().join("heads").join(format!("{name}.head")));
            let rows: Vec<(f64, String)> = head
                .lines()
                .filter(|l| !l.starts_with('#'))
                .map(|l| {
                    let mut it = l.splitn(3, ',');
                    it.next();
                    (it.next().unwrap().parse().unwrap(), it.next().unwrap_or("").to_string())
                })
                .collect();
            let mut c = Scripted { outs: rows.iter().map(|r| r.0).collect(), states: rows.iter().map(|r| r.1.clone()).collect(), i: 0 };
            let mut text = String::new();
            let mut lines = 0;
            let set = &p.sets[algo][s % 8];
            // only as many frames as the head holds
            closed_loop(algo, s, set, rows.len(), p.reset_every, p.seed_base, &mut c, Some(&mut |t: &str| {
                lines += t.matches('\n').count();
                text.push_str(t)
            }));
            assert_eq!(lines, head.lines().count());
            assert_eq!(text, head, "{name}: the generated inputs differ from the committed head (bit for bit)");
            n += 1;
        }
    }
    assert_eq!(n, 12);
}

/// The full-length proof: with PHD2's Identity (a pass-through) the generator and the `%.17g` text reproduce all 200 digests,
/// 5,000 frames each, resets and backlash feedback included. Also the exact candidates of every other algorithm, as they arrive.
#[test]
fn every_exact_candidate_reproduces_its_full_length_digests() {
    let p = load_params();
    let dg = digests(platform_zfilter_file());
    let mut checked = 0;
    for algo in ALGOS {
        for e in candidates(algo).into_iter().filter(|e| e.exact) {
            for s in 0..p.scenarios {
                let name = format!("loop-{algo}-{s:03}");
                let set = &p.sets[algo][s % 8];
                let mut c = (e.make)(algo);
                apply_set(c.as_mut(), set);
                let mut h = Sha256::new();
                let mut first = String::new();
                let sum = closed_loop(algo, s, set, p.frames, p.reset_every, p.seed_base, c.as_mut(), Some(&mut |t: &str| {
                    h.update(t.as_bytes());
                    if first.lines().count() < 32 {
                        first.push_str(t);
                    }
                }));
                let committed = &dg[&name];
                assert_eq!(sum.rows, committed.1, "{name}: rows");
                let got = hex(&h.finalize());
                if got != committed.0 {
                    let head = read(&golden_dir().join("heads").join(format!("{name}.head")));
                    panic!("{}", check_digest(&name, &first, &(committed.0.clone(), committed.1), Some(&head)).err().unwrap_or_else(|| format!("{name}: digest {got} differs from {}", committed.0)));
                }
                checked += 1;
            }
        }
    }
    assert!(checked >= 200, "at least the pass-through of Identity is checked, got {checked}");
}

/// Exact candidates also reproduce every boundary vector bit for bit (open loop).
#[test]
fn every_exact_candidate_reproduces_the_boundary_vectors() {
    let p = load_params();
    let files = boundary_files();
    let mut checked = 0;
    for (name, text) in &files {
        let algo = boundary_algo_of(name);
        for e in candidates(algo).into_iter().filter(|e| e.exact) {
            let mut c = (e.make)(algo);
            apply_set(c.as_mut(), &p.sets[algo][0]);
            let rows = parse_rows(text);
            let a = open_loop(c.as_mut(), &rows);
            assert_eq!(a.bit_exact, a.steps, "{name}: {} differs from PHD2 ({} of {} steps)", e.name, a.steps - a.bit_exact, a.steps);
            checked += 1;
        }
    }
    assert!(checked >= 5);
}

/// The output-stage vectors of PR 1.1b through the ported output stage: the camera-to-mount transform (1e-9), 200 seeded `MoveOffset` sequences
/// with real algorithms, caps, Dec modes, failing pulses and guiding switched off, the rounding grid and the limit alert (the count, the direction,
/// the 30 s rate limit, the 120 s grace).
#[test]
fn the_ported_output_stage_reproduces_the_output_vectors() {
    let p = load_params();
    let outputs = output_files();
    let bad = output_replay::check_output_vectors(&outputs, &p.sets, None);
    assert!(bad.is_empty(), "{} differences, the first ones:\n{}", bad.len(), bad.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
}

// ---------------------------------------------------------------------------------------------------------------------------
// ZFilter: compared with a tolerance, because its coefficients are derived here and not read from PHD2's table of twelve digits

/// The plan's 1e-12 (section 4.1) was written for a port that reads PHD2's own table; the owner decided to derive the coefficients instead, and
/// PHD2's table has twelve digits, so the coefficients differ by up to 1e-11 (measured, below) and the outputs by up to 1e-11: the coefficients
/// must agree to this relative amount ...
const ZFILTER_COEFF_TOL: f64 = 1e-10;
/// ... and the outputs to this (ten times what is measured, and a thousand times smaller than anything that matters to a guide pulse), relative to the larger of 1, the output and the sum of the corrections (the output is a difference of
/// numbers of that size), with the same decision (zero or not, and the sign) on every step.
const ZFILTER_OUT_TOL: f64 = 1e-10;

fn near(mine: f64, theirs: f64, tol: f64) -> bool {
    (mine - theirs).abs() <= tol * theirs.abs().max(1.0)
}

/// What a ZFilter run disagreed about and the largest deviation seen: `(messages, max relative deviation of an output)`.
fn zfilter_rows(c: &mut dyn Candidate, text: &str, label: &str, out: &mut Vec<String>, worst: &mut f64) {
    for (i, l) in text.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()).enumerate() {
        if l == "RESET" {
            c.reset();
            continue;
        }
        let f: Vec<&str> = l.split(',').collect();
        let (input, theirs, theirs_sum): (f64, f64, f64) = (f[0].parse().unwrap(), f[1].parse().unwrap(), f[2].parse().unwrap());
        let mine = c.step(input);
        let mine_sum: f64 = c.state().parse().unwrap();
        let scale = theirs.abs().max(theirs_sum.abs()).max(1.0);
        *worst = worst.max((mine - theirs).abs() / scale).max((mine_sum - theirs_sum).abs() / scale);
        let same_decision = (mine == 0.0) == (theirs == 0.0) && (mine == 0.0 || mine.signum() == theirs.signum());
        let tol = |a: f64, b: f64| (a - b).abs() <= ZFILTER_OUT_TOL * scale;
        if !same_decision || !tol(mine, theirs) || !tol(mine_sum, theirs_sum) {
            out.push(format!("{label} row {i}: input {input}: PHD2 {theirs} (sum {theirs_sum}), ported {mine} (sum {mine_sum})"));
        }
    }
}

/// The ZFilter vectors against the port: the open-loop boundary vectors (set 0), the first 500 frames of the closed loop of each of the eight
/// parameter sets, fed PHD2's own inputs (so the two never drift apart) with their resets, and the coefficients.
fn zfilter_differences(p: &Params, files: &BTreeMap<String, String>, mutant: Option<Mutant>) -> (Vec<String>, f64) {
    let mut bad = vec![];
    let mut worst = 0.0f64;
    for (name, text) in files.iter().filter(|(n, _)| boundary_algo_of(n) == "zfilter") {
        let mut c = Ported::new("zfilter", mutant);
        apply_set(&mut c, &p.sets["zfilter"][0]);
        zfilter_rows(&mut c, text, name, &mut bad, &mut worst);
    }
    let loops = read(&golden_dir().join("misc/zfilter-loops.csv"));
    let mut sections: Vec<(String, String)> = vec![];
    for l in loops.split_inclusive('\n') {
        if l.starts_with("# zfilter scenario ") {
            sections.push((l.to_string(), String::new()));
        } else {
            sections.last_mut().unwrap().1.push_str(l);
        }
    }
    assert_eq!(sections.len(), 8);
    for (i, (header, rows)) in sections.iter().enumerate() {
        // the header names the parameter set PHD2 used: `params "minMove=0.1 expFactor=2"`
        let set = header.split('"').nth(1).unwrap();
        assert_eq!(set, p.sets["zfilter"][i % 8], "the committed loop {i} uses the parameter set of params.txt");
        let mut c = Ported::new("zfilter", mutant);
        apply_set(&mut c, set);
        zfilter_rows(&mut c, rows, &format!("loop {i}"), &mut bad, &mut worst);
    }
    for l in read(&golden_dir().join("misc/zfilter-coeffs.csv")).lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = l.split(',').collect();
        let mut z = ZFilter::new();
        if let Some(m) = mutant {
            z.set_mutant(Some(m));
        }
        z.set_param("expFactor", f[0].parse().unwrap());
        let (d, gain) = (z.filter().design.name(), z.filter().gain);
        let theirs: Vec<f64> = f[3..].iter().map(|v| v.parse().unwrap()).collect();
        let mut mine = vec![gain];
        mine.extend(&z.filter().x);
        mine.extend(&z.filter().y);
        if d != f[1] {
            bad.push(format!("expFactor {}: PHD2 uses {}, ported {d}", f[0], f[1]));
        }
        for (k, (a, b)) in mine.iter().zip(&theirs).enumerate() {
            // y[0] is -1 and not used; a coefficient that is zero in exact arithmetic is rounding noise in both
            if !near(*a, *b, ZFILTER_COEFF_TOL) {
                bad.push(format!("expFactor {}: coefficient {k}: PHD2 {b}, ported {a}", f[0]));
            }
        }
    }
    (bad, worst)
}

/// Did any vector notice the planted bug? The open-loop boundary vectors of the two algorithms, then the output vectors, then (only when nothing
/// has yet) the first closed-loop scenarios.
fn vectors_noticing(m: Mutant, p: &Params, files: &BTreeMap<String, String>, outputs: &BTreeMap<String, String>) -> usize {
    let mut n = 0;
    for (name, text) in files {
        let algo = boundary_algo_of(name);
        if !matches!(algo, "hysteresis" | "resistswitch" | "lowpass" | "lowpass2") {
            continue;
        }
        let mut c = Ported::new(algo, Some(m));
        apply_set(&mut c, &p.sets[algo][0]);
        let a = open_loop(&mut c, &parse_rows(text));
        if a.bit_exact != a.steps {
            n += 1;
        }
    }
    n += output_replay::check_output_vectors(outputs, &p.sets, Some(m)).len();
    n += zfilter_differences(p, files, Some(m)).0.len();
    if n == 0 {
        let dg = digests(platform_zfilter_file());
        for algo in ["hysteresis", "resistswitch", "lowpass", "lowpass2"] {
            for s in 0..p.scenarios {
                let set = &p.sets[algo][s % 8];
                let mut c = Ported::new(algo, Some(m));
                apply_set(&mut c, set);
                let mut h = Sha256::new();
                closed_loop(algo, s, set, p.frames, p.reset_every, p.seed_base, &mut c, Some(&mut |t: &str| h.update(t.as_bytes())));
                if hex(&h.finalize()) != dg[&format!("loop-{algo}-{s:03}")].0 {
                    n += 1;
                }
            }
        }
    }
    n
}

/// Plan section 5: the nineteen boundary mutants (`>` for `>=` at each threshold, `round` for `floor(x + 0.5)`, four alerts for five, stage 2.2's six for Low-pass and Low-pass 2 and stage 2.3's three for ZFilter). Each one, planted
/// in the port, must make at least one golden vector fail; without one the port passes everything.
#[test]
fn every_boundary_mutant_is_caught_by_at_least_one_vector() {
    let p = load_params();
    let files = boundary_files();
    let outputs = output_files();
    assert_eq!(Mutant::ALL.len(), 19);
    let mut missed = vec![];
    for m in Mutant::ALL {
        let n = vectors_noticing(m, &p, &files, &outputs);
        eprintln!("mutant {m:?}: {n} vector(s) fail");
        if n == 0 {
            missed.push(m);
        }
    }
    assert!(missed.is_empty(), "no golden vector notices: {missed:?}");
}

/// ZFilter against PHD2, within the tolerances of plan section 4.1 (PHD2's filter is made from a table of twelve digits, ours from the definition).
#[test]
fn zfilter_follows_phd2_within_tolerance() {
    let p = load_params();
    let (bad, worst) = zfilter_differences(&p, &boundary_files(), None);
    eprintln!("ZFilter: the largest deviation of an output or of the sum of the corrections from PHD2's is {worst:e} (relative to max(1, |value|))");
    assert!(bad.is_empty(), "{} differences, the first ones:\n{}", bad.len(), bad.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
}

/// All 200 closed-loop scenarios of ZFilter (5,000 frames each, 1,000,000 steps) against PHD2 itself, run from the harness build
/// (`tools/phd2-golden/build.sh`; the long vectors are not committed, only their digests), fed PHD2's own inputs, same tolerance.
#[test]
#[ignore = "needs the PHD2 harness build: tools/phd2-golden/build.sh"]
fn zfilter_follows_phd2_on_all_the_closed_loop_scenarios() {
    let bin = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/phd2-golden/.cache/phd2-golden");
    assert!(bin.exists(), "build the harness first: tools/phd2-golden/build.sh");
    let p = load_params();
    let (mut bad, mut worst) = (vec![], 0.0f64);
    for s in 0..p.scenarios {
        let out = std::process::Command::new(&bin).args(["loop", "zfilter", &s.to_string()]).output().unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        let mut c = Ported::new("zfilter", None);
        apply_set(&mut c, &p.sets["zfilter"][s % 8]);
        zfilter_rows(&mut c, &text, &format!("loop-zfilter-{s:03}"), &mut bad, &mut worst);
    }
    eprintln!("ZFilter, 200 scenarios: the largest deviation is {worst:e}");
    assert!(bad.is_empty(), "{} differences, the first ones:\n{}", bad.len(), bad.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
}

/// REPORT MODE. Runs every candidate that is not exact and writes what it measured to `target/phd2/report.json`. Asserts nothing
/// about the numbers (the guider is not changed in stage 1); it asserts only that the report was made.
#[test]
fn report_the_legacy_baseline() {
    let p = load_params();
    let files = boundary_files();
    let mut out = String::new();
    out.push_str(&format!(
        "{{\n  \"pin\": \"{PIN}\",\n  \"mode\": \"report\",\n  \"note\": \"legacy = AxisCorrector as the guider runs it today (5 px cap); LowPass, LowPass2 and ZFilter have no counterpart, so legacy runs its RA law with the minMove of the set\",\n  \"algorithms\": {{\n"
    ));
    let mut first_algo = true;
    // doing nothing, per scenario: the disturbance does not depend on the algorithm
    let unguided: Vec<f64> = (0..p.scenarios)
        .map(|s| {
            let mut u = Unguided;
            let su = closed_loop("identity", s, "", p.frames, p.reset_every, p.seed_base, &mut u, None);
            (su.sum_sq / su.rows as f64).sqrt()
        })
        .collect();
    for algo in ALGOS {
        let mut blocks = vec![];
        for e in candidates(algo).into_iter().filter(|e| !e.exact) {
            // 1. boundary vectors, open loop, against PHD2's outputs
            let mut b = Agreement::default();
            for (name, text) in files.iter().filter(|(n, _)| boundary_algo_of(n) == algo) {
                let _ = name;
                let mut c = (e.make)(algo);
                apply_set(c.as_mut(), &p.sets[algo][0]);
                b.merge(&open_loop(c.as_mut(), &parse_rows(text)));
            }
            // 2. the committed heads, open loop
            let mut hd = Agreement::default();
            for s in 0..2 {
                let head = read(&golden_dir().join("heads").join(format!("loop-{algo}-{s:03}.head")));
                let mut c = (e.make)(algo);
                apply_set(c.as_mut(), &p.sets[algo][s % 8]);
                hd.merge(&open_loop(c.as_mut(), &parse_rows(&head)));
            }
            // 3. closed loop on the 200 seeded scenarios: the digest can only match when the output does (PHD2's outputs are not
            //    committed for the long vectors), so report how far the candidate and doing nothing leave the error
            let dg = digests(platform_zfilter_file());
            let (mut digest_match, mut rms_c, mut rms_u, mut move_rms) = (0usize, 0.0f64, 0.0f64, 0.0f64);
            // the text is only made (and hashed) for the first scenarios of each algorithm: the fast gate has 5 s
            const DIGEST_CHECKED: usize = 20;
            for s in 0..p.scenarios {
                let set = &p.sets[algo][s % 8];
                let mut c = (e.make)(algo);
                apply_set(c.as_mut(), set);
                let mut h = Sha256::new();
                let sum = if s < DIGEST_CHECKED {
                    let sm = closed_loop(algo, s, set, p.frames, p.reset_every, p.seed_base, c.as_mut(), Some(&mut |t: &str| h.update(t.as_bytes())));
                    if hex(&h.finalize()) == dg[&format!("loop-{algo}-{s:03}")].0 {
                        digest_match += 1;
                    }
                    sm
                } else {
                    closed_loop(algo, s, set, p.frames, p.reset_every, p.seed_base, c.as_mut(), None)
                };
                rms_c += (sum.sum_sq / sum.rows as f64).sqrt();
                move_rms += (sum.sum_sq_moves / sum.rows as f64).sqrt();
                rms_u += unguided[s];
            }
            let n = p.scenarios as f64;
            blocks.push(format!(
                "      \"{}\": {{\n        \"boundary_open_loop\": {},\n        \"heads_open_loop\": {},\n        \"closed_loop\": {{\"scenarios\": {}, \"digests_checked\": {}, \"digests_matching\": {}, \"mean_rms_px\": {:.4}, \"mean_rms_unguided_px\": {:.4}, \"mean_rms_of_moves_px\": {:.4}}}\n      }}",
                e.name, b.json(), hd.json(), p.scenarios, DIGEST_CHECKED, digest_match, rms_c / n, rms_u / n, move_rms / n
            ));
        }
        if !first_algo {
            out.push_str(",\n");
        }
        first_algo = false;
        out.push_str(&format!("    \"{algo}\": {{\n{}\n    }}", blocks.join(",\n")));
    }
    out.push_str("\n  },\n  \"output_stage\": {\n");
    let outputs = output_files();
    let groups = ["output-transform-", "output-move-", "output-lockreflect-", "misc-minmove-", "output-limit-", "output-rounding"];
    let lines: Vec<String> = groups
        .iter()
        .map(|g| {
            let v: Vec<&String> = outputs.iter().filter(|(k, _)| k.starts_with(g)).map(|(_, t)| t).collect();
            let rows: usize = v.iter().map(|t| t.lines().filter(|l| !l.starts_with('#')).count()).sum();
            format!("    \"{}\": {{\"vectors\": {}, \"rows\": {}, \"legacy\": \"no counterpart yet (compared from stage 2)\"}}", g.trim_end_matches('-'), v.len(), rows)
        })
        .collect();
    out.push_str(&lines.join(",\n"));
    out.push_str("\n  }\n}\n");
    let target = std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"));
    let dir = target.join("phd2");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("report.json"), &out).unwrap();
    assert!(out.contains("\"legacy\""));
}

// ---- the runner's own tests ----

#[test]
fn g17_is_the_c_format() {
    for (v, want) in [
        (0.0, "0"),
        (-0.0, "-0"),
        (1.0, "1"),
        (-1.4946569999999999, "-1.4946569999999999"),
        (0.199321, "0.199321"),
        (0.1, "0.10000000000000001"),
        (100.0, "100"),
        (1e16, "10000000000000000"),
        (1e17, "1e+17"),
        (1.5e-5, "1.5e-05"),
        (3.0e-5, "3.0000000000000001e-05"),
        (0.0001, "0.0001"),
        (123456789.125, "123456789.125"),
        (5e-324, "4.9406564584124654e-324"),
    ] {
        assert_eq!(g17(v), want, "{v:e}");
    }
    // the value 9.999999999999999e-5 rounds up to a different exponent at 17 digits: the exponent is taken after rounding
    assert_eq!(g17(0.99999999999999999), "1");
}

#[test]
fn the_rng_and_the_sine_follow_the_harness() {
    // the first draws of seed 0x5EED0000, the values that start loop-identity-000's header
    let mut r = Rng::new(0x5EED_0000);
    assert_eq!(g17(0.5 + 6.0 * r.uni()), "1.1739493224145423");
    assert_eq!(g17(200.0 + 400.0 * r.uni()), "399.38592574900304");
    for i in 0..1000 {
        let s = psin(i as f64 / 37.0);
        assert!((s - (2.0 * std::f64::consts::PI * (i as f64 / 37.0)).sin()).abs() < 0.0017, "Bhaskara is within 0.17 % of a sine");
    }
    assert_eq!(psin(0.0), 0.0);
}

#[test]
fn a_broken_digest_fails_and_says_where() {
    let head = read(&golden_dir().join("heads/loop-identity-000.head"));
    let dg = digests(platform_zfilter_file());
    let good = dg["loop-identity-000"].clone();
    // the full text is not stored, so the committed digest cannot be recomputed from the head; use a small vector whole
    let files = boundary_files();
    let name = "boundary-identity-thresholds";
    let text = &files[name];
    let committed = &dg[name];
    assert!(check_digest(name, text, committed, None).is_ok());
    // one changed character in the text: it fails, and the message shows the first different line
    let mut broken = text.clone();
    let pos = broken.find(',').unwrap();
    broken.replace_range(pos..pos + 1, ";");
    let err = check_digest(name, &broken, committed, Some(text)).unwrap_err();
    assert!(err.contains("differs from the committed") && err.contains("first difference at line 2"), "{err}");
    // a broken committed digest fails the same way
    let mut bad = committed.clone();
    bad.0.replace_range(0..1, if bad.0.starts_with('0') { "1" } else { "0" });
    assert!(check_digest(name, text, &bad, None).is_err());
    // and a head that differs from a text shows both lines
    let err = check_digest("head", &head.replace("0.199321", "0.199322"), &good, Some(&head)).unwrap_err();
    assert!(err.contains("committed:") && err.contains("computed:"), "{err}");
}

#[test]
fn a_wrong_candidate_is_told_apart_from_an_exact_one() {
    // the harness's rule of "same decision" and bit equality, on a few pairs
    let mut a = Agreement::default();
    a.add(0.5, 0.5);
    a.add(0.0, -0.0);
    a.add(0.5, 0.6);
    a.add(-0.5, 0.5);
    a.add(0.0, 0.2);
    assert_eq!((a.steps, a.bit_exact, a.same_decision), (5, 2, 3));
    assert!((a.max_abs_diff - 1.0).abs() < 1e-12);
    // a pass-through that is off by one float fails the bit test on the boundary vector of Identity
    struct Off;
    impl Candidate for Off {
        fn set(&mut self, _: &str, _: f64) {}
        fn reset(&mut self) {}
        fn step(&mut self, i: f64) -> f64 {
            f64::from_bits(i.to_bits() + 1)
        }
    }
    let files = boundary_files();
    let rows = parse_rows(&files["boundary-identity-thresholds"]);
    let mut c = Off;
    let ag = open_loop(&mut c, &rows);
    assert!(ag.bit_exact < ag.steps);
    let mut ok = PassThrough;
    let ag = open_loop(&mut ok, &rows);
    assert_eq!(ag.bit_exact, ag.steps);
}

#[test]
fn the_parameter_file_and_the_bundle_are_read_whole() {
    let p = load_params();
    assert_eq!((p.scenarios, p.frames, p.reset_every, p.seed_base), (200, 5000, 400, 0x5EED_0000));
    for a in ALGOS {
        assert_eq!(p.sets[a].len(), 8, "{a}");
    }
    let t = "### a\n1,2,\nRESET\n### b\n3,4,\n";
    let m = split_bundle(t);
    assert_eq!(m["a"], "1,2,\nRESET\n");
    assert_eq!(m["b"], "3,4,\n");
}

// ---------------------------------------------------------------------------------------------------------------------------
// stage 3: the calibration sanity checks, the calibration distance and PHD2's step calculator, bit for bit

/// The harness's `misc-calcheck` cases, with the same inputs and the same arithmetic (`e * D`, `0.001 * cos(radians(dd)) * 1.6`).
fn calcheck_cases() -> Vec<(String, skyctl_tracking::phd2::calcheck::CalForm, skyctl_tracking::phd2::calcheck::CalDetails, Option<skyctl_tracking::phd2::calcheck::Previous>)> {
    use skyctl_tracking::phd2::calcheck::{CalDetails, CalForm, Previous};
    use std::f64::consts::PI;
    let d = PI / 180.0;
    let radians = |x: f64| x * PI / 180.;
    let mut v = Vec::new();
    // name, xAngle, yAngle, xRate, yRate, dec (999 unknown), ra steps, dec steps, old yRate (0: none), old xAngle, scale, old scale
    let mut cal = |name: String, x_angle: f64, y_angle: f64, x_rate: f64, y_rate: f64, dec: f64, ra: i32, decs: i32, old_y: f64, old_x: f64, scale: f64, old_scale: f64| {
        let form = CalForm { x_angle, y_angle, x_rate, y_rate, declination: if dec > 900.0 { None } else { Some(radians(dec)) } };
        let det = CalDetails { ra_steps: ra, dec_steps: decs, ra_guide_speed: 0.5, dec_guide_speed: 0.5, image_scale: scale };
        let prev = (old_y > 0.0).then_some(Previous { y_rate: old_y, x_angle: old_x, image_scale: old_scale });
        v.push((name, form, det, prev));
    };
    for st in [3, 4, 5] {
        cal(format!("ra-steps-{st}"), 0.0, PI / 2.0, 0.001, 0.001, 0.0, st, 10, 0.0, 0.0, 1.0, 1.0);
    }
    for st in [0, 1, 3, 4] {
        cal(format!("dec-steps-{st}"), 0.0, PI / 2.0, 0.001, 0.001, 0.0, 10, st, 0.0, 0.0, 1.0, 1.0);
    }
    for e in [12.25, 12.5, 12.75, 0.0, -12.75] {
        cal(format!("ortho-{e:.2}"), 0.0, PI / 2.0 + e * d, 0.001, 0.001, 0.0, 10, 10, 0.0, 0.0, 1.0, 1.0);
    }
    for r in [0.99, 1.19, 1.2, 1.21, 1.3] {
        cal(format!("rate-ratio-{r:.2}"), 0.0, PI / 2.0, 0.001, 0.001 / r, 0.0, 10, 10, 0.0, 0.0, 1.0, 1.0);
    }
    for dd in [0.0, 59.9, 60.0, 60.1] {
        cal(format!("dec-{dd:.1}"), 0.0, PI / 2.0, 0.001 * radians(dd).cos() * 1.6, 0.001, dd, 10, 10, 0.0, 0.0, 1.0, 1.0);
    }
    cal("dec-unknown".into(), 0.0, PI / 2.0, 0.001, 0.0005, 999.0, 10, 10, 0.0, 0.0, 1.0, 1.0);
    for q in [0.79, 0.81, 1.19, 1.21] {
        cal(format!("vs-previous-{q:.2}"), 0.0, PI / 2.0, 0.001, 0.001, 999.0, 10, 10, 0.001 * q, 0.0, 1.0, 1.0);
    }
    cal("vs-previous-other-scale".into(), 0.0, PI / 2.0, 0.001, 0.001, 999.0, 10, 10, 0.0015, 0.0, 1.0, 1.2);
    cal("vs-previous-other-angle".into(), 0.0, PI / 2.0, 0.001, 0.001, 999.0, 10, 10, 0.0015, 6.0 * d, 1.0, 1.0);
    v
}

/// PHD2's `SanityCheckCalibration` gives the same issue and the same details text on every edge case of the harness.
#[test]
fn the_ported_calibration_checks_reproduce_the_calcheck_vectors() {
    use skyctl_tracking::phd2::calcheck::sanity_check;
    let text = read(&golden_dir().join("misc/calcheck.csv"));
    let mut want: BTreeMap<String, (i32, String)> = BTreeMap::new();
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        let mut p = line.splitn(3, ',');
        let (name, issue, det) = (p.next().unwrap(), p.next().unwrap(), p.next().unwrap_or(""));
        want.insert(name.to_string(), (issue.parse().unwrap(), det.to_string()));
    }
    let cases = calcheck_cases();
    assert_eq!(cases.len(), want.len(), "every vector has its case");
    let mut bad = Vec::new();
    for (name, form, det, prev) in &cases {
        let got = sanity_check(form, det, prev.as_ref());
        let (issue, details) = got.map_or((0, String::new()), |i| (i.number(), i.details()));
        if want.get(name) != Some(&(issue, details.clone())) {
            bad.push(format!("{name}: PHD2 {:?}, here {issue} {details:?}", want.get(name)));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// PHD2's calibration distance (in `smartmove.csv`) and step calculator (`calstep.csv`), from the inputs in the vectors; the image scale is
/// compared as the text `%.17g`, so a last-bit difference fails.
#[test]
fn the_ported_calibration_distance_and_step_calculator_reproduce_their_vectors() {
    use skyctl_tracking::phd2::calcheck::{calibration_distance, calibration_step_ms, pixel_scale, DEFAULT_STEPS};
    let mut bad = Vec::new();
    let sm = read(&golden_dir().join("misc/smartmove.csv"));
    let mut n = 0;
    for line in sm.lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = line.split(',').collect();
        let (focal, pixel, bin): (i32, f64, i32) = (f[0].parse().unwrap(), f[1].parse().unwrap(), f[2].parse().unwrap());
        let scale = pixel_scale(pixel, focal, bin);
        let (want_scale, want_dist) = (f[3], f[5]);
        if g17(scale) != want_scale || calibration_distance(scale).to_string() != want_dist {
            bad.push(format!("smartmove {line}: here {} {}", g17(scale), calibration_distance(scale)));
        }
        n += 1;
    }
    assert_eq!(n, 20);
    let cs = read(&golden_dir().join("misc/calstep.csv"));
    let mut n = 0;
    for line in cs.lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = line.split(',').collect();
        let (focal, pixel, bin): (i32, f64, i32) = (f[0].parse().unwrap(), f[1].parse().unwrap(), f[2].parse().unwrap());
        let (speed, steps, dec): (f64, i32, f64) = (f[3].parse().unwrap(), f[4].parse().unwrap(), f[5].parse().unwrap());
        assert_eq!(steps, DEFAULT_STEPS);
        let scale = pixel_scale(pixel, focal, bin);
        let dist = calibration_distance(scale);
        let step = calibration_step_ms(scale, speed, steps, dec, dist);
        if dist.to_string() != f[6] || g17(scale) != f[7] || step.to_string() != f[8] {
            bad.push(format!("calstep {line}: here {dist} {} {step}", g17(scale)));
        }
        n += 1;
    }
    assert_eq!(n, 60);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

// ---------------------------------------------------------------------------------------------------------------------------
// stage 4: the smart default min move and the Guiding Assistant's recommendation

/// The harness's min-move case (`vectors_output.h`, `minmove_run`): a Dec series from the seeded generator, the rounding of the values to 6
/// and of the times to 3 decimals, and PHD2's answer in the vector.
struct MinMoveCase {
    focal: i32,
    pixel_um: f64,
    binning: i32,
    seconds: i32,
    dt: f64,
    sigma: f64,
    drift_px_min: f64,
    multi: bool,
    enc: bool,
}

fn minmove_series(k: &MinMoveCase, r: &mut Rng) -> Vec<(f64, f64)> {
    let per = 40.0 + 200.0 * r.uni();
    let amp = 0.3 * k.sigma * 4.0 * r.uni();
    let ph0 = r.uni();
    let mut t = 0.0_f64;
    let mut out = Vec::new();
    while t <= k.seconds as f64 {
        let pos = amp * psin(t / per + ph0) + k.drift_px_min * t / 60.0 + k.sigma * r.gauss();
        let pos: f64 = format!("{pos:.6}").parse().unwrap();
        out.push((t, pos));
        t += k.dt * (0.8 + 0.4 * r.uni());
        t = format!("{t:.3}").parse().unwrap();
    }
    out
}

/// The rows of `misc-minmove-*`: every case of the harness regenerated here and the recommendation compared as `%.17g` text.
#[test]
fn the_ported_min_move_recommendation_reproduces_phd2s_on_every_vector() {
    use skyctl_tracking::phd2::calcheck::pixel_scale;
    use skyctl_tracking::phd2::smartmove::{min_move_recs, smart_default_min_move, MinMoveContext};
    let files = output_files();
    let check = |k: &MinMoveCase, series: &[(f64, f64)], want: &str, bad: &mut Vec<String>| {
        let f: Vec<&str> = want.split(',').collect();
        let scale = pixel_scale(k.pixel_um, k.focal, k.binning);
        // PHD2's `GetCameraPixelScale` says 1.0 when the focal length is unknown, while the smart default divides by the real (infinite) scale
        let ga_scale = if k.focal == 0 || k.pixel_um == 0.0 { 1.0 } else { scale };
        let r = min_move_recs(series, MinMoveContext { scale_arcsec_px: ga_scale, multistar: k.multi, hp_encoders: k.enc }, smart_default_min_move(scale));
        assert_eq!(f[4].parse::<usize>().unwrap(), series.len(), "{want}: the series has PHD2's length");
        if g17(r.ra) != f[11] || g17(r.dec) != f[12] {
            bad.push(format!("{}: PHD2 {} {}, here {} {}", f[0], f[11], f[12], g17(r.ra), g17(r.dec)));
        }
    };
    let mut bad = Vec::new();
    let mut n = 0;
    for s in 0..120u64 {
        let mut r = Rng::new(0x3314000 + s);
        const FOC: [i32; 7] = [400, 600, 800, 1000, 1200, 2000, 0];
        const SECS: [i32; 11] = [30, 60, 100, 120, 143, 144, 145, 200, 300, 600, 1200];
        let pixel_um = 2.4 + 6.6 * r.uni();
        let dt = 1.0 + 2.0 * r.uni();
        let sigma = if s % 13 == 12 { 2.0 + 3.0 * r.uni() } else { 0.05 + 0.9 * r.uni() };
        let drift_px_min = if s % 4 == 0 { 0.0 } else { 0.5 * (r.uni() - 0.5) * (s % 4) as f64 };
        let k = MinMoveCase { focal: FOC[(s % 7) as usize], pixel_um, binning: 1 + (s % 3 == 2) as i32, seconds: SECS[(s % 11) as usize], dt, sigma, drift_px_min, multi: s % 5 == 0, enc: s % 9 == 0 };
        let series = minmove_series(&k, &mut r);
        let text = &files[&format!("misc-minmove-{s:03}")];
        check(&k, &series, text.lines().find(|l| !l.starts_with('#')).unwrap(), &mut bad);
        n += 1;
    }
    // the edges: one generator for all 28 scale and noise cases and the four short runs
    let mut r = Rng::new(0x3314ED6);
    let edges: Vec<&str> = files["misc-minmove-edges"].lines().filter(|l| !l.starts_with('#')).collect();
    let mut e = edges.iter();
    for scale in [1.4999, 1.5, 1.5001, 1.24, 1.26, 0.3, 6.0] {
        for sigma in [0.05, 0.3, 0.6, 1.1] {
            let k = MinMoveCase { focal: 1000, pixel_um: scale * 1000.0 / 206.265, binning: 1, seconds: 100, dt: 2.0, sigma, drift_px_min: 0.0, multi: false, enc: false };
            let series = minmove_series(&k, &mut r);
            check(&k, &series, e.next().unwrap(), &mut bad);
            n += 1;
        }
    }
    for secs in [0, 1, 2, 3] {
        let k = MinMoveCase { focal: 800, pixel_um: 3.75, binning: 1, seconds: secs, dt: 1.0, sigma: 0.3, drift_px_min: 0.0, multi: false, enc: false };
        let series = minmove_series(&k, &mut r);
        check(&k, &series, e.next().unwrap(), &mut bad);
        n += 1;
    }
    assert!(e.next().is_none());
    assert_eq!(n, 152);
    assert!(bad.is_empty(), "{} of {n} differ from PHD2:\n{}", bad.len(), bad.join("\n"));
}

/// The smart default at the 20 scales of `smartmove.csv` (PHD2's `SmartDefaultMinMove`), and at unknown optics (0.2).
#[test]
fn the_ported_smart_default_min_move_reproduces_its_vectors() {
    use skyctl_tracking::phd2::calcheck::pixel_scale;
    use skyctl_tracking::phd2::smartmove::{smart_default_min_move, smart_default_or_unknown};
    let sm = read(&golden_dir().join("misc/smartmove.csv"));
    let mut n = 0;
    for line in sm.lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = line.split(',').collect();
        let scale = pixel_scale(f[1].parse().unwrap(), f[0].parse().unwrap(), f[2].parse().unwrap());
        assert_eq!(g17(smart_default_min_move(scale)), f[4], "{line}");
        n += 1;
    }
    assert_eq!(n, 20);
    let u = read(&golden_dir().join("misc/smartmove-unknown-optics.csv"));
    assert_eq!(g17(smart_default_or_unknown(None)), u.trim());
}

/// PHD2's `HighPassFilter` (1 s cutoff) and the sigma of its output at five exposures, `misc-hpf` (stage 4): every value as `%.17g` text.
#[test]
fn the_ported_high_pass_filter_reproduces_its_vectors() {
    use skyctl_tracking::phd2::smartmove::{DescriptiveStats, HighPassFilter};
    let text = read(&golden_dir().join("misc/hpf.csv"));
    let mut filters: BTreeMap<String, (HighPassFilter, DescriptiveStats)> = BTreeMap::new();
    let (mut rows, mut sigmas, mut bad) = (0, 0, Vec::new());
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = line.split(',').collect();
        if f[0] == "sigma" {
            let (_, st) = &filters[f[1]];
            if g17(st.sigma()) != f[2] {
                bad.push(format!("sigma at {} s: PHD2 {}, here {}", f[1], f[2], g17(st.sigma())));
            }
            sigmas += 1;
            continue;
        }
        let exposure: f64 = f[0].parse().unwrap();
        let e = filters.entry(f[0].to_string()).or_insert_with(|| (HighPassFilter::new(1.0, exposure), DescriptiveStats::default()));
        let out = e.0.add(f[2].parse().unwrap());
        e.1.add(out);
        if g17(out) != f[3] {
            bad.push(format!("{line}: here {}", g17(out)));
        }
        rows += 1;
    }
    assert_eq!((rows, sigmas), (1500, 5));
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Stage 6.1: PHD2's spiral dither, its first 200 steps with RA only and with both axes, bit for bit.
#[test]
fn the_ported_spiral_reproduces_the_first_200_steps_bit_for_bit() {
    for (file, ra_only) in [("spiral-both.csv", false), ("spiral-ra-only.csv", true)] {
        let text = read(&golden_dir().join("misc").join(file));
        assert_eq!(text.lines().filter(|l| !l.starts_with('#')).count(), 200);
        let bad = dither_replay::check_spiral(&text, ra_only);
        assert!(bad.is_empty(), "{file}: {}", bad.join("\n"));
    }
}

/// Stage 6.1: which of the four reflections the lock takes, on 200 x 20 moves near the edges and corners of five frame sizes.
#[test]
fn the_ported_lock_reflections_choose_as_phd2_does_on_every_edge_vector() {
    let outputs = output_files();
    assert_eq!(outputs.keys().filter(|k| k.starts_with("output-lockreflect-")).count(), 200);
    let bad = dither_replay::check_lock_vectors(&outputs);
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
}
