//! The stacker against synthetic recordings with known shifts, blur and noise.

use skyctl_stack::align::{accumulate_shifted, Aligner};
use skyctl_stack::calib::Calibration;
use skyctl_stack::image::{bin, box_blur, valid_mask, Img};
use skyctl_stack::stack::{stack_ser, Options, Rank};

/// Small deterministic pseudo-random numbers (no dependency).
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as f32) / (1u64 << 31) as f32
    }
    fn gauss(&mut self) -> f32 { (0..6).map(|_| self.next()).sum::<f32>() - 3.0 }
}

const W: usize = 320;
const H: usize = 240;

/// A bright disc with chromospheric-looking texture (smoothed noise) and a limb.
fn scene(seed: u64) -> Vec<f32> {
    let mut r = Rng(seed);
    let noise: Vec<f32> = (0..W * H).map(|_| r.next() - 0.5).collect();
    let tex = box_blur(&box_blur(&noise, W, H, 2), W, H, 2);
    let mut v = vec![0f32; W * H];
    for y in 0..H {
        for x in 0..W {
            let d = (((x as f32 - 160.0).powi(2) + (y as f32 - 120.0).powi(2)) as f32).sqrt();
            let disc = 1.0 / (1.0 + ((d - 90.0) / 1.5).exp());
            v[y * W + x] = 20000.0 * disc * (1.0 + 6.0 * tex[y * W + x]) + 300.0;
        }
    }
    v
}

fn shifted(src: &[f32], dx: f64, dy: f64) -> Vec<f32> {
    // content displaced by (dx, dy): out(x) = src(x - d)
    let mut out = vec![0f32; W * H];
    accumulate_shifted(&mut out, src, W, H, -dx, -dy);
    out
}

fn blur(src: &[f32], r: usize) -> Vec<f32> { if r == 0 { src.to_vec() } else { box_blur(src, W, H, r) } }

#[test]
fn alignment_recovers_known_shifts() {
    let base = scene(7);
    let valid = valid_mask(&Img { w: W, h: H, d: base.clone() }, 2.0, 8);
    let al = Aligner::new(W, H, &valid, 0.7);
    let refp = al.prepare(&Img { w: W, h: H, d: base.clone() });
    for (dx, dy) in [(0.0, 0.0), (3.0, -2.0), (-4.4, 1.7), (1.25, 5.5), (-0.6, -0.4)] {
        let mut img = shifted(&base, dx, dy);
        let mut r = Rng(11);
        for v in &mut img {
            *v += 150.0 * r.gauss();
        }
        let (mx, my) = al.shift(&refp, &al.prepare(&Img { w: W, h: H, d: img }));
        assert!((mx - dx).abs() < 0.15 && (my - dy).abs() < 0.15, "shift ({dx}, {dy}) measured ({mx:.2}, {my:.2})");
    }
}

#[test]
fn aligning_with_the_measured_shift_puts_the_content_back() {
    let base = scene(3);
    let (dx, dy) = (2.5, -3.5);
    let img = shifted(&base, dx, dy);
    let valid = valid_mask(&Img { w: W, h: H, d: base.clone() }, 2.0, 8);
    let al = Aligner::new(W, H, &valid, 0.7);
    let (mx, my) = al.shift(&al.prepare(&Img { w: W, h: H, d: base.clone() }), &al.prepare(&Img { w: W, h: H, d: img.clone() }));
    let mut back = vec![0f32; W * H];
    accumulate_shifted(&mut back, &img, W, H, mx, my);
    let err = |a: &[f32]| (60..H - 60).flat_map(|y| (60..W - 60).map(move |x| (x, y))).map(|(x, y)| ((a[y * W + x] - base[y * W + x]) as f64).powi(2)).sum::<f64>();
    assert!(err(&back) < 0.05 * err(&img), "aligned error {} vs unaligned {}", err(&back), err(&img));
}

fn write_ser(path: &std::path::Path, frames: &[Vec<f32>]) {
    use skyctl_core::{Frame, PixelFormat};
    let mut w = skyctl_capture::ser::SerWriter::create(path, W as u32, H as u32, PixelFormat::Mono16, "test", "test").unwrap();
    for f in frames {
        let data: Vec<u8> = f.iter().flat_map(|&v| (v.clamp(0.0, 65535.0) as u16).to_le_bytes()).collect();
        w.write_frame(&Frame::new(W as u32, H as u32, PixelFormat::Mono16, data)).unwrap();
    }
    w.finalize().unwrap();
}

/// A synthetic burst: every frame is the scene, shifted by seeing jitter, blurred by a varying amount, with noise.
fn burst(n: usize) -> (Vec<Vec<f32>>, Vec<usize>) {
    let base = scene(5);
    let mut r = Rng(99);
    let (mut frames, mut blurs) = (Vec::new(), Vec::new());
    for i in 0..n {
        let b = if i % 4 == 0 { 0 } else if i % 4 == 1 { 1 } else { 2 };
        blurs.push(b);
        let mut f = blur(&shifted(&base, (3.0 * r.gauss() / 2.0) as f64, (3.0 * r.gauss() / 2.0) as f64), b);
        for v in &mut f {
            *v = (*v + 250.0 * r.gauss()).max(3.0);
        }
        frames.push(f);
    }
    (frames, blurs)
}

