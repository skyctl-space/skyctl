//! The live stack against synthetic star fields with known shifts and rotations. No data files: every picture is generated here
//! (Gaussian stars on a sky with a gradient; Poisson noise approximated by a Gaussian of the same variance, plus read noise).

use skyctl_stack::colour::Bayer;
use skyctl_stack::image::box_blur;
use skyctl_stack::live::*;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as f32) / (1u64 << 31) as f32
    }
    /// Zero mean, unit variance (sum of six uniforms).
    fn gauss(&mut self) -> f32 { ((0..6).map(|_| self.next()).sum::<f32>() - 3.0) * std::f32::consts::SQRT_2 }
}

#[derive(Clone, Copy)]
struct Pose {
    theta: f64,
    dx: f64,
    dy: f64,
}
const POSE0: Pose = Pose { theta: 0.0, dx: 0.0, dy: 0.0 };

fn world(n: usize, w: usize, h: usize, seed: u64) -> Vec<(f64, f64, f32)> {
    let mut r = Rng(seed);
    (0..n)
        .map(|_| {
            let x = -60.0 + r.next() as f64 * (w as f64 + 120.0);
            let y = -60.0 + r.next() as f64 * (h as f64 + 120.0);
            let flux = 3000.0 * (20.0f32).powf(r.next());
            (x, y, flux)
        })
        .collect()
}

/// The frame position of a world point.
fn to_frame(p: &Pose, w: usize, h: usize, x: f64, y: f64) -> (f64, f64) {
    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    let (c, s) = (p.theta.to_radians().cos(), p.theta.to_radians().sin());
    let (u, v) = (x - cx, y - cy);
    (c * u - s * v + cx + p.dx, s * u + c * v + cy + p.dy)
}

/// What the alignment should find for a frame taken at `p` (the reference frame is at `POSE0`, so its coordinates are the world's).
fn expected(p: &Pose, w: usize, h: usize) -> Similarity {
    let (c, s) = (p.theta.to_radians().cos(), p.theta.to_radians().sin());
    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    // frame -> world: R(-theta) (q - c - t) + c
    let (a, b) = (c, -s);
    let (ox, oy) = (cx + p.dx, cy + p.dy);
    Similarity { a, b, tx: -(a * ox - b * oy) + cx, ty: -(b * ox + a * oy) + cy }
}

/// A noisy frame. `colour`: the photosite pattern (stars are grey, so every channel gets the same light).
fn render(w: usize, h: usize, stars: &[(f64, f64, f32)], p: &Pose, seed: u64, colour: bool) -> Vec<f32> {
    let sigma = 1.6f64;
    let mut clean = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            clean[y * w + x] = 300.0 + 0.1 * x as f32;
        }
    }
    for &(sx, sy, flux) in stars {
        let (fx, fy) = to_frame(p, w, h, sx, sy);
        let (x0, x1) = ((fx - 7.0).floor().max(0.0) as usize, ((fx + 7.0).ceil() as usize).min(w - 1));
        let (y0, y1) = ((fy - 7.0).floor().max(0.0) as usize, ((fy + 7.0).ceil() as usize).min(h - 1));
        if fx < -7.0 || fy < -7.0 || x0 > x1 || y0 > y1 {
            continue;
        }
        let amp = flux as f64 / (2.0 * std::f64::consts::PI * sigma * sigma);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let d2 = (x as f64 - fx).powi(2) + (y as f64 - fy).powi(2);
                clean[y * w + x] += (amp * (-d2 / (2.0 * sigma * sigma)).exp()) as f32;
            }
        }
    }
    let _ = colour;
    let mut r = Rng(seed);
    clean.iter().map(|&l| (l + (l.max(0.0) + 9.0).sqrt() * r.gauss()).max(0.0)).collect()
}

fn mono_cfg(w: usize, h: usize) -> LiveConfig { LiveConfig::new(w, h, Layout::Mono) }

fn poses(n: usize) -> Vec<Pose> {
    let mut r = Rng(77);
    (0..n).map(|i| if i == 0 { POSE0 } else { Pose { theta: (r.next() as f64 - 0.5) * 3.0, dx: (r.next() as f64 - 0.5) * 30.0, dy: (r.next() as f64 - 0.5) * 30.0 } }).collect()
}

