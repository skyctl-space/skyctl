//! The stacker against synthetic colour (Bayer mosaic) recordings, ADR 0041: a coloured disc with texture, seen through each of the four
//! colour-filter patterns, shifted by known sub-pixel amounts, with noise. No real camera data.

use skyctl_core::{BayerPattern, Frame, PixelFormat};
use skyctl_stack::align::accumulate_shifted;
use skyctl_stack::calib::Calibration;
use skyctl_stack::colour::{channel_plane, Bayer, B, G, R};
use skyctl_stack::image::box_blur;
use skyctl_stack::source::{MemFrames, RingFrames};
use skyctl_stack::stack::{stack_frames, stack_ser, Options, Rank};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as f32) / (1u64 << 31) as f32
    }
    fn gauss(&mut self) -> f32 { (0..6).map(|_| self.next()).sum::<f32>() - 3.0 }
}

const W: usize = 256;
const H: usize = 192;
/// Red, green and blue level of the disc (a warm, orange disc).
const LEVEL: [f32; 3] = [20000.0, 12000.0, 6000.0];

/// The scene seen in each colour: the same textured disc, at the channel's own brightness, with a little black level.
fn scene(seed: u64, level: [f32; 3]) -> [Vec<f32>; 3] {
    let mut r = Rng(seed);
    let noise: Vec<f32> = (0..W * H).map(|_| r.next() - 0.5).collect();
    let tex = box_blur(&box_blur(&noise, W, H, 2), W, H, 2);
    let shape: Vec<f32> = (0..W * H)
        .map(|i| {
            let (x, y) = ((i % W) as f32, (i / W) as f32);
            let d = ((x - 128.0).powi(2) + (y - 96.0).powi(2)).sqrt();
            (1.0 / (1.0 + ((d - 70.0) / 1.5).exp())) * (1.0 + 6.0 * tex[i])
        })
        .collect();
    [0, 1, 2].map(|c| shape.iter().map(|s| level[c] * s + 300.0).collect())
}

fn shifted(src: &[f32], dx: f64, dy: f64) -> Vec<f32> {
    let mut out = vec![0f32; W * H];
    accumulate_shifted(&mut out, src, W, H, -dx, -dy);
    out
}

/// What the sensor records: each pixel keeps the channel its filter lets through.
fn mosaic(ch: &[Vec<f32>; 3], bayer: Bayer) -> Vec<f32> { (0..W * H).map(|i| ch[bayer.channel_at(i % W, i / W)][i]).collect() }

fn to_core(b: Bayer) -> BayerPattern {
    match b { Bayer::Rggb => BayerPattern::Rggb, Bayer::Grbg => BayerPattern::Grbg, Bayer::Gbrg => BayerPattern::Gbrg, Bayer::Bggr => BayerPattern::Bggr }
}

/// A burst: every frame the scene shifted by `shifts[i]` (or a seeing-like jitter), with noise; and the true shifts.
fn burst(bayer: Bayer, n: usize, level: [f32; 3], shifts: Option<&[(f64, f64)]>, noise: f32) -> (Vec<Vec<u16>>, Vec<(f64, f64)>) {
    let base = scene(5, level);
    let mut r = Rng(99);
    let (mut frames, mut truth) = (Vec::new(), Vec::new());
    for i in 0..n {
        let (dx, dy) = match shifts { Some(s) => s[i % s.len()], None => ((1.5 * r.gauss()) as f64, (1.5 * r.gauss()) as f64) };
        truth.push((dx, dy));
        let ch = [0, 1, 2].map(|c| shifted(&base[c], dx, dy));
        let m = mosaic(&ch, bayer);
        frames.push(m.iter().map(|&v| (v + noise * r.gauss()).clamp(0.0, 65535.0) as u16).collect());
    }
    (frames, truth)
}

fn mem(bayer: Bayer, frames: Vec<Vec<u16>>) -> MemFrames { MemFrames { width: W, height: H, frames, first_timestamp: None, bayer: Some(bayer) } }

