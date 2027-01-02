//! PHD2 parity, stage 7 (docs/project/phd2-parity-plan-2027-01-01.md): the guider reading only a box around the star, on the image world
//! (`SimGuideCamera` at PHD2's simulator defaults, pulses that take effect over their length, the tracker and the guider as they are).
//!
//! The camera here is a crop of the simulated frame, as a driver's region of interest is, read where the planner says and aligned to a driver's
//! limits. The engine's own tests (`engine/tests/guide_subframe_tests.rs`) play the same rule through the camera thread.

use skyctl_core::{Roi, RoiLimits, Vec2};
use skyctl_tracking::phd2::subframe::{Decision, Inputs, Planner, FULL_FRAME_EVERY_S};
use skyctl_tracking::simguide::{phd2_scenarios, SimGuideCamera};
use skyctl_tracking::starguide::{GuideParams, StarGuide, StarTracker, TrackParams};

const LIM: RoiLimits = RoiLimits { step_x: 2, step_y: 2, step_w: 4, step_h: 2, min_w: 64, min_h: 64 };

struct Run {
    total_rms: f64,
    bytes_per_frame: f64,
    full_frames: usize,
    box_frames: usize,
    lost_frames: usize,
}

fn crop(f: &[u16], w: usize, r: &Roi) -> Vec<u16> {
    let mut out = Vec::with_capacity((r.width * r.height) as usize);
    for y in r.y..r.y + r.height {
        out.extend_from_slice(&f[y as usize * w + r.x as usize..y as usize * w + (r.x + r.width) as usize]);
    }
    out
}

/// `subframes`: read boxes. `hide_at`: (seconds, frames) the star nearest the lock disappears at that time for that many frames.
fn run(name: &str, seed: u64, subframes: bool, measure_s: f64) -> Run {
    let sc = phd2_scenarios().into_iter().find(|s| s.name == name).unwrap();
    let cfg = sc.config(seed);
    let (w, h, scale, dec) = (cfg.width, cfg.height, cfg.scale(), cfg.dec_deg);
    let mut cam = SimGuideCamera::new(cfg);
    let cal = cam.true_calibration();
    let exp = sc.exposure_s;
    let first = cam.expose(exp);
    let mut tracker = StarTracker::lock_on(w, h, &first, TrackParams::default()).expect("a star");
    let origin = cam.offset_at(cam.time() - exp / 2.0);
    let mut guide = StarGuide::new(cal, GuideParams::default());
    let mut planner = Planner::new();
    planner.note_full_frame(cam.time());
    let mut star: Option<Vec2> = Some(tracker.lock());
    let start_s = 60.0;
    let (mut sum, mut n, mut bytes, mut frames) = (0.0, 0usize, 0u64, 0u64);
    let (mut full, mut boxed, mut lost) = (0, 0, 0);
    while cam.time() < start_s + measure_s {
        let wait = cam.pulses_end_at() - cam.time();
        if wait > 0.0 { cam.advance(wait); }
        let want = if subframes {
            planner.decide(&Inputs { wanted: true, guiding: true, star, lock: tracker.lock(), search: 12, bin: 1, sensor: (w as u32, h as u32), now_s: cam.time() }, &LIM)
        } else {
            Decision::Full(skyctl_tracking::phd2::subframe::FullReason::Off)
        };
        let f = cam.expose(exp);
        let mid = cam.time() - exp / 2.0;
        let m = match want {
            Decision::Box(r) => {
                let px = crop(&f, w, &r);
                bytes += px.len() as u64 * 2;
                boxed += 1;
                tracker.measure_box(Vec2::new(r.x as f64, r.y as f64), r.width as usize, r.height as usize, &px)
            }
            Decision::Full(_) => {
                bytes += f.len() as u64 * 2;
                full += 1;
                planner.note_full_frame(cam.time());
                tracker.measure(w, h, &f)
            }
        };
        frames += 1;
        let (ea, ed) = cal.to_axes(cam.offset_at(mid) - origin);
        if cam.time() >= start_s {
            let (ea, ed) = (ea * scale, ed * scale);
            sum += ea * ea + ed * ed;
            n += 1;
        }
        star = m.offset.map(|o| tracker.lock() + o);
        match m.offset {
            Some(o) => {
                let s = guide.step(o, dec);
                cam.queue_pulse_ra(s.ra_ms);
                cam.queue_pulse_dec(s.dec_ms);
            }
            None => lost += 1,
        }
    }
    Run { total_rms: (sum / n.max(1) as f64).sqrt(), bytes_per_frame: bytes as f64 / frames as f64, full_frames: full, box_frames: boxed, lost_frames: lost }
}

#[test]
fn total_rms_with_subframes_is_within_two_percent_of_the_whole_frame_on_three_image_world_scenarios() {
    for name in ["default", "wind", "scale-4"] {
        let (mut a, mut b) = (0.0, 0.0);
        let seeds = [1u64, 2, 3];
        let mut boxes = 0;
        for s in seeds {
            let (f, x) = (run(name, s, false, 600.0), run(name, s, true, 600.0));
            a += f.total_rms;
            b += x.total_rms;
            boxes += x.box_frames;
            assert!(x.full_frames >= 1, "{name}: the start is a whole frame");
            eprintln!("{name} seed {s}: whole frame {:.4}\" , box {:.4}\" ({} box frames, {} whole, {} lost)", f.total_rms, x.total_rms, x.box_frames, x.full_frames, x.lost_frames);
        }
        let (a, b) = (a / seeds.len() as f64, b / seeds.len() as f64);
        eprintln!("{name}: mean whole frame {a:.4}\", box {b:.4}\", ratio {:.4}", b / a);
        assert!(boxes > 200, "{name}: boxes were really read ({boxes})");
        assert!((b / a - 1.0).abs() <= 0.02, "{name}: box {b:.4} against whole frame {a:.4}");
    }
}

#[test]
fn a_box_reads_a_tenth_of_the_bytes_or_less_and_the_whole_frame_comes_every_minute() {
    let r = run("default", 1, true, 600.0);
    let whole = (320 * 240 * 2) as f64;
    eprintln!("bytes per frame {:.0} of {whole}; {} whole frames in 600 s", r.bytes_per_frame, r.full_frames);
    assert!(r.bytes_per_frame * 10.0 <= whole, "{} bytes a frame", r.bytes_per_frame);
    let expected = (600.0 / FULL_FRAME_EVERY_S) as usize;
    assert!(r.full_frames >= expected && r.full_frames <= expected + 4, "one a minute: {}", r.full_frames);
}
