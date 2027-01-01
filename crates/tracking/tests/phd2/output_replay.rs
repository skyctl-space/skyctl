//! The output-stage vectors of the golden set (PR 1.1b) replayed through the ported output stage (`skyctl_tracking::phd2::output`) and the ported
//! algorithms. SkyCtl's own code; included by `phd2_golden.rs` (`#[path]`).
//!
//! * `output-transform-*`: the camera-to-mount transform against PHD2's, tolerance 1e-9 (the text has 9 decimals).
//! * `output-move-*`: 60 seeded `MoveOffset` calls per vector with PHD2's algorithms (Identity, Hysteresis and Resist Switch run for real; a
//!   LowPass/LowPass2 axis is replayed with its logged guide distance, a deduced move with the logged deduced distance: the output stage is what
//!   the vector tests), the caps, the Dec guide modes, a guide call that fails, guiding disabled part of the way, the limit alert.
//! * `output-rounding`: `floor(x + 0.5)` on both sides of every half, no minimum pulse, calibration and manual moves.
//! * `output-limit-*`: the cap, the count of limited moves in one direction, the 30 s rate limit, the 120 s grace, the wording.
//!
//! A vector that differs is a line in the list this returns: the mutation test counts them.

use skyctl_tracking::phd2::algo::{AxisAlgorithm, Hysteresis, Identity, ResistSwitch};
use skyctl_tracking::phd2::mutant::Mutant;
use skyctl_tracking::phd2::output::{AlertAxis, AxisMove, Direction, LimitAlert, LimitAlertKind, MountCal, MoveOptions, MoveResult, Offset, OutputStage};
use skyctl_tracking::starguide::DecMode;
use std::collections::BTreeMap;

/// A "guide algorithm" that answers with what the vector logged: for the algorithms the port does not have (LowPass, LowPass2) and for the
/// preset deduced moves. Its `result` returns `next`.
#[derive(Debug, Clone, Default)]
pub struct Scripted {
    pub next: f64,
}

impl AxisAlgorithm for Scripted {
    fn name(&self) -> &'static str {
        "Scripted"
    }
    fn result(&mut self, _input_px: f64) -> f64 {
        self.next
    }
    fn deduce_result(&mut self) -> f64 {
        self.next
    }
    fn reset(&mut self) {}
    fn min_move(&self) -> f64 {
        0.0
    }
    fn set_param(&mut self, _: &str, _: f64) -> bool {
        true
    }
    fn get_param(&self, _: &str) -> Option<f64> {
        None
    }
    fn param_names(&self) -> &'static [&'static str] {
        &[]
    }
    fn trace(&self) -> skyctl_tracking::phd2::algo::AlgoTrace {
        Default::default()
    }
    fn boxed_clone(&self) -> Box<dyn AxisAlgorithm> {
        Box::new(self.clone())
    }
}

fn dir_of(c: &str) -> Direction {
    match c {
        "N" => Direction::North,
        "S" => Direction::South,
        "E" => Direction::East,
        "W" => Direction::West,
        _ => Direction::None,
    }
}

fn dec_mode(n: i32) -> DecMode {
    match n {
        0 => DecMode::Off,
        2 => DecMode::NorthOnly,
        3 => DecMode::SouthOnly,
        _ => DecMode::Both,
    }
}

/// `fx`: `%.9f`, no negative zero.
fn fx(v: f64) -> String {
    let s = format!("{v:.9}");
    if s == "-0.000000000" { "0.000000000".into() } else { s }
}

fn near(a: &str, b: f64, tol: f64) -> bool {
    a.parse::<f64>().map(|x| (x - b).abs() <= tol).unwrap_or(false)
}