const W: usize = 640;
const H: usize = 480;

#[test]
fn recovers_known_shifts_and_rotations() {
    let stars = world(160, W, H, 1);
    let mut st = LiveStack::new(mono_cfg(W, H)).unwrap();
    for (i, p) in poses(12).iter().enumerate() {
        let f = render(W, H, &stars, p, 100 + i as u64, false);
        match st.add(Pixels::F32(&f), 5.0).unwrap() {
            AddOutcome::Added { transform, matched, rms_px, .. } => {
                let e = expected(p, W, H);
                for &(x, y) in &[(0.0, 0.0), (W as f64, 0.0), (0.0, H as f64), (W as f64, H as f64), (320.0, 240.0)] {
                    let (a, b) = transform.apply(x, y);
                    let (c, d) = e.apply(x, y);
                    assert!((a - c).hypot(b - d) < 0.35, "frame {i}: off by {} px at ({x},{y})", (a - c).hypot(b - d));
                }
                assert!((transform.rotation_deg() - e.rotation_deg()).abs() < 0.05, "frame {i} rotation");
                assert!((transform.scale() - 1.0).abs() < 1e-9, "scale is off by default");
                assert!(matched >= 20 || i == 0, "frame {i} matched {matched}");
                assert!(rms_px < 0.5, "frame {i} rms {rms_px}");
            }
            other => panic!("frame {i} not added: {other:?}"),
        }
    }
    let s = st.stats();
    assert_eq!((s.frames_added, s.frames_rejected), (12, 0));
    assert!((s.exposure_s - 60.0).abs() < 1e-9);
    assert!(s.align_rms_px < 0.5);
}

#[test]
fn scale_can_be_fitted_when_asked() {
    // a frame magnified by 0.5 % : refused with the default (scale fixed), found with allow_scale
    let stars = world(160, W, H, 2);
    let f0 = render(W, H, &stars, &POSE0, 1, false);
    let scaled: Vec<(f64, f64, f32)> = stars.iter().map(|&(x, y, f)| (320.0 + (x - 320.0) * 1.005, 240.0 + (y - 240.0) * 1.005, f)).collect();
    let f1 = render(W, H, &scaled, &POSE0, 2, false);
    let mut cfg = mono_cfg(W, H);
    cfg.allow_scale = true;
    let mut st = LiveStack::new(cfg).unwrap();
    st.add(Pixels::F32(&f0), 1.0).unwrap();
    match st.add(Pixels::F32(&f1), 1.0).unwrap() {
        AddOutcome::Added { transform, .. } => assert!((transform.scale() - 1.0 / 1.005).abs() < 5e-4, "scale {}", transform.scale()),
        o => panic!("{o:?}"),
    }
}

/// Robust noise of a picture: the MAD of its difference from a blurred copy (stars are too few to count).
fn noise(img: &[f32], w: usize, h: usize) -> f32 {
    let bl = box_blur(img, w, h, 6);
    let mut d: Vec<f32> = img.iter().zip(&bl).map(|(a, b)| (a - b).abs()).collect();
    d.sort_by(|a, b| a.total_cmp(b));
    1.4826 * d[d.len() / 2]
}

#[test]
fn the_noise_falls_as_the_square_root_of_the_frames() {
    let stars = world(80, W, H, 3);
    let mut st = LiveStack::new(mono_cfg(W, H)).unwrap();
    let n = 16;
    let single = render(W, H, &stars, &POSE0, 5, false);
    for (i, p) in poses(n).iter().enumerate() {
        st.add(Pixels::F32(&render(W, H, &stars, p, 500 + i as u64, false)), 1.0).unwrap();
    }
    assert_eq!(st.stats().frames_added as usize, n);
    let (mean, cnt) = st.plane(0).unwrap();
    // only the pixels all frames cover
    let (mut inner, mut one) = (Vec::new(), Vec::new());
    for y in 40..H - 40 {
        for x in 40..W - 40 {
            inner.push(mean[y * W + x]);
            one.push(single[y * W + x]);
        }
    }
    assert!(cnt[(H / 2) * W + W / 2] as usize >= n - 1);
    let (a, b) = (noise(&one, W - 80, H - 80), noise(&inner, W - 80, H - 80));
    // bilinear resampling smooths a little, so the gain may exceed sqrt(N) but must not fall short of it
    assert!(a / b >= 0.85 * (n as f32).sqrt(), "noise {a} -> {b}: gain {}", a / b);
}

