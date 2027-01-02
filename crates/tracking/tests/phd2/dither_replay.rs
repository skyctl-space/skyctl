//! Stage 6.1: the spiral dither and the lock reflections through the ported `skyctl_tracking::phd2::dither`, against PHD2's vectors.
//! SkyCtl's own code; included by `phd2_golden.rs` (`#[path]`).
//!
//! * `misc-spiral-*`: the first 200 steps, RA only and both axes, bit for bit.
//! * `output-lockreflect-*`: `Guider::MoveLockPosition` near the frame edges, 200 vectors of 20 lock moves (4000 moves, far more than
//!   the 40 edge vectors of the acceptance), tolerance 1.5e-9 (the text has 9 decimals): the reflection's choice, the new lock, its validity, the
//!   distances and the fast re-centre state.

use skyctl_tracking::phd2::dither::{move_lock_position, DitherSpiral, LockFrame, LockMoveError};
use skyctl_tracking::phd2::output::MountCal;
use std::collections::BTreeMap;

fn near(a: &str, b: f64) -> bool {
    a.parse::<f64>().map(|x| (x - b).abs() <= 1.5e-9).unwrap_or(false)
}

/// The spiral against a vector's text: the lines that differ.
pub fn check_spiral(text: &str, ra_only: bool) -> Vec<String> {
    let mut s = DitherSpiral::new();
    let mut bad = vec![];
    for (i, l) in text.lines().filter(|l| !l.starts_with('#')).enumerate() {
        let (a, d) = s.get_dither(1.5, ra_only);
        let got = format!("{},{}", crate::g17(a), crate::g17(d));
        if got != l {
            bad.push(format!("spiral step {i}: {got} wanted {l}"));
        }
    }
    bad
}

/// Every lock-reflection vector through the port; the lines that differ.
pub fn check_lock_vectors(files: &BTreeMap<String, String>) -> Vec<String> {
    let mut bad = vec![];
    for (name, text) in files.iter().filter(|(k, _)| k.starts_with("output-lockreflect-")) {
        let mut it = text.lines();
        let head: Vec<&str> = it.next().unwrap().split_whitespace().collect();
        let at = |k: &str| head.iter().position(|x| *x == k).map(|i| head[i + 1]).unwrap();
        let (w, h) = at("frame").split_once('x').map(|(w, h)| (w.parse::<usize>().unwrap(), h.parse::<usize>().unwrap())).unwrap();
        let frame = LockFrame { width: w, height: h, search_region: at("search").parse().unwrap() };
        let fast = at("fast") == "1";
        let cal = MountCal { x_angle: at("xAngle").parse().unwrap(), y_angle: at("yAngle").parse().unwrap(), x_rate: 1.0, y_rate: 1.0 };
        let mut n = 0;
        for l in it {
            let f: Vec<&str> = l.split(',').collect();
            if f[0] == "uncalibrated" || f[0] == "invalid" {
                if f[0] == "invalid" && move_lock_position((1.0, 1.0), (f64::NAN, f64::NAN), &cal, &frame, fast) != Err(LockMoveError::InvalidDelta) {
                    bad.push(format!("{name}: an invalid delta must be refused"));
                }
                continue;
            }
            n += 1;
            let p = |i: usize| f[i].parse::<f64>().unwrap();
            let r = move_lock_position((p(1), p(2)), (p(3), p(4)), &cal, &frame, fast);
            let err = f[5] == "1";
            // The harness's `SetLockPosition` only stores the point (it has no image); PHD2's refuses a point outside the image, which is what the
            // port does, so a row where the harness stored one outside is an error here.
            let outside = !(p(6) >= 0.0 && p(6) < w as f64 && p(7) >= 0.0 && p(7) < h as f64);
            let err = err || outside;
            match r {
                Err(_) if err => {}
                Ok(m) if !err => {
                    let mut why = vec![];
                    if !(near(f[6], m.lock.0) && near(f[7], m.lock.1)) {
                        why.push(format!("lock {:?} wanted ({}, {})", m.lock, f[6], f[7]));
                    }
                    if (f[8] == "1") != m.valid {
                        why.push(format!("valid {} wanted {}", m.valid, f[8]));
                    }
                    // PHD2 adds the distances to an average that is 0 here
                    if !(near(f[9], m.distance) && near(f[10], m.ra_distance)) {
                        why.push(format!("distances {} {} wanted {} {}", m.distance, m.ra_distance, f[9], f[10]));
                    }
                    match (fast && m.recenter.is_some(), f.len() > 11, m.recenter) {
                        (true, true, Some(r)) => {
                            if f[11] != r.dir.0.to_string() || f[12] != r.dir.1.to_string() || !(near(f[13], r.step.0) && near(f[14], r.step.1)) {
                                why.push(format!("recentre {r:?} wanted {}", f[11..].join(",")));
                            }
                        }
                        (false, false, _) => {}
                        (a, b, _) => why.push(format!("recentre present {a}, wanted {b}")),
                    }
                    if !why.is_empty() {
                        bad.push(format!("{name} move {}: {}", f[0], why.join("; ")));
                    }
                }
                other => bad.push(format!("{name} move {}: {other:?} wanted error {err}", f[0])),
            }
        }
        if n != 20 {
            bad.push(format!("{name}: {n} moves, wanted 20"));
        }
    }
    bad
}