/// The alert texts of a vector row as the kinds the port reports.
fn alert_kinds(field: &str) -> Vec<(AlertAxis, &'static str, bool)> {
    if field == "-" {
        return vec![];
    }
    field
        .split('|')
        .map(|a| {
            let axis = if a.contains("MaxRALimit") { AlertAxis::Ra } else { AlertAxis::Dec };
            let msg = a.split_once('=').map(|x| x.1).unwrap_or("");
            if msg.starts_with("PHD2 is not able") {
                (axis, "cannot", !msg.contains("ST-4"))
            } else if msg.starts_with("Your ") {
                (axis, "low", false)
            } else if msg.starts_with("Even using") {
                (axis, "max", false)
            } else {
                (axis, "unknown", false)
            }
        })
        .collect()
}

fn mine_kind(a: &LimitAlert) -> (AlertAxis, &'static str, bool) {
    match a.kind {
        LimitAlertKind::CannotCorrect { can_pulse } => (a.axis, "cannot", can_pulse),
        LimitAlertKind::CapBelowDefault => (a.axis, "low", false),
        LimitAlertKind::AtMaximum => (a.axis, "max", false),
    }
}

fn calls_str(calls: &[(Direction, i32)]) -> String {
    if calls.is_empty() {
        return "-".into();
    }
    calls.iter().map(|(d, n)| format!("{}:{n}", d.char())).collect::<Vec<_>>().join("|")
}

fn words<'a>(header: &'a str, key: &str) -> Option<&'a str> {
    let w: Vec<&str> = header.split_whitespace().collect();
    w.iter().position(|x| *x == key).and_then(|i| w.get(i + 1)).copied()
}

/// The parameter set of a PHD2 algorithm in the harness's text (`set_params`, with Hysteresis set 4 replaced by 3).
fn make_algo(name: &str, s: usize, sets: &BTreeMap<String, Vec<String>>, mutant: Option<Mutant>) -> Box<dyn AxisAlgorithm> {
    let mut a: Box<dyn AxisAlgorithm> = match name {
        "hysteresis" => Box::new(Hysteresis::new()),
        "resistswitch" => Box::new(ResistSwitch::new()),
        "identity" => Box::new(Identity),
        _ => Box::new(Scripted::default()),
    };
    a.set_mutant(mutant);
    if let Some(v) = sets.get(name) {
        let s = if name == "hysteresis" && s % 8 == 4 { 3 } else { s };
        for kv in v[s % 8].split_whitespace() {
            if let Some((k, x)) = kv.split_once('=') {
                a.set_param(k, x.parse().unwrap());
            }
        }
    }
    a
}

fn cal_of(header: &str) -> MountCal {
    let f = |k: &str| words(header, k).unwrap().parse::<f64>().unwrap();
    MountCal { x_angle: f("xAngle"), y_angle: f("yAngle"), x_rate: f("xRate"), y_rate: f("yRate") }
}