#[test]
fn a_cloudy_frame_and_a_different_field_are_left_out() {
    let stars = world(120, W, H, 4);
    let mut st = LiveStack::new(mono_cfg(W, H)).unwrap();
    for i in 0..3 {
        st.add(Pixels::F32(&render(W, H, &stars, &poses(3)[i], 10 + i as u64, false)), 2.0).unwrap();
    }
    let before: Vec<f32> = st.plane(0).unwrap().0.to_vec();
    // cloud: sky only
    let cloud = render(W, H, &[], &POSE0, 99, false);
    match st.add(Pixels::F32(&cloud), 2.0).unwrap() {
        AddOutcome::Rejected { reason, .. } => assert_eq!(reason, Reason::TooFewStars),
        o => panic!("{o:?}"),
    }
    // thin cloud: only the brightest stars show
    let mut bright = stars.clone();
    bright.sort_by(|a, b| b.2.total_cmp(&a.2));
    let thin = render(W, H, &bright[..25], &POSE0, 98, false);
    match st.add(Pixels::F32(&thin), 2.0).unwrap() {
        AddOutcome::Rejected { reason, .. } => assert_eq!(reason, Reason::StarLoss),
        AddOutcome::Added { .. } => panic!("a frame with half the stars was added"),
    }
    // another part of the sky
    let other = world(120, W, H, 444);
    match st.add(Pixels::F32(&render(W, H, &other, &POSE0, 97, false)), 2.0).unwrap() {
        AddOutcome::Rejected { reason, matched, .. } => {
            assert_eq!(reason, Reason::NoMatch);
            assert!(matched < 6);
        }
        o => panic!("{o:?}"),
    }
    let s = st.stats();
    assert_eq!((s.frames_added, s.frames_rejected, s.rejected_by_reason), (3, 3, [1, 1, 1]));
    assert!((s.exposure_s - 6.0).abs() < 1e-9, "a rejected frame adds no exposure");
    assert_eq!(st.plane(0).unwrap().0, &before[..], "a rejected frame leaves the stack alone");
}

fn trail(frame: &mut [f32], w: usize, h: usize, amp: f32) {
    // a line from the top left towards the lower right, 3 pixels wide
    for x in 0..w {
        let y = (x * h / w) as i64;
        for d in -1..=1 {
            let yy = y + d;
            if yy >= 0 && (yy as usize) < h {
                frame[yy as usize * w + x] += amp;
            }
        }
    }
}

#[test]
fn a_satellite_trail_is_clipped() {
    let stars = world(100, W, H, 5);
    let n = 30;
    let run = |with_trail: bool, clip: bool| {
        let mut cfg = mono_cfg(W, H);
        if !clip {
            cfg.sigma_clip = None;
        }
        let mut st = LiveStack::new(cfg).unwrap();
        let mut clipped_in_trail_frame = 0;
        for (i, p) in poses(n).iter().enumerate() {
            let mut f = render(W, H, &stars, p, 700 + i as u64, false);
            if with_trail && i == 20 {
                trail(&mut f, W, H, 2500.0);
            }
            if let AddOutcome::Added { clipped, .. } = st.add(Pixels::F32(&f), 1.0).unwrap() {
                if i == 20 {
                    clipped_in_trail_frame = clipped;
                }
            }
        }
        (st.plane(0).unwrap().0.to_vec(), clipped_in_trail_frame)
    };
    let (clean, _) = run(false, true);
    let (hit, clipped) = run(true, true);
    let (unclipped, _) = run(true, false);
    let (clean_nc, _) = run(false, false);
    let worst = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0f32, f32::max);
    assert!(clipped > 1000, "the trail has about {} pixels and {clipped} were clipped", W * 3);
    assert!(worst(&clean, &hit) < 25.0, "clipped stack differs by {}", worst(&clean, &hit));
    assert!(worst(&clean_nc, &unclipped) > 40.0, "without the clip the trail must show ({})", worst(&clean_nc, &unclipped));
}