#[test]
fn the_best_frames_are_the_sharp_ones_and_stacking_beats_the_mean() {
    let dir = std::env::temp_dir().join(format!("rf-stack-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("burst.ser");
    let (frames, blurs) = burst(48);
    write_ser(&path, &frames);
    let cal = Calibration::default();
    let o = Options { keep: 0.25, threads: 2, ..Options::default() };
    let best = stack_ser(&path, &o, &cal).unwrap();
    // the kept frames are the unblurred ones
    let unblurred = best.report.kept_frames.iter().filter(|&&i| blurs[i] == 0).count();
    assert!(unblurred >= best.report.kept * 3 / 4, "only {unblurred} of {} kept frames are the sharp ones", best.report.kept);
    // the shifts were found (jitter of about 1.5 px rms per axis)
    assert!(best.report.shift_rms_px > 0.8 && best.report.shift_rms_px < 4.0, "shift rms {}", best.report.shift_rms_px);
    // better than averaging everything, and better than not aligning
    let all = stack_ser(&path, &Options { keep: 1.0, ..o.clone() }, &cal).unwrap();
    let unaligned = stack_ser(&path, &Options { align: false, ..o.clone() }, &cal).unwrap();
    let worst = stack_ser(&path, &Options { rank: Rank::Worst, ..o.clone() }, &cal).unwrap();
    assert!(best.report.signal > all.report.signal * 1.15, "best 25% {:.6} vs all {:.6}", best.report.signal, all.report.signal);
    assert!(best.report.signal > unaligned.report.signal * 1.2, "aligned {:.6} vs unaligned {:.6}", best.report.signal, unaligned.report.signal);
    assert!(best.report.signal > worst.report.signal * 1.5, "best {:.6} vs worst {:.6}", best.report.signal, worst.report.signal);
    // and the stack is a plausible image: same size, brightness of the scene
    assert_eq!((best.width, best.height), (W, H));
    let c = best.data[120 * W + 160];
    assert!(c > 1000.0 && c < 60000.0);
    let _ = bin(&best.data, W, H, 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn split_files_read_as_one_recording_and_cut_files_report_what_they_hold() {
    use skyctl_stack::ser::Ser;
    let dir = std::env::temp_dir().join(format!("rf-stack-ser-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (frames, _) = burst(6);
    write_ser(&dir.join("take.ser"), &frames[..4]);
    write_ser(&dir.join("take_part2.ser"), &frames[4..]);
    let mut s = Ser::open(&dir.join("take.ser")).unwrap();
    assert_eq!((s.width, s.height, s.frames()), (W, H, 6));
    let f5 = s.read_frame(5).unwrap();
    assert_eq!(f5[1000], frames[5][1000].clamp(0.0, 65535.0) as u16); // the sixth frame is the second of the second part
    assert!(s.read_frame(6).is_err());
    assert!(s.timestamp(0).is_some());
    // a file cut in the middle of its last frame (a pulled drive): the header may still claim every frame
    let cut = dir.join("cut.ser");
    write_ser(&cut, &frames);
    let len = std::fs::metadata(&cut).unwrap().len();
    std::fs::OpenOptions::new().write(true).open(&cut).unwrap().set_len(len - 8 * 6 - (W * H * 2 / 2) as u64).unwrap();
    let mut c = Ser::open(&cut).unwrap();
    assert_eq!(c.frames(), 5);
    assert!(c.read_frame(4).is_ok());
    assert!(c.timestamp(0).is_none()); // the trailer is gone
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn masters_are_built_from_the_raw_recordings() {
    let dir = std::env::temp_dir().join(format!("rf-stack-cal-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = Rng(5);
    let dark: Vec<Vec<f32>> = (0..8).map(|_| (0..W * H).map(|_| 200.0 + 4.0 * r.gauss()).collect()).collect();
    // a flat with vignetting, on top of the same dark level
    let vig = |x: usize, y: usize| 1.0 - 0.4 * ((((x as f32 - 160.0).powi(2) + (y as f32 - 120.0).powi(2)).sqrt()) / 200.0).powi(2);
    let flat: Vec<Vec<f32>> = (0..8).map(|_| (0..W * H).map(|i| 200.0 + 30000.0 * vig(i % W, i / W) + 20.0 * r.gauss()).collect()).collect();
    write_ser(&dir.join("dark.ser"), &dark);
    write_ser(&dir.join("flat.ser"), &flat);
    let cal = Calibration::load(Some(&dir.join("dark.ser")), Some(&dir.join("flat.ser"))).unwrap();
    let d = cal.dark.as_ref().unwrap();
    assert!((d.iter().sum::<f32>() / d.len() as f32 - 200.0).abs() < 1.0); // the test frames are truncated to integers
    let f = cal.flat.as_ref().unwrap();
    assert!((f.iter().sum::<f32>() / f.len() as f32 - 1.0).abs() < 0.01, "the flat is normalised to a mean of 1");
    assert!(f[120 * W + 160] > 1.1 && f[5 * W + 5] < 0.8, "vignetting is in the flat: centre {} corner {}", f[120 * W + 160], f[5 * W + 5]);
    // a frame of a flat sky, calibrated, is flat
    let sky: Vec<u16> = (0..W * H).map(|i| (200.0 + 20000.0 * vig(i % W, i / W)) as u16).collect();
    let out = cal.apply(&sky);
    let (c, e) = (out[120 * W + 160], out[5 * W + 5]);
    assert!((c - e).abs() / c < 0.05, "centre {c} corner {e}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sigma_clipping_removes_outliers_and_brightness_changes_are_evened_out() {
    let dir = std::env::temp_dir().join(format!("rf-stack-clip-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let base = scene(5);
    let mut r = Rng(21);
    // every frame the same scene (no jitter), noise, brightness varying by +-25 %, a hot pixel in one frame
    let frames: Vec<Vec<f32>> = (0..20)
        .map(|i| {
            let g = 1.0 + 0.25 * ((i % 5) as f32 - 2.0) / 2.0;
            let mut f: Vec<f32> = base.iter().map(|v| v * g + 200.0 * r.gauss()).map(|v| v.max(3.0)).collect();
            if i == 7 {
                f[120 * W + 160] = 65000.0; // a cosmic-ray hit on the disc
            }
            f
        })
        .collect();
    let path = dir.join("b.ser");
    write_ser(&path, &frames);
    let cal = Calibration::default();
    let plain = stack_ser(&path, &Options { keep: 1.0, ..Options::default() }, &cal).unwrap();
    let clipped = stack_ser(&path, &Options { keep: 1.0, clip: 2.5, ..Options::default() }, &cal).unwrap();
    let truth = base[120 * W + 160];
    let (p, c) = (plain.data[120 * W + 160], clipped.data[120 * W + 160]);
    assert!((p - truth).abs() > 1500.0, "the hit pulls the plain mean: {p} vs {truth}");
    assert!((c - truth).abs() < 600.0, "clipping removes it: {c} vs {truth}");
    assert!(clipped.report.clipped_fraction > 0.0 && clipped.report.clipped_fraction < 0.1);
    // brightness: the stack is at the median frame's level, not dragged by the extremes
    let level = |d: &[f32]| (60..H - 60).flat_map(|y| (60..W - 60).map(move |x| d[y * W + x] as f64)).sum::<f64>() / ((H - 120) * (W - 120)) as f64;
    let ratio = level(&plain.data) / level(&base);
    assert!((ratio - 1.0).abs() < 0.04, "level ratio {ratio}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_second_alignment_pass_converges() {
    let dir = std::env::temp_dir().join(format!("rf-stack-ref-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (frames, _) = burst(40);
    let path = dir.join("b.ser");
    write_ser(&path, &frames);
    let cal = Calibration::default();
    let two = stack_ser(&path, &Options::default(), &cal).unwrap();
    let one = stack_ser(&path, &Options { refine: 0.0, ..Options::default() }, &cal).unwrap();
    assert!(two.report.refine_change_px < 1.0, "the second pass moved the frames by {} px", two.report.refine_change_px);
    assert!(two.report.signal >= one.report.signal * 0.95, "refined {} vs single pass {}", two.report.signal, one.report.signal);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `base` bent by a smooth displacement field: out(x, y) = base(x - u, y - v), with u, v of a few pixels varying across the image
/// (what seeing does: patches a few arcseconds apart move independently).
fn warped(base: &[f32], a: f32, b: f32, p: f32, q: f32, jitter: (f32, f32)) -> Vec<f32> {
    let at = |x: isize, y: isize| base[(y.clamp(0, H as isize - 1) as usize) * W + x.clamp(0, W as isize - 1) as usize];
    let mut out = vec![0f32; W * H];
    for y in 0..H {
        for x in 0..W {
            let u = jitter.0 + a * (y as f32 / 45.0 + p).sin();
            let v = jitter.1 + b * (x as f32 / 50.0 + q).sin();
            let (sx, sy) = (x as f32 - u, y as f32 - v);
            let (ix, iy) = (sx.floor(), sy.floor());
            let (fx, fy) = (sx - ix, sy - iy);
            let (ix, iy) = (ix as isize, iy as isize);
            out[y * W + x] = at(ix, iy) * (1.0 - fx) * (1.0 - fy) + at(ix + 1, iy) * fx * (1.0 - fy) + at(ix, iy + 1) * (1.0 - fx) * fy + at(ix + 1, iy + 1) * fx * fy;
        }
    }
    out
}

#[test]
fn multipoint_follows_local_distortion_that_one_shift_per_frame_cannot() {
    let dir = std::env::temp_dir().join(format!("rf-stack-mp-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let base = scene(13);
    let mut r = Rng(77);
    let frames: Vec<Vec<f32>> = (0..60)
        .map(|_| {
            let mut f = warped(&base, 2.5 * r.gauss(), 2.5 * r.gauss(), 6.0 * r.next(), 6.0 * r.next(), (r.gauss(), r.gauss()));
            for v in &mut f {
                *v = (*v + 200.0 * r.gauss()).max(3.0);
            }
            f
        })
        .collect();
    let path = dir.join("w.ser");
    write_ser(&path, &frames);
    let cal = Calibration::default();
    let small = Options { ap_half: 8, search: 10, min_structure: 0.02, keep: 0.5, register: 1.0, ..Options::default() };
    let global = stack_ser(&path, &Options { multipoint: false, ..small.clone() }, &cal).unwrap();
    let multi = stack_ser(&path, &small, &cal).unwrap();
    assert!(multi.report.aps > 4, "{} points", multi.report.aps);
    assert!(multi.report.local_shift_rms_px > 0.4, "the points moved by {} px from the global shift", multi.report.local_shift_rms_px);
    // both stacks live in the (distorted) coordinates of the reference frames, so compare them by the detail their two halves
    // share (noise and the reference's own distortion cancel), not against the true scene
    assert!(multi.report.signal > multi.report.signal_global * 1.08, "split-half detail {} vs {}", multi.report.signal, multi.report.signal_global);
    assert_eq!(global.report.aps, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn local_aligner_measures_the_displacement_at_each_point() {
    use skyctl_stack::multipoint::LocalAligner;
    let base = scene(17);
    let (a, b, p, q) = (3.0f32, -2.0f32, 1.0f32, 2.0f32);
    let img = warped(&base, a, b, p, q, (0.5, -0.5));
    let la = LocalAligner::new(16, 10);
    let mut worst = 0.0f32;
    let mut n = 0;
    for &(cx, cy) in &[(110usize, 100usize), (160, 120), (200, 90), (130, 150), (190, 140)] {
        let r = la.prepare(&base, W, H, cx as isize, cy as isize);
        let i = la.prepare(&img, W, H, cx as isize, cy as isize);
        let (dx, dy, ncc) = la.correlate(&r, &i);
        // the true displacement at this point (see `warped`): img(x) = base(x - u)
        let u = 0.5 + a * (cy as f32 / 45.0 + p).sin();
        let v = -0.5 + b * (cx as f32 / 50.0 + q).sin();
        worst = worst.max((dx - u).abs()).max((dy - v).abs());
        assert!(ncc > 0.5, "correlation {ncc} at ({cx}, {cy})");
        n += 1;
    }
    assert!(worst < 0.5, "worst error {worst} px over {n} points");
}

fn as_u16(frames: &[Vec<f32>]) -> Vec<Vec<u16>> { frames.iter().map(|f| f.iter().map(|&v| v.clamp(0.0, 65535.0) as u16).collect()).collect() }

#[cfg(unix)] // no ring on Windows yet
fn to_ring(frames: &[Vec<u16>], slots: usize) -> (skyctl_ring::Ring, std::os::fd::OwnedFd) {
    let (ring, fd) = skyctl_ring::Ring::create(skyctl_ring::Geometry { width: W as u32, height: H as u32, bits: 16, format: 0 }, slots).unwrap();
    let mut p = ring.become_producer();
    for (i, f) in frames.iter().enumerate() {
        let bytes: Vec<u8> = f.iter().flat_map(|v| v.to_le_bytes()).collect();
        p.push(&bytes, skyctl_ring::FrameMeta { ts_ns: 1_700_000_000_000_000_000 + i as u64 * 1_000_000, ..Default::default() }).unwrap();
    }
    (ring, fd)
}

#[cfg(unix)] // no ring on Windows yet
#[test]
fn a_stack_from_memory_or_from_the_ring_is_the_same_computation_as_from_the_file() {
    use skyctl_stack::source::{MemFrames, RingFrames};
    use skyctl_stack::stack::stack_frames;
    let dir = std::env::temp_dir().join(format!("rf-stack-src-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (fl, _) = burst(40);
    let frames = as_u16(&fl);
    let path = dir.join("b.ser");
    write_ser(&path, &fl);
    let cal = Calibration::default();
    let o = Options { threads: 1, ..Options::default() }; // one thread: the order of the float sums is then fixed
    let from_file = stack_ser(&path, &o, &cal).unwrap();
    let from_mem = stack_frames(&MemFrames { width: W, height: H, frames: frames.clone(), first_timestamp: None, bayer: None }, &o, &cal).unwrap();
    let (ring, _fd) = to_ring(&frames, 64);
    let consumer = ring.attach_consumer("stacker", false, false).unwrap();
    let from_ring = stack_frames(&RingFrames::new(consumer, 1, frames.len()).unwrap(), &o, &cal).unwrap();
    for (name, s) in [("memory", &from_mem), ("ring", &from_ring)] {
        assert_eq!(s.data, from_file.data, "the stack from {name} differs from the one from the file");
        assert_eq!((s.report.kept_frames.clone(), s.report.aps), (from_file.report.kept_frames.clone(), from_file.report.aps), "{name}");
        assert_eq!(s.report.signal, from_file.report.signal, "{name}");
    }
    // the ring knows when the first frame was taken; the stack carries it
    assert!(from_ring.report.first_timestamp.unwrap() > 1.6e9);
    // and the stacker shows up in the ring's consumer list while it works (advisory pin), and is gone after
    assert!(ring.consumers().iter().all(|c| c.pin_seq == 0), "the pin is released when the source is dropped");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)] // no ring on Windows yet
#[test]
fn a_ring_frame_overwritten_before_or_during_the_stack_is_an_error_and_never_a_silent_gap() {
    use skyctl_stack::source::RingFrames;
    use skyctl_stack::stack::stack_frames;
    let (fl, _) = burst(24);
    let frames = as_u16(&fl);
    // a ring too small for the burst: the first frames are already gone when the stacker starts
    let (small, _fd) = to_ring(&frames, 16);
    let c = small.attach_consumer("stacker", false, false).unwrap();
    let err = RingFrames::new(c, 1, frames.len()).err().unwrap();
    assert!(err.contains("overwritten"), "{err}");
    // a ring that held the burst at first and is then overwritten by the camera while the stacker has not finished
    let (ring, _fd2) = to_ring(&frames, 24);
    let c = ring.attach_consumer("stacker", false, false).unwrap();
    let src = RingFrames::new(c, 1, frames.len()).unwrap();
    assert!(src.intact());
    let mut p = ring.become_producer();
    let bytes: Vec<u8> = frames[0].iter().flat_map(|v| v.to_le_bytes()).collect();
    for _ in 0..6 { p.push(&bytes, Default::default()).unwrap(); } // the camera wraps over frames 1 to 6
    assert!(!src.intact());
    let e = stack_frames(&src, &Options::default(), &Calibration::default()).err().unwrap();
    assert!(e.contains("overwritten"), "the failure says why: {e}");
}

#[test]
fn a_catalog_in_the_recordings_folder_chooses_the_dark_and_a_nearest_match_is_not_applied() {
    use skyctl_stack::{calib::CalSet, session};
    let dir = std::env::temp_dir().join(format!("rf-stack-catalog-{}", std::process::id()));
    let lib = dir.join("calibration/cam/darks");
    let day = dir.join("2026-11-28/saturn_cam");
    std::fs::create_dir_all(&lib).unwrap();
    std::fs::create_dir_all(&day).unwrap();
    let mut r = Rng(5);
    let dark: Vec<Vec<f32>> = (0..4).map(|_| (0..W * H).map(|_| 300.0 + 3.0 * r.gauss()).collect()).collect();
    write_ser(&lib.join("dark_exact.ser"), &dark);
    write_ser(&lib.join("dark_off.ser"), &dark);
    let (frames, _) = burst(12);
    write_ser(&day.join("seq_a.ser"), &frames);
    write_ser(&day.join("seq_b.ser"), &frames);
    let catalog = serde_json::json!({ "version": 1, "recordings": [
        { "file": "seq_a.ser", "dark": { "file": "../../calibration/cam/darks/dark_exact.ser", "match": "exact", "differs": [] }, "flat": { "file": null, "match": "none", "differs": [] } },
        { "file": "seq_b.ser", "dark": { "file": "../../calibration/cam/darks/dark_off.ser", "match": "nearest", "differs": ["offset"] }, "flat": { "file": null, "match": "none", "differs": [] } },
    ]});
    std::fs::write(day.join("catalog.json"), catalog.to_string()).unwrap();
    let out = dir.join("stacks");
    let o = Options { keep: 0.5, threads: 2, ..Options::default() };
    let a = session::stack_one(&dir, &out, &day.join("seq_a.ser"), &o, &CalSet::default(), true).unwrap();
    assert!(a.dark_applied, "the exact dark of the catalog is applied");
    assert!(a.notes.iter().any(|n| n.contains("dark_exact.ser") && n.contains("exact")), "{:?}", a.notes);
    let b = session::stack_one(&dir, &out, &day.join("seq_b.ser"), &o, &CalSet::default(), true).unwrap();
    assert!(!b.dark_applied, "a nearest match is not applied");
    assert!(b.notes.iter().any(|n| n.contains("nearest") && n.contains("offset")), "{:?}", b.notes);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_flat_dark_makes_the_stack_flatter_than_a_flat_with_its_own_dark_current_left_in() {
    use skyctl_stack::calib::{CalSet, CatalogChoice, Settings};
    let dir = std::env::temp_dir().join(format!("rf-stack-flatdark-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = Rng(11);
    // a long flat exposure builds dark current: an amp glow in one corner and a hot column that the short imaging frames do not have
    let glow = |x: usize, y: usize| (if x < 80 && y < 60 { 4000.0 * (1.0 - (x as f32 / 80.0)) * (1.0 - (y as f32 / 60.0)) } else { 0.0 }) + if x == 200 { 2500.0 } else { 0.0 };
    let vig = |x: usize, y: usize| 1.0 - 0.4 * ((((x as f32 - 160.0).powi(2) + (y as f32 - 120.0).powi(2)).sqrt()) / 200.0).powi(2);
    let flat_dark: Vec<Vec<f32>> = (0..8).map(|_| (0..W * H).map(|i| 300.0 + glow(i % W, i / W) + 3.0 * r.gauss()).collect()).collect();
    let flat: Vec<Vec<f32>> = (0..8).map(|_| (0..W * H).map(|i| 300.0 + glow(i % W, i / W) + 20000.0 * vig(i % W, i / W) + 20.0 * r.gauss()).collect()).collect();
    let imaging_dark: Vec<Vec<f32>> = (0..8).map(|_| (0..W * H).map(|_| 300.0 + 3.0 * r.gauss()).collect()).collect();
    for (n, f) in [("flat", &flat), ("flat_dark", &flat_dark), ("dark", &imaging_dark)] {
        write_ser(&dir.join(format!("{n}.ser")), f);
    }
    // a flat sky as the imaging frames see it: the imaging offset and vignetting, no glow
    let sky: Vec<u16> = (0..W * H).map(|i| (300.0 + 15000.0 * vig(i % W, i / W)) as u16).collect();
    let flatness = |cal: &Calibration| {
        let out = cal.apply(&sky);
        let mean = out.iter().sum::<f32>() / out.len() as f32;
        (out.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / out.len() as f32).sqrt() / mean
    };
    // the vignetting itself is in the sky, so compare against what a perfect calibration leaves: a constant
    let settings = Settings { exposure_us: Some(6767.0), gain: Some(71.0), rotated180: false };
    let choice = |fd: Option<&str>| CatalogChoice { dark: Some(dir.join("dark.ser")), flat: Some(dir.join("flat.ser")), flat_dark: fd.map(|n| dir.join(n)), notes: vec![] };
    let without = CalSet::from_catalog(&choice(None), settings).unwrap();
    let with = CalSet::from_catalog(&choice(Some("flat_dark.ser")), settings).unwrap();
    let (c_without, _) = without.for_settings(settings);
    let (c_with, _) = with.for_settings(settings);
    assert!(!c_without.flat_dark_applied && c_with.flat_dark_applied);
    let (a, b) = (flatness(&c_without), flatness(&c_with));
    assert!(b < 0.02, "with the flat dark the calibrated sky is flat: {b}");
    assert!(a > 3.0 * b, "without it the glow and the hot column stay in the stack: {a} vs {b}");
    let _ = std::fs::remove_dir_all(&dir);
}

fn save_master(ser: &std::path::Path) -> std::path::PathBuf {
    use skyctl_stack::master;
    let (w, h, mean) = skyctl_stack::calib::mean_of_ser(ser).unwrap();
    let m = master::master_path(&master::stem_of(ser));
    master::write_verified(&m, w, h, &mean, &[master::int("NFRAMES", 6, "frames"), master::int("NREJECT", 0, "")]).unwrap();
    m
}

#[test]
fn a_saved_master_calibrates_exactly_like_the_frames_it_was_made_from_and_replaces_them() {
    let dir = std::env::temp_dir().join(format!("rf-stack-master-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = Rng(21);
    let dark: Vec<Vec<f32>> = (0..6).map(|_| (0..W * H).map(|_| 200.0 + 4.0 * r.gauss()).collect()).collect();
    let flat: Vec<Vec<f32>> = (0..6).map(|_| (0..W * H).map(|i| 200.0 + 20000.0 * (1.0 - 0.3 * ((i % W) as f32 / W as f32)) + 20.0 * r.gauss()).collect()).collect();
    write_ser(&dir.join("dark_a.ser"), &dark);
    write_ser(&dir.join("flat_a.ser"), &flat);
    let old = Calibration::load(Some(&dir.join("dark_a.ser")), Some(&dir.join("flat_a.ser"))).unwrap();
    let (dm, fm) = (save_master(&dir.join("dark_a.ser")), save_master(&dir.join("flat_a.ser")));
    let bits = |a: &Calibration| (a.dark.as_ref().unwrap().iter().map(|v| v.to_bits()).collect::<Vec<_>>(), a.flat.as_ref().unwrap().iter().map(|v| v.to_bits()).collect::<Vec<_>>());
    // the master FITS named directly, the raw recording with its master beside it, and the raw recording gone: all the same numbers
    let direct = Calibration::load(Some(&dm), Some(&fm)).unwrap();
    assert_eq!(bits(&direct), bits(&old), "the master holds the mean the stacker built from the frames");
    assert_eq!(bits(&Calibration::load(Some(&dir.join("dark_a.ser")), Some(&dir.join("flat_a.ser"))).unwrap()), bits(&old));
    std::fs::remove_file(dir.join("dark_a.ser")).unwrap();
    std::fs::remove_file(dir.join("flat_a.ser")).unwrap();
    assert_eq!(bits(&Calibration::load(Some(&dir.join("dark_a.ser")), Some(&dir.join("flat_a.ser"))).unwrap()), bits(&old), "a recording that was deleted is read from its master");
    // the note beside the master is the one of the entry (exposure and gain for the dark matching)
    std::fs::write(dir.join("dark_a.json"), r#"{"controls":{"exposure_us":6767.0,"gain":71.0}}"#).unwrap();
    assert_eq!(skyctl_stack::calib::Settings::from_sidecar(&dm).gain, Some(71.0));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn when_the_frames_and_the_master_are_both_there_the_master_is_used_and_a_library_of_frames_alone_still_works() {
    let dir = std::env::temp_dir().join(format!("rf-stack-both-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dark: Vec<Vec<f32>> = (0..4).map(|_| vec![300.0; W * H]).collect();
    write_ser(&dir.join("dark_both.ser"), &dark);
    write_ser(&dir.join("dark_old.ser"), &dark);
    skyctl_stack::master::write_verified(&skyctl_stack::master::master_path(&dir.join("dark_both")), W, H, &vec![310.5; W * H], &[skyctl_stack::master::int("NFRAMES", 4, "")]).unwrap();
    let both = Calibration::load(Some(&dir.join("dark_both.ser")), None).unwrap();
    assert_eq!(both.dark.unwrap()[7], 310.5, "the master wins over the frames");
    let old = Calibration::load(Some(&dir.join("dark_old.ser")), None).unwrap();
    assert_eq!(old.dark.unwrap()[7], 300.0, "frames alone are averaged as before");
    // a master that cannot be read does not lose the dark while the frames are there
    std::fs::write(dir.join("dark_old_master.fits"), b"not a fits file").unwrap();
    assert_eq!(Calibration::load(Some(&dir.join("dark_old.ser")), None).unwrap().dark.unwrap()[7], 300.0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_catalog_finds_a_dark_whose_frames_were_deleted_after_its_master_was_saved() {
    use skyctl_stack::calib::choice_from_record;
    let dir = std::env::temp_dir().join(format!("rf-stack-gone-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let lib = dir.join("calibration/cam/darks");
    std::fs::create_dir_all(&lib).unwrap();
    write_ser(&lib.join("dark_x.ser"), &[vec![5.0; W * H]]);
    let m = save_master(&lib.join("dark_x.ser"));
    std::fs::remove_file(lib.join("dark_x.ser")).unwrap();
    let rec = serde_json::json!({ "dark": { "file": "calibration/cam/darks/dark_x.ser", "match": "exact", "differs": [] }, "flat": { "file": null, "match": "none" } });
    let c = choice_from_record(&rec, &dir, "catalog.json");
    assert_eq!(c.dark, Some(m));
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- the rank test bench: dim frames in a burst, and a folder of stacks with a few poor ones ----

const SW: usize = 96;
const SH: usize = 72;

fn small_scene(seed: u64) -> Vec<f32> {
    let mut r = Rng(seed);
    let noise: Vec<f32> = (0..SW * SH).map(|_| r.next() - 0.5).collect();
    let tex = box_blur(&box_blur(&noise, SW, SH, 1), SW, SH, 1);
    (0..SW * SH)
        .map(|i| {
            let (x, y) = ((i % SW) as f32, (i / SW) as f32);
            let d = ((x - 48.0).powi(2) + (y - 36.0).powi(2)).sqrt();
            20000.0 / (1.0 + ((d - 27.0) / 1.2).exp()) * (1.0 + 7.0 * tex[i]) + 300.0
        })
        .collect()
}

fn write_small_ser(path: &std::path::Path, frames: &[Vec<f32>]) {
    use skyctl_core::{Frame, PixelFormat};
    let mut w = skyctl_capture::ser::SerWriter::create(path, SW as u32, SH as u32, PixelFormat::Mono16, "test", "test").unwrap();
    for f in frames {
        let data: Vec<u8> = f.iter().flat_map(|&v| (v.clamp(0.0, 65535.0) as u16).to_le_bytes()).collect();
        w.write_frame(&Frame::new(SW as u32, SH as u32, PixelFormat::Mono16, data)).unwrap();
    }
    w.finalize().unwrap();
}

/// 64 frames of 96x72: the scene with seeing jitter, a blur of 0, 1 or 2 pixels (every third frame each) and photon + read noise. A quarter are
/// dimmed (by 5 to 50 %, every other one also with a soft gradient across the picture, like a shadow's penumbra), spread over all three blurs.
/// Returns the frames, each one's brightness factor and its blur.
fn dim_burst() -> (Vec<Vec<f32>>, Vec<f32>, Vec<usize>) {
    let base = small_scene(5);
    let mut r = Rng(1234);
    let (mut frames, mut factors, mut blurs) = (Vec::new(), Vec::new(), Vec::new());
    for i in 0..64usize {
        let dim = i % 4 == 3;
        let g = if dim { 1.0 - (0.05 + 0.45 * (((i / 4) % 8) as f32 / 7.0)) } else { 1.0 };
        let soft_gradient = dim && (i / 4) % 2 == 0;
        let blur_r = i % 3;
        let scene = if blur_r > 0 { box_blur(&base, SW, SH, blur_r) } else { base.clone() };
        let mut f = vec![0f32; SW * SH];
        accumulate_shifted(&mut f, &scene, SW, SH, -(1.5 * r.gauss()) as f64, -(1.5 * r.gauss()) as f64);
        for (k, v) in f.iter_mut().enumerate() {
            let shade = if soft_gradient { 1.0 - 0.5 * (k % SW) as f32 / SW as f32 } else { 1.0 };
            let signal = *v * g * shade;
            *v = (signal + (signal.max(0.0)).sqrt() * 2.0 * r.gauss() + 30.0 * r.gauss()).max(3.0);
        }
        factors.push(g);
        blurs.push(blur_r);
        frames.push(f);
    }
    (frames, factors, blurs)
}

/// What this bench pins down (measured; ADR 0036 and scripts/analysis/rank_bench.py): the frame score is per unit of brightness on purpose (light
/// changes during a burst, and a dim frame is rescaled to the kept frames' median), so dimming alone neither attracts nor repels a frame;
/// what must hold is that the ranking still finds the sharp frames when a quarter of the burst is dimmed, that the stack's level is that
/// of the full-light frames, and that `kept_brightness_rel` tells how much of the kept light was the burst's best.
#[test]
fn rank_bench_the_ranking_finds_the_sharp_frames_in_a_burst_with_dim_ones() {
    let dir = std::env::temp_dir().join(format!("rf-rank-bench-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("dim.ser");
    let (frames, factors, blurs) = dim_burst();
    write_small_ser(&path, &frames);
    let o = Options { keep: 0.25, threads: 2, multipoint: false, ..Options::default() };
    let s = stack_ser(&path, &o, &Calibration::default()).unwrap();
    let kept = &s.report.kept_frames;
    assert_eq!(kept.len(), 16);
    let sharp = kept.iter().filter(|&&i| blurs[i] == 0).count();
    let dim_kept = kept.iter().filter(|&&i| factors[i] < 1.0).count();
    // the numbers a change to the ranking has to be judged by (the same table for a real recording: scripts/analysis/rank_bench.py)
    eprintln!("kept {} frames: {sharp} unblurred, {dim_kept} dimmed (16 of 64 were), kept_brightness_rel {:.3}", kept.len(), s.report.kept_brightness_rel);
    assert!(sharp >= 12, "only {sharp} of the 16 kept frames are unblurred");
    assert!(dim_kept < 8, "{dim_kept} of the 16 kept frames are dimmed ones: dimming must not attract the ranking");
    assert!(s.report.kept_brightness_rel > 0.6 && s.report.kept_brightness_rel <= 1.0 + 1e-9, "kept_brightness_rel {}", s.report.kept_brightness_rel);
    // the stack is at the level of the full-light frames, not dragged down by the dimmed ones
    let base = small_scene(5);
    let level = |d: &[f32]| (20..SH - 20).flat_map(|y| (30..SW - 30).map(move |x| d[y * SW + x] as f64)).sum::<f64>() / ((SH - 40) * (SW - 60)) as f64;
    let ratio = level(&s.data) / level(&base);
    assert!((ratio - 1.0).abs() < 0.12, "the stack's level is {ratio} of the scene's");
    // and a stack made of the worst frames is poorer by the split-half detail measure
    let worst = stack_ser(&path, &Options { rank: Rank::Worst, ..o.clone() }, &Calibration::default()).unwrap();
    assert!(s.report.signal > worst.report.signal * 1.2, "{} vs {}", s.report.signal, worst.report.signal);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rank_bench_a_burst_dark_as_a_whole_is_graded_dark_against_its_folder() {
    use skyctl_stack::measure::{grade_folder, measure_file, GradeInput};
    use skyctl_stack::output::write_fits;
    use skyctl_stack::calib::Settings;
    let dir = std::env::temp_dir().join(format!("rf-rank-folder-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let base = small_scene(5);
    let o = Options { keep: 0.25, threads: 2, multipoint: false, ..Options::default() };
    // 8 bursts: five in full light, one at 40 % (cloud), one at 8 % (nearly black), one blurred (seeing); each stacked and written as a FITS
    let mut inputs = Vec::new();
    let mut want = Vec::new();
    for (k, (g, blur_r, want_grade)) in [(1.0f32, 0usize, "good"), (0.95, 0, "good"), (1.05, 0, "good"), (1.0, 0, "good"), (0.97, 0, "good"), (0.4, 0, "dim"), (0.08, 0, "dark"), (1.0, 5, "soft")].into_iter().enumerate() {
        let mut r = Rng(900 + k as u64);
        let scene: Vec<f32> = if blur_r > 0 { box_blur(&base, SW, SH, blur_r) } else { base.clone() };
        let frames: Vec<Vec<f32>> = (0..24)
            .map(|_| {
                let mut f = vec![0f32; SW * SH];
                accumulate_shifted(&mut f, &scene, SW, SH, -(1.0 * r.gauss()) as f64, -(1.0 * r.gauss()) as f64);
                f.iter().map(|&v| (v * g + (v * g).max(0.0).sqrt() * 2.0 * r.gauss() + 30.0 * r.gauss()).max(3.0)).collect()
            })
            .collect();
        let ser = dir.join(format!("b{k}.ser"));
        write_small_ser(&ser, &frames);
        let s = stack_ser(&ser, &o, &Calibration::default()).unwrap();
        let fits = dir.join(format!("stack_b{k}.fits"));
        write_fits(&fits, &s, &ser, &o, true, Settings::default()).unwrap();
        let m = measure_file(&fits).unwrap();
        inputs.push(GradeInput { measure: m, exposure_us: Some(1000.0), gain: Some(100.0) });
        want.push(want_grade);
    }
    let g = grade_folder(&inputs);
    for (k, w) in want.iter().enumerate() {
        let got = g[k].as_ref().unwrap();
        assert_eq!(&got.grade, w, "stack {k}: {:?} from {:?}", got, inputs[k].measure);
    }
    assert!(g[6].as_ref().unwrap().quality < g[5].as_ref().unwrap().quality && g[5].as_ref().unwrap().quality < g[0].as_ref().unwrap().quality);
    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------------------------------------------ mono stays as it was (ADR 0041)

/// FNV-1a over the bit patterns of the pixels: any change to any pixel of a mono stack shows.
fn fnv(d: &[f32]) -> u64 { d.iter().fold(0xcbf29ce484222325u64, |h, v| (h ^ v.to_bits() as u64).wrapping_mul(0x100000001b3)) }

/// Digest of three configurations of the mono pipeline (multi-point, global with the second pass, global with sigma clipping), one thread
/// so the float sums have a fixed order.
fn mono_digest() -> Vec<(u64, f64, f64, usize)> {
    let dir = std::env::temp_dir().join(format!("rf-stack-golden-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("burst.ser");
    let (frames, _) = burst(40);
    write_ser(&path, &frames);
    let cal = Calibration::default();
    let base = Options { threads: 1, ..Options::default() };
    let out = [base.clone(), Options { multipoint: false, ..base.clone() }, Options { multipoint: false, clip: 2.5, keep: 0.5, ..base.clone() }]
        .iter()
        .map(|o| {
            let s = stack_ser(&path, o, &cal).unwrap();
            (fnv(&s.data), s.report.signal, s.report.shift_rms_px, s.report.kept_frames.iter().sum::<usize>())
        })
        .collect();
    let _ = std::fs::remove_dir_all(&dir);
    out
}

#[test]
fn a_mono_recording_stacks_exactly_as_before_colour_was_added() {
    let d = mono_digest();
    println!("MONO_DIGEST {d:?}");
    // The hashes are those of the code before colour stacking was added, taken on aarch64 (the Pi and a Mac: NEON kernels); another
    // architecture rounds the vectorised sums differently, so there the numbers must only agree to six digits.
    let golden: [(u64, f64, f64, usize); 3] = [
        // multi-point: updated on 2026-12-11 when the tiles were blended with windows twice the pitch wide and faded into the global stack by
        // a ramp (ADR 0036, amendment); shifts, frames kept and the two global configurations below are bit for bit what they were
        (12766106437256750129, 0.09527878458632016, 1.588427955786159, 180),
        (6632111851815484574, 0.10125467388189067, 1.722495592780548, 180),
        (7656769098928054346, 0.08467832325902802, 1.7592281637394918, 370),
    ];
    for (got, want) in d.iter().zip(golden) {
        assert_eq!(got.3, want.3, "the same frames are kept");
        #[cfg(target_arch = "aarch64")]
        assert_eq!(got.0, want.0, "the stack changed bit for bit");
        assert!((got.1 - want.1).abs() <= 1e-4 * want.1.abs().max(1e-9) && (got.2 - want.2).abs() <= 1e-4 * want.2.abs().max(1e-9), "{got:?} vs {want:?}");
    }
}

/// A burst through a moving shadow edge: every frame is the scene shifted by seeing jitter, sharp in some cells of the picture and blurred
/// in the others (different cells in every frame, as seeing is), with the left of an edge dimmed to half light; the edge is somewhere else
/// in every frame (a tree's shadow sweeping across).
fn shadow_burst(n: usize, shadow: bool) -> Vec<Vec<f32>> {
    let base = scene(21);
    let soft = blur(&base, 2);
    let mut r = Rng(5);
    (0..n)
        .map(|i| {
            let (dx, dy) = ((2.0 * r.gauss()) as f64, (2.0 * r.gauss()) as f64);
            let (sharp, dull) = (shifted(&base, dx, dy), shifted(&soft, dx, dy));
            let edge = -60.0 + 440.0 * ((i * 37 % n) as f32 / n as f32);
            let cell: Vec<bool> = (0..(W / 32 + 1) * (H / 32 + 1)).map(|_| r.next() < 0.5).collect();
            let mut f = vec![0f32; W * H];
            for y in 0..H {
                for x in 0..W {
                    let v = if cell[(y / 32) * (W / 32 + 1) + x / 32] { sharp[y * W + x] } else { dull[y * W + x] };
                    let light = if shadow { 1.0 - 0.8 / (1.0 + ((x as f32 - edge) / 45.0).exp()) } else { 1.0 };
                    f[y * W + x] = (v * light + 120.0 * r.gauss()).max(3.0);
                }
            }
            f
        })
        .collect()
}

/// The steps between tiles of one stack against another made of the same frames in even light: over the tile centres of the grid the tests
/// use (16 px from the edge, every 24 px; a 12 px block each), the ratio of the two stacks' blocks, each against the mean ratio of its
/// neighbours on both sides (its second difference along the row and the column: a smooth change of the light across the picture is not a step), the spread (95th minus 5th percentile) over the disc.
fn tile_step_spread(a: &[f32], b: &[f32]) -> f64 {
    let (a, b) = (&blur(a, 2), &blur(b, 2));
    let (nx, ny) = ((W - 32) / 24 + 1, (H - 32) / 24 + 1);
    let mut r = vec![f64::NAN; nx * ny];
    for j in 0..ny {
        for i in 0..nx {
            let (cx, cy) = (16 + 24 * i, 16 + 24 * j);
            if (((cx as f32 - 160.0).powi(2) + (cy as f32 - 120.0).powi(2)).sqrt()) > 62.0 {
                continue;
            }
            let (mut sa, mut sb) = (0.0f64, 0.0f64);
            for y in cy - 6..cy + 6 {
                for x in cx - 6..cx + 6 {
                    sa += a[y * W + x] as f64;
                    sb += b[y * W + x] as f64;
                }
            }
            r[j * nx + i] = sa / sb;
        }
    }
        let mut v = Vec::new();
    for j in 1..ny - 1 {
        for i in 1..nx - 1 {
            let at = |a: usize, b: usize| r[b * nx + a];
            for (p, q) in [(at(i - 1, j), at(i + 1, j)), (at(i, j - 1), at(i, j + 1))] {
                if !(r[j * nx + i].is_nan() || p.is_nan() || q.is_nan()) {
                    v.push(r[j * nx + i] / (0.5 * (p + q)) - 1.0);
                }
            }
        }
    }
    v.sort_by(|x, y| x.partial_cmp(y).unwrap());
    v[(v.len() - 1) * 95 / 100] - v[(v.len() - 1) * 5 / 100]
}

#[test]
fn a_shadow_edge_across_the_burst_does_not_make_a_patchwork_of_tiles() {
    let dir = std::env::temp_dir().join(format!("rf-stack-quilt-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("shadow.ser");
    write_ser(&path, &shadow_burst(80, true));
    let cal = Calibration::default();
    let o = Options { ap_half: 8, search: 10, min_structure: 0.02, keep: 0.2, register: 1.0, ..Options::default() };
    let (off, on) = (stack_ser(&path, &Options { level_match: false, ..o.clone() }, &cal).unwrap(), stack_ser(&path, &o, &cal).unwrap());
    // the same frames in even light: what the stack should look like
    write_ser(&path, &shadow_burst(80, false));
    let even = stack_ser(&path, &o, &cal).unwrap();
    assert!(on.report.aps > 20, "{} points", on.report.aps);
    let (raw, matched) = (off.report.quilt.unwrap(), on.report.quilt.unwrap());
    let (img_off, img_on) = (tile_step_spread(&off.data, &even.data), tile_step_spread(&on.data, &even.data));
    eprintln!("quilt without matching {raw:.4}, with {matched:.4}; tile steps in the picture (against the same frames in even light) {img_off:.4} without, {img_on:.4} with");
    assert!((off.report.quilt_raw.unwrap() - raw).abs() < 1e-9 && (on.report.quilt_raw.unwrap() - raw).abs() < 1e-6, "the raw quilt is the same with the matching on or off");
    // the tiles of the unmatched stack carry their own frames' light: visible steps, as the statistic says and the picture shows
    assert!(raw > 0.05, "raw quilt {raw}");
    assert!(img_off > 0.04, "tile steps without matching {img_off}");
    // matched: every tile has the light of its surroundings
    assert!(matched < 0.012 && matched < raw / 4.0, "quilt with matching {matched}");
    assert!(img_on < img_off / 2.5, "tile steps with matching {img_on} against {img_off} without");
    // and nothing else changed: the same detail (the split-half measure), the same overall level
    assert!(on.report.signal > off.report.signal * 0.97, "detail {} vs {}", on.report.signal, off.report.signal);
    let (mean_on, mean_off) = (on.data.iter().map(|&v| v as f64).sum::<f64>(), off.data.iter().map(|&v| v as f64).sum::<f64>());
    assert!((mean_on / mean_off - 1.0).abs() < 0.01, "overall level {mean_on} vs {mean_off}");
    // a burst of even light is not touched at all
    let (frames, _) = burst(40);
    write_ser(&path, &frames);
    let even_o = Options { threads: 1, ..Options::default() }; // one thread: the float sums have a fixed order
    let (a, b) = (stack_ser(&path, &Options { level_match: false, ..even_o.clone() }, &cal).unwrap(), stack_ser(&path, &even_o, &cal).unwrap());
    assert!(a.data.iter().zip(&b.data).all(|(x, y)| x.to_bits() == y.to_bits()), "an even burst stacks the same with the level matching");
    assert!(b.report.quilt.unwrap() < 0.01, "an even burst has quilt {:?}", b.report.quilt);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A burst of even light: the tiles and the global stack must hand over without a step at the outline of the gridded area and without
/// seams (ADR 0036, amendment of 2026-12-11). The measures are the stacker's own (`Report::border`, `Report::grid`).
#[test]
fn a_burst_of_even_light_has_no_step_at_the_outline_of_the_tiles_and_no_seams() {
    let dir = std::env::temp_dir().join(format!("rf-stack-border-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("even.ser");
    let (frames, _) = burst(40);
    write_ser(&path, &frames);
    let s = stack_ser(&path, &Options::default(), &Calibration::default()).unwrap();
    assert!(s.report.aps > 0);
    let (border, grid) = (s.report.border.unwrap_or(0.0), s.report.grid.unwrap_or(0.0));
    eprintln!("even light: border {border:.5}, grid {grid:.5}, patchwork {:?}", s.report.quilt);
    assert!(border < 0.015 && grid < 0.006, "border {border}, grid {grid}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The time stamps of a recording: new SkyCtl files say in the Telescope field that they are exposure starts, older ones (just "SkyCtl") do not,
/// and the stacker reads the first and the last stamp of both (a fake clock: the frames carry fixed times).
#[test]
fn the_stacker_tells_start_stamps_from_older_end_stamps() {
    use skyctl_capture::SerWriter;
    use skyctl_core::{Frame, PixelFormat};
    use skyctl_stack::source::FrameSource;
    let dir = std::env::temp_dir().join(format!("skyctl-stamps-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let write = |name: &str, telescope: &str| {
        let p = dir.join(name);
        let mut w = SerWriter::create(&p, 4, 2, PixelFormat::Mono16, "cam", telescope).unwrap();
        for i in 0..3u64 {
            let mut f = Frame::new(4, 2, PixelFormat::Mono16, vec![0; 16]);
            f.captured_at = std::time::UNIX_EPOCH + std::time::Duration::from_millis(1_800_000_000_000 + i * 500);
            w.write_frame(&f).unwrap();
        }
        w.finalize().unwrap();
        skyctl_stack::ser::Ser::open(&p).unwrap()
    };
    let new = write("new.ser", skyctl_capture::ser::TELESCOPE_START_STAMPS);
    let old = write("old.ser", "SkyCtl");
    assert!(new.stamps_are_exposure_start && !old.stamps_are_exposure_start);
    for s in [&new, &old] {
        assert_eq!(s.first_timestamp(), Some(1_800_000_000.0));
        assert_eq!(s.last_timestamp(), Some(1_800_000_001.0));
    }
    std::fs::remove_dir_all(&dir).ok();
}
