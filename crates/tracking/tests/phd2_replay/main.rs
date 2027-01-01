//! PHD2's own guide logs replayed through the star guider's laws (plan 4.2, PR 1.3). `harness = false`: one named test per fixture,
//! `cargo test -p skyctl-tracking --test phd2_replay phd2_logs::performance_dataset03`.
//!
//! Each fixture in `tests/phd2/logs/<name>.gz` has `tests/phd2/logs/<name>.expect.toml` (the subset in `expect.rs`). Today the only law is
//! `legacy` (the guider as it was before stage 2, frozen in `legacy.rs`): the expectations record its agreement with PHD2 per axis, the
//! baseline every later stage is measured against. `PHD2_REPLAY_SCAFFOLD=<dir>` writes a fresh `<name>.expect.toml.new` for each fixture
//! (never over the old one) for a deliberate re-record; the diff is the review.

mod expect;
mod legacy;
mod replay;
mod transform;

use libtest_mimic::{Arguments, Failed, Trial};
use replay::{replay_axis, replay_transform, AxisLaw, Policy};
use skyctl_tracking::phd2::log::{self, Axis, ImportedLog};
use std::io::Read;
use std::path::{Path, PathBuf};

fn logs_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/phd2/logs")
}

fn fixtures() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(logs_dir()).expect("tests/phd2/logs").filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().map_or(false, |x| x == "gz")).collect();
    v.sort();
    v
}

