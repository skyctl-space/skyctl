//! A diagnostic for a person with an SVBONY camera (Windows first): runs the app's own SVBONY driver against the camera and writes what happened to
//! `svbony-report.txt`. It reads settings, takes a few short frames and changes exposure, gain and the region. It never writes the cooler or firmware.

use skyctl_camera::svbony::{self, SvbonyDriver};
use skyctl_core::camera::*;
use skyctl_core::{Error, Frame, PixelFormat};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const REPORT: &str = "svbony-report.txt";

static OUT: Mutex<Option<std::fs::File>> = Mutex::new(None);
static PRIVATE: Mutex<Vec<(String, &str)>> = Mutex::new(Vec::new());

/// One line to the window and the report, without the folders that carry the person's user name.
fn say(line: String) {
    let mut line = line;
    for (from, to) in PRIVATE.lock().unwrap().iter() {
        line = line.replace(from.as_str(), to);
    }
    println!("{line}");
    if let Some(f) = OUT.lock().unwrap().as_mut() {
        let _ = writeln!(f, "{line}");
    }
}

struct Log;
impl log::Log for Log {
    fn enabled(&self, _: &log::Metadata) -> bool { true }
    fn log(&self, r: &log::Record) { say(format!("  log {}: {}", r.level(), r.args())); }
    fn flush(&self) {}
}
static LOG: Log = Log;

/// What the pixel values of a frame look like. `bits` is every value ORed together: low zero bits mean the data sits in the high bits.
fn stats(f: &Frame) -> String {
    let values: Vec<u32> = match f.format {
        PixelFormat::Mono16 => f.data.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]) as u32).collect(),
        _ => f.data.iter().map(|b| *b as u32).collect(),
    };
    let (mut min, mut max, mut sum, mut bits) = (u32::MAX, 0, 0u64, 0u32);
    for v in &values {
        min = min.min(*v);
        max = max.max(*v);
        sum += *v as u64;
        bits |= *v;
    }
    format!("min {min} max {max} mean {:.1} bits 0x{bits:04x}", sum as f64 / values.len().max(1) as f64)
}

/// One frame, waiting through the driver's "not yet" answers as the app does.
fn frame(cam: &mut dyn Camera) -> Result<Frame, Error> {
    let end = Instant::now() + Duration::from_secs(40);
    loop {
        match cam.capture(Duration::from_millis(250)) {
            Err(Error::Timeout) if Instant::now() < end => {}
            r => return r,
        }
    }
}

fn frames(cam: &mut dyn Camera, what: &str, n: u32) -> u32 {
    say(format!("-- {what}: {n} frames"));
    let started = Instant::now();
    for k in 1..=n {
        let t = Instant::now();
        match frame(cam) {
            Ok(f) => say(format!("frame {k}: {} x {} {:?} after {} ms, {}", f.width, f.height, f.format, t.elapsed().as_millis(), stats(&f))),
            Err(e) => {
                say(format!("frame {k} FAILED after {} ms: {e}", t.elapsed().as_millis()));
                return 1;
            }
        }
    }
    say(format!("{what}: {:.1} frames per second", n as f64 / started.elapsed().as_secs_f64().max(0.001)));
    0
}

fn set(cam: &mut dyn Camera, id: &str, v: f64) -> u32 {
    match cam.set_control(id, v) {
        Ok(()) => { say(format!("set {id} = {v}: ok")); 0 }
        Err(e) => { say(format!("set {id} = {v}: FAILED: {e}")); 1 }
    }
}

fn camera(info: &CameraInfo) -> u32 {
    say(format!("== camera {}: {}", info.id, info.name));
    let mut cam = match SvbonyDriver.open(&info.id) {
        Ok(c) => c,
        Err(e) => { say(format!("OPEN FAILED: {e}")); return 1; }
    };
    let cam = cam.as_mut();
    let mut problems = 0;
    say(format!("sensor {:?}, pixel {:?} um, bayer {:?}, binning modes {:?}", cam.sensor_size(), cam.pixel_size_um(), cam.bayer(), cam.binning_modes()));
    match cam.controls() {
        Ok(cs) => for c in cs { say(format!("control {} = {} (range {} to {})", c.id, c.value, c.min, c.max)); },
        Err(e) => { say(format!("CONTROLS FAILED: {e}")); problems += 1; }
    }
    say(format!("temperature {:?} C, cooler (read only) {:?}", cam.temperature_c(), cam.cooler()));
    problems += set(cam, CTRL_EXPOSURE_US, 10_000.0);
    problems += frames(cam, "full sensor, 16 bit, 10 ms", 10);
    problems += set(cam, CTRL_GAIN, 100.0);
    problems += frames(cam, "after a gain change", 3);
    if let Some((w, h)) = cam.sensor_size() {
        let (rw, rh) = (640.min(w), 480.min(h));
        match cam.set_roi(Roi { x: (w - rw) / 2, y: (h - rh) / 2, width: rw, height: rh }) {
            Ok(()) => { say(format!("region {:?}", cam.roi())); problems += frames(cam, "small region", 30); }
            Err(e) => { say(format!("REGION FAILED: {e}")); problems += 1; }
        }
    }
    problems += set(cam, CTRL_HIGH_BIT_DEPTH, 0.0);
    problems += frames(cam, "8 bit", 3);
    problems += set(cam, CTRL_EXPOSURE_US, 10_000_000.0);
    problems += frames(cam, "one long exposure of 10 s", 1);
    problems
}

fn main() {
    let folder = std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from)).unwrap_or_else(|| PathBuf::from("."));
    {
        let mut p = PRIVATE.lock().unwrap();
        p.push((folder.to_string_lossy().into_owned(), "<probe folder>"));
        for var in ["USERPROFILE", "HOME"] {
            if let Some(h) = std::env::var(var).ok().filter(|h| h.len() > 3) { p.push((h, "<home>")); }
        }
    }
    let report = folder.join(REPORT);
    *OUT.lock().unwrap() = std::fs::File::create(&report).ok();
    let _ = log::set_logger(&LOG);
    log::set_max_level(log::LevelFilter::Info);
    say(format!("svbony-probe {} on {} {}", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH));
    let st = svbony::sdk_status();
    let mut problems = 0;
    if let Some(e) = st.error {
        say(e);
        problems += 1;
    } else {
        say(format!("SDK {:?} from {:?}", st.version, st.path));
        match SvbonyDriver.enumerate() {
            Ok(list) if list.is_empty() => {
                say("No SVBONY camera found. Is it plugged in, is SVBONY's camera driver installed, and is no other program using it?".into());
                problems += 1;
            }
            Ok(list) => for info in &list { problems += camera(info); },
            Err(e) => { say(format!("LISTING FAILED: {e}")); problems += 1; }
        }
    }
    say(format!("done: {problems} problem(s). The report is {REPORT}, next to the program."));
    println!("Press Enter to close.");
    let _ = std::io::stdin().read_line(&mut String::new());
}