/// One `MoveOffset` row against the vector's text. `None` when it agrees, else what differs.
#[allow(clippy::too_many_arguments)]
fn check_row(
    row: &str,
    stage: &mut OutputStage,
    cal: &MountCal,
    ra: &mut dyn AxisAlgorithm,
    dec: &mut dyn AxisAlgorithm,
    ncalls: &mut i64,
    fail: (i64, MoveResult),
    preset: bool,
) -> Option<String> {
    let f: Vec<&str> = row.splitn(if row.split(',').nth(6) == Some("nostep") { 10 } else { 17 }, ',').collect(); // the alert texts hold commas
    let opts = MoveOptions::from_bits(f[1].parse().unwrap());
    let (cx, cy): (f64, f64) = (f[2].parse().unwrap(), f[3].parse().unwrap());
    let nostep = f[6] == "nostep";
    let (res_i, calls_f, alerts_f) = if nostep { (7, 8, 9) } else { (14, 15, 16) };
    let mut calls: Vec<(Direction, i32)> = vec![];
    let offset = if preset { Offset::Mount(f[4].parse().unwrap(), f[5].parse().unwrap()) } else { Offset::Camera(cx, cy) };
    let out = stage.move_offset(cal, offset, opts, ra, dec, &mut |d, ms| {
        calls.push((d, ms));
        let r = if *ncalls == fail.0 { fail.1 } else { MoveResult::Ok };
        *ncalls += 1;
        r
    });
    let mut bad = vec![];
    if (out.result as i32).to_string() != f[res_i] {
        bad.push(format!("result {:?} wanted {}", out.result, f[res_i]));
    }
    if calls_str(&calls) != f[calls_f] {
        bad.push(format!("pulses {} wanted {}", calls_str(&calls), f[calls_f]));
    }
    // the mount offset after the call (9 decimals: a tolerance of 1e-9 for the transform)
    match (out.mount_offset, f[4]) {
        (None, "-") => {}
        (Some((x, y)), a) if a != "-" => {
            if !(near(f[4], x, 1.5e-9) && near(f[5], y, 1.5e-9)) {
                bad.push(format!("mount offset ({x}, {y}) wanted ({}, {})", f[4], f[5]));
            }
        }
        (m, a) => bad.push(format!("mount offset {m:?} wanted {a}")),
    }
    match (&out.step, nostep) {
        (None, true) => {}
        (Some(st), false) => {
            let want = (f[6], f[7]);
            if !(near(want.0, st.guide_distance.0, 1.5e-9) && near(want.1, st.guide_distance.1, 1.5e-9)) {
                bad.push(format!("guide distance ({}, {}) wanted ({}, {})", fx(st.guide_distance.0), fx(st.guide_distance.1), want.0, want.1));
            }
            let axis = |m: &AxisMove, i: usize| -> Option<String> {
                let w = (f[i].parse::<i32>().unwrap(), f[i + 1], f[i + 2].parse::<i32>().unwrap());
                if (m.duration_ms, m.direction.char().to_string().as_str(), m.limited as i32) != (w.0, w.1, w.2) {
                    Some(format!("axis {} {}{} limited {} wanted {} {} {}", i, m.duration_ms, m.direction.char(), m.limited as i32, w.0, w.1, w.2))
                } else {
                    None
                }
            };
            if let Some(m) = axis(&st.ra, 8) {
                bad.push(m);
            }
            if let Some(m) = axis(&st.dec, 11) {
                bad.push(m);
            }
        }
        (s, n) => bad.push(format!("step {} wanted {}", s.is_some(), !n)),
    }
    let mut mine: Vec<_> = vec![];
    if let Some(st) = &out.step {
        mine.extend(st.ra.alert.iter().map(mine_kind));
        mine.extend(st.dec.alert.iter().map(mine_kind));
    }
    let want = alert_kinds(f[alerts_f]);
    if mine != want {
        bad.push(format!("alerts {mine:?} wanted {want:?}"));
    }
    if bad.is_empty() { None } else { Some(bad.join("; ")) }
}