pub fn read_gz(p: &Path) -> String {
    let f = std::fs::File::open(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    let mut s = String::new();
    flate2::read::GzDecoder::new(f).read_to_string(&mut s).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    s
}

fn stem(p: &Path) -> String {
    p.file_name().unwrap().to_string_lossy().trim_end_matches(".gz").to_string()
}

fn expect_path(p: &Path) -> PathBuf {
    p.with_file_name(format!("{}.expect.toml", stem(p)))
}

fn out_dir() -> PathBuf {
    let base = option_env!("CARGO_TARGET_TMPDIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let d = base.join("phd2-replay");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn report(name: &str, log: &ImportedLog, pol: Policy) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    let _ = write!(s, "{{\"fixture\":\"{name}\",\"sections\":{},\"problems\":{},\"axes\":[", log.sections.len(), log.problems.len());
    for (i, a) in [Axis::Ra, Axis::Dec].into_iter().enumerate() {
        let r = replay_axis(log, a, &expect::make_for_print(), pol);
        if i > 0 {
            s.push(',');
        }
        let _ = write!(s, "{{\"axis\":\"{}\",\"algo\":\"{}\",\"replayable\":{},\"steps\":{},\"agreement\":{:.4},\"decision\":{:.4},\"value\":{:.4},\"pulse\":{:.4},\"max_abs_err\":{:.4},\"causes\":{{", r.axis.name(), r.algo, r.replayable, r.steps.len(), r.agreement(), r.decision_agreement(), r.value_agreement(), r.pulse_agreement(), r.max_abs_error());
        for (j, (c, n)) in r.by_cause().iter().enumerate() {
            if j > 0 {
                s.push(',');
            }
            let _ = write!(s, "\"{c}\":{n}");
        }
        s.push_str("},\"disagreeing\":[");
        for (j, st) in r.steps.iter().filter(|x| !x.agrees()).enumerate() {
            if j > 0 {
                s.push(',');
            }
            let _ = write!(s, "[{},{},{},{},{},{},\"{}\"]", st.frame, st.raw, st.logged, st.ours, st.ms_logged, st.ms_ours.map_or("null".to_string(), |m| m.to_string()), st.cause.unwrap_or("other"));
        }
        s.push_str("]}");
    }
    s.push_str("]}");
    s
}

/// A scaffold of the expectations: the legacy baseline as measured now.
fn scaffold(name: &str, log: &ImportedLog, pol: Policy) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    let first = log.guiding().next();
    let algos = first.map(|f| {
        let n = |a: &Option<log::AlgoSpec>| a.as_ref().map(|x| x.name.clone()).unwrap_or_else(|| "unknown".into());
        format!("RA {}, Dec {}", n(&f.header.ra_algo), n(&f.header.dec_algo))
    });
    let _ = writeln!(s, "log = \"{name}.gz\"");
    match &algos {
        Some(a) if first.map_or(false, |f| f.has_header) => {
            let _ = writeln!(s, "about = \"One of PHD2's own guide logs: {a}. Each replayable axis is replayed open loop through the legacy guider and compared with what PHD2 logged; the numbers below are that baseline, the value stage 2 must beat.\"");
        }
        _ => {
            let _ = writeln!(s, "about = \"A file from PHD2's test data that is not a replayable guide log (no header, or not a guide log at all): the importer must read what it can and report the rest, never panic.\"");
        }
    }
    let _ = writeln!(s, "source = \"OpenPHDGuiding/phd2 at 9174a180, contributions/MPI_IS_gaussian_process/tests/gaussian_process/{name} (BSD-3-Clause, LICENSE.phd2)\"\n");
    let _ = writeln!(s, "[replay]\nmode = \"open\"\ncompare_logged = \"phd2_3dp\"\nreset_on_resume = {}\nreset_on_dither = {}\n", pol.reset_on_resume, pol.reset_on_dither);
    let _ = writeln!(s, "[[expect]]\nname = \"what the importer reads\"\nsections = {}\nproblems = {}\n", log.sections.len(), log.problems.len());
    for a in [Axis::Ra, Axis::Dec] {
        let r = replay_axis(log, a, &expect::make_for_print(), pol);
        let ax = a.name();
        if !r.replayable {
            let _ = writeln!(s, "[[expect]]\nname = \"the {ax} axis cannot be replayed yet\"\naxis = \"{ax}\"\nreplayable = false\n");
            continue;
        }
        let _ = writeln!(s, "[[expect]]\nname = \"legacy baseline, {ax} ({})\"\naxis = \"{ax}\"\nguider = \"legacy\"\nsteps = {}\nagreement = {{ approx = {:.4}, tol = 0.0005 }}\ndecision_agreement = {{ approx = {:.4}, tol = 0.0005 }}\nvalue_agreement = {{ approx = {:.4}, tol = 0.0005 }}\npulse_agreement = {{ approx = {:.4}, tol = 0.0005 }}\n", r.algo, r.steps.len(), r.agreement(), r.decision_agreement(), r.value_agreement(), r.pulse_agreement());
        let _ = writeln!(s, "[[expect]]\nname = \"no pulse on a lost frame, {ax}\"\naxis = \"{ax}\"\nno_pulse_when = \"lost\"\n");
        if let Some(v) = replay::rms_raw(log, a, 0, u32::MAX) {
            let _ = writeln!(s, "[[expect]]\nname = \"raw error of the whole log, {ax}\"\naxis = \"{ax}\"\nrms_raw_px = {{ approx = {v:.4}, tol = 0.0005 }}\n");
        }
    }
    let l = replay_transform(log, &legacy::to_axes, pol.tol);
    if l.steps > 0 {
        let p = replay_transform(log, &transform::camera_to_mount, pol.tol);
        let _ = writeln!(s, "[[expect]]\nname = \"camera to mount, legacy matrix inverse\"\ntransform = \"legacy\"\ntransform_agreement = {{ approx = {:.4}, tol = 0.0005 }}\n", l.agreement());
        let _ = writeln!(s, "[[expect]]\nname = \"camera to mount, PHD2's angle decomposition\"\ntransform = \"phd2\"\ntransform_agreement = {{ approx = {:.4}, tol = 0.0005 }}\n", p.agreement());
    }
    s
}

fn fixture_test(p: PathBuf) -> Result<(), Failed> {
    let name = stem(&p);
    let text = read_gz(&p);
    let log = log::import(&text);
    if let Ok(dir) = std::env::var("PHD2_REPLAY_SCAFFOLD") {
        let d = PathBuf::from(dir);
        std::fs::create_dir_all(&d).ok();
        std::fs::write(d.join(format!("{name}.expect.toml.new")), scaffold(&name, &log, Policy::default())).map_err(|e| e.to_string())?;
    }
    let ex = expect_path(&p);
    let doc_text = std::fs::read_to_string(&ex).map_err(|e| format!("{}: {e} (write it with PHD2_REPLAY_SCAFFOLD=<dir>)", ex.display()))?;
    let doc = expect::parse(&doc_text).map_err(|e| format!("{}: {e}", ex.display()))?;
    if doc.log_file != format!("{name}.gz") {
        return Err(format!("{}: `log` names {} but the fixture is {name}.gz", ex.display(), doc.log_file).into());
    }
    let pol = expect::policy(&doc);
    let _ = std::fs::write(out_dir().join(format!("{name}.json")), report(&name, &log, pol));
    let fails = expect::check(&doc, &log);
    if fails.is_empty() {
        Ok(())
    } else {
        Err(format!("{} expectation(s) failed in {}:\n  {}\nreport: {}", fails.len(), ex.display(), fails.join("\n  "), out_dir().join(format!("{name}.json")).display()).into())
    }
}

/// The frozen legacy law must be the guider's own until the guider is replaced (then delete this test and `legacy.rs` with it).
fn legacy_copy_matches_the_guider() -> Result<(), Failed> {
    use skyctl_tracking::starguide::{AxisCorrector, AxisParams};
    let mut seed = 20270101u64;
    let mut rnd = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((seed >> 33) as f64 / (1u64 << 31) as f64) * 2.0 - 1.0
    };
    for resist in [false, true] {
        let mut real = AxisCorrector::new(AxisParams { aggression: 0.8, hysteresis: if resist { 0.0 } else { 0.3 }, min_move_px: 0.2, max_move_px: 5.0, resist_switch: resist, fast_switch_px: 3.0 });
        let mut copy = legacy::Legacy::new(legacy::Params { aggression: 0.8, hysteresis: if resist { 0.0 } else { 0.3 }, min_move_px: 0.2, max_move_px: 5.0, resist_switch: resist, fast_switch_px: 3.0 });
        for i in 0..5000 {
            let e = rnd() * 6.0;
            let (a, b) = (real.correct(e), copy.result(e));
            if a.to_bits() != b.to_bits() {
                return Err(format!("step {i}: the guider says {a}, the frozen copy {b}").into());
            }
        }
    }
    Ok(())
}

fn eleven_fixtures_each_with_an_expect_file() -> Result<(), Failed> {
    let f = fixtures();
    if f.len() != 11 {
        return Err(format!("{} fixtures, PHD2 ships 11 logs", f.len()).into());
    }
    for p in &f {
        if !expect_path(p).exists() {
            return Err(format!("{} has no expect file", stem(p)).into());
        }
    }
    if !logs_dir().join("LICENSE.phd2").exists() {
        return Err("LICENSE.phd2 must sit beside the logs".into());
    }
    let root = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../LICENSE.phd2")).map_err(|e| e.to_string())?;
    if root != std::fs::read_to_string(logs_dir().join("LICENSE.phd2")).map_err(|e| e.to_string())? {
        return Err("the LICENSE.phd2 beside the logs differs from the one at the repository root".into());
    }
    Ok(())
}

/// Nothing private and nothing big goes into the repository with a log: no site, serial number, address, path or person's name.
fn small_and_anonymous() -> Result<(), Failed> {
    let mut total = 0u64;
    let deny = ["latitude", "longitude", "lat =", "lon =", "serial", "s/n", "/users/", "/home/", "c:\\", "@", "http", "://", "password", "token", "bluetooth", "mac address", "ssid"];
    for p in fixtures() {
        let size = std::fs::metadata(&p).map_err(|e| e.to_string())?.len();
        total += size;
        if size > 150_000 {
            return Err(format!("{} is {size} bytes gzipped (limit 150 kB)", stem(&p)).into());
        }
        let text = read_gz(&p);
        for (i, line) in text.lines().enumerate() {
            // header and event lines only: the numeric rows cannot carry text
            let l = line.to_ascii_lowercase();
            if l.as_bytes().first().map_or(false, |b| b.is_ascii_digit()) {
                continue;
            }
            for d in deny {
                if l.contains(d) {
                    return Err(format!("{} line {}: `{d}` in {line:?}", stem(&p), i + 1).into());
                }
            }
        }
    }
    if total > 1_000_000 {
        return Err(format!("{total} bytes of fixtures (limit 1 MB)").into());
    }
    Ok(())
}

fn main() {
    let args = Arguments::from_args();
    let mut trials: Vec<Trial> = fixtures().into_iter().map(|p| Trial::test(format!("phd2_logs::{}", stem(&p).trim_end_matches(".txt").trim_end_matches(".csv")), move || fixture_test(p))).collect();
    trials.push(Trial::test("fixtures::legacy_copy_matches_the_guider", legacy_copy_matches_the_guider));
    trials.push(Trial::test("fixtures::eleven_logs_each_with_an_expect_file_and_the_licence", eleven_fixtures_each_with_an_expect_file));
    trials.push(Trial::test("fixtures::small_and_anonymous", small_and_anonymous));
    libtest_mimic::run(&args, trials).exit();
}
