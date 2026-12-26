//! A small JPEG of each saved deep-sky frame (slice D3 of `docs/project/deep-sky/visual/build-plan.md`), for the filmstrip and Review: about 160 px
//! wide, stretched, grey, in the hidden `.thumbs` folder beside the frame (`<folder>/.thumbs/<frame name without .fits>.jpg`). Display only: the frame
//! is read and never written.
//!
//! **A capture comes first.** One thread at the lowest CPU and disk priority makes them, one at a time (one frame in memory at most). It waits while a
//! high-rate recording runs. The run journal offers each frame it counts; the queue is bounded and drops what does not fit: the route makes what is
//! missing when it is asked for.

use crate::status::Status;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::OnceLock;
use std::time::Duration;
use tokio::sync::{oneshot, watch};

pub const WIDTH: usize = 160;
/// The larger picture Review shows of one frame (`?size=large`), made only when it is asked for.
pub const LARGE: usize = 960;
/// Frames waiting for their picture. A full queue drops the offer.
const QUEUE: usize = 64;

struct Job {
    frame: PathBuf,
    width: usize,
    done: Option<oneshot::Sender<Result<(), String>>>,
}

static QUEUE_TX: OnceLock<SyncSender<Job>> = OnceLock::new();
static STATUS: OnceLock<watch::Receiver<Status>> = OnceLock::new();
/// Set by [`start`] only: without it (a test) nothing is written that was not asked for.
static EAGER: AtomicBool = AtomicBool::new(false);

/// A recording with short exposures or several frames a second: no picture is made while it runs.
pub fn high_rate(s: &Status) -> bool {
    if s.capture.state == "idle" { return false }
    let Some(c) = s.camera.as_ref() else { return false };
    c.fps > 1.0 || c.controls.iter().any(|k| k.id == "exposure" && k.value < 1_000_000.0)
}

fn busy() -> bool { STATUS.get().is_some_and(|rx| high_rate(&rx.borrow())) }

/// The calling thread gets the lowest CPU priority and, on Linux, the idle disk class. Never an error.
fn lowest_priority() {
    #[cfg(any(windows, target_os = "macos"))]
    crate::platform::priority::background_thread();
    #[cfg(target_os = "linux")]
    {
        const IOPRIO_WHO_PROCESS: libc::c_int = 1;
        const IOPRIO_CLASS_IDLE: libc::c_int = 3 << 13;
        // SAFETY: gettid, setpriority and ioprio_set take plain integers.
        unsafe {
            let tid = libc::syscall(libc::SYS_gettid) as libc::id_t;
            libc::setpriority(libc::PRIO_PROCESS, tid, 19);
            libc::syscall(libc::SYS_ioprio_set, IOPRIO_WHO_PROCESS, 0, IOPRIO_CLASS_IDLE);
        }
    }
}

fn queue() -> &'static SyncSender<Job> {
    QUEUE_TX.get_or_init(|| {
        let (tx, rx) = sync_channel::<Job>(QUEUE);
        let spawned = std::thread::Builder::new().name("thumbs".into()).spawn(move || {
            lowest_priority();
            while let Ok(job) = rx.recv() {
                while busy() { std::thread::sleep(Duration::from_secs(1)) }
                // whoever asked has given up: do not read the drive for nobody
                if job.done.as_ref().is_some_and(|d| d.is_closed()) { continue }
                let r = make_at(&job.frame, job.width);
                if let Err(e) = &r { log::debug!("no thumbnail for {}: {e}", job.frame.display()) }
                if let Some(d) = job.done { let _ = d.send(r); }
            }
        });
        if let Err(e) = spawned { log::warn!("no thumbnail thread: {e}") }
        tx
    })
}

/// Called once by `main`: from then on every counted frame gets its picture.
pub fn start(status: watch::Receiver<Status>) {
    let _ = STATUS.set(status);
    EAGER.store(true, Ordering::Relaxed);
    queue();
}

fn is_fits(p: &Path) -> bool { p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("fits") || e.eq_ignore_ascii_case("fit")) }

/// A frame the journal counted (`rel` is relative to the capture folder). Never waits.
pub fn offer(data_dir: &Path, rel: &str) {
    if !EAGER.load(Ordering::Relaxed) { return }
    let Some(frame) = frame_path(data_dir, rel) else { return };
    let _ = queue().try_send(Job { frame, width: WIDTH, done: None });
}

/// The frame a journal line names, when it is a FITS file below the capture folder.
pub fn frame_path(data_dir: &Path, rel: &str) -> Option<PathBuf> {
    let p = Path::new(rel);
    (p.components().all(|c| matches!(c, Component::Normal(_))) && is_fits(p)).then(|| data_dir.join(p))
}

pub fn path_at(frame: &Path, width: usize) -> PathBuf {
    let stem = frame.file_stem().unwrap_or_default().to_string_lossy();
    let large = if width > WIDTH { ".large" } else { "" };
    frame.parent().unwrap_or_else(|| Path::new(".")).join(".thumbs").join(format!("{stem}{large}.jpg"))
}