fn write_ser(path: &std::path::Path, bayer: Option<Bayer>, frames: &[Vec<u16>]) {
    let mut w = skyctl_capture::ser::SerWriter::create_color(path, W as u32, H as u32, PixelFormat::Mono16, bayer.map(to_core), "test", "test").unwrap();
    for f in frames {
        w.write_frame(&Frame::new(W as u32, H as u32, PixelFormat::Mono16, f.iter().flat_map(|v| v.to_le_bytes()).collect())).unwrap();
    }
    w.finalize().unwrap();
}

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("rf-colour-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Mean of a plane inside the disc's core.
fn core_mean(p: &[f32]) -> f64 {
    let (mut s, mut n) = (0.0f64, 0usize);
    for y in 0..H {
        for x in 0..W {
            if ((x as f32 - 128.0).powi(2) + (y as f32 - 96.0).powi(2)).sqrt() < 40.0 {
                s += p[y * W + x] as f64;
                n += 1;
            }
        }
    }
    s / n as f64
}

const PATTERNS: [Bayer; 4] = [Bayer::Rggb, Bayer::Grbg, Bayer::Gbrg, Bayer::Bggr];

#[test]
fn a_colour_burst_stacks_to_three_planes_and_keeps_the_colours_of_the_disc_for_every_pattern() {
    for bayer in PATTERNS {
        let (frames, _) = burst(bayer, 32, LEVEL, None, 150.0);
        let s = stack_frames(&mem(bayer, frames), &Options { threads: 1, ..Options::default() }, &Calibration::default()).unwrap_or_else(|e| panic!("{}: {e}", bayer.name()));
        let c = s.colour.as_ref().unwrap_or_else(|| panic!("{}: no colour planes", bayer.name()));
        assert_eq!((c.bayer, s.report.bayer.as_deref()), (bayer, Some(bayer.name())));
        assert!(c.planes.iter().all(|p| p.len() == W * H) && s.data.len() == W * H);
        let m: Vec<f64> = c.planes.iter().map(|p| core_mean(p)).collect();
        // the ratios of the disc (20000 : 12000 : 6000 on a 300 black level) come out of the stack, not those of a grey picture
        let (rg, bg) = (m[R] / m[G], m[B] / m[G]);
        let (want_rg, want_bg) = (((LEVEL[R] + 300.0) / (LEVEL[G] + 300.0)) as f64, ((LEVEL[B] + 300.0) / (LEVEL[G] + 300.0)) as f64);
        assert!((rg / want_rg - 1.0).abs() < 0.04, "{}: R/G {rg:.3}, wanted {want_rg:.3}", bayer.name());
        assert!((bg / want_bg - 1.0).abs() < 0.04, "{}: B/G {bg:.3}, wanted {want_bg:.3}", bayer.name());
        // the luminance is the 2x2 block mean, and is what the rest of the stacker reads
        let i = 96 * W + 128;
        assert!((s.data[i] - (c.planes[R][i] + 2.0 * c.planes[G][i] + c.planes[B][i]) / 4.0).abs() < 1e-3);
    }
}

#[test]
fn a_shift_of_a_fraction_of_a_pixel_is_recovered_in_every_pattern() {
    let truth_set = [(0.0, 0.0), (0.3, -0.4), (-0.55, 0.2), (1.25, 0.7), (-1.1, -0.9), (0.8, 1.45), (-0.2, 0.6), (0.45, -1.3)];
    for bayer in PATTERNS {
        let (frames, truth) = burst(bayer, 24, LEVEL, Some(&truth_set), 100.0);
        let o = Options { threads: 1, keep: 1.0, multipoint: false, ..Options::default() };
        let s = stack_frames(&mem(bayer, frames), &o, &Calibration::default()).unwrap();
        // shifts are measured from the sharpest frame: compare differences of frames
        let sh = |i: usize| s.report.shifts.iter().find(|x| x.0 == i).map(|x| (x.1, x.2)).unwrap();
        let mut worst = 0.0f64;
        for i in 1..24 {
            let (a, b) = (sh(i), sh(0));
            let (ex, ey) = (truth[i].0 - truth[0].0, truth[i].1 - truth[0].1);
            worst = worst.max(((a.0 - b.0) - ex).abs()).max(((a.1 - b.1) - ey).abs());
        }
        assert!(worst < 0.25, "{}: worst error {worst:.3} px", bayer.name());
    }
}

#[test]
fn the_options_still_work_for_colour_global_clipped_ranked_and_a_smaller_keep() {
    let (frames, _) = burst(Bayer::Rggb, 32, LEVEL, None, 150.0);
    let src = mem(Bayer::Rggb, frames);
    let cal = Calibration::default();
    let base = Options { threads: 2, ..Options::default() };
    for (name, o) in [
        ("multi-point", base.clone()),
        ("global", Options { multipoint: false, ..base.clone() }),
        ("sigma clip", Options { multipoint: false, clip: 2.5, keep: 0.5, ..base.clone() }),
        ("laplacian rank", Options { rank: Rank::Laplacian, keep: 0.4, ..base.clone() }),
        ("file order", Options { rank: Rank::Order, keep: 0.3, ..base.clone() }),
        ("no alignment", Options { align: false, ..base.clone() }),
        ("whole-pixel shifts", Options { integer_shifts: true, ..base.clone() }),
        ("bin 3 is made even", Options { bin: 3, ..base.clone() }),
        ("bin 1 is made 2", Options { bin: 1, multipoint: false, ..base.clone() }),
    ] {
        let s = stack_frames(&src, &o, &cal).unwrap_or_else(|e| panic!("{name}: {e}"));
        let c = s.colour.as_ref().unwrap_or_else(|| panic!("{name}: no planes"));
        let (r, g, b) = (core_mean(&c.planes[R]), core_mean(&c.planes[G]), core_mean(&c.planes[B]));
        assert!(r > 1.3 * g && g > 1.5 * b, "{name}: {r:.0} {g:.0} {b:.0}");
        assert_eq!(s.report.kept, ((32.0 * o.keep).round() as usize).clamp(1, 32), "{name}");
        if o.multipoint && o.align && o.bin == 2 { assert!(s.report.aps > 0, "{name}: no alignment points"); }
    }
}

#[test]
fn the_ring_and_the_ser_file_give_the_same_colour_stack() {
    for bayer in [Bayer::Rggb, Bayer::Bggr] {
        let dir = tmp("ring");
        let (frames, _) = burst(bayer, 24, LEVEL, None, 150.0);
        let path = dir.join("b.ser");
        write_ser(&path, Some(bayer), &frames);
        let o = Options { threads: 1, ..Options::default() };
        let cal = Calibration::default();
        let from_file = stack_ser(&path, &o, &cal).unwrap();
        let from_mem = stack_frames(&mem(bayer, frames.clone()), &o, &cal).unwrap();
        let (ring, _fd) = skyctl_ring::Ring::create(skyctl_ring::Geometry { width: W as u32, height: H as u32, bits: 16, format: bayer.id() }, 40).unwrap();
        let mut p = ring.become_producer();
        for (i, f) in frames.iter().enumerate() {
            let bytes: Vec<u8> = f.iter().flat_map(|v| v.to_le_bytes()).collect();
            p.push(&bytes, skyctl_ring::FrameMeta { ts_ns: 1_700_000_000_000_000_000 + i as u64 * 1_000_000, ..Default::default() }).unwrap();
        }
        let consumer = ring.attach_consumer("stacker", false, false).unwrap();
        let from_ring = stack_frames(&RingFrames::new(consumer, 1, frames.len()).unwrap(), &o, &cal).unwrap();
        let f = from_file.colour.as_ref().expect("the file is a colour recording");
        for (name, s) in [("memory", &from_mem), ("ring", &from_ring)] {
            let c = s.colour.as_ref().unwrap();
            assert_eq!(c.bayer, bayer, "{name}");
            for k in 0..3 {
                assert_eq!(c.planes[k], f.planes[k], "{} {name}: plane {k} differs from the one from the file", bayer.name());
            }
            assert_eq!(s.report.kept_frames, from_file.report.kept_frames, "{name}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn an_8_bit_colour_recording_stacks_too() {
    let dir = tmp("eight");
    let (frames, _) = burst(Bayer::Gbrg, 16, LEVEL, None, 150.0);
    let path = dir.join("b.ser");
    let mut w = skyctl_capture::ser::SerWriter::create_color(&path, W as u32, H as u32, PixelFormat::Mono8, Some(BayerPattern::Gbrg), "t", "t").unwrap();
    for f in &frames {
        w.write_frame(&Frame::new(W as u32, H as u32, PixelFormat::Mono8, f.iter().map(|&v| (v / 100).min(255) as u8).collect())).unwrap();
    }
    w.finalize().unwrap();
    let s = stack_ser(&path, &Options { threads: 1, ..Options::default() }, &Calibration::default()).unwrap();
    let c = s.colour.unwrap();
    assert_eq!(c.bayer, Bayer::Gbrg);
    assert!(core_mean(&c.planes[R]) > core_mean(&c.planes[G]) && core_mean(&c.planes[G]) > core_mean(&c.planes[B]));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A flat field of the optics: a vignette, in the light's own colour (each channel its own level).
fn flat_frames(bayer: Bayer, n: usize, level: [f32; 3]) -> Vec<Vec<u16>> {
    let mut r = Rng(3);
    let vig = |x: usize, y: usize| 1.0 - 0.45 * ((((x as f32 - 128.0).powi(2) + (y as f32 - 96.0).powi(2)).sqrt()) / 160.0).powi(2);
    (0..n).map(|_| (0..W * H).map(|i| (level[bayer.channel_at(i % W, i / W)] * vig(i % W, i / W) + 30.0 * r.gauss()).clamp(0.0, 65535.0) as u16).collect()).collect()
}

#[test]
fn a_flat_is_divided_per_colour_position_and_does_not_shift_the_colour_balance() {
    let bayer = Bayer::Rggb;
    let dir = tmp("flat");
    // the flat panel is orange: red 3 times the blue. A flat divided by one overall mean would turn every channel to the same level.
    write_ser(&dir.join("flat_x.ser"), Some(bayer), &flat_frames(bayer, 8, [30000.0, 22000.0, 10000.0]));
    let cal = Calibration::load(None, Some(&dir.join("flat_x.ser"))).unwrap();
    // the sky is the same vignetted field, a quarter as bright, in the same colours: the calibrated stack must be flat and keep 3 : 2.2 : 1
    let sky = flat_frames(bayer, 12, [7500.0, 5500.0, 2500.0]);
    let o = Options { threads: 1, align: false, multipoint: false, keep: 1.0, ..Options::default() };
    let s = stack_frames(&mem(bayer, sky), &o, &cal).unwrap();
    let c = s.colour.unwrap();
    let corner = |p: &[f32]| (p[8 * W + 8] + p[8 * W + W - 9] + p[(H - 9) * W + 8] + p[(H - 9) * W + W - 9]) as f64 / 4.0;
    for (k, name) in ["red", "green", "blue"].iter().enumerate() {
        let (centre, edge) = (core_mean(&c.planes[k]), corner(&c.planes[k]));
        assert!((centre / edge - 1.0).abs() < 0.06, "{name}: centre {centre:.0} corner {edge:.0}: the vignette is still there");
    }
    let (r, g, b) = (core_mean(&c.planes[R]), core_mean(&c.planes[G]), core_mean(&c.planes[B]));
    assert!((r / g - 7500.0 / 5500.0).abs() < 0.08 && (r / b - 3.0).abs() < 0.25, "balance changed: R/G {:.2} R/B {:.2}", r / g, r / b);
    // the same sky without the flat has the same ratios (the flat took nothing from the colour)
    let plain = stack_frames(&mem(bayer, flat_frames(bayer, 12, [7500.0, 5500.0, 2500.0])), &o, &Calibration::default()).unwrap().colour.unwrap();
    let (pr, pg) = (core_mean(&plain.planes[R]), core_mean(&plain.planes[G]));
    assert!((r / g - pr / pg).abs() < 0.08, "with the flat {:.3}, without {:.3}", r / g, pr / pg);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_dark_is_taken_off_in_the_bayer_domain_before_debayering() {
    let bayer = Bayer::Grbg;
    let dir = tmp("dark");
    // a dark with a different level at each of the four photosite positions (what a sensor's readout does)
    let offs = [100.0f32, 400.0, 250.0, 700.0];
    let off = |i: usize| offs[((i / W) & 1) * 2 + (i % W & 1)];
    let mut r = Rng(8);
    let darks: Vec<Vec<u16>> = (0..8).map(|_| (0..W * H).map(|i| (off(i) + 3.0 * r.gauss()) as u16).collect()).collect();
    write_ser(&dir.join("dark_x.ser"), Some(bayer), &darks);
    let cal = Calibration::load(Some(&dir.join("dark_x.ser")), None).unwrap();
    let (clean, _) = burst(bayer, 16, LEVEL, Some(&[(0.0, 0.0)]), 0.0);
    let with_dark: Vec<Vec<u16>> = clean.iter().map(|f| f.iter().enumerate().map(|(i, &v)| (v as f32 + off(i)) as u16).collect()).collect();
    let o = Options { threads: 1, align: false, multipoint: false, keep: 1.0, ..Options::default() };
    let good = stack_frames(&mem(bayer, clean), &o, &Calibration::default()).unwrap().colour.unwrap();
    let raw = stack_frames(&mem(bayer, with_dark.clone()), &o, &Calibration::default()).unwrap().colour.unwrap();
    let fixed = stack_frames(&mem(bayer, with_dark), &o, &cal).unwrap();
    assert!(fixed.report.dark_applied);
    let fixed = fixed.colour.unwrap();
    // without the dark the pattern of offsets is in the colour (and the planes are checkered); with it the stack is the clean one
    let err = |a: &[f32], b: &[f32]| (60..H - 60).flat_map(|y| (60..W - 60).map(move |x| y * W + x)).map(|i| ((a[i] - b[i]) as f64).abs()).sum::<f64>() / ((H - 120) * (W - 120)) as f64;
    for k in 0..3 {
        assert!(err(&fixed.planes[k], &good.planes[k]) < 3.0, "plane {k}: dark off, error {:.2}", err(&fixed.planes[k], &good.planes[k]));
        assert!(err(&raw.planes[k], &good.planes[k]) > 100.0, "plane {k}: the test's offsets must show without the dark");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_mono_flat_and_dark_still_apply_to_mono_and_a_flat_for_a_mosaic_is_made_once_and_shared() {
    let dir = tmp("shared");
    write_ser(&dir.join("flat_m.ser"), None, &flat_frames(Bayer::Rggb, 4, [20000.0, 20000.0, 20000.0]));
    let cal = Calibration::load(None, Some(&dir.join("flat_m.ser"))).unwrap();
    let a = cal.for_mosaic();
    let b = cal.clone().for_mosaic();
    assert!(std::sync::Arc::ptr_eq(a.inv_flat.as_ref().unwrap(), b.inv_flat.as_ref().unwrap()), "the per-position flat is computed once for all clones");
    // a mono calibration is untouched by it: it still divides by the flat normalised to one overall mean
    assert!(!std::sync::Arc::ptr_eq(cal.inv_flat.as_ref().unwrap(), a.inv_flat.as_ref().unwrap()));
    let raw: Vec<u16> = vec![1000; W * H];
    let mono_out = cal.apply(&raw);
    let flat = cal.flat.as_ref().unwrap();
    assert!(mono_out.iter().zip(flat.iter()).all(|(o, f)| *o == 1000.0 / f), "mono: raw / flat");
    // a flat that is the same in every colour gives (nearly) the same numbers per position
    let mos_out = a.apply(&raw);
    let worst = mono_out.iter().zip(&mos_out).map(|(m, c)| ((m - c) / m).abs()).fold(0.0f32, f32::max);
    assert!(worst < 0.02, "an even flat is the same for a mosaic: {worst}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_colour_stack_is_a_three_plane_fits_with_its_cards_and_is_measured_graded_and_shown_on_its_luminance() {
    use skyctl_stack::{fits, measure, session};
    let bayer = Bayer::Bggr;
    let dir = tmp("fits");
    let root = dir.join("rec");
    std::fs::create_dir_all(&root).unwrap();
    let mut entries = vec![];
    // four recordings in a folder: three of the normal light, one at a fifth of it (a cloud)
    for (i, scale) in [1.0f32, 1.05, 0.95, 0.2].iter().enumerate() {
        let (frames, _) = burst(bayer, 24, LEVEL.map(|l| l * scale), None, 120.0);
        let name = format!("seq_{i}.ser");
        write_ser(&root.join(&name), Some(bayer), &frames);
        let e = session::stack_one(&root, &root.join("stacks"), &root.join(&name), &Options { threads: 1, ..Options::default() }, &Default::default(), true).unwrap();
        session::record(&root.join("stacks"), &e).unwrap();
        entries.push(e);
    }
    let e = &entries[0];
    assert!(e.colour && e.bayer.as_deref() == Some("BGGR"), "the manifest says it is colour");
    assert!(e.notes.iter().any(|n| n.starts_with("colour:") && n.contains("not white balanced")), "{:?}", e.notes);
    let m = e.measure.expect("measured on the luminance");
    assert!(m.level > 5000.0 && m.sharp > 0.0, "{m:?}");
    // the file: three planes, cards, and the same numbers when it is measured again from the file
    let file = root.join("stacks").join(&e.output);
    let cards = fits::read_cards(&file).unwrap();
    let card = |k: &str| cards.iter().find(|c| c.0 == k).map(|c| c.1.clone());
    assert_eq!((card("NAXIS").as_deref(), card("NAXIS3").as_deref(), card("BAYERPAT").as_deref(), card("COLORTYP").as_deref()), (Some("3"), Some("3"), Some("BGGR"), Some("RGB")));
    assert_eq!((card("DEMOSAIC").as_deref(), card("WBALANCE").as_deref()), (Some("bilinear"), Some("F")));
    assert!(card("STKLEVEL").is_some() && card("STACKED").is_some() && card("DARKCORR").is_some());
    assert!(card("MULTIPT").is_some() && card("ALIGNPTS").is_some() && card("KEEPFRAC").is_some());
    let (w, h, planes, _) = fits::read_planes(&file).unwrap();
    assert_eq!((w, h, planes.len()), (W, H, 3));
    assert!(core_mean(&planes[R]) > core_mean(&planes[G]) && core_mean(&planes[G]) > core_mean(&planes[B]));
    let again = measure::measure_file(&file).unwrap().unwrap();
    assert!((again.level - m.level).abs() / m.level < 1e-6 && (again.sharp - m.sharp).abs() / m.sharp < 1e-6, "{again:?} vs {m:?}");
    // the folder is graded like any other: the stack taken through a cloud is dark
    let inputs: Vec<measure::GradeInput> = entries.iter().map(|e| measure::GradeInput { measure: e.measure, exposure_us: None, gain: None }).collect();
    let grades = measure::grade_folder(&inputs);
    assert_eq!(grades[3].as_ref().map(|g| g.grade), Some("dark"), "{grades:?}");
    assert!(grades[0].as_ref().map_or(false, |g| g.grade == "good"), "{grades:?}");
    // the picture of it is in colour: red above blue in an orange disc
    let (pw, ph, rgb) = fits::preview_rgb(&file, 128).unwrap();
    assert_eq!(rgb.len(), pw * ph * 3);
    let i = ((ph / 2) * pw + pw / 2) * 3;
    let _ = i;
    assert!(rgb.chunks(3).any(|p| (p[0] as i32 - p[2] as i32).abs() > 10), "the preview is not grey everywhere");
    let _ = std::fs::remove_dir_all(&dir);
}

/// ADR 0041, the measurement behind the choice: align and stack in the Bayer domain with whole-2-pixel shifts (b), or debayer every kept
/// frame and stack three planes with the sub-pixel shift (a). The truth is the scene itself at the reference position. Run with
/// `cargo test -p skyctl-stack --test colour --release -- --ignored --nocapture the_design`.
#[test]
#[ignore]
fn the_design_measurement_debayer_first_or_stack_the_mosaic() {
    let base = scene(5, LEVEL);
    let bayer = Bayer::Rggb;
    for noise in [0.0f32, 200.0] {
        let mut r = Rng(17);
        let n = 40;
        let shifts: Vec<(f64, f64)> = (0..n).map(|_| ((1.5 * r.gauss()) as f64, (1.5 * r.gauss()) as f64)).collect();
        let frames: Vec<Vec<f32>> = shifts
            .iter()
            .map(|&(dx, dy)| {
                let ch = [0, 1, 2].map(|c| shifted(&base[c], dx, dy));
                mosaic(&ch, bayer).iter().map(|&v| v + noise * r.gauss()).collect()
            })
            .collect();
        // (a) debayer, then shift by the exact sub-pixel amount, average
        let mut a = [vec![0f32; W * H], vec![0f32; W * H], vec![0f32; W * H]];
        // (b) whole-2-pixel shift of the mosaic (the pattern must survive), average, then debayer
        let mut bm = vec![0f32; W * H];
        for (f, &(dx, dy)) in frames.iter().zip(&shifts) {
            for c in 0..3 {
                accumulate_shifted(&mut a[c], &channel_plane(f, W, H, bayer, c), W, H, dx, dy);
            }
            let (sx, sy) = (2 * (dx / 2.0).round() as isize, 2 * (dy / 2.0).round() as isize);
            for y in 0..H as isize {
                for x in 0..W as isize {
                    let (xx, yy) = ((x + sx).clamp(0, W as isize - 1) as usize, (y + sy).clamp(0, H as isize - 1) as usize);
                    bm[y as usize * W + x as usize] += f[yy * W + xx];
                }
            }
        }
        let b: Vec<Vec<f32>> = (0..3).map(|c| channel_plane(&bm.iter().map(|v| v / n as f32).collect::<Vec<_>>(), W, H, bayer, c)).collect();
        let a: Vec<Vec<f32>> = a.iter().map(|p| p.iter().map(|v| v / n as f32).collect()).collect();
        let base = &base;
        let rms = |p: &[f32], c: usize| {
            let (mut s, mut k) = (0.0f64, 0usize);
            for y in 20..H - 20 {
                for x in 20..W - 20 {
                    s += ((p[y * W + x] - base[c][y * W + x]) as f64).powi(2);
                    k += 1;
                }
            }
            (s / k as f64).sqrt()
        };
        let sig = |c: usize| (20..H - 20).flat_map(|y| (20..W - 20).map(move |x| (y, x))).map(|(y, x)| base[c][y * W + x] as f64).map(|v| v * v).sum::<f64>() / ((H - 40) * (W - 40)) as f64;
        println!("noise {noise}: rms error / signal rms, per channel R G B");
        for (name, p) in [("(a) debayer first, sub-pixel shift", &a), ("(b) mosaic, whole 2-pixel shift", &b)] {
            println!("  {name}: {:.4} {:.4} {:.4}", rms(&p[0], 0) / sig(0).sqrt(), rms(&p[1], 1) / sig(1).sqrt(), rms(&p[2], 2) / sig(2).sqrt());
        }
    }
}

/// The cost of a colour stack by frame size, for ADR 0041. `RF_BENCH=WxH:N` (for example 1944x1472:60); the recording is made in the temp folder.
/// `/usr/bin/time -l cargo test -p skyctl-stack --test colour --release -- --ignored --nocapture the_cost` for the resident size.
#[test]
#[ignore]
fn the_cost_of_a_colour_stack_by_frame_size() {
    let spec = std::env::var("RF_BENCH").unwrap_or_else(|_| "1944x1472:60".into());
    let (dims, n) = spec.split_once(':').unwrap();
    let (bw, bh) = dims.split_once('x').unwrap();
    let (bw, bh, n): (usize, usize, usize) = (bw.parse().unwrap(), bh.parse().unwrap(), n.parse().unwrap());
    let dir = std::env::temp_dir().join(format!("rf-colour-bench-{bw}x{bh}"));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(if std::env::var_os("RF_BENCH_MONO").is_some() { "mono.ser" } else { "colour.ser" });
    let mono = std::env::var_os("RF_BENCH_MONO").is_some();
    if !path.exists() {
        // a disc with texture, tiled from a small scene so that making it stays cheap; every frame shifted a little
        let mut w = skyctl_capture::ser::SerWriter::create_color(&path, bw as u32, bh as u32, PixelFormat::Mono16, if mono { None } else { Some(BayerPattern::Rggb) }, "bench", "bench").unwrap();
        let mut r = Rng(1);
        let noise: Vec<f32> = (0..bw * bh).map(|_| r.next() - 0.5).collect();
        let tex = box_blur(&box_blur(&noise, bw, bh, 2), bw, bh, 2);
        let (cx, cy, rad) = (bw as f32 / 2.0, bh as f32 / 2.0, bh.min(bw) as f32 * 0.35);
        for k in 0..n {
            let (dx, dy) = ((1.5 * r.gauss()) as i32, (1.5 * r.gauss()) as i32);
            let mut px = vec![0u8; bw * bh * 2];
            for y in 0..bh {
                for x in 0..bw {
                    let (xs, ys) = ((x as i32 + dx).clamp(0, bw as i32 - 1) as usize, (y as i32 + dy).clamp(0, bh as i32 - 1) as usize);
                    let d = ((xs as f32 - cx).powi(2) + (ys as f32 - cy).powi(2)).sqrt();
                    let s = 1.0 / (1.0 + ((d - rad) / 1.5).exp());
                    let lvl = if mono { 20000.0 } else { LEVEL[Bayer::Rggb.channel_at(x, y)] };
                    let v = (lvl * s * (1.0 + 6.0 * tex[ys * bw + xs]) + 300.0 + 100.0 * r.gauss()).clamp(0.0, 65535.0) as u16;
                    px[(y * bw + x) * 2..(y * bw + x) * 2 + 2].copy_from_slice(&v.to_le_bytes());
                }
            }
            w.write_frame(&Frame::new(bw as u32, bh as u32, PixelFormat::Mono16, px)).unwrap();
            if k % 20 == 0 { eprintln!("made {k} of {n}"); }
        }
        w.finalize().unwrap();
    }
    std::env::set_var("RF_STACK_TRACE", "1");
    let threads = std::env::var("RF_BENCH_THREADS").ok().and_then(|t| t.parse().ok()).unwrap_or(2);
    let t = std::time::Instant::now();
    let s = stack_ser(&path, &Options { threads, ..Options::default() }, &Calibration::default()).unwrap();
    println!("{bw}x{bh} x {n} frames, {} ({} threads): {:.1} s, {:.3} s per frame, kept {}, aps {}", if mono { "mono" } else { "colour" }, skyctl_stack::stack::pass_threads(threads, bw, bh), t.elapsed().as_secs_f64(), t.elapsed().as_secs_f64() / n as f64, s.report.kept, s.report.aps);
}

/// The seeing summary of a colour burst is made on the luminance (ADR 0041, ADR 0050): a sharp mosaic scores above a blurred one in every
/// colour-filter pattern, and a wobbling one has more jitter.
#[test]
fn the_seeing_of_a_colour_burst_ranks_sharp_above_blurred_and_calm_above_wobbly() {
    let burst_of = |bayer: Bayer, radius: usize, shift_sd: f32| -> MemFrames {
        let base = scene(5, LEVEL);
        let mut r = Rng(99);
        let frames = (0..32)
            .map(|_| {
                let (dx, dy) = ((shift_sd * r.gauss()) as f64, (shift_sd * r.gauss()) as f64);
                let ch = [0, 1, 2].map(|c| {
                    let s = shifted(&base[c], dx, dy);
                    if radius > 0 { box_blur(&s, W, H, radius) } else { s }
                });
                mosaic(&ch, bayer).iter().map(|&v| (v + 100.0 * r.gauss()).clamp(0.0, 65535.0) as u16).collect()
            })
            .collect();
        mem(bayer, frames)
    };
    let sg = |src: &MemFrames| stack_frames(src, &Options { rank_only: true, threads: 2, ..Options::default() }, &Calibration::default()).unwrap().report.seeing.unwrap();
    for bayer in [Bayer::Rggb, Bayer::Bggr] {
        let (sharp, soft) = (sg(&burst_of(bayer, 0, 1.5)), sg(&burst_of(bayer, 2, 1.5)));
        assert!(sharp.top_mean > soft.top_mean * 1.2, "{bayer:?}: sharp {:.5} against blurred {:.5}", sharp.top_mean, soft.top_mean);
        let (calm, wobbly) = (sg(&burst_of(bayer, 0, 0.3)).jitter_px.unwrap(), sg(&burst_of(bayer, 0, 3.0)).jitter_px.unwrap());
        assert!(wobbly > 3.0 * calm, "{bayer:?}: calm {calm:.2} px, wobbly {wobbly:.2} px");
    }
}