/// `output-move-NNN`.
fn check_move(name: &str, text: &str, sets: &BTreeMap<String, Vec<String>>, mutant: Option<Mutant>) -> Vec<String> {
    let mut lines = text.lines();
    let header = lines.next().unwrap();
    let s: usize = words(header, "move").unwrap().parse().unwrap();
    let cal = cal_of(header);
    let (ra_name, dec_name) = (words(header, "ra").unwrap(), words(header, "dec").unwrap());
    let iv = |k: &str| words(header, k).unwrap().parse::<i32>().unwrap();
    let mut stage = OutputStage::new(iv("maxRa"), iv("maxDec"), dec_mode(iv("decMode")));
    stage.set_mutant(mutant);
    stage.can_pulse_guide = iv("canPulse") != 0;
    let dt: i64 = iv("dt") as i64;
    stage.now_s = 10_000_000 * (s as i64 + 1);
    if s % 3 == 1 {
        stage.defer_limit_alert();
    }
    let mut ra = make_algo(ra_name, s, sets, mutant);
    let mut dec = make_algo(dec_name, s / 3, sets, mutant);
    let scripted_ra = !matches!(ra_name, "identity" | "hysteresis" | "resistswitch"); // lowpass, lowpass2, deduce
    let scripted_dec = !matches!(dec_name, "identity" | "hysteresis" | "resistswitch");
    let mut fail = (-1i64, MoveResult::Error);
    if s % 6 == 5 {
        fail = ((9 + s % 5) as i64, MoveResult::ErrorSlewing);
    }
    if s % 11 == 10 {
        fail = (4, MoveResult::Error);
    }
    let disable_late = s % 10 == 9;
    let mut ncalls = 0i64;
    let mut bad = vec![];
    for (k, row) in lines.filter(|l| !l.starts_with('#') && !l.is_empty()).enumerate() {
        stage.now_s += dt;
        if disable_late && k == 30 {
            stage.guiding_enabled = false;
        }
        if disable_late && k == 45 {
            stage.guiding_enabled = true;
        }
        // an algorithm the port lacks, or a deduced move, answers with what the vector logged (they keep no state the vector tests)
        let f: Vec<&str> = row.split(',').collect();
        let (g0, g1) = if f[6] == "nostep" { (0.0, 0.0) } else { (f[6].parse::<f64>().unwrap(), f[7].parse::<f64>().unwrap()) };
        let mut sa: Box<dyn AxisAlgorithm> = Box::new(Scripted { next: g0 });
        let mut sb: Box<dyn AxisAlgorithm> = Box::new(Scripted { next: g1 });
        let (ra_ref, dec_ref): (&mut dyn AxisAlgorithm, &mut dyn AxisAlgorithm) = (if scripted_ra { sa.as_mut() } else { ra.as_mut() }, if scripted_dec { sb.as_mut() } else { dec.as_mut() });
        if let Some(m) = check_row(row, &mut stage, &cal, ra_ref, dec_ref, &mut ncalls, fail, false) {
            bad.push(format!("{name} row {k}: {m}"));
        }
    }
    bad
}

fn next_after(v: f64, up: bool) -> f64 {
    if v == 0.0 {
        return if up { f64::from_bits(1) } else { -f64::from_bits(1) };
    }
    let b = v.to_bits();
    f64::from_bits(if (v > 0.0) == up { b + 1 } else { b - 1 })
}

/// The mount offsets and options of `rounding_vector()` of the harness, for one (rate, mode) block, in order. The text holds only nine
/// decimals, which cannot tell a value from its neighbour one bit away: the inputs are made again exactly as the harness made them.
fn rounding_inputs(rate: f64) -> Vec<((f64, f64), MoveOptions)> {
    let mut v = vec![];
    for n in 0..=42 {
        for sg in [1.0, -1.0] {
            for d in -1..=1 {
                let mut x = sg * (n as f64 + 0.5) * rate;
                if d < 0 {
                    x = next_after(x, false);
                } else if d > 0 {
                    x = next_after(x, true);
                }
                v.push(((x, 0.0), MoveOptions::GUIDE_STEP));
                v.push(((0.0, x), MoveOptions::GUIDE_STEP));
                v.push(((x, -x), MoveOptions::GUIDE_STEP));
            }
        }
    }
    for x in [0.0, 1e-300, -1e-300, 0.49 * rate, 0.5 * rate, 100.0 * rate] {
        v.push(((x, x), MoveOptions::GUIDE_STEP));
        v.push(((x, x), MoveOptions::CALIBRATION));
        v.push(((x, x), MoveOptions { manual: true, ..MoveOptions::CALIBRATION }));
    }
    v
}