/// Asks the thread for this frame's picture. `None`: the queue is full.
pub fn request(frame: PathBuf, width: usize) -> Option<oneshot::Receiver<Result<(), String>>> {
    let (tx, rx) = oneshot::channel();
    queue().try_send(Job { frame, width, done: Some(tx) }).ok().map(|()| rx)
}

/// Makes the picture when there is none yet.
#[cfg(test)]
fn make(frame: &Path) -> Result<(), String> { make_at(frame, WIDTH) }

fn make_at(frame: &Path, width: usize) -> Result<(), String> {
    let out = path_at(frame, width);
    if out.is_file() { return Ok(()) }
    let jpg = render(frame, width)?;
    let dir = out.parent().ok_or("no folder")?;
    match std::fs::create_dir(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(e.to_string()),
        _ => {}
    }
    skyctl_core::durable::write_atomic(&out, &[&jpg], skyctl_core::durable::Sync::File).map_err(|e| e.to_string())
}

/// The frame made small: a colour mosaic is averaged in 2x2 first, then boxes of pixels, then stretched from the sky's level to the bright end.
fn render(frame: &Path, width: usize) -> Result<Vec<u8>, String> {
    let (w, h, px, cards) = skyctl_stack::fits::read_with_cards(frame)?;
    let (px, w, h) = if cards.iter().any(|c| c.0 == "BAYERPAT") { crate::starhfr::bin2(&px, w, h) } else { (px, w, h) };
    if w == 0 || h == 0 || px.len() < w * h { return Err("an empty frame".into()) }
    let f = w.div_ceil(width).max(1);
    let (tw, th) = ((w / f).max(1), (h / f).max(1));
    let mut small = Vec::with_capacity(tw * th);
    for y in 0..th {
        for x in 0..tw {
            let (mut sum, mut n) = (0.0f32, 0u32);
            for yy in y * f..((y + 1) * f).min(h) {
                for xx in x * f..((x + 1) * f).min(w) {
                    sum += px[yy * w + xx];
                    n += 1;
                }
            }
            small.push(sum / n.max(1) as f32);
        }
    }
    let mut sorted = small.clone();
    sorted.sort_by(f32::total_cmp);
    let at = |q: f64| sorted[((sorted.len() - 1) as f64 * q) as usize];
    let (black, white) = (at(0.05), at(0.995));
    let span = (white - black).max(1.0);
    // asinh: faint sky stays visible without the stars taking the whole range
    let k = 12.0f32;
    let grey: Vec<u8> = small.iter().map(|&v| ((((v - black) / span).clamp(0.0, 1.0) * k).asinh() / k.asinh() * 255.0).round() as u8).collect();
    let mut out = Vec::new();
    jpeg_encoder::Encoder::new(&mut out, 75).encode(&grey, tw as u16, th as u16, jpeg_encoder::ColorType::Luma).map_err(|e| e.to_string())?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status::CameraStatus;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("skyctl-thumbs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn frame(path: &Path, w: usize, h: usize) {
        let px: Vec<f32> = (0..w * h).map(|i| if i % 977 == 0 { 40000.0 } else { 500.0 + (i % 7) as f32 }).collect();
        skyctl_stack::fits::write(path, w, h, &px, false, &[]).unwrap();
    }

    #[test]
    fn the_picture_is_small_hidden_beside_the_frame_and_the_frame_is_not_touched() {
        let d = dir("make");
        let f = d.join("a.fits");
        frame(&f, 800, 600);
        let before = std::fs::read(&f).unwrap();
        make(&f).unwrap();
        let out = d.join(".thumbs/a.jpg");
        let j = std::fs::read(&out).unwrap();
        assert_eq!(&j[..2], &[0xFF, 0xD8]);
        assert!(j.len() < 40_000, "{}", j.len());
        assert_eq!(std::fs::read(&f).unwrap(), before);
        make(&f).unwrap();
        assert_eq!(std::fs::read_dir(d.join(".thumbs")).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn only_a_fits_frame_below_the_capture_folder_is_taken() {
        let d = Path::new("/data");
        assert!(frame_path(d, "2026-12-22/t/a.fits").is_some());
        for bad in ["../a.fits", "/etc/a.fits", "2026-12-22/a.ser", "a/../../b.fits"] {
            assert!(frame_path(d, bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn a_high_rate_recording_holds_the_work() {
        let mut s = Status { camera: Some(CameraStatus { fps: 60.0, ..Default::default() }), ..Default::default() };
        s.capture.state = "idle";
        assert!(!high_rate(&s), "a live view is not a recording");
        s.capture.state = "sequence";
        assert!(high_rate(&s));
        s.camera.as_mut().unwrap().fps = 0.01;
        assert!(!high_rate(&s), "long exposures");
    }
}
