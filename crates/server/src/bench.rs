//! Developer benchmark of the per-frame analysis on a real full-resolution frame:
//! `RF_BENCH_PNG=path/to/frame.png cargo test --release -p rustflare-server bench_analysis -- --ignored --nocapture`
use rustflare_tracking::{locate_sun, Tracker};
use std::time::Instant;

fn time<T>(name: &str, n: u32, mut f: impl FnMut() -> T) {
    let _ = f();
    let t = Instant::now();
    for _ in 0..n {
        std::hint::black_box(f());
    }
    println!("{name:<34} {:>8.3} ms", t.elapsed().as_secs_f64() * 1000.0 / n as f64);
}

#[test]
#[ignore]
fn bench_analysis() {
    let Ok(path) = std::env::var("RF_BENCH_PNG") else { return };
    let frame = rustflare_capture::read_png(std::path::Path::new(&path)).expect("png");
    println!("frame {}x{} {:?}", frame.width, frame.height, frame.format);
    time("mean_fraction", 100, || frame.mean_fraction());
    time("saturated_fraction", 100, || frame.saturated_fraction());
    time("histogram(64)", 100, || frame.histogram(64));
    time("frame.clone()", 50, || frame.clone());
    time("locate_sun(hint 1228)", 30, || locate_sun(&frame, Some(1228.0)));
    time("locate_sun(no hint)", 30, || locate_sun(&frame, None));
    if let Ok(mut t) = Tracker::limb(&frame, Some(1228.0)) {
        time("tracker(limb).update", 30, || t.update(&frame));
    } else {
        println!("tracker(limb) could not start on this frame");
    }
}

/// Where the Sun's centre is in a series of raw frames (`RF_BENCH_DIR` holds `<name>.u16` 1944x1472 little-endian and `<name>.t` unix seconds).
#[test]
#[ignore]
fn bench_sun_positions() {
    let Ok(dir) = std::env::var("RF_BENCH_DIR") else { return };
    let mut names: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().map_or(false, |e| e == "u16")).collect();
    names.sort();
    let mut first: Option<(f64, f64, f64)> = None;
    for p in names {
        let data = std::fs::read(&p).unwrap();
        let frame = rustflare_core::Frame::new(1944, 1472, rustflare_core::PixelFormat::Mono16, data);
        let t: f64 = std::fs::read_to_string(p.with_extension("t")).unwrap().trim().parse().unwrap();
        let locked = locate_sun(&frame, Some(1228.46));
        let free = locate_sun(&frame, None);
        let f = |l: &Option<rustflare_tracking::SunLocation>| l.as_ref().map_or("none".to_string(), |s| format!("({:7.1},{:7.1}) r {:7.1}", s.pos.x, s.pos.y, s.radius));
        let t0 = *first.get_or_insert((t, 0.0, 0.0));
        println!("{} t+{:6.1}s  radius-locked {}  free {}  mean {:.3}", p.file_stem().unwrap().to_string_lossy().chars().skip(6).take(14).collect::<String>(), t - t0.0, f(&locked), f(&free), frame.mean_fraction());
    }
}

/// The large-frame audit (QHY stage B, ADR 0055): the per-frame work of the engine on a synthetic frame the size of a QHY600 (9600 x 6422, 61.6 MP, 123 MB at 16 bits) or
/// whatever `RF_BENCH_SIZE=WxH` says (a 151 MP QHY411 is 14304x10560). A Sun-like disc on a gradient sky, so the detector and the tracker have something to find.
/// `RF_BENCH_SIZE=9600x6422 cargo test --release -p rustflare-server bench_large_frame -- --ignored --nocapture`
#[test]
#[ignore]
fn bench_large_frame() {
    use rustflare_core::{Frame, PixelFormat};
    let (w, h) = std::env::var("RF_BENCH_SIZE")
        .ok()
        .and_then(|s| s.split_once('x').and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?))))
        .unwrap_or((9600, 6422));
    let (cx, cy, r) = (w as f64 * 0.52, h as f64 * 0.48, h as f64 * 0.31);
    let mut data = Vec::with_capacity(w as usize * h as usize * 2);
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = (x as f64 - cx, y as f64 - cy);
            let d = (dx * dx + dy * dy).sqrt();
            let v = if d < r { 52000.0 * (1.0 - 0.45 * (1.0 - (1.0 - (d / r).powi(2)).max(0.0).sqrt())) } else { 600.0 + 150.0 * (x as f64 / w as f64) + ((x ^ y) & 15) as f64 };
            data.extend_from_slice(&(v as u16).to_le_bytes());
        }
    }
    let frame = Frame::new(w, h, PixelFormat::Mono16, data);
    println!("frame {w}x{h} = {:.1} MP, {:.0} MB", w as f64 * h as f64 / 1e6, frame.data.len() as f64 / 1048576.0);
    time("frame.clone()", 10, || frame.clone());
    time("stats(64) (every 4th pixel of every 4th row)", 20, || frame.stats(64));
    time("locate_sun(hint)", 5, || locate_sun(&frame, Some(r)));
    time("locate_sun(no hint)", 5, || locate_sun(&frame, None));
    time("locate_planet", 5, || rustflare_tracking::locate_planet(&frame, None));
    time("locate_moon", 5, || rustflare_tracking::tracker::locate_moon(&frame, Some(r)));
    if let Ok(mut t) = Tracker::limb(&frame, Some(r)) {
        time("tracker(limb).update", 5, || t.update(&frame));
    } else {
        println!("tracker(limb) could not start on this frame");
    }
    time("preview encode, no stretch (JPEG of a reduced copy)", 5, || crate::preview::encode(&frame, false, false));
    time("preview encode, auto stretch", 5, || crate::preview::encode(&frame, true, false));
    let one = frame.data.len() as u64;
    println!("buffer plan, 1024 MB setting, 8 GB Pi (6000 MB free): {:?}", crate::memory::plan_buffer(one, 1024, Some(6000), 0, None));
    println!("buffer plan, 1024 MB setting, 4 GB Pi (2500 MB free): {:?}", crate::memory::plan_buffer(one, 1024, Some(2500), 0, None));
}