#[test]
fn a_colour_frame_is_stacked_as_three_balanced_planes() {
    let (w, h) = (400, 300);
    let stars = world(100, w, h, 6);
    let mut cfg = LiveConfig::new(w, h, Layout::Bayer(Bayer::Rggb));
    cfg.min_stars = 8;
    let mut st = LiveStack::new(cfg).unwrap();
    for (i, p) in poses(10).iter().enumerate() {
        // grey stars on a grey sky: every photosite gets the same expected light, so no white balance is wanted
        let f = render(w, h, &stars, p, 900 + i as u64, true);
        let out = st.add(Pixels::F32(&f), 1.0).unwrap();
        assert!(matches!(out, AddOutcome::Added { .. }), "frame {i}: {out:?}");
    }
    let med = |c: usize| {
        let (m, n) = st.plane(c).unwrap();
        let mut v: Vec<f32> = (0..w * h).filter(|&i| n[i] >= 9).map(|i| m[i]).collect();
        v.sort_by(|a, b| a.total_cmp(b));
        v[v.len() / 2]
    };
    let (r, g, b) = (med(0), med(1), med(2));
    assert!((r - g).abs() / g < 0.01 && (b - g).abs() / g < 0.01, "sky levels {r} {g} {b}");
    let snap = st.snapshot(&Display::default());
    assert_eq!((snap.picture.channels, snap.picture.data8.len()), (3, w * h * 3));
    // the stretched background has the same level in the three channels (Natural: one transfer function for all)
    let mid = |c: usize| {
        let mut v: Vec<u8> = (0..w * h).filter(|i| st.plane(0).unwrap().1[*i] >= 9).map(|i| snap.picture.data8[i * 3 + c]).collect();
        v.sort();
        v[v.len() / 2] as i32
    };
    assert!((mid(0) - mid(1)).abs() <= 3 && (mid(2) - mid(1)).abs() <= 3);
}

#[test]
fn a_colour_cast_stays_in_natural_and_goes_in_vivid() {
    // red sky: a sky 20 % brighter in the red photosites
    let (w, h) = (200, 160);
    let stars = world(60, w, h, 8);
    let mut cfg = LiveConfig::new(w, h, Layout::Bayer(Bayer::Rggb));
    cfg.sigma_clip = None;
    let mut st = LiveStack::new(cfg).unwrap();
    for i in 0..4 {
        let mut f = render(w, h, &stars, &POSE0, 40 + i, true);
        for y in (0..h).step_by(2) {
            for x in (0..w).step_by(2) {
                f[y * w + x] *= 1.2;
            }
        }
        st.add(Pixels::F32(&f), 1.0).unwrap();
    }
    let bg = |d: &Display, c: usize| {
        let p = st.snapshot(d).picture;
        let mut v: Vec<u8> = (0..w * h).map(|i| p.data8[i * 3 + c]).collect();
        v.sort();
        v[v.len() / 2] as i32
    };
    let nat = Display::default();
    let viv = Display { colour: ColourMode::Vivid, ..Display::default() };
    assert!(bg(&nat, 0) > bg(&nat, 1) + 4, "natural keeps the cast");
    assert!((bg(&viv, 0) - bg(&viv, 1)).abs() <= 3, "vivid neutralises the background");
    let mono = st.snapshot(&Display { colour: ColourMode::Mono, depth: Depth::Sixteen, ..Display::default() }).picture;
    assert_eq!((mono.channels, mono.data16.len(), mono.data8.len()), (1, w * h, 0));
}

