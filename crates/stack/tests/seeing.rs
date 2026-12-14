//! The seeing summary of a burst (ADR 0050) against synthetic recordings of known sharpness and known wobble: a sharp series, a blurred series,
//! a half-and-half series and a wobbling series must come out in the right order. No real camera data.

use rustflare_stack::align::accumulate_shifted;
use rustflare_stack::calib::{CalSet, Calibration};
use rustflare_stack::image::box_blur;
use rustflare_stack::session;
use rustflare_stack::source::MemFrames;
use rustflare_stack::stack::{stack_frames, Options};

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

fn scene() -> Vec<f32> {
    let mut r = Rng(5);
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

/// A burst: frame `i` is the scene shifted by a random amount (`wobble` pixels of standard deviation on each axis), blurred by `blur(i)`, with noise.
fn burst(n: usize, wobble: f32, blur: impl Fn(usize) -> usize) -> MemFrames {
    let base = scene();
    let mut r = Rng(99);
    let mut frames = Vec::new();
    for i in 0..n {
        let (dx, dy) = ((wobble * r.gauss()) as f64, (wobble * r.gauss()) as f64);
        let mut f = vec![0f32; W * H];
        accumulate_shifted(&mut f, &base, W, H, -dx, -dy);
        let b = blur(i);
        if b > 0 {
            f = box_blur(&f, W, H, b);
        }
        frames.push(f.iter().map(|&v| (v + 250.0 * r.gauss()).clamp(0.0, 65535.0) as u16).collect());
    }
    MemFrames { width: W, height: H, frames, first_timestamp: None, bayer: None }
}

fn seeing(src: &MemFrames) -> rustflare_stack::seeing::Seeing {
    let o = Options { rank_only: true, threads: 2, ..Options::default() };
    stack_frames(src, &o, &Calibration::default()).unwrap().report.seeing.expect("a seeing summary")
}

#[test]
fn a_sharp_burst_scores_above_a_blurred_one() {
    let sharp = seeing(&burst(40, 1.5, |_| 0));
    let soft = seeing(&burst(40, 1.5, |_| 2));
    let softer = seeing(&burst(40, 1.5, |_| 3));
    assert!(sharp.top_mean > soft.top_mean * 1.3, "sharp {:.5} against blurred {:.5}", sharp.top_mean, soft.top_mean);
    assert!(soft.top_mean > softer.top_mean, "blurred {:.5} against more blurred {:.5}", soft.top_mean, softer.top_mean);
    assert!(sharp.median > soft.median && soft.median > softer.median);
    assert_eq!((sharp.frames, sharp.top_percent, sharp.version), (40, 25, 1));
}

#[test]
fn a_burst_that_is_sharp_only_half_the_time_has_the_same_best_frames_but_fewer_good_ones() {
    let steady = seeing(&burst(40, 1.5, |_| 0));
    let half = seeing(&burst(40, 1.5, |i| if i % 2 == 0 { 0 } else { 3 }));
    // the best quarter of both bursts are sharp frames
    assert!((half.top_mean / steady.top_mean - 1.0).abs() < 0.15, "top means {:.5} and {:.5}", half.top_mean, steady.top_mean);
    // but only half the frames reach 80 % of it, and the median falls
    assert!(steady.good_frames >= 34, "{} good frames of 40 in a steady burst", steady.good_frames);
    assert!((14..=26).contains(&half.good_frames), "{} good frames of 40 in a burst sharp every other frame", half.good_frames);
    assert!(half.median < 0.8 * steady.median, "medians {:.5} and {:.5}", half.median, steady.median);
}

#[test]
fn a_wobbling_burst_has_more_jitter_than_a_calm_one_and_the_number_is_in_pixels() {
    let calm = seeing(&burst(40, 0.3, |_| 0));
    let wobbly = seeing(&burst(40, 3.0, |_| 0));
    let (c, w) = (calm.jitter_px.unwrap(), wobbly.jitter_px.unwrap());
    assert!(w > 3.0 * c, "calm {c:.2} px, wobbly {w:.2} px");
    // a standard deviation of 3 px on each axis is about 4.2 px of wobble (the alignment is good to a fraction of a pixel)
    assert!((w - 3.0 * 2.0_f64.sqrt()).abs() < 1.2, "{w:.2} px measured for 3 px per axis");
}

#[test]
fn ranking_only_gives_the_numbers_of_the_stack_and_the_stack_carries_them() {
    let src = burst(24, 1.5, |i| if i % 3 == 0 { 0 } else { 2 });
    let only = seeing(&src);
    let full = stack_frames(&src, &Options { threads: 2, ..Options::default() }, &Calibration::default()).unwrap();
    assert_eq!(full.report.seeing, Some(only), "the same passes, the same numbers");
    assert!(!full.data.is_empty());
    let none = stack_frames(&src, &Options { rank_only: true, threads: 2, ..Options::default() }, &Calibration::default()).unwrap();
    assert!(none.data.is_empty(), "no picture is made");
    assert_eq!(none.report.score.len(), 24);
}

fn write_ser(path: &std::path::Path, src: &MemFrames) {
    use rustflare_core::{Frame, PixelFormat};
    let mut w = rustflare_capture::ser::SerWriter::create(path, W as u32, H as u32, PixelFormat::Mono16, "test", "test").unwrap();
    for f in &src.frames {
        w.write_frame(&Frame::new(W as u32, H as u32, PixelFormat::Mono16, f.iter().flat_map(|v| v.to_le_bytes()).collect())).unwrap();
    }
    w.finalize().unwrap();
}

#[test]
fn bursts_are_stacked_together_and_a_recording_is_measured_without_a_stack() {
    let root = std::env::temp_dir().join(format!("rf-seeing-root-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let day = root.join("2026-12-08");
    std::fs::create_dir_all(&day).unwrap();
    let names = ["seq_100000.ser", "seq_100100.ser", "seq_100200.ser"];
    write_ser(&day.join(names[0]), &burst(16, 1.5, |_| 0));
    write_ser(&day.join(names[1]), &burst(16, 1.5, |_| 3));
    write_ser(&day.join(names[2]), &burst(16, 1.5, |_| 0));
    let out = root.join("stacks");
    let opts = Options { threads: 2, ..Options::default() };

    // a recording that was never stacked: the summary goes to stacks/seeing.json, nothing is stacked
    let sharp = session::seeing_one(&root, &out, &day.join(names[0]), &opts, &CalSet::default()).unwrap();
    let soft = session::seeing_one(&root, &out, &day.join(names[1]), &opts, &CalSet::default()).unwrap();
    assert!(sharp.top_mean > soft.top_mean);
    assert_eq!(session::seeing_of(&out, "2026-12-08/seq_100000.ser"), Some(sharp));
    assert!(session::read_manifest(&out).is_empty(), "no stack was made");
    assert!(!out.join("2026-12-08").exists());

    // a recording with a manifest entry gets the summary there, and the stack's header is not rewritten
    session::stack_one(&root, &out, &day.join(names[2]), &opts, &CalSet::default(), true).and_then(|e| session::record(&out, &e)).unwrap();
    let entry = session::read_manifest(&out).pop().unwrap();
    let stacked = entry.seeing.expect("a stack made now carries its seeing");
    let fits = std::fs::read(out.join(&entry.output)).unwrap();
    assert!(String::from_utf8_lossy(&fits[..2880 * 3]).contains("STKSTOP"), "the header has the seeing cards");
    let again = session::seeing_one(&root, &out, &day.join(names[2]), &opts, &CalSet::default()).unwrap();
    assert_eq!(again, stacked, "the same recording measured alone gives the number it got inside its stack");

    // the best of the three together: one file, ranked as one list, the two sharp bursts supply the kept frames
    let files: Vec<std::path::PathBuf> = names.iter().map(|n| day.join(n)).collect();
    let both = session::stack_best(&root, &out, &files, &Options { keep: 0.5, threads: 2, ..Options::default() }, &CalSet::default(), true).unwrap();
    assert_eq!(both.frames, 48);
    assert_eq!(both.output, "2026-12-08/stack_best3_seq_100000.fits");
    assert_eq!(both.source, "2026-12-08/best3_seq_100000.ser");
    assert!(out.join(&both.output).is_file());
    assert!(both.notes.iter().any(|n| n.contains("combined from 3 recordings")));
    assert!(session::read_manifest(&out).iter().any(|e| e.source == both.source), "it is in the manifest like any stack");
    // one recording is not a combination
    assert!(session::stack_best(&root, &out, &files[..1], &opts, &CalSet::default(), true).is_err());
    let _ = std::fs::remove_dir_all(&root);
}