/// `output-rounding`: blocks of identity moves with a mount offset given.
fn check_rounding(text: &str, mutant: Option<Mutant>) -> Vec<String> {
    let mut bad = vec![];
    let mut stage: Option<OutputStage> = None;
    let mut cal = MountCal { x_angle: 0.0, y_angle: std::f64::consts::FRAC_PI_2, x_rate: 1.0, y_rate: 1.0 };
    let mut inputs: Vec<((f64, f64), MoveOptions)> = vec![];
    let mut k = 0usize;
    let mut blocks = 0;
    for (n, l) in text.lines().enumerate() {
        if let Some(h) = l.strip_prefix("# rate ") {
            let h = format!("rate {h}");
            let rate: f64 = words(&h, "rate").unwrap().parse().unwrap();
            let mode: i32 = words(&h, "decMode").unwrap().parse().unwrap();
            cal = MountCal { x_angle: 0.0, y_angle: std::f64::consts::FRAC_PI_2, x_rate: rate, y_rate: rate };
            let mut st = OutputStage::new(40, 40, dec_mode(mode));
            st.set_mutant(mutant);
            st.now_s = 3_000_000_000;
            st.defer_limit_alert();
            stage = Some(st);
            inputs = rounding_inputs(rate);
            k = 0;
            blocks += 1;
        } else if !l.starts_with('#') && !l.is_empty() {
            let st = stage.as_mut().expect("a rate header first");
            let (mut a, mut b) = (Identity, Identity);
            let ((x, y), opts) = inputs[k];
            k += 1;
            // the row's own options column must be the one the harness used
            let want_opts = l.split(',').nth(1).unwrap();
            let mine_opts = if opts == MoveOptions::GUIDE_STEP { "13" } else if opts.manual { "16" } else { "0" };
            if want_opts != mine_opts {
                bad.push(format!("output-rounding line {n}: the inputs are out of step with the vector (options {mine_opts} against {want_opts})"));
                continue;
            }
            let mut calls = vec![];
            let out = st.move_offset(&cal, Offset::Mount(x, y), opts, &mut a, &mut b, &mut |d, ms| {
                calls.push((d, ms));
                MoveResult::Ok
            });
            let f: Vec<&str> = l.split(',').collect();
            let step = out.step.expect("a step");
            let got = format!("{},{},{},{},{},{},{}", step.ra.duration_ms, step.ra.direction.char(), step.ra.limited as i32, step.dec.duration_ms, step.dec.direction.char(), step.dec.limited as i32, calls_str(&calls));
            let want = format!("{},{},{},{},{},{},{}", f[8], f[9], f[10], f[11], f[12], f[13], f[15]);
            if got != want {
                bad.push(format!("output-rounding line {n} (x {x:e}, y {y:e}): {got} wanted {want}"));
            }
        }
    }
    if blocks != 12 {
        bad.push(format!("output-rounding: {blocks} blocks, 12 expected"));
    }
    bad
}