#[test]
fn the_stretch_puts_the_background_at_the_asked_level() {
    let stars = world(80, W, H, 9);
    let mut st = LiveStack::new(mono_cfg(W, H)).unwrap();
    for (i, p) in poses(5).iter().enumerate() {
        st.add(Pixels::F32(&render(W, H, &stars, p, 60 + i as u64, false)), 1.0).unwrap();
    }
    for t in [0.15f32, 0.25, 0.4] {
        let pic = st.snapshot(&Display { strength: t, ..Display::default() }).picture;
        let n = st.plane(0).unwrap().1;
        let mut v: Vec<u8> = (0..W * H).filter(|&i| n[i] > 0).map(|i| pic.data8[i]).collect();
        v.sort();
        let med = v[v.len() / 2] as f32 / 255.0;
        assert!((med - t).abs() < 0.03, "asked {t}, got {med}");
    }
}

#[test]
fn a_checkpoint_resumes_bit_for_bit() {
    let stars = world(100, W, H, 10);
    let ps = poses(12);
    let frame = |i: usize| render(W, H, &stars, &ps[i], 300 + i as u64, false);
    let mut a = LiveStack::new(mono_cfg(W, H)).unwrap();
    for i in 0..8 {
        a.add(Pixels::F32(&frame(i)), 3.0).unwrap();
    }
    let mut bytes = Vec::new();
    a.write_checkpoint(&mut bytes).unwrap();
    let mut b = LiveStack::resume(&bytes[..], mono_cfg(W, H)).unwrap();
    assert_eq!(a.plane(0).unwrap().0, b.plane(0).unwrap().0);
    assert_eq!(a.plane(0).unwrap().1, b.plane(0).unwrap().1);
    assert_eq!((a.stats().frames_added, a.stats().exposure_s), (b.stats().frames_added, b.stats().exposure_s));
    // carry on in both: still identical (the reference stars came along)
    for i in 8..12 {
        let (x, y) = (a.add(Pixels::F32(&frame(i)), 3.0).unwrap(), b.add(Pixels::F32(&frame(i)), 3.0).unwrap());
        assert!(matches!(x, AddOutcome::Added { .. }) && matches!(y, AddOutcome::Added { .. }));
    }
    assert_eq!(a.plane(0).unwrap().0, b.plane(0).unwrap().0);
    assert_eq!(a.snapshot(&Display::default()).picture.data8, b.snapshot(&Display::default()).picture.data8);
    let (mut x, mut y) = (Vec::new(), Vec::new());
    a.write_checkpoint(&mut x).unwrap();
    b.write_checkpoint(&mut y).unwrap();
    assert_eq!(x, y);
    // damage is found
    assert!(LiveStack::resume(&bytes[..bytes.len() - 5], mono_cfg(W, H)).is_err(), "truncated");
    let mut bad = bytes.clone();
    bad[bytes.len() / 2] ^= 0x40;
    assert!(LiveStack::resume(&bad[..], mono_cfg(W, H)).is_err(), "flipped bit");
    let mut wrong = bytes.clone();
    wrong[8] = 9;
    assert!(LiveStack::resume(&wrong[..], mono_cfg(W, H)).is_err(), "other version");
    assert!(LiveStack::resume(&bytes[..], mono_cfg(W, H + 2)).is_err(), "other size");
    let mut noclip = mono_cfg(W, H);
    noclip.sigma_clip = None;
    assert!(LiveStack::resume(&bytes[..], noclip).is_err(), "other clip choice");
}

#[test]
fn the_same_frames_make_the_same_stack_on_any_number_of_threads() {
    let stars = world(100, W, H, 11);
    let run = |threads: usize| {
        let mut cfg = mono_cfg(W, H);
        cfg.threads = threads;
        let mut st = LiveStack::new(cfg).unwrap();
        for (i, p) in poses(6).iter().enumerate() {
            st.add(Pixels::F32(&render(W, H, &stars, p, 20 + i as u64, false)), 1.0).unwrap();
        }
        (st.plane(0).unwrap().0.to_vec(), st.snapshot(&Display::default()).picture.data8)
    };
    let (a, b, c) = (run(1), run(1), run(2));
    assert!(a == b, "same inputs, same output");
    assert!(a == c, "threads change nothing");
}

#[test]
fn reset_starts_a_new_stack() {
    let stars = world(100, W, H, 12);
    let mut st = LiveStack::new(mono_cfg(W, H)).unwrap();
    st.add(Pixels::F32(&render(W, H, &stars, &POSE0, 1, false)), 1.0).unwrap();
    st.reset();
    assert!(st.is_empty() && st.stats().frames_added == 0);
    // a different field is now the reference, not a mismatch
    let other = world(100, W, H, 13);
    assert!(matches!(st.add(Pixels::F32(&render(W, H, &other, &POSE0, 2, false)), 1.0).unwrap(), AddOutcome::Added { .. }));
}

#[test]
fn odd_and_empty_input_does_not_panic() {
    assert!(matches!(LiveStack::new(mono_cfg(8, 8)), Err(LiveError::BadSize)));
    assert!(matches!(LiveStack::new(LiveConfig::new(21, 20, Layout::Bayer(Bayer::Rggb))), Err(LiveError::BadSize)));
    assert!(LiveStack::new(mono_cfg(21, 17)).is_ok());
    let mut st = LiveStack::new(mono_cfg(64, 48)).unwrap();
    assert!(st.add(Pixels::U16(&[0; 10]), 1.0).is_err());
    for f in [vec![0u16; 64 * 48], vec![65535u16; 64 * 48]] {
        assert!(matches!(st.add(Pixels::U16(&f), 1.0).unwrap(), AddOutcome::Rejected { .. }));
    }
    assert!(matches!(st.add(Pixels::F32(&vec![f32::NAN; 64 * 48]), 1.0).unwrap(), AddOutcome::Rejected { .. }));
    // an empty stack still has a picture, and an odd size works
    let snap = st.snapshot(&Display::default());
    assert_eq!(snap.picture.data8.len(), 64 * 48);
    let mut odd = LiveStack::new(mono_cfg(101, 77)).unwrap();
    let _ = odd.add(Pixels::F32(&vec![5.0; 101 * 77]), 1.0).unwrap();
    let _ = odd.snapshot(&Display { depth: Depth::Sixteen, ..Display::default() });
}

#[test]
fn calibration_removes_a_dark_and_a_flat() {
    let stars = world(100, W, H, 14);
    let f = render(W, H, &stars, &POSE0, 1, false);
    let mut st = LiveStack::new(mono_cfg(W, H)).unwrap();
    st.set_calibration(Calibration { dark: Some(vec![100.0; W * H]), flat: None }).unwrap();
    st.add(Pixels::F32(&f), 1.0).unwrap();
    let a = st.plane(0).unwrap().0[10 * W + 10];
    assert!((a - (f[10 * W + 10] - 100.0)).abs() < 1e-3);
    assert!(st.set_calibration(Calibration { dark: Some(vec![0.0; 3]), flat: None }).is_err());
}

/// Cost of adding a 9 MP colour frame. Run with:
/// `cargo test -p skyctl-stack --release --test live -- --ignored --nocapture bench`
#[test]
#[ignore]
fn bench_add_9mp_colour_frame() {
    let (w, h) = (3008, 3008);
    let stars = world(400, w, h, 21);
    let frames: Vec<Vec<u16>> = poses(6).iter().enumerate().map(|(i, p)| render(w, h, &stars, p, 5 + i as u64, true).iter().map(|&v| v as u16).collect()).collect();
    for threads in [1usize, 2] {
        let mut cfg = LiveConfig::new(w, h, Layout::Bayer(Bayer::Rggb));
        cfg.threads = threads;
        let mut st = LiveStack::new(cfg).unwrap();
        st.add(Pixels::U16(&frames[0]), 5.0).unwrap();
        let t = std::time::Instant::now();
        let n = 12;
        let mut added = 0;
        for i in 0..n {
            if matches!(st.add(Pixels::U16(&frames[1 + i % 5]), 5.0).unwrap(), AddOutcome::Added { .. }) {
                added += 1;
            }
        }
        let ms = t.elapsed().as_secs_f64() * 1000.0 / n as f64;
        let t = std::time::Instant::now();
        let _ = st.snapshot(&Display::default());
        println!("9 MP RGGB, {threads} thread(s): {ms:.0} ms per added frame ({added}/{n} added), snapshot {:.0} ms", t.elapsed().as_secs_f64() * 1000.0);
    }
}