/// `output-limit-*`.
fn check_limit(name: &str, text: &str, mutant: Option<Mutant>) -> Vec<String> {
    let mut bad = vec![];
    let mut it = text.lines();
    let head = it.next().unwrap();
    let is_dec = head.contains("axis dec");
    let maxv: i32 = words(head, "max").unwrap().parse().unwrap();
    let mut cfg_idx = 0;
    let mut stage = OutputStage::new(maxv, maxv, DecMode::Both);
    let (mut now, mut dt) = (0i64, 0i64);
    let axis_no = if is_dec { 1000 } else { 0 };
    // the max index is in the name: output-limit-ra-N
    let max_idx: i64 = name.rsplit('-').next().unwrap().parse().unwrap();
    for l in it {
        if let Some(h) = l.strip_prefix("# canPulse ") {
            let h = format!("canPulse {h}");
            let can: i32 = words(&h, "canPulse").unwrap().parse().unwrap();
            let defer: i32 = words(&h, "defer").unwrap().parse().unwrap();
            dt = words(&h, "dt").unwrap().parse().unwrap();
            now = 4_000_000_000 + 100_000 * (axis_no + max_idx * 100 + cfg_idx);
            cfg_idx += 1;
            stage = OutputStage::new(maxv, maxv, DecMode::Both);
            stage.set_mutant(mutant);
            stage.can_pulse_guide = can != 0;
            stage.now_s = now;
            if defer != 0 {
                stage.defer_limit_alert();
            }
        } else if !l.starts_with('#') && !l.is_empty() {
            now += dt;
            stage.now_s = now;
            let f: Vec<&str> = l.splitn(10, ',').collect(); // the alert texts hold commas
            let dir = dir_of(f[1]);
            let want: i32 = f[2].parse().unwrap();
            let mut calls = vec![];
            let (res, m) = stage.move_axis(dir, want, MoveOptions::GUIDE_STEP, &mut |d, ms| {
                calls.push((d, ms));
                MoveResult::Ok
            });
            let ((rc, rd), (dc, dd)) = stage.limit_counts();
            let (cnt, ld) = if is_dec { (dc, dd) } else { (rc, rd) };
            let mine_alerts: Vec<_> = m.alert.iter().map(mine_kind).collect();
            let got = format!("{},{},{},{},{}", m.duration_ms, m.limited as i32, res as i32, cnt, ld.char());
            let wantrow = format!("{},{},{},{},{}", f[3], f[4], f[5], f[6], f[7]);
            if got != wantrow || calls_str(&calls) != f[8] || mine_alerts != alert_kinds(f[9]) {
                bad.push(format!("{name} config {} (canPulse {}, dt {dt}) row {}: {got} {} {mine_alerts:?} wanted {wantrow} {} {:?}", cfg_idx - 1, stage.can_pulse_guide, f[0], calls_str(&calls), f[8], alert_kinds(f[9])));
            }
        }
    }
    bad
}

/// `output-transform-*`.
fn check_transform(name: &str, text: &str) -> Vec<String> {
    let mut bad = vec![];
    let mut it = text.lines();
    let head = it.next().unwrap();
    let f = |k: &str| words(head, k).unwrap().parse::<f64>().unwrap();
    let cal = MountCal { x_angle: f("xAngle"), y_angle: f("yAngle"), x_rate: 1.0, y_rate: 1.0 };
    if (cal.y_angle_error() - f("yAngleError")).abs() > 1e-9 {
        bad.push(format!("{name}: y angle error {} wanted {}", cal.y_angle_error(), f("yAngleError")));
    }
    for l in it {
        let c: Vec<&str> = l.split(',').collect();
        if c[0] == "invalid" {
            if cal.camera_to_mount((f64::NAN, f64::NAN)).is_some() {
                bad.push(format!("{name}: an invalid point must be refused"));
            }
            continue;
        }
        let (x, y): (f64, f64) = (c[1].parse().unwrap(), c[2].parse().unwrap());
        let m = cal.camera_to_mount((x, y));
        match (m, c[3]) {
            (Some((mx, my)), "0") => {
                if !(near(c[4], mx, 1.5e-9) && near(c[5], my, 1.5e-9)) {
                    bad.push(format!("{name} point {}: ({mx}, {my}) wanted ({}, {})", c[0], c[4], c[5]));
                }
            }
            (None, "1") => {}
            (m, e) => bad.push(format!("{name} point {}: {m:?} wanted error {e}", c[0])),
        }
    }
    bad
}

/// Every output vector through the port; the lines that differ. `mutant` plants a bug in the stage and the algorithms.
pub fn check_output_vectors(files: &BTreeMap<String, String>, sets: &BTreeMap<String, Vec<String>>, mutant: Option<Mutant>) -> Vec<String> {
    let mut bad = vec![];
    for (name, text) in files {
        if name.starts_with("output-transform-") {
            bad.extend(check_transform(name, text));
        } else if name.starts_with("output-move-") {
            bad.extend(check_move(name, text, sets, mutant));
        } else if name == "output-rounding" {
            bad.extend(check_rounding(text, mutant));
        } else if name.starts_with("output-limit-") {
            bad.extend(check_limit(name, text, mutant));
        }
    }
    bad
}
