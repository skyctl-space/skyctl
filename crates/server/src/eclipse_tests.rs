//! A whole eclipse through the real engine on the simulators: the Moon crosses the Sun (first contact, the bite growing, the disc covered,
//! the bite shrinking, last contact) while the mount tracks and the guider holds the Sun at its target.
//!
//! The simulated Sun's true place is known (the simulated sky is shared with the test), so every second the test compares what the engine
//! *says* (the sun model's outline, the tracker's position) with the truth, and what the guider did with it.

use crate::engine::{spawn_with_sky, Command, Handle};
use crate::preview;
use crate::status::Status;
use crate::storage::Storage;
use skyctl_core::sim::SimSky;
use std::sync::Arc;
use std::time::{Duration, Instant};

const FRAME: (f64, f64) = (1280.0, 960.0);

#[derive(Clone, Debug)]
struct Sample {
    t: f64,
    progress: f64,
    truth: (f64, f64),
    sun: Option<(f64, f64, f64)>,
    tracker: Option<(f64, f64, bool)>,
    guide: &'static str,
    error_px: Option<f64>,
    dead: bool,
    held: bool,
    /// the Moon's disc as the engine says it (x, y, radius, predicted) and as the simulator has it
    occluder: Option<(f64, f64, f64, bool)>,
    moon_truth: (f64, f64),
}

async fn start() -> (Handle, SimSky, std::path::PathBuf) {
    // one folder per test: tests run side by side, and one that sets the site must not give it to the next
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!("skyctl-eclipse-test-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let sky = SimSky::new();
    let (h, _jh) = spawn_with_sky(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()), sky.clone());
    (h, sky, dir)
}

async fn wait_for<F: Fn(&Status) -> bool>(h: &Handle, secs: f64, what: &str, f: F) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * crate::engine::test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let s = h.status.borrow();
    panic!("{what}: not within {secs} s (sun {:?}, tracking {:?}, guiding {}, flip {:?}, last flip {:?}, error {:?})", s.sun.map(|l| (l.pos.x, l.pos.y, l.radius)), s.tracking.as_ref().map(|t| (t.x, t.y, t.lost)), s.guiding.state, s.flip.as_ref().map(|f| (f.phase.clone(), f.detail.clone())), s.last_flip.as_ref().and_then(|l| l.get("result").cloned()), s.error);
}

/// Sets the simulated Sun up on a tracked, calibrated, guided simulated mount.
async fn guided_sun(h: &Handle) {
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::SetProfile { id: "sun_ha".into() }).await.unwrap();
    // the optics that make the simulated disc (300 px) the size the engine expects
    h.call(Command::SetOptics { focal_length_mm: Some(242.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await.unwrap();
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    wait_for(h, 15.0, "the Sun is found", |s| s.sun.is_some()).await;
    h.call(Command::StartTracking { mode: "limb".into(), x: None, y: None, radius: None }).await.unwrap();
    wait_for(h, 15.0, "the tracker runs", |s| s.tracking.as_ref().is_some_and(|t| !t.lost)).await;
    h.call(Command::Calibrate).await.unwrap();
    wait_for(h, 120.0, "calibration finishes", |s| s.guiding.state == "off" && s.guiding.calibration.is_some()).await;
    h.call(Command::StartGuiding { center: false }).await.unwrap();
    wait_for(h, 30.0, "guiding", |s| s.guiding.state == "guiding").await;
}

fn sample(h: &Handle, sky: &SimSky, t0: Instant, progress: f64) -> Sample {
    let off = sky.offset();
    let s = h.status.borrow();
    let truth = (FRAME.0 / 2.0 + off.x, FRAME.1 / 2.0 + off.y);
    let m = skyctl_camera::simulator::moon_offset(progress, 300.0);
    Sample {
        t: t0.elapsed().as_secs_f64(),
        progress,
        truth,
        occluder: s.occluder.map(|o| (o.x, o.y, o.r, o.predicted)),
        moon_truth: (truth.0 + m.0, truth.1 + m.1),
        sun: s.sun.map(|l| (l.pos.x, l.pos.y, l.radius)),
        tracker: s.tracking.as_ref().map(|t| (t.x, t.y, t.lost)),
        guide: s.guiding.state,
        error_px: s.guiding.error_px,
        dead: s.guiding.dead_reckoning,
        held: s.guiding.held,
    }
}

/// Runs the eclipse: `lead` seconds with the Moon far away, `ingress` seconds from first contact to the middle, `total` seconds held in the
/// middle, `egress` seconds back out, `tail` seconds after. Returns a sample every half second.
async fn eclipse(h: &Handle, sky: &SimSky, lead: f64, ingress: f64, total: f64, egress: f64, tail: f64) -> Vec<Sample> {
    eclipse_with(h, sky, "sim_eclipse", lead, ingress, total, egress, tail).await
}

async fn eclipse_with(h: &Handle, sky: &SimSky, control: &str, lead: f64, ingress: f64, total: f64, egress: f64, tail: f64) -> Vec<Sample> {
    let mut out = vec![];
    let t0 = Instant::now();
    let end = lead + ingress + total + egress + tail;
    // first contact is at progress 0 and the middle at 0.5: the Moon's path in progress is split evenly in time between ingress and egress
    let progress_at = |t: f64| -> f64 {
        if t < lead { 0.0 }
        else if t < lead + ingress { 0.5 * (t - lead) / ingress }
        else if t < lead + ingress + total { 0.5 }
        else if t < lead + ingress + total + egress { 0.5 + 0.5 * (t - lead - ingress - total) / egress }
        // after the last contact the Moon moves on (it does not stay tangent to the Sun's limb)
        else { 1.0 + 0.2 * ((t - lead - ingress - total - egress) / 10.0).min(1.0) }
    };
    let mut last = -1.0;
    while t0.elapsed().as_secs_f64() < end {
        let t = t0.elapsed().as_secs_f64();
        let p = progress_at(t);
        // the camera is told the Moon's place about ten times a second
        h.call(Command::SetControl { id: control.into(), value: p }).await.unwrap();
        if t - last >= 0.5 {
            last = t;
            out.push(sample(h, sky, t0, p));
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    out
}

fn dist(a: (f64, f64), b: (f64, f64)) -> f64 { (a.0 - b.0).hypot(a.1 - b.1) }

fn report(rows: &[Sample]) -> String {
    let mut s = String::from("   t  prog  truth(x,y)      sun(x,y,r)             tracker            guide  err  dead held  |sun-truth| |trk-truth|\n");
    for r in rows {
        let sun = r.sun.map(|v| format!("{:7.1},{:6.1},{:5.0}", v.0, v.1, v.2)).unwrap_or_else(|| "      none           ".into());
        let trk = r.tracker.map(|v| format!("{:7.1},{:6.1}{}", v.0, v.1, if v.2 { " LOST" } else { "     " })).unwrap_or_else(|| "      none        ".into());
        let ds = r.sun.map(|v| format!("{:7.1}", dist((v.0, v.1), r.truth))).unwrap_or_else(|| "      -".into());
        let dt = r.tracker.map(|v| format!("{:7.1}", dist((v.0, v.1), r.truth))).unwrap_or_else(|| "      -".into());
        let occ = r.occluder.map(|o| format!("{:7.1},{:6.1},{:4.0}{} off {:5.1}", o.0, o.1, o.2, if o.3 { "P" } else { " " }, dist((o.0, o.1), r.moon_truth))).unwrap_or_else(|| "none".into());
        s += &format!("{:5.1} {:4.2}  {:7.1},{:6.1}  {}  {}  {:7} {:4} {:5} {:5}  {} {}   moon {}\n", r.t, r.progress, r.truth.0, r.truth.1, sun, trk, r.guide, r.error_px.map_or("  - ".into(), |e| format!("{e:4.0}")), r.dead, r.held, ds, dt, occ);
    }
    s
}

#[tokio::test]
#[ignore = "diagnostic: prints the whole run (cargo test eclipse_run -- --ignored --nocapture)"]
async fn eclipse_run() {
    let (h, sky, dir) = start().await;
    guided_sun(&h).await;
    let rows = eclipse(&h, &sky, 80.0, 50.0, 0.0, 50.0, 20.0).await;
    eprintln!("{}", report(&rows));
    let _ = std::fs::remove_dir_all(dir);
}

/// How close a run came to `assert_held`'s limits, printed pass or fail, so a failure can be read against the passing runs. The outline's error at the
/// end of totality is the sum of two things: what it was when the guider began to dead reckon (the last fits of a thin crescent), and how far the true
/// Sun and the carried one moved apart after that (the learned drift against the simulated mount's).
fn margins(rows: &[Sample]) -> String {
    let err = |r: &Sample| r.sun.map_or(f64::NAN, |s| dist((s.0, s.1), r.truth));
    let worst = rows.iter().filter(|r| r.sun.is_some()).max_by(|a, b| err(a).total_cmp(&err(b)));
    let mut s = worst.map_or("no outline".into(), |r| format!("worst outline error {:.1} px at {:.0} s (progress {:.2})", err(r), r.t, r.progress));
    // the first stretch of dead reckoning (totality, or the beads)
    let dead: Vec<&Sample> = rows.iter().skip_while(|r| !r.dead).take_while(|r| r.dead).collect();
    if let (Some(a), Some(b)) = (dead.first(), dead.last()) {
        s += &format!("; dead reckoning from {:.0} s to {:.0} s, error {:.1} -> {:.1} px, the Sun moved ({:.1}, {:.1})", a.t, b.t, err(a), err(b), b.truth.0 - a.truth.0, b.truth.1 - a.truth.1);
        if let (Some(p), Some(q)) = (a.sun, b.sun) { s += &format!(", the outline ({:.1}, {:.1})", q.0 - p.0, q.1 - p.1); }
    }
    s
}

/// What an eclipse must not do to the picture the engine draws and the guider holds: the Sun stays where it is, the guider keeps guiding (on its
/// learned drift while the Sun is hidden) and never swings, the Moon is drawn where it is, and after the last contact everything is as it was.
fn assert_held(rows: &[Sample], what: &str) {
    eprintln!("{what}: {}", margins(rows));
    let first_cover = rows.iter().position(|r| r.progress > 0.0).unwrap();
    for r in rows.iter().filter(|r| r.t > 0.0) {
        // the model's outline and the tracker's position against the true Sun
        if let Some(s) = r.sun {
            let d = dist((s.0, s.1), r.truth);
            assert!(d < 20.0, "{what}: at {:.0} s (progress {:.2}) the outline is {d:.0} px from the Sun\n{}", r.t, r.progress, report(rows));
        }
        // while the Sun is being measured (not carried on) the outline and the tracker are close to it, not merely plausible
        if r.progress > 0.05 && r.progress < 0.40 {
            let t = r.tracker.unwrap_or_else(|| panic!("{what}: no tracker at {:.0} s\n{}", r.t, report(rows)));
            assert!(!t.2 && !r.dead && !r.held, "{what}: the tracker is lost or the guider dead-reckoning at {:.0} s (progress {:.2}), while a crescent is lit\n{}", r.t, r.progress, report(rows));
            let d = dist((t.0, t.1), r.truth);
            assert!(d < 12.0, "{what}: the tracker is {d:.0} px from the Sun at {:.0} s (progress {:.2})\n{}", r.t, r.progress, report(rows));
        }
        // the guider keeps guiding (dead reckoning counts) and its error never swings
        assert_eq!(r.guide, "guiding", "{what}: at {:.0} s the guider is {} (held {})\n{}", r.t, r.guide, r.held, report(rows));
        if let Some(e) = r.error_px { assert!(e < 40.0, "{what}: at {:.0} s the guiding error is {e:.0} px\n{}", r.t, report(rows)); }
    }
    // after the last contact the Sun is measured again and held at its target
    let end = rows.last().unwrap();
    assert!(!end.dead && !end.held && end.tracker.is_some_and(|t| !t.2), "{what}: the Sun is not found again\n{}", report(rows));
    assert!(dist((end.sun.unwrap().0, end.sun.unwrap().1), end.truth) < 10.0, "{what}: the outline is off the Sun at the end");
    let _ = first_cover;
}

#[tokio::test]
#[ignore = "long (about 4 minutes): run in CI with --ignored; cargo test eclipse_whole -- --ignored --nocapture"]
async fn eclipse_whole() {
    let (h, sky, dir) = start().await;
    guided_sun(&h).await;
    // a lead-in of 80 s guided: the guider learns the drift it will have to carry through totality (it needs a minute)
    let rows = eclipse(&h, &sky, 80.0, 50.0, 0.0, 50.0, 25.0).await;
    assert_held(&rows, "a total eclipse");
    // the Moon: seen across the bite while some of the Sun is lit, carried on in totality, gone after the last contact
    let measured: Vec<&Sample> = rows.iter().filter(|r| r.occluder.is_some_and(|o| !o.3) && r.progress > 0.1).collect();
    assert!(measured.len() > 20, "the Moon was fitted in {} samples only\n{}", measured.len(), report(&rows));
    for r in &measured {
        let o = r.occluder.unwrap();
        // the first seconds after a fit starts are rough; after that the Moon's edge is within a few pixels (an odd fit now and then is 25 to 30)
        if r.t > measured[0].t + 6.0 {
            assert!(dist((o.0, o.1), r.moon_truth) < 35.0, "the Moon is drawn {:.0} px from where it is at {:.0} s\n{}", dist((o.0, o.1), r.moon_truth), r.t, report(&rows));
        }
    }
    for r in rows.iter().filter(|r| r.dead && r.progress > 0.4 && r.progress < 0.6) {
        let o = r.occluder.expect("in totality the Moon is carried on");
        // measured or carried on, the Moon is drawn and is where it is
        assert!(dist((o.0, o.1), r.moon_truth) < 60.0, "the Moon is {:.0} px off at {:.0} s in totality\n{}", dist((o.0, o.1), r.moon_truth), r.t, report(&rows));
    }
    assert!(rows.last().unwrap().occluder.is_none(), "after the last contact the Moon is still drawn\n{}", report(&rows));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
#[ignore = "very long (about 10 minutes): the Sun side of a 6.5 minute totality; cargo test eclipse_long_totality -- --ignored --nocapture"]
async fn eclipse_long_totality() {
    let (h, sky, dir) = start().await;
    guided_sun(&h).await;
    // ingress, then the disc held covered for 6.5 minutes (a Moon that stops: harder for the Moon model, but it is the Sun side that is tested here),
    // then egress
    let rows = eclipse(&h, &sky, 80.0, 25.0, 390.0, 25.0, 25.0).await;
    // the Moon model runs on at the speed it learned while the (frozen) simulated one stands still, so only the Sun and the guider are held to account
    let rows: Vec<Sample> = rows.into_iter().map(|mut r| { r.occluder = None; r }).collect();
    assert_held(&rows, "a 6.5 minute totality");
    let _ = std::fs::remove_dir_all(dir);
}

/// One simulated Moon frame (scene 2, radius 300 px, centred at (640, 480)) at a phase and a stage of the lunar eclipse.
fn moon_frame(phase: f64, lunar: f64) -> skyctl_core::Frame {
    use skyctl_core::CameraDriver;
    let d = skyctl_camera::simulator::SimulatorDriver::new(SimSky::new());
    let mut cam = d.open("sim0").unwrap();
    cam.set_control("sim_scene", 2.0).unwrap();
    cam.set_control("sim_phase", phase).unwrap();
    cam.set_control("sim_lunar_eclipse", lunar).unwrap();
    cam.capture(Duration::from_secs(2)).unwrap()
}

fn describe(l: Option<skyctl_tracking::SunLocation>) -> String {
    l.map_or("none".into(), |l| format!("({:6.1},{:6.1}) r {:5.0}{} {}", l.pos.x, l.pos.y, l.radius, if l.partial { " partial" } else { "" }, l.fit_rms.map_or(String::new(), |r| format!("rms {r:.1}"))))
}

#[test]
#[ignore = "diagnostic: the Moon detector at every phase and through a lunar eclipse (cargo test moon_stages -- --ignored --nocapture)"]
fn moon_stages() {
    use skyctl_tracking::tracker::locate_moon;
    eprintln!("phase: with the optics' radius (300 px) / without   [truth (640, 480) r 300]");
    for i in 1..=19 {
        let ph = i as f64 / 20.0;
        let f = moon_frame(ph, 0.0);
        eprintln!("{ph:4.2}  {}   |   {}", describe(locate_moon(&f, Some(300.0))), describe(locate_moon(&f, None)));
    }
    eprintln!("lunar eclipse (full Moon):");
    for i in 0..=20 {
        let p = i as f64 / 20.0;
        let f = moon_frame(0.5, p);
        eprintln!("{p:4.2}  {}   |   {}", describe(locate_moon(&f, Some(300.0))), describe(locate_moon(&f, None)));
    }
}

/// The Moon's centre from the detector, with the optics' radius known, at every phase and through a lunar eclipse: the lit part's centroid is
/// not the disc's centre (a crescent's is 230 px off), so the disc's own limb must be what gives it. Frames only: fast.
#[test]
fn the_moons_centre_is_found_at_every_phase_and_through_a_lunar_eclipse() {
    use skyctl_tracking::tracker::locate_moon;
    let mut bad = vec![];
    let mut check = |what: String, f: skyctl_core::Frame, want: bool| {
        let got = locate_moon(&f, Some(300.0));
        match (want, got) {
            (true, Some(l)) if (l.pos.x - 640.0).hypot(l.pos.y - 480.0) < 14.0 && (l.radius - 300.0).abs() < 8.0 => {}
            (true, other) => bad.push(format!("{what}: {}", describe(other))),
            (false, None) => {}
            (false, other) => bad.push(format!("{what}: expected nothing, got {}", describe(other))),
        }
    };
    for i in 2..=18 { let ph = i as f64 / 20.0; check(format!("phase {ph:.2}"), moon_frame(ph, 0.0), true); }
    check("phase 0.00 (new)".into(), moon_frame(0.0, 0.0), false);
    for i in 0..=20 {
        let p = i as f64 / 20.0;
        // the middle of the shadow, where the Moon is a dim disc with no edge to see, gives nothing: the sun model holds the last place
        check(format!("lunar eclipse {p:.2}"), moon_frame(0.5, p), !(0.47..=0.53).contains(&p));
    }
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}

async fn moon_setup(h: &Handle) -> f64 {
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::SetProfile { id: "moon".into() }).await.unwrap();
    h.call(Command::SetControl { id: "sim_scene".into(), value: 2.0 }).await.unwrap();
    h.call(Command::SetOptics { focal_length_mm: Some(250.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await.unwrap();
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    // the simulated Moon is made the size the engine expects, so that the optics' radius is the truth
    let expected = h.status.borrow().optics.expected_radius_px.expect("an expected radius");
    h.call(Command::SetControl { id: "sim_zoom".into(), value: expected / 300.0 }).await.unwrap();
    expected
}

#[tokio::test]
#[ignore = "diagnostic: Disc-edge tracking of the simulated Moon at every phase (cargo test moon_tracking -- --ignored --nocapture)"]
async fn moon_tracking_stages() {
    let (h, sky, dir) = start().await;
    let expected = moon_setup(&h).await;
    eprintln!("expected radius {expected:.0} px");
    for ph in [0.5, 0.35, 0.25, 0.15, 0.65, 0.75, 0.85] {
        h.call(Command::StopTracking).await.unwrap();
        h.call(Command::SetControl { id: "sim_phase".into(), value: ph }).await.unwrap();
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let started = h.call(Command::StartTracking { mode: "limb".into(), x: None, y: None, radius: None }).await;
        tokio::time::sleep(Duration::from_millis(3500)).await;
        let off = sky.offset();
        let truth = (FRAME.0 / 2.0 + off.x, FRAME.1 / 2.0 + off.y);
        let s = h.status.borrow();
        eprintln!("phase {ph:.2}: started {:?}  tracker {:?}  sun {:?}  truth ({:.0}, {:.0})  error {}", started.is_ok(), s.tracking.as_ref().map(|t| (t.x.round(), t.y.round(), t.lost)), s.sun.map(|l| (l.pos.x.round(), l.pos.y.round(), l.radius.round())), truth.0, truth.1,
            s.tracking.as_ref().map_or("-".into(), |t| format!("{:.0} px", dist((t.x, t.y), truth))));
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
#[ignore = "diagnostic: prints a whole lunar eclipse through the engine (cargo test lunar_eclipse_run -- --ignored --nocapture)"]
async fn lunar_eclipse_run() {
    let (h, sky, dir) = start().await;
    moon_setup(&h).await;
    h.call(Command::SetControl { id: "sim_phase".into(), value: 0.5 }).await.unwrap();
    tokio::time::sleep(Duration::from_secs(2)).await;
    h.call(Command::StartTracking { mode: "limb".into(), x: None, y: None, radius: None }).await.unwrap();
    wait_for(&h, 15.0, "the tracker runs", |s| s.tracking.as_ref().is_some_and(|t| !t.lost)).await;
    let rows = eclipse_with(&h, &sky, "sim_lunar_eclipse", 8.0, 40.0, 0.0, 40.0, 10.0).await;
    eprintln!("{}", report(&rows));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
#[ignore = "about 2 minutes: run in CI with --ignored; cargo test lunar_eclipse_whole -- --ignored --nocapture"]
async fn lunar_eclipse_whole() {
    let (h, sky, dir) = start().await;
    // the Moon's apparent size follows the date (perigee to apogee is about 14 %): the simulated Moon is made the size the engine expects today
    let expected = moon_setup(&h).await;
    h.call(Command::SetControl { id: "sim_phase".into(), value: 0.5 }).await.unwrap();
    tokio::time::sleep(Duration::from_secs(2)).await;
    h.call(Command::StartTracking { mode: "limb".into(), x: None, y: None, radius: None }).await.unwrap();
    wait_for(&h, 15.0, "the tracker runs", |s| s.tracking.as_ref().is_some_and(|t| !t.lost)).await;
    let rows = eclipse_with(&h, &sky, "sim_lunar_eclipse", 8.0, 40.0, 0.0, 40.0, 10.0).await;
    // the Earth's shadow is a gradient, not a limb: the outline must not follow it (it is a long way from the Moon's centre), whatever the Moon
    // looks like, and in totality, when nothing can be measured, it stays where the Moon is
    for r in &rows {
        if let Some(s) = r.sun {
            let d = dist((s.0, s.1), r.truth);
            assert!(d < 15.0, "at {:.0} s (shadow {:.2}) the outline is {d:.0} px from the Moon\n{}", r.t, r.progress, report(&rows));
            assert!((s.2 - expected).abs() < 0.08 * expected, "the outline's radius is {:.0} (expected {expected:.0}) at {:.0} s\n{}", s.2, r.t, report(&rows));
        } else if r.t > 3.0 {
            panic!("the Moon's outline vanished at {:.0} s\n{}", r.t, report(&rows));
        }
    }
    let end = rows.last().unwrap();
    assert!(end.tracker.is_some_and(|t| !t.2), "the Moon is not tracked again after the shadow\n{}", report(&rows));
    let _ = std::fs::remove_dir_all(dir);
}

/// The eclipse mode and the eclipse trace, on a short bite (about 40 s): off shows nothing, auto shows the Moon once fits agree, starts the trace
/// (a session log with key frames) by itself, and off again switches it all off.
#[tokio::test]
async fn eclipse_mode_off_shows_nothing_and_auto_starts_the_trace_with_key_frames() {
    let (h, _sky, dir) = start().await;
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::SetProfile { id: "sun_ha".into() }).await.unwrap();
    h.call(Command::SetOptics { focal_length_mm: Some(242.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await.unwrap();
    // a made-up site, so there is an ephemeris to compare with (the real Moon is nowhere near the real Sun now)
    h.call(Command::SetSite { latitude: 0.0, longitude: 0.0 }).await.unwrap();
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    wait_for(&h, 15.0, "the Sun is found", |s| s.sun.is_some()).await;
    assert_eq!(h.status.borrow().eclipse_settings.mode, "auto");

    // off: a third of the Sun covered, and nothing is fitted, shown or traced
    h.call(Command::SetEclipse { mode: Some("off".into()), trace: None }).await.unwrap();
    h.call(Command::SetControl { id: "sim_eclipse".into(), value: 0.17 }).await.unwrap();
    tokio::time::sleep(Duration::from_secs(6)).await;
    {
        let s = h.status.borrow();
        assert!(s.occluder.is_none() && s.eclipse.is_none() && !s.session_log.enabled && s.eclipse_settings.mode == "off", "off shows nothing");
    }

    // auto: the Moon is drawn once three fits agree, the trace starts, and the key frames are saved
    h.call(Command::SetEclipse { mode: Some("auto".into()), trace: Some(true) }).await.unwrap();
    wait_for(&h, 25.0, "the Moon is fitted and shown", |s| s.occluder.is_some() && s.eclipse.as_ref().is_some_and(|e| e.state == "partial")).await;
    wait_for(&h, 15.0, "the trace runs by itself", |s| s.session_log.enabled && s.eclipse_settings.trace_running).await;
    wait_for(&h, 20.0, "a key frame is saved", |s| s.eclipse_settings.keyframes >= 1).await;
    assert!(h.status.borrow().notices.iter().any(|n| n.text.contains("collecting a debug trace")), "the owner is told");
    let day = std::fs::read_dir(dir.join("data").join("logs")).unwrap().flatten().next().expect("a logs day folder").path();
    let kf: Vec<_> = std::fs::read_dir(day.join("eclipse")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    assert!(kf.iter().any(|n| n.ends_with(".png")) && kf.iter().any(|n| n.ends_with(".json")), "key frame and its note: {kf:?}");
    let note: serde_json::Value = serde_json::from_slice(&std::fs::read(day.join("eclipse").join(kf.iter().find(|n| n.ends_with(".json")).unwrap())).unwrap()).unwrap();
    assert!(note["eclipse"]["state"] == "partial" && note["occluder"]["r"].as_f64().unwrap_or(0.0) > 250.0, "the note says what we believed: {note}");
    let log = std::fs::read_dir(&day).unwrap().flatten().find(|e| e.file_name().to_string_lossy().starts_with("session_") && e.file_name().to_string_lossy().ends_with(".jsonl")).expect("the session log");
    h.call(Command::SetSessionLog { enabled: false, frame_every_s: None }).await.unwrap(); // flushes
    let text = std::fs::read_to_string(log.path()).unwrap();
    assert!(text.contains("\"eclipse\":{") && text.contains("\"occluder\":{"), "the session lines carry the eclipse state and the Moon");

    // off again: everything is switched off at once
    h.call(Command::SetEclipse { mode: Some("off".into()), trace: None }).await.unwrap();
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(h.status.borrow().occluder.is_none() && h.status.borrow().eclipse.is_none());
    h.call(Command::SetControl { id: "sim_eclipse".into(), value: 0.0 }).await.unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

/// The next eclipse at the site: refused without a site, and with one an answer in the same shape whatever the date is.
#[tokio::test]
async fn the_next_eclipse_needs_a_site_and_answers_in_one_shape() {
    let (h, _sky, dir) = start().await;
    let e = h.call(Command::EclipseNext { days: 800.0 }).await.unwrap_err();
    assert!(e.contains("site is not set"), "{e}");
    h.call(Command::SetSite { latitude: 25.5, longitude: 33.16 }).await.unwrap();
    let r = h.call(Command::EclipseNext { days: 3000.0 }).await.unwrap();
    assert!(r["now"].as_f64().unwrap() > 1.7e9);
    // eight years at a place on the path of the 2027 total eclipse always holds an eclipse that is above the horizon
    assert_eq!(r["found"], true, "{r}");
    assert!(["partial", "total", "annular"].contains(&r["kind"].as_str().unwrap()));
    let (c1, max, c4) = (r["c1"].as_f64().unwrap(), r["max"].as_f64().unwrap(), r["c4"].as_f64().unwrap());
    assert!(c1 < max && max < c4 && c4 - c1 < 4.0 * 3600.0, "{r}");
    assert!(r["obscuration"].as_f64().unwrap() > 0.0 && r["accuracy_s"].as_f64().unwrap() <= 5.0);
    let _ = std::fs::remove_dir_all(dir);
}

/// A rehearsed eclipse through the real tracker and Moon model, fast (about 70 s): refused without the simulated camera, the Moon is seen and drawn, the
/// eclipse ends by itself and the rehearsal with it; a shallow partial one can be stopped.
#[tokio::test]
#[ignore = "long (about 90 s): run in CI with the eclipse simulations; cargo test eclipse_rehearsal -- --ignored --nocapture"]
async fn eclipse_rehearsal() {
    let (h, _sky, dir) = start().await;
    let e = h.call(Command::EclipseRehearsal { action: "start".into(), mode: None, totality_s: None, depth_pct: None, speed: None }).await.unwrap_err();
    assert!(e.contains("simulated camera"), "{e}");
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::SetProfile { id: "sun_ha".into() }).await.unwrap();
    h.call(Command::SetOptics { focal_length_mm: Some(242.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await.unwrap();
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    wait_for(&h, 15.0, "the Sun is found", |s| s.sun.is_some()).await;

    // a total eclipse with 30 s of totality at 60 times the speed: 630 s of eclipse in about 10 s, between 20 s of lead and 40 s of tail
    let r = h.call(Command::EclipseRehearsal { action: "start".into(), mode: Some("total".into()), totality_s: Some(30.0), depth_pct: None, speed: Some(60.0) }).await.unwrap();
    assert!(r["wall_total_s"].as_f64().unwrap() > 60.0 && r["wall_total_s"].as_f64().unwrap() < 80.0, "{r}");
    assert!(h.call(Command::EclipseRehearsal { action: "start".into(), mode: None, totality_s: None, depth_pct: None, speed: None }).await.unwrap_err().contains("already running"));
    let (mut saw_moon, mut max_progress) = (false, 0.0f64);
    // the Moon is drawn for a part of the crossing only; a look every 250 ms can miss all of it on a runner that is short of CPU (the rehearsal then took 150 s
    // instead of 90 and the test saw no Moon at all). A watcher sees every published status.
    let moon_seen = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let watcher = {
        let (mut rx, flag) = (h.status.clone(), moon_seen.clone());
        tokio::spawn(async move { while rx.changed().await.is_ok() { if rx.borrow().occluder.is_some() { flag.store(true, std::sync::atomic::Ordering::SeqCst); } } })
    };
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < 110.0 * crate::engine::test_slack() {
        tokio::time::sleep(Duration::from_millis(250)).await;
        let s = h.status.borrow();
        let Some(rh) = s.rehearsal.as_ref() else { break };
        saw_moon |= moon_seen.load(std::sync::atomic::Ordering::SeqCst);
        max_progress = max_progress.max(rh.progress);
        assert!(s.sun.is_some() || rh.phase == "totality", "the Sun was lost at {:.0}% ({})", rh.progress * 100.0, rh.phase);
    }
    // (totality lasts half a second of the wall clock at this speed: the progress, not the phase, says it went through)
    watcher.abort();
    saw_moon |= moon_seen.load(std::sync::atomic::Ordering::SeqCst);
    assert!(saw_moon && max_progress > 0.95, "the Moon was drawn ({saw_moon}) and the eclipse went through to {max_progress}");
    assert!(h.status.borrow().rehearsal.is_none(), "the rehearsal ended by itself");
    // the eclipse ended with it: the whole Sun was seen again (a few seconds after the Moon had gone)
    wait_for(&h, 25.0, "the Moon is gone", |s| s.occluder.is_none() && s.eclipse.is_none()).await;

    // a shallow partial eclipse (30 percent) can be stopped part way
    h.call(Command::EclipseRehearsal { action: "start".into(), mode: Some("partial".into()), totality_s: None, depth_pct: Some(30.0), speed: Some(60.0) }).await.unwrap();
    wait_for(&h, 15.0, "the partial rehearsal runs", |s| s.rehearsal.as_ref().is_some_and(|r| r.mode == "partial")).await;
    h.call(Command::EclipseRehearsal { action: "stop".into(), mode: None, totality_s: None, depth_pct: None, speed: None }).await.unwrap();
    assert!(h.status.borrow().rehearsal.is_none());
    assert!(h.call(Command::EclipseRehearsal { action: "stop".into(), mode: None, totality_s: None, depth_pct: None, speed: None }).await.unwrap_err().contains("no rehearsal"));
    let _ = std::fs::remove_dir_all(dir);
}

/// Tell the mount that where it points now is where the Sun is: refused without a mount or a site, refused when the mount has the wrong idea of the
/// Sun's place by degrees (the wrong object), and when it is a few arcminutes off the mount's model is corrected and says by how much.
#[tokio::test]
async fn a_sync_corrects_the_mounts_idea_of_where_the_sun_is() {
    let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
    let _g = SOLVE_TESTS.lock().unwrap_or_else(|e| e.into_inner()); // the solver's answers are global (the mount's pointing is per engine)
    let (h, sky, dir) = start().await;
    let e = h.call(Command::MountSync { target: "sun".into(), allow_unsynced_clock: true, centred: false }).await.unwrap_err();
    assert!(e.contains("no mount connected"), "{e}");
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    assert!(h.status.borrow().mount.as_ref().unwrap().can_sync);
    let e = match h.call(Command::MountSync { target: "sun".into(), allow_unsynced_clock: true, centred: false }).await { Err(e) => e, Ok(v) => panic!("the sync was not refused for want of a site: {v}; the site is set: {}", h.status.borrow().site.is_some()) };
    assert!(e.contains("site"), "{e}");
    // a site where it is about eleven in the morning by the Sun now, whatever the time: the Sun is up and an hour before the meridian
    let utc_h = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() % 86400.0 / 3600.0;
    let lon = (((11.0 - utc_h) * 15.0 + 180.0).rem_euclid(360.0)) - 180.0;
    h.call(Command::SetSite { latitude: 20.0, longitude: lon }).await.unwrap();
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::SetProfile { id: "sun_ha".into() }).await.unwrap();
    h.call(Command::SetOptics { focal_length_mm: Some(242.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    wait_for(&h, 15.0, "the Sun is found", |s| s.sun.is_some()).await;
    // a Go to puts the mount on the Sun (and notes which side of the meridian); wait for it to stop moving
    h.call(Command::MountGoto { target: "sun".into(), allow_unsynced_clock: true, allow_below_horizon: false }).await.unwrap();
    wait_for(&h, 20.0, "the Go to is done", |s| s.goto.is_none() && s.mount.as_ref().is_some_and(|m| m.slewing != Some(true))).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let (ra, dec) = skyctl_tracking::solar::sun_equatorial(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64());

    // the mount thinks it points degrees away: the sync goes through anyway and says how far off it was
    skyctl_mount::simulator::set_sim_pointing(&sky, ra + 2.0, dec);
    let r = h.call(Command::MountSync { target: "sun".into(), allow_unsynced_clock: true, centred: false }).await.unwrap();
    assert!(r["before_arcmin"].as_f64().unwrap() > 600.0, "{r}");
    assert!(r["after_arcmin"].as_f64().unwrap() < 1.0, "{r}");

    // a few arcminutes off (0.01 hour of right ascension is 9 arcminutes): corrected, and it says how far off it was
    skyctl_mount::simulator::set_sim_pointing(&sky, ra + 0.01, dec);
    let r = h.call(Command::MountSync { target: "sun".into(), allow_unsynced_clock: true, centred: false }).await.unwrap();
    let before = r["before_arcmin"].as_f64().unwrap();
    assert!((before - 9.0 * dec.to_radians().cos()).abs() < 1.5, "the model was {before} arcminutes off");
    assert!(r["after_arcmin"].as_f64().unwrap() < 1.0, "synced: {r}");
    assert!(h.status.borrow().notices.iter().any(|n| n.text.contains("The mount is synced to the Sun")));
    let _ = std::fs::remove_dir_all(dir);
}

/// The Moon larger than the field has no limb to find (#218): the person says the middle of the picture is the Moon's centre and the mount is told
/// where the ephemeris puts the Moon's centre. Only for the Moon, only with a camera open (the middle of ITS picture), and the same refusals and the
/// same correction as any sync; no detection is needed, so it works with the Moon nowhere in the picture.
#[tokio::test]
async fn a_sync_on_the_middle_of_the_picture_tells_the_mount_where_the_moons_centre_is() {
    let _turn = crate::engine::real_time_turn().await;
    let _g = SOLVE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
    let (h, sky, dir) = start().await;
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
    // a site where the Moon is up now, whatever the time: the best of twelve longitudes
    let moon_alt = |lon: f64| skyctl_tracking::bodies::altitude_azimuth(skyctl_tracking::bodies::Body::Moon, now(), 20.0, lon).2;
    let lon = (0..12).map(|i| -180.0 + 30.0 * i as f64).max_by(|a, b| moon_alt(*a).total_cmp(&moon_alt(*b))).unwrap();
    assert!(moon_alt(lon) > 5.0, "the Moon is up somewhere: {}", moon_alt(lon));
    h.call(Command::SetSite { latitude: 20.0, longitude: lon }).await.unwrap();
    h.call(Command::SetProfile { id: "moon".into() }).await.unwrap();
    // no camera open: there is no picture whose middle could be the Moon's centre
    let e = h.call(Command::MountSync { target: "moon".into(), allow_unsynced_clock: true, centred: true }).await.unwrap_err();
    assert!(e.contains("no camera"), "{e}");
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    // the size of the picture is known from the first frame on (a command is served after the frame in hand on one thread, and at once on the camera thread)
    wait_for(&h, 15.0, "the first picture", |st| st.camera.as_ref().is_some_and(|c| c.width > 0 && c.picture_ready)).await;
    // only the Moon: for the Sun and the planets the detector finds the disc
    let e = h.call(Command::MountSync { target: "sun".into(), allow_unsynced_clock: true, centred: true }).await.unwrap_err();
    assert!(e.contains("only be taken as the centre of the Moon"), "{e}");
    // the mount thinks it points 9 arcminutes of right ascension off the Moon's centre: the sync puts it right and says how far off it was
    let (ra, dec) = skyctl_tracking::bodies::equatorial(skyctl_tracking::bodies::Body::Moon, now(), 20.0, lon);
    skyctl_mount::simulator::set_sim_pointing(&sky, ra + 0.01, dec);
    let r = h.call(Command::MountSync { target: "moon".into(), allow_unsynced_clock: true, centred: true }).await.unwrap();
    let before = r["before_arcmin"].as_f64().unwrap();
    assert!((before - 9.0 * dec.to_radians().cos()).abs() < 2.0, "the model was {before} arcminutes off the Moon's centre");
    assert!(r["after_arcmin"].as_f64().unwrap() < 1.0, "synced: {r}");
    assert_eq!(r["centred"], true);
    assert!(r["centre_offset_px"].as_f64().unwrap() < 1.0, "the middle of the picture is on the axis: {r}");
    assert!(h.status.borrow().notices.iter().any(|n| n.text.contains("The mount is synced to the Moon (the middle of the picture taken as its centre)")));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_meridian_rule_refuses_a_sync_after_the_mount_has_tracked_across() {
    // an hour east then, an hour west now: across; the same side: fine; both at the meridian: fine
    assert!(super::engine::crossed_meridian(-1.0, 1.0));
    assert!(super::engine::crossed_meridian(0.5, -0.1));
    assert!(!super::engine::crossed_meridian(-1.0, -0.2));
    assert!(!super::engine::crossed_meridian(0.01, -0.01));
    // the hour angle wraps to -12 .. 12
    assert!((super::engine::hour_angle_wrapped(1.0, 23.0) - 2.0).abs() < 1e-9);
    assert!((super::engine::hour_angle_wrapped(23.0, 1.0) + 2.0).abs() < 1e-9);
}


/// Issue #133: an annular eclipse. The Moon (0.9 of the Sun's radius) is wholly inside the Sun's outline: no bite on the limb, a dark disc in the middle.
/// The Moon is fitted and drawn as a disc inside the disc, at its own size, not taken for a hole in the Sun.
#[tokio::test]
async fn an_annular_moon_inside_the_sun_is_fitted_as_a_disc_inside_the_disc() {
    let (h, _sky, dir) = start().await;
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::SetProfile { id: "sun_ha".into() }).await.unwrap();
    h.call(Command::SetOptics { focal_length_mm: Some(242.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await.unwrap();
    h.call(Command::SetSite { latitude: 0.0, longitude: 0.0 }).await.unwrap();
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    wait_for(&h, 15.0, "the Sun is found", |s| s.sun.is_some()).await;
    h.call(Command::SetEclipse { mode: Some("force".into()), trace: None }).await.unwrap();
    h.call(Command::SetControl { id: "sim_moon_ratio".into(), value: 0.9 }).await.unwrap();
    // the middle of the annular phase: the Moon's centre on the Sun's
    h.call(Command::SetControl { id: "sim_eclipse".into(), value: 0.5 }).await.unwrap();
    wait_for(&h, 30.0, "the Moon is fitted inside the Sun", |s| s.occluder.is_some()).await;
    let (sun, moon) = {
        let s = h.status.borrow();
        let o = s.occluder.as_ref().unwrap();
        (s.sun.as_ref().map(|u| (u.pos.x, u.pos.y, u.radius)).unwrap(), (o.x, o.y, o.r))
    };
    wait_for(&h, 10.0, "the state says annular", |s| s.eclipse.as_ref().is_some_and(|e| e.state == "annular")).await;
    let ob = h.status.borrow().eclipse.as_ref().and_then(|e| e.measured_obscuration).unwrap();
    assert!((ob - 0.81).abs() < 0.08, "the Moon covers 0.9 squared of the Sun: {ob:.2}");
    assert!((moon.2 / sun.2 - 0.9).abs() < 0.08, "the Moon's radius over the Sun's is {:.2}, expected 0.9 (moon {moon:?}, sun {sun:?})", moon.2 / sun.2);
    assert!(((moon.0 - sun.0).powi(2) + (moon.1 - sun.1).powi(2)).sqrt() < 25.0, "the Moon is not in the middle of the Sun (moon {moon:?}, sun {sun:?})");
    // a thinner ring (the real ones are 1 to 10 percent of the Sun's radius wide): 5 percent still has the Moon measured, and the Sun's own size and place
    // stay right (from the whole outer limb, not from the area of the ring, which would give a Sun a third of the size)
    h.call(Command::SetControl { id: "sim_moon_ratio".into(), value: 0.95 }).await.unwrap();
    wait_for(&h, 30.0, "the 5 percent ring's Moon is measured", |s| match (s.occluder.as_ref(), s.sun.as_ref()) {
        (Some(o), Some(u)) => (o.r / u.radius - 0.95).abs() < 0.04 && !o.predicted && (u.radius - 300.0).abs() < 15.0,
        _ => false,
    }).await;
    // 3 percent: the Moon is no longer measured (carried on), but the Sun is still the whole Sun
    h.call(Command::SetControl { id: "sim_moon_ratio".into(), value: 0.97 }).await.unwrap();
    wait_for(&h, 30.0, "the Sun stays the whole Sun with a 3 percent ring", |s| s.sun.as_ref().is_some_and(|u| (u.radius - 300.0).abs() < 15.0 && !(u.pos.x < 0.0))).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(h.status.borrow().sun.as_ref().is_some_and(|u| (u.radius - 300.0).abs() < 15.0), "the Sun's radius held with the thin ring");
    let _ = std::fs::remove_dir_all(dir);
}

/// Issue #133: an annular eclipse rehearsed through the real tracker and Moon model (about 90 s): the Sun is never lost (a ring is always left), the Moon
/// is fitted and drawn, and the rehearsal and the Moon end by themselves.
#[tokio::test]
#[ignore = "long (about 90 s): run in CI with the eclipse simulations; cargo test eclipse_rehearsal -- --ignored --nocapture"]
async fn annular_eclipse_rehearsal() {
    let (h, _sky, dir) = start().await;
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::SetProfile { id: "sun_ha".into() }).await.unwrap();
    h.call(Command::SetOptics { focal_length_mm: Some(242.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await.unwrap();
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    wait_for(&h, 15.0, "the Sun is found", |s| s.sun.is_some()).await;
    // 30 s of ring at 60 times the speed (the Moon's radius is 0.95 of the Sun's, so the ring phase is about 2.6 percent of first to last contact)
    h.call(Command::EclipseRehearsal { action: "start".into(), mode: Some("annular".into()), totality_s: Some(30.0), depth_pct: None, speed: Some(60.0) }).await.unwrap();
    let (mut saw_moon, mut max_progress) = (false, 0.0f64);
    // a watcher sees every published status: a look every 250 ms can miss the Moon on a runner that is short of CPU
    let moon_seen = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let watcher = {
        let (mut rx, flag) = (h.status.clone(), moon_seen.clone());
        tokio::spawn(async move { while rx.changed().await.is_ok() { if rx.borrow().occluder.is_some() { flag.store(true, std::sync::atomic::Ordering::SeqCst); } } })
    };
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < 120.0 * crate::engine::test_slack() {
        tokio::time::sleep(Duration::from_millis(250)).await;
        let s = h.status.borrow();
        let Some(rh) = s.rehearsal.as_ref() else { break };
        saw_moon |= moon_seen.load(std::sync::atomic::Ordering::SeqCst);
        max_progress = max_progress.max(rh.progress);
        assert!(s.sun.is_some(), "the Sun was lost at {:.0}% ({}): a ring is always left", rh.progress * 100.0, rh.phase);
    }
    watcher.abort();
    saw_moon |= moon_seen.load(std::sync::atomic::Ordering::SeqCst);
    assert!(saw_moon && max_progress > 0.95, "the Moon was drawn ({saw_moon}) and the eclipse went through to {max_progress}");
    // (the ring lasts half a second of the wall clock at this speed: too short to catch by polling; the state `annular` is checked at a standstill in
    // `an_annular_moon_inside_the_sun_is_fitted_as_a_disc_inside_the_disc`)
    assert!(h.status.borrow().rehearsal.is_none(), "the rehearsal ended by itself");
    wait_for(&h, 25.0, "the Moon is gone", |s| s.occluder.is_none() && s.eclipse.is_none()).await;
    // the camera's Moon is back to its own size for whatever comes next
    assert!(h.status.borrow().camera.as_ref().unwrap().controls.iter().any(|c| c.id == "sim_moon_ratio" && (c.value - 1.1).abs() < 1e-6));
    let _ = std::fs::remove_dir_all(dir);
}

/// Issue #134, the exposure change at second contact: in totality the exposure is raised to see the corona (here 40 times) and brought back before the
/// Moon moves on. The picture is bright again while the Sun is still covered, and dark again with a brighter exposure after: the darkness rules must not
/// take the corona for the Sun, lose the guider, or fail to find the Sun after third contact.
#[tokio::test]
#[ignore = "long (about 5 minutes): run in CI with --ignored; cargo test eclipse_whole -- --ignored --nocapture"]
async fn eclipse_whole_with_an_exposure_change_in_totality() {
    let (h, sky, dir) = start().await;
    guided_sun(&h).await;
    // 80 s lead, 50 s ingress, 30 s of totality (the change is made 8 s into it and undone 14 s later), 50 s egress, 25 s tail
    let (h2, normal) = (h.clone(), h.status.borrow().camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == "exposure_us").map(|c| c.value)).unwrap_or(2000.0));
    let change = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs_f64(80.0 + 50.0 + 8.0)).await;
        h2.call(Command::SetControl { id: "exposure_us".into(), value: normal * 40.0 }).await.unwrap();
        tokio::time::sleep(Duration::from_secs(14)).await;
        h2.call(Command::SetControl { id: "exposure_us".into(), value: normal }).await.unwrap();
    });
    let rows = eclipse(&h, &sky, 80.0, 50.0, 30.0, 50.0, 25.0).await;
    let _ = change.await;
    assert_held(&rows, "a total eclipse with the exposure raised in totality");
    let _ = std::fs::remove_dir_all(dir);
}

/// The progress of the simulated Moon at time `t` along a piecewise linear schedule of (time, progress) knots (held at the last one after it).
fn schedule_progress(knots: &[(f64, f64)], t: f64) -> f64 {
    let Some(i) = knots.iter().position(|k| k.0 > t) else { return knots.last().unwrap().1 };
    if i == 0 { return knots[0].1; }
    let ((t0, p0), (t1, p1)) = (knots[i - 1], knots[i]);
    p0 + (p1 - p0) * (t - t0) / (t1 - t0)
}

/// Runs the simulated eclipse along `knots` for `end` seconds, a sample every half second (like `eclipse_with`, with the Moon's pace set by the schedule).
async fn eclipse_scheduled(h: &Handle, sky: &SimSky, knots: &[(f64, f64)], end: f64) -> Vec<Sample> {
    let (mut out, t0, mut last) = (vec![], Instant::now(), -1.0);
    while t0.elapsed().as_secs_f64() < end {
        let t = t0.elapsed().as_secs_f64();
        let p = schedule_progress(knots, t);
        h.call(Command::SetControl { id: "sim_eclipse".into(), value: p }).await.unwrap();
        if t - last >= 0.5 {
            last = t;
            out.push(sample(h, sky, t0, p));
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    out
}

/// Issue #134: Baily's beads and the diamond ring at both inner contacts, and the exposure raised for the corona exactly there. The simulated Moon crawls
/// through the 6 px where its limb's valleys let the Sun through as separate beads (a crescent of a few pixels breaking into points, then one, then the
/// glare and the chromosphere), 15 s at each contact, with totality between. The exposure is raised 40 times as the last bead goes (the owner's plan: the
/// diamond ring is the signal) and lowered again a few seconds before the first bead of the third contact. What must hold: the outline stays on the Sun
/// through the beads (the detector finds short arcs or specks there), the guider never swings and carries through totality, and the Sun is found again.
///
/// Found while writing it: with a LANE recording (a disc lane and a masked 40 ms corona lane alternating) started in the partial phase, the outline was
/// 21 to 55 px off the Sun from 100 s on, before any bead (progress 0.39): not examined here, the lane recording is left out of this test.
#[tokio::test]
#[ignore = "long (about 3.5 minutes): run in CI with --ignored; cargo test eclipse_beads -- --ignored --nocapture"]
async fn eclipse_beads_and_the_diamond_ring_with_the_exposure_raised_between_them() {
    let (h, sky, dir) = start().await;
    guided_sun(&h).await;
    // the Moon's centre is |1 - 2p| * 630 px from the Sun's: 2nd contact (no crescent left) at p = 0.4762, the beads between p = 0.4725 and 0.4775
    let knots = [(0.0, 0.0), (80.0, 0.0), (105.0, 0.4725), (120.0, 0.4775), (124.0, 0.5), (132.0, 0.5), (136.0, 0.5225), (151.0, 0.5275), (176.0, 1.0), (190.0, 1.2)];
    let normal = h.status.borrow().camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == "exposure_us").map(|c| c.value)).unwrap_or(2000.0);
    let h2 = h.clone();
    let change = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs_f64(119.0)).await; // as the last bead goes
        h2.call(Command::SetControl { id: "exposure_us".into(), value: normal * 40.0 }).await.unwrap();
        tokio::time::sleep(Duration::from_secs(14)).await; // before the third contact's first bead
        h2.call(Command::SetControl { id: "exposure_us".into(), value: normal }).await.unwrap();
    });
    let rows = eclipse_scheduled(&h, &sky, &knots, 190.0).await;
    let _ = change.await;
    assert_held(&rows, "a total eclipse through the beads and the diamond ring with the corona exposure");
    let _ = std::fs::remove_dir_all(dir);
}

/// The simulated mount's "stop short" hook is one value for the whole process: the tests that use it take turns.

fn goto_residual_events(dir: &std::path::Path) -> Vec<serde_json::Value> {
    fn find(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() { find(&p, out) } else if p.file_name().is_some_and(|n| n == "events.jsonl") { out.push(p) }
        }
    }
    let mut files = Vec::new();
    find(dir, &mut files);
    files.iter().filter_map(|f| std::fs::read_to_string(f).ok()).flat_map(|t| t.lines().filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok()).collect::<Vec<_>>())
        .filter(|v| v["event"] == "goto_residual").map(|v| v["detail"].clone()).collect()
}

/// A Go to the Moon where the mount stops short: when it has stopped the engine reads where the mount says it points, finds the Moon is elsewhere
/// and sends the Go to again; the second landing is exact, so it stops there. Both looks are in the event log with their residual.
#[tokio::test]
async fn a_go_to_the_moon_that_stops_short_is_sent_again_and_the_residual_is_logged() {
    let _turn = SOLVE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
    let (h, sky, dir) = start().await;
    h.call(Command::SetSite { latitude: 20.0, longitude: 10.0 }).await.unwrap();
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    skyctl_mount::simulator::set_sim_goto_shortfall(&sky, 0.05, 0.0); // 0.05 hour is 45 arcminutes of right ascension
    h.call(Command::MountGoto { target: "moon".into(), allow_unsynced_clock: true, allow_below_horizon: true }).await.unwrap();
    wait_for(&h, 40.0, "the Go to is done", |s| s.goto.is_none() && s.mount.as_ref().is_some_and(|m| m.slewing != Some(true) && m.tracking)).await;
    let t0 = Instant::now();
    let mut ev = goto_residual_events(&dir);
    while ev.len() < 2 && t0.elapsed().as_secs_f64() < 5.0 {
        tokio::time::sleep(Duration::from_millis(200)).await;
        ev = goto_residual_events(&dir);
    }
    assert_eq!(ev.len(), 2, "{ev:?}");
    assert_eq!((ev[0]["attempt"].as_u64(), ev[0]["sent_again"].as_bool()), (Some(0), Some(true)), "{ev:?}");
    assert!(ev[0]["residual_arcsec"].as_f64().unwrap() > 1000.0, "{ev:?}");
    assert_eq!((ev[1]["attempt"].as_u64(), ev[1]["sent_again"].as_bool()), (Some(1), Some(false)), "{ev:?}");
    assert!(ev[1]["residual_arcsec"].as_f64().unwrap() < 15.0, "the second landing is on the Moon: {ev:?}");
    let _ = std::fs::remove_dir_all(dir);
}

/// The Go to card on the picture needs where it goes, where the mount was and how far is left; the mount sent again says it is on its second step.
#[tokio::test]
async fn a_go_to_says_where_it_goes_where_it_was_and_how_far_is_left() {
    let _turn = SOLVE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
    let (h, sky, dir) = start().await;
    h.call(Command::SetSite { latitude: 20.0, longitude: 10.0 }).await.unwrap();
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    skyctl_mount::simulator::set_sim_goto_shortfall(&sky, 0.05, 0.0);
    h.call(Command::MountGoto { target: "moon".into(), allow_unsynced_clock: true, allow_below_horizon: true }).await.unwrap();
    wait_for(&h, 10.0, "the Go to is reported with its target", |s| s.goto.as_ref().is_some_and(|g| g.distance_deg.is_some())).await;
    let g = h.status.borrow().goto.clone().unwrap();
    assert_eq!(g.target, "moon");
    assert!((0.0..24.0).contains(&g.ra_hours) && (-90.0..=90.0).contains(&g.dec_deg), "{g:?}");
    assert!(g.from_ra_hours.is_some() && g.from_dec_deg.is_some(), "where the mount was: {g:?}");
    assert!(g.distance_deg.unwrap() >= 0.0 && g.attempt == 0, "{g:?}");
    // the mount stops 45 arcminutes short, is sent again, and the card says it is the second step
    let t0 = Instant::now();
    let mut most = 0u8;
    while t0.elapsed().as_secs_f64() < 40.0 {
        match h.status.borrow().goto.as_ref() {
            Some(g) => most = most.max(g.attempt),
            None => break,
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    assert!(h.status.borrow().goto.is_none(), "the Go to ends");
    assert_eq!(most, 1, "the card saw the second step");
    let _ = std::fs::remove_dir_all(dir);
}

/// A mount that lands right is not sent again, and a reading that is far from the target (not comparable) is not chased; the Sun is never looked at twice.
#[tokio::test]
async fn a_go_to_that_lands_right_or_is_nonsense_is_not_sent_again_and_the_sun_is_left_alone() {
    let _turn = SOLVE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
    let (h, sky, dir) = start().await;
    // a site where the Sun is up whatever the time (about eleven in the morning by the Sun now)
    let utc_h = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() % 86400.0 / 3600.0;
    let lon = (((11.0 - utc_h) * 15.0 + 180.0).rem_euclid(360.0)) - 180.0;
    h.call(Command::SetSite { latitude: 20.0, longitude: lon }).await.unwrap();
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    // exact landing: one look, nothing sent
    h.call(Command::MountGoto { target: "jupiter".into(), allow_unsynced_clock: true, allow_below_horizon: true }).await.unwrap();
    wait_for(&h, 40.0, "the Go to is done", |s| s.goto.is_none() && s.mount.as_ref().is_some_and(|m| m.slewing != Some(true) && m.tracking)).await;
    // three hours off: more than the limit, so it is not believed and not chased
    skyctl_mount::simulator::set_sim_goto_shortfall(&sky, 3.0, 0.0);
    h.call(Command::MountGoto { target: "moon".into(), allow_unsynced_clock: true, allow_below_horizon: true }).await.unwrap();
    wait_for(&h, 40.0, "the second Go to is done", |s| s.goto.is_none() && s.mount.as_ref().is_some_and(|m| m.slewing != Some(true) && m.tracking)).await;
    // the Sun with a shortfall: no look at all
    skyctl_mount::simulator::set_sim_goto_shortfall(&sky, 0.05, 0.0);
    h.call(Command::MountGoto { target: "sun".into(), allow_unsynced_clock: true, allow_below_horizon: true }).await.unwrap();
    wait_for(&h, 40.0, "the Sun Go to is done", |s| s.goto.is_none() && s.mount.as_ref().is_some_and(|m| m.slewing != Some(true) && m.tracking)).await;
    let t0 = Instant::now();
    let mut ev = goto_residual_events(&dir);
    while ev.len() < 2 && t0.elapsed().as_secs_f64() < 5.0 {
        tokio::time::sleep(Duration::from_millis(200)).await;
        ev = goto_residual_events(&dir);
    }
    tokio::time::sleep(Duration::from_millis(600)).await;
    ev = goto_residual_events(&dir);
    assert_eq!(ev.len(), 2, "one look at Jupiter, one at the Moon, none at the Sun: {ev:?}");
    assert!(ev.iter().all(|e| e["sent_again"] == false), "{ev:?}");
    assert!(ev[0]["residual_arcsec"].as_f64().unwrap() < 15.0, "{ev:?}");
    assert!(ev[1]["residual_arcsec"].as_f64().unwrap() > 7200.0, "{ev:?}");
    let _ = std::fs::remove_dir_all(dir);
}

/// The simulated solver's sky and scale (`platesolve::set_sim_sky`, `set_sim_scale`) are process-global: the tests that set them take this lock.
pub(crate) static SOLVE_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A plate solve measures the picture's scale, and that is the same suggestion the size of a disc gives: the effective focal length (and so the
/// Barlow or reducer factor) the picture implies, kept per sensor pixel so a change of binning does not spoil it. A blind solve works without the scale.
#[tokio::test]
async fn a_solve_measures_the_scale_and_suggests_the_focal_length_the_stars_imply() {
    let _g = SOLVE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
    let (h, _sky, dir) = start().await;
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::SetProfile { id: "moon".into() }).await.unwrap();
    h.call(Command::SetOptics { focal_length_mm: Some(2800.0), focal_multiplier: 1.0, pixel_size_um: Some(3.76), binning: 1 }).await.unwrap();
    wait_for(&h, 15.0, "a picture", |s| s.camera.as_ref().is_some_and(|c| c.width > 0) && s.solver.ready).await;
    assert!(h.status.borrow().optics.measured_source.is_none() || h.status.borrow().optics.measured_source == Some("disc"));
    // the stars say 0.5 arcsec per pixel: with 3.76 um pixels that is 1551 mm, a 0.554x factor on the 2800 mm entered
    crate::platesolve::set_sim_scale(Some(0.5));
    h.call(Command::PlateSolve { blind: true }).await.unwrap(); // blind: it does not need the scale of the setup
    wait_for(&h, 10.0, "the solve", |s| s.solve.as_ref().is_some_and(|v| v.phase == "solved")).await;
    {
        let s = h.status.borrow();
        let o = &s.optics;
        assert_eq!(o.measured_source, Some("stars"));
        assert!((o.suggested_effective_focal_mm.unwrap() - 206.265 * 3.76 / 0.5).abs() < 0.5, "{:?}", o.suggested_effective_focal_mm);
        assert!((o.suggested_multiplier.unwrap() - 206.265 * 3.76 / 0.5 / 2800.0).abs() < 0.001);
        assert!((o.measured_scale_arcsec_px.unwrap() - 0.5).abs() < 1e-9);
        assert!((s.solve.as_ref().unwrap().scale_arcsec_px.unwrap() - 0.5).abs() < 1e-9);
    }
    // 2x2 binning: the picture's scale per pixel doubles, the focal length it implies does not
    h.call(Command::SetBinning { bin: 2 }).await.unwrap();
    wait_for(&h, 10.0, "the binned picture", |s| s.optics.binning == 2).await;
    {
        let s = h.status.borrow();
        assert!((s.optics.suggested_effective_focal_mm.unwrap() - 206.265 * 3.76 / 0.5).abs() < 0.5, "{:?}", s.optics.suggested_effective_focal_mm);
        assert!((s.optics.measured_scale_arcsec_px.unwrap() - 1.0).abs() < 1e-9);
    }
    // another camera: what was measured is not carried over
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_osc".into() }).await.unwrap();
    wait_for(&h, 10.0, "the other camera", |s| s.camera.as_ref().is_some_and(|c| c.id == "sim_osc")).await;
    assert_ne!(h.status.borrow().optics.measured_source, Some("stars"));
    crate::platesolve::set_sim_scale(None);
    let _ = std::fs::remove_dir_all(dir);
}

/// Plate solving on the simulators: a solve says where the picture points and how far the mount is from that; the mount is synced to it only when
/// the user says so (and only while it has not moved since the picture); and a sync and Go to corrects the model and then slews.
#[tokio::test]
async fn a_solve_reports_the_offset_and_a_sync_after_it_corrects_the_mount() {
    let _g = SOLVE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
    let (h, sky, dir) = start().await;
    // nothing to solve without a picture
    assert!(h.call(Command::PlateSolve { blind: false }).await.unwrap_err().contains("no picture"));
    // an offset learned earlier for this mount (#612): a sync from a solve changes the mount's model, so it has to go with it
    let seeded = serde_json::json!({ "Simulated mount": { "east": { "dra_deg": 0.2, "ddec_deg": -1.0, "at": chrono::Utc::now().timestamp(), "n": 3 }, "west": { "dra_deg": 0.2, "ddec_deg": -1.0, "at": chrono::Utc::now().timestamp(), "n": 3 }, "jump": null } });
    crate::config::set(&dir.join("cfg.json"), "pointing_offsets", seeded).unwrap();
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    let utc_h = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() % 86400.0 / 3600.0;
    let lon = (((11.0 - utc_h) * 15.0 + 180.0).rem_euclid(360.0)) - 180.0;
    h.call(Command::SetSite { latitude: 20.0, longitude: lon }).await.unwrap();
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::SetProfile { id: "moon".into() }).await.unwrap();
    h.call(Command::SetOptics { focal_length_mm: Some(2800.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await.unwrap();
    wait_for(&h, 15.0, "a picture", |s| s.camera.as_ref().is_some_and(|c| c.width > 0) && s.solver.ready).await;
    assert!(h.status.borrow().solver.ready, "{:?}", h.status.borrow().solver.reason);
    // sync before a solve is refused
    assert!(h.call(Command::SolveSync { goto: None, allow_unsynced_clock: true }).await.unwrap_err().contains("solve the picture first"));
    // the mount is on the Sun by a Go to; the picture really points at the Sun's place, but the mount believes it is 0.02 hours of right ascension off
    h.call(Command::MountGoto { target: "sun".into(), allow_unsynced_clock: true, allow_below_horizon: false }).await.unwrap();
    wait_for(&h, 20.0, "the Go to is done", |s| s.goto.is_none() && s.mount.as_ref().is_some_and(|m| m.slewing != Some(true))).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
    let (ra, dec) = skyctl_tracking::solar::sun_equatorial(now);
    assert!(h.status.borrow().mount.as_ref().unwrap().pointing_offset.is_some(), "the learned offset was in use for that Go to");
    skyctl_mount::simulator::set_sim_pointing(&sky, ra + 0.02, dec);
    crate::platesolve::set_sim_sky(Some((ra, dec)));
    h.call(Command::PlateSolve { blind: false }).await.unwrap();
    wait_for(&h, 10.0, "the solve", |s| s.solve.as_ref().is_some_and(|v| v.phase != "solving")).await;
    let solve = h.status.borrow().solve.clone().unwrap();
    assert_eq!(solve.phase, "solved", "{}", solve.message);
    let expect = 0.02 * 15.0 * 60.0 * dec.to_radians().cos();
    assert!((solve.offset_arcmin.unwrap() - expect).abs() < 1.5, "offset {:?} expected {expect}", solve.offset_arcmin);
    assert!(!solve.synced && solve.simulated);
    // the mount moves after the picture: the solution no longer says where it points
    skyctl_mount::simulator::set_sim_pointing(&sky, ra + 0.5, dec);
    tokio::time::sleep(Duration::from_millis(500)).await;
    let e = h.call(Command::SolveSync { goto: None, allow_unsynced_clock: true }).await.unwrap_err();
    assert!(e.contains("moved since the picture"), "{e}");
    // solve again with the mount still: the sync corrects it and says how far off it was
    skyctl_mount::simulator::set_sim_pointing(&sky, ra + 0.02, dec);
    tokio::time::sleep(Duration::from_millis(500)).await;
    h.call(Command::PlateSolve { blind: false }).await.unwrap();
    wait_for(&h, 10.0, "the second solve", |s| s.solve.as_ref().is_some_and(|v| v.phase == "solved")).await;
    let r = h.call(Command::SolveSync { goto: None, allow_unsynced_clock: true }).await.unwrap();
    assert!(r["before_arcmin"].as_f64().unwrap() > 3.0 && r["after_arcmin"].as_f64().unwrap() < 1.0, "{r}");
    assert!(h.status.borrow().solve.as_ref().unwrap().synced);
    // the sync forgot the learned offset, in the status, in the settings file and for the next Go to (#612)
    assert!(h.status.borrow().mount.as_ref().unwrap().pointing_offset.is_none(), "no offset in use after the sync");
    assert!(crate::config::read(&dir.join("cfg.json")).get("pointing_offsets").and_then(|v| v.get("Simulated mount")).is_none(), "and none kept for the next session");
    let cleared = h.journal.since(0, 2000).events.into_iter().find(|e| e["event"] == "pointing_offset_cleared").expect("the journal says it");
    assert_eq!(cleared["detail"]["why"], "plate_solve_sync");
    assert!(h.status.borrow().notices.iter().any(|n| n.text.contains("synced to the solved position")));
    // a second sync needs a new solve
    assert!(h.call(Command::SolveSync { goto: None, allow_unsynced_clock: true }).await.unwrap_err().contains("solve the picture first"));
    crate::platesolve::set_sim_sky(None);
    let _ = std::fs::remove_dir_all(dir);
}

/// Cancel stops a running solve, counts the seconds while it runs, and leaves the engine ready for the next one.
#[tokio::test]
async fn a_solve_can_be_cancelled_and_counts_its_seconds() {
    let _g = SOLVE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
    let (h, _sky, dir) = start().await;
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::SetProfile { id: "moon".into() }).await.unwrap();
    wait_for(&h, 15.0, "a picture", |s| s.camera.as_ref().is_some_and(|c| c.width > 0) && s.solver.ready).await;
    assert!(h.call(Command::SolveCancel).await.unwrap_err().contains("no solve is running"));
    h.call(Command::SimSolveDelay { seconds: 30.0 }).await.unwrap();
    let r = h.call(Command::PlateSolve { blind: false }).await.unwrap();
    assert!(r["warning"].as_str().unwrap().contains("Still"), "Video mode: the call is allowed, the answer says what to expect: {r}");
    wait_for(&h, 5.0, "the seconds count", |s| s.solve.as_ref().is_some_and(|v| v.phase == "solving" && v.seconds.is_some_and(|t| t >= 1.0))).await;
    assert_eq!(h.status.borrow().solve.as_ref().unwrap().limit_seconds, Some(120));
    h.call(Command::SolveCancel).await.unwrap();
    wait_for(&h, 5.0, "cancelled", |s| s.solve.as_ref().is_some_and(|v| v.phase == "cancelled")).await;
    // a clean state: another solve runs and answers
    h.call(Command::SimSolveDelay { seconds: 0.0 }).await.unwrap();
    h.call(Command::PlateSolve { blind: false }).await.unwrap();
    wait_for(&h, 10.0, "the solve", |s| s.solve.as_ref().is_some_and(|v| v.phase == "solved")).await;
    let _ = std::fs::remove_dir_all(dir);
}

/// The automatic flip goes by the MOUNT's own hour angle, not the Sun's (the owner frames the limb of a Sun larger than the frame, so the two differ by
/// minutes), and when the mount does not turn over it says so and tries again (the simulated mount never turns the picture over).
#[tokio::test]
async fn the_automatic_flip_follows_the_mounts_hour_angle_and_reports_what_happened() {
    let (h, sky, dir) = start().await;
    let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
    let (sra, sdec) = skyctl_tracking::solar::sun_equatorial(now());
    // a site where the Sun crossed the meridian ten minutes ago
    let lst0 = skyctl_tracking::solar::local_sidereal_hours(now(), 0.0);
    let lon = ((sra + 10.0 / 60.0 - lst0) * 15.0 + 180.0).rem_euclid(360.0) - 180.0;
    h.call(Command::SetSite { latitude: 20.0, longitude: lon }).await.unwrap();
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::SetProfile { id: "sun_ha".into() }).await.unwrap();
    h.call(Command::SetOptics { focal_length_mm: Some(242.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await.unwrap();
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    wait_for(&h, 15.0, "the Sun is found", |s| s.sun.is_some()).await;
    // the mount points three minutes short of its own meridian
    let lst = |lon: f64| skyctl_tracking::solar::local_sidereal_hours(now(), lon);
    skyctl_mount::simulator::set_sim_pointing(&sky, (lst(lon) + 3.0 / 60.0).rem_euclid(24.0), sdec);
    wait_for(&h, 15.0, "the mount's own position is read", |s| s.mount.as_ref().and_then(|m| m.pointing.as_ref()).is_some_and(|p| p.minutes_to_meridian.is_some_and(|m| m > 1.0 && m < 5.0))).await;
    h.call(Command::SetAutoFlip { enabled: true, record_min: 5.0, flip_min: 1.0 }).await.unwrap();
    tokio::time::sleep(Duration::from_secs(4)).await;
    {
        let s = h.status.borrow();
        assert!(s.flip.is_none(), "the Sun is ten minutes past its meridian but the mount is not: no flip yet");
        assert!(s.last_flip.as_ref().and_then(|l| l.get("result")).is_none());
    }
    // now the mount is past its meridian too
    skyctl_mount::simulator::set_sim_pointing(&sky, (lst(lon) - 3.0 / 60.0).rem_euclid(24.0), sdec);
    wait_for(&h, 90.0, "the flip ran", |s| s.last_flip.as_ref().and_then(|l| l.get("result")).is_some()).await;
    let l = h.status.borrow().last_flip.clone().unwrap();
    // it started because the MOUNT was past its meridian (the simulated Sun sits at the middle of the frame, where turned over and not look alike,
    // so what it concluded about the turn is not asserted here)
    assert!(l["mount_hour_angle_h"].as_f64().unwrap() > 0.0, "{l}");
    assert!(l["summary"].as_str().is_some_and(|t| t.contains("guiding calibration")), "{l}");
    let _ = std::fs::remove_dir_all(dir);
}

fn burst_notes(dir: &std::path::Path) -> Vec<serde_json::Value> {
    fn walk(d: &std::path::Path, out: &mut Vec<serde_json::Value>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() { walk(&p, out); }
            else if p.extension().is_some_and(|x| x == "json") {
                if let Some(v) = std::fs::read(&p).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()).and_then(|v| v.get("details").cloned()).filter(|d| d.get("burst").is_some()) { out.push(v); }
            }
        }
    }
    let mut v = vec![];
    walk(&dir.join("data"), &mut v);
    v
}

async fn capture_note(h: &Handle, dir: &std::path::Path, name: &str) -> serde_json::Value {
    h.call(Command::CaptureBursts { name: Some(name.into()), frames: Some(3), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, until_stopped: false, filter: None }).await.unwrap();
    wait_for(h, 30.0, "the burst is saved", |s| s.capture.state == "idle" && s.capture.last_file.is_some()).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    burst_notes(dir).into_iter().find(|n| n["name"] == name).unwrap_or_else(|| panic!("no note for {name}"))
}

/// Issue #81: a flip assist that turns the picture over toggles the recording rotation, and the burst notes after
/// it say when the flip was and that the frames were turned. The simulated mount does not turn the picture over
/// by itself, so the test mirrors the Sun during the slew, as a real turned-over mount would show it.
#[tokio::test]
async fn a_flip_that_turns_the_picture_over_turns_the_recordings_after_it_and_the_next_one_back() {
    let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
    let (h, sky, dir) = start().await;
    h.call(Command::SetSite { latitude: 20.0, longitude: 0.0 }).await.unwrap();
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::SetProfile { id: "sun_ha".into() }).await.unwrap();
    h.call(Command::SetOptics { focal_length_mm: Some(242.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await.unwrap();
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    h.call(Command::SetFlipRotation { rotate_recordings: Some(true), rotate_live: Some(true) }).await.unwrap();
    {
        let s = h.status.borrow();
        assert!(s.flip_rotation.rotate_recordings && s.flip_rotation.rotate_live && !s.flip_rotation.active, "prefs on, not active yet: {:?}", (s.flip_rotation.rotate_recordings, s.flip_rotation.rotate_live, s.flip_rotation.active));
    }
    wait_for(&h, 15.0, "the Sun is found", |s| s.sun.is_some()).await;
    // off centre, so a turned-over picture is distinguishable from one that did not turn
    sky.nudge(skyctl_core::Vec2::new(200.0, 100.0));
    wait_for(&h, 20.0, "the Sun model follows the nudge", |s| s.sun.is_some_and(|p| (p.pos.x - 840.0).abs() < 60.0 && (p.pos.y - 580.0).abs() < 60.0)).await;
    // a recording before any flip: nothing turned, the note says so
    let before = capture_note(&h, &dir, "beforefliprun").await;
    assert!(before["flip_rotation"].is_null(), "before the flip: {before}");

    for (mirror, expect_active, run) in [(skyctl_core::Vec2::new(-400.0, -200.0), true, "turnedrun"), (skyctl_core::Vec2::new(400.0, 200.0), false, "backrun")] {
        let flip_unix0 = h.status.borrow().last_flip.as_ref().and_then(|l| l["flip_rotation"]["flip_unix"].as_i64()).unwrap_or(0);
        h.call(Command::StartFlip { record_only: false, restore: false }).await.unwrap();
        // while the simulated mount slews, mirror the Sun, as the turned-over picture would show it
        let t0 = Instant::now();
        while t0.elapsed().as_secs() < 15 {
            if h.status.borrow().flip.as_ref().is_some_and(|f| f.phase == "slewing") { break; }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        sky.nudge(mirror);
        wait_for(&h, 60.0, "the flip finished", |s| {
            s.flip.is_none() && s.flip_rotation.active == expect_active
                && s.last_flip.as_ref().and_then(|l| l.get("turned_over")).and_then(|v| v.as_bool()).unwrap_or(false)
                && (!expect_active || s.flip_rotation.flip_unix.unwrap_or(0) > flip_unix0)
        }).await;
        let (l, flip_unix) = { let s = h.status.borrow(); (s.last_flip.clone().unwrap(), s.flip_rotation.flip_unix) };
        assert_eq!(l["turned_over"], serde_json::json!(true), "{l}");
        if expect_active {
            assert_eq!(l["flip_rotation"]["rotated180"], serde_json::json!(true), "{l}");
            assert!(l["flip_rotation"]["flip_unix"].as_i64().unwrap() > flip_unix0, "{l}");
        } else {
            assert!(l["flip_rotation"].is_null(), "the second turn-over puts the picture back: {l}");
        }
        // a recording now: turned (with the flip in its note) only while the rotation is active
        let note = capture_note(&h, &dir, run).await;
        if expect_active {
            assert_eq!(note["flip_rotation"]["rotated180"], serde_json::json!(true), "{note}");
            assert_eq!(note["flip_rotation"]["flip_unix"].as_i64(), flip_unix, "{note}");
            assert!(note["flip_rotation"]["flip_utc"].as_str().is_some_and(|t| t.contains('T')), "{note}");
        } else {
            assert!(note["flip_rotation"].is_null(), "after the second flip nothing is turned: {note}");
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// The picture turns about the middle of the SENSOR. With an off-centre region of interest the Sun lands elsewhere than the region's own
/// mirror, and the flip has to judge "did the mount turn over" against that place: here the Sun is so close to the optical axis that the
/// plain rule (against the region's centre) would call a turned-over picture "not turned".
#[tokio::test]
async fn a_flip_with_an_off_centre_region_judges_the_turn_against_where_the_optics_put_the_sun() {
    let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
    let (h, sky, dir) = start().await;
    h.call(Command::SetSite { latitude: 20.0, longitude: 0.0 }).await.unwrap();
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::SetProfile { id: "sun_ha".into() }).await.unwrap();
    h.call(Command::SetOptics { focal_length_mm: Some(242.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await.unwrap();
    // a 1000 x 700 region at (100, 100) of the 1280 x 960 sensor: the centred one would start at (140, 130)
    h.call(Command::SetRoi { fraction: None, region: Some(skyctl_core::Roi { x: 100, y: 100, width: 1000, height: 700 }) }).await.unwrap();
    wait_for(&h, 15.0, "the region is the picture", |s| s.camera.as_ref().is_some_and(|c| c.width == 1000 && c.height == 700)).await;
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    wait_for(&h, 15.0, "the Sun is found", |s| s.sun.is_some()).await;
    sky.nudge(skyctl_core::Vec2::new(30.0, 0.0)); // 30 px from the optical axis
    wait_for(&h, 20.0, "the Sun model follows the nudge", |s| s.sun.is_some_and(|p| (p.pos.x - 570.0).abs() < 25.0 && (p.pos.y - 380.0).abs() < 25.0)).await;
    h.call(Command::StartTracking { mode: "limb".into(), x: None, y: None, radius: None }).await.unwrap();
    wait_for(&h, 15.0, "the tracker runs", |s| s.tracking.as_ref().is_some_and(|t| !t.lost)).await;
    h.call(Command::StartFlip { record_only: false, restore: false }).await.unwrap();
    wait_for(&h, 15.0, "the flip slews", |s| s.flip.as_ref().is_some_and(|f| f.phase == "slewing")).await;
    // the simulated sky shifts a little during a slew: once the mount has settled, put the Sun where the optics would show it after the turn
    // (the sensor is 1280 x 960 and the region starts at (100, 100): the landing is (1080 - x, 760 - y) in the region's pixels)
    wait_for(&h, 30.0, "the mount has arrived", |s| s.flip.as_ref().is_some_and(|f| f.phase == "settling")).await;
    let now_at = h.status.borrow().sun.expect("the Sun is in view").pos;
    sky.nudge(skyctl_core::Vec2::new((1080.0 - 570.0) - now_at.x, (760.0 - 380.0) - now_at.y));
    wait_for(&h, 90.0, "the flip is finished", |s| s.flip.is_none() && s.last_flip.as_ref().and_then(|l| l.get("result")).is_some()).await;
    let l = h.status.borrow().last_flip.clone().unwrap();
    assert_eq!(l["image_turned_over"], serde_json::json!(true), "the picture decided, and it said turned over: {l}");
    assert_eq!(l["turned_over_from"], serde_json::json!("the picture"), "{l}");
    // the framing to put the object back to: the mirror of the recorded place, in picture coordinates
    let (pre, fr) = (&l["pre"], &l["framing"]);
    assert_eq!(fr["turned_over"], serde_json::json!(true), "{l}");
    assert!((fr["x"].as_f64().unwrap() - (pre["frame_w"].as_f64().unwrap() - pre["sun_x"].as_f64().unwrap())).abs() < 1.0, "{l}");
    assert!((fr["y"].as_f64().unwrap() - (pre["frame_h"].as_f64().unwrap() - pre["sun_y"].as_f64().unwrap())).abs() < 1.0, "{l}");
    let _ = std::fs::remove_dir_all(dir);
}

/// An object off the optical axis: the button may correct for it, the automatic learning never does, and without what the correction needs the
/// answer says what is missing (never a silent save of an offset that is wrong by the object's distance from the axis).
#[tokio::test]
async fn the_pointing_offset_from_an_off_centre_object_asks_for_what_the_correction_needs() {
    let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
    let (h, sky, dir) = start().await;
    // a site where the Sun is two hours before the meridian: the mount takes its east side
    let utc_h = (chrono::Utc::now().timestamp() % 86_400) as f64 / 3600.0;
    let lon = ((((11.0 - utc_h) * 15.0 + 180.0) % 360.0 + 360.0) % 360.0 - 180.0) - 30.0;
    h.call(Command::SetSite { latitude: 20.0, longitude: ((lon + 540.0) % 360.0) - 180.0 }).await.unwrap();
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::SetProfile { id: "sun_ha".into() }).await.unwrap();
    h.call(Command::SetOptics { focal_length_mm: Some(242.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await.unwrap();
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    wait_for(&h, 15.0, "the Sun is found", |s| s.sun.is_some()).await;
    h.call(Command::MountGoto { target: "sun".into(), allow_unsynced_clock: true, allow_below_horizon: false }).await.unwrap();
    wait_for(&h, 15.0, "the Go to starts", |s| s.goto.is_some()).await;
    wait_for(&h, 120.0, "the Go to is over", |s| s.goto.is_none() && s.mount.as_ref().is_some_and(|m| m.pointing.is_some() && m.slewing != Some(true))).await;
    sky.nudge(skyctl_core::Vec2::new(200.0, 100.0)); // far outside the 8 percent the button allows without a correction
    wait_for(&h, 20.0, "the Sun model follows the nudge", |s| s.sun.is_some_and(|p| (p.pos.x - 840.0).abs() < 60.0)).await;
    // the mount's position is read every few seconds at rest (a reading taken while it still moved is not used): press again until there is one
    let press = || async {
        let t0 = Instant::now();
        loop {
            let r = h.call(Command::PointingOffset { learn: true, clear: false }).await;
            if !matches!(&r, Err(e) if e.contains("not been read lately") || e.contains("read while it moved") || e.contains("is moving")) || t0.elapsed().as_secs() > 30 { return r; }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    };
    let err = press().await.unwrap_err();
    assert!(err.contains("px from the middle of the sensor"), "it says how far off the object is: {err}");
    assert!(err.contains("no guiding calibration"), "and what is missing: {err}");
    assert!(h.status.borrow().mount.as_ref().unwrap().pointing_offset.is_none(), "nothing was saved");
    // by itself it never learns from an object off the axis
    tokio::time::sleep(Duration::from_secs(8)).await;
    assert!(h.status.borrow().mount.as_ref().unwrap().pointing_offset.is_none(), "automatic learning keeps its strict rule");
    // back on the axis: the button saves it as before, with no mention of a correction
    sky.nudge(skyctl_core::Vec2::new(-200.0, -100.0));
    wait_for(&h, 20.0, "the Sun is centred again", |s| s.sun.is_some_and(|p| (p.pos.x - 640.0).abs() < 50.0 && (p.pos.y - 480.0).abs() < 50.0)).await;
    let r = press().await.unwrap();
    assert_eq!(r["learned"], serde_json::json!(true), "{r}");
    assert!(r.get("corrected_deg").is_none(), "centred: nothing was corrected: {r}");
    let _ = std::fs::remove_dir_all(dir);
}

/// A tracked Sun, a flip started and its slew under way, the light reference settled as it is after a minute of running (so the pushed-out Sun is
/// judged DARK, the case of a real flip on an engine that has been up a while: #473; the reference's age no longer matters to the search), then the
/// Sun pushed far outside the frame. Returns when the picture is judged dark. `limits` are the test's own (whole search, dark without a break), seconds.
async fn flip_with_the_sun_out_of_frame(limits: (Option<f64>, Option<f64>)) -> (Handle, SimSky, std::path::PathBuf) {
    let (h, sky, dir) = start().await;
    h.call(Command::SetSite { latitude: 20.0, longitude: 0.0 }).await.unwrap();
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::SetProfile { id: "sun_ha".into() }).await.unwrap();
    h.call(Command::SetOptics { focal_length_mm: Some(242.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await.unwrap();
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    wait_for(&h, 15.0, "the Sun is found", |s| s.sun.is_some()).await;
    h.call(Command::StartTracking { mode: "limb".into(), x: None, y: None, radius: None }).await.unwrap();
    wait_for(&h, 15.0, "the tracker runs", |s| s.tracking.as_ref().is_some_and(|t| !t.lost)).await;
    h.call(Command::TestFlipSearch { total_s: limits.0, dark_s: limits.1, settle_light_reference: true }).await.unwrap();
    h.call(Command::StartFlip { record_only: false, restore: false }).await.unwrap();
    wait_for(&h, 15.0, "the flip slews", |s| s.flip.as_ref().is_some_and(|f| f.phase == "slewing")).await;
    sky.nudge(skyctl_core::Vec2::new(1300.0, 0.0)); // the Sun is far outside the frame
    let t0 = Instant::now();
    loop {
        let r = h.call(Command::TestFlipSearch { total_s: None, dark_s: None, settle_light_reference: false }).await.unwrap();
        if r["dark"] == serde_json::json!(true) { break; }
        assert!(t0.elapsed().as_secs_f64() < 30.0 * crate::engine::test_slack(), "the empty picture is judged dark: {r}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    (h, sky, dir)
}

/// ADR 0047, point 6: a flip that leaves the Sun out of the picture looks round the place it aimed at, a step at a time, and goes on when the
/// tracker finds it. The simulated picture does not follow the mount, so the test pushes the Sun out when the flip slews and brings it back
/// at the third look, as a mount that had pointed there would show it. The picture is DARK throughout (#473): the search starts anyway.
#[tokio::test]
async fn a_flip_that_misses_the_sun_looks_round_the_aim_and_goes_on_when_it_finds_it() {
    let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
    let (h, sky, dir) = flip_with_the_sun_out_of_frame((None, None)).await;
    wait_for(&h, 60.0, "the search starts in the dark", |s| s.flip.as_ref().is_some_and(|f| f.phase == "searching")).await;
    wait_for(&h, 60.0, "the third look", |s| s.flip.as_ref().is_some_and(|f| f.phase == "searching" && f.detail.starts_with("step 3 of"))).await;
    sky.nudge(skyctl_core::Vec2::new(-1300.0, 0.0)); // the mount has come round to where the Sun is
    wait_for(&h, 60.0, "the search leaves", |s| s.flip.as_ref().is_none_or(|f| f.phase != "searching")).await;
    wait_for(&h, 120.0, "the flip is finished", |s| s.flip.is_none() && s.last_flip.as_ref().and_then(|l| l.get("result")).is_some()).await;
    let l = h.status.borrow().last_flip.clone().unwrap();
    let found = &l["search"]["found"];
    assert!(found.is_object(), "the search found it: {l}");
    assert!(l["search"]["looks"].as_u64().unwrap() >= 3, "{l}");
    let (dra, ddec) = (found["dra_deg"].as_f64().unwrap(), found["ddec_deg"].as_f64().unwrap());
    assert!((dra * dra + ddec * ddec).sqrt() <= crate::pointing::SEARCH_RADIUS_DEG + 1e-9, "the look was inside the search radius: {l}");
    let _ = std::fs::remove_dir_all(dir);
}

/// STOP ends the search like any flip, at once, in the dark too.
#[tokio::test]
async fn stop_ends_the_search_for_the_sun_inside_a_flip_at_once() {
    let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
    let (h, _sky, dir) = flip_with_the_sun_out_of_frame((None, None)).await;
    wait_for(&h, 60.0, "the search starts in the dark", |s| s.flip.as_ref().is_some_and(|f| f.phase == "searching")).await;
    // STOP ends it at once, like any flip
    h.call(Command::MountStop).await.unwrap();
    assert!(h.status.borrow().flip.is_none() || { tokio::time::sleep(Duration::from_millis(500)).await; h.status.borrow().flip.is_none() });
    // and nothing starts it again
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(h.status.borrow().flip.is_none());
    let _ = std::fs::remove_dir_all(dir);
}

/// The search ends the same way whatever the reason: the flip is over with a plain result, the event says why, the mount goes back to the aim and
/// holds there (no look after the one that gave up), and the mount tracks again.
async fn assert_gave_up(h: &Handle, dir: &std::path::Path, why: &str, words: &str) {
    wait_for(h, 120.0, "the flip is finished", |s| s.flip.is_none() && s.last_flip.as_ref().and_then(|l| l.get("result")).is_some()).await;
    let l = h.status.borrow().last_flip.clone().unwrap();
    let result = l["result"].as_str().unwrap();
    assert!(result.contains(words) && result.contains("the search stopped") && result.contains("press Start guiding"), "{l}");
    assert!(l["search"]["found"].is_null(), "{l}");
    let ev = named_events(dir, "flip_search_gave_up");
    assert!(ev.last().is_some_and(|e| e["why"] == why), "the event says why ({why}): {ev:?}");
    // the mount goes back to the aim (a slew, started by the give-up) and then holds: it stays still for 4 s in a row, no search goes on
    let mut still_since: Option<Instant> = None;
    let t0 = Instant::now();
    while still_since.is_none_or(|t| t.elapsed() < Duration::from_secs(4)) {
        assert!(t0.elapsed().as_secs_f64() < 120.0 * crate::engine::test_slack(), "the mount holds at the aim");
        let (slewing, flip) = { let s = h.status.borrow(); (s.mount.as_ref().is_none_or(|m| m.slewing == Some(true)), s.flip.is_some()) };
        assert!(!flip, "no search goes on");
        if slewing { still_since = None } else { still_since.get_or_insert_with(Instant::now); }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    wait_for(h, 60.0, "tracking resumes at the aim", |s| s.mount.as_ref().is_some_and(|m| m.tracking)).await;
}

/// A picture that stays dark does NOT end a search that has not sighted the Sun (#553): the dark limit is a cloud guard that applies only after a
/// sighting. With the limit shortened to 3 seconds, a look later the search is still going; STOP ends it.
#[tokio::test]
async fn a_dark_picture_does_not_end_a_search_that_has_not_sighted_the_sun() {
    let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
    let (h, _sky, dir) = flip_with_the_sun_out_of_frame((None, Some(3.0))).await;
    wait_for(&h, 60.0, "the search starts in the dark", |s| s.flip.as_ref().is_some_and(|f| f.phase == "searching")).await;
    wait_for(&h, 90.0, "the third look, past the dark limit", |s| s.flip.as_ref().is_some_and(|f| f.phase == "searching" && f.detail.starts_with("step 3 of"))).await;
    assert!(named_events(&dir, "flip_search_gave_up").is_empty(), "the dark limit stopped a search that had not sighted the Sun");
    h.call(Command::MountStop).await.unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

/// The whole search may not take longer than the total limit, dark or not; the limit is shortened for the test.
#[tokio::test]
async fn the_search_gives_up_after_its_total_time_and_the_mount_holds() {
    let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
    let (h, _sky, dir) = flip_with_the_sun_out_of_frame((Some(6.0), None)).await;
    wait_for(&h, 60.0, "the search starts in the dark", |s| s.flip.as_ref().is_some_and(|f| f.phase == "searching")).await;
    assert_gave_up(&h, &dir, "total", "took longer than").await;
    let _ = std::fs::remove_dir_all(dir);
}

fn named_events(dir: &std::path::Path, name: &str) -> Vec<serde_json::Value> {
    fn find(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() { find(&p, out) } else if p.file_name().is_some_and(|n| n == "events.jsonl") { out.push(p) }
        }
    }
    let mut files = Vec::new();
    find(dir, &mut files);
    files.iter().filter_map(|f| std::fs::read_to_string(f).ok()).flat_map(|t| t.lines().filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok()).collect::<Vec<_>>())
        .filter(|v| v["event"] == name).map(|v| v["detail"].clone()).collect()
}

/// The event log carries what a guiding session needs to be judged afterwards: the calibration's measured positions, each correction with what the
/// calibration expects of it, and what the picture did (gain along the expectation and the angle off it) with the quality of the measurement.
#[tokio::test]
async fn guiding_writes_each_correction_and_what_the_picture_did_about_it() {
    let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
    let (h, sky, dir) = start().await;
    guided_sun(&h).await;
    tokio::time::sleep(Duration::from_millis(800)).await;
    let done = named_events(&dir, "calibration_done");
    assert!(!done.is_empty(), "the calibration was logged");
    let d = &done[done.len() - 1];
    assert!(d["trace"].as_array().is_some_and(|t| t.len() > 10), "the calibration's positions are in its event: {}", d["trace"]);
    assert!(d["quality"].is_object() && d["mount"].is_object(), "{d}");
    let start_ev = named_events(&dir, "guiding_start");
    assert!(start_ev.last().is_some_and(|e| e["calibration"]["primary_dir"].is_array() && e["quality"].is_object()), "{start_ev:?}");
    // push the Sun off its place: the guider answers with corrections
    sky.nudge(skyctl_core::Vec2::new(70.0, 50.0));
    let t0 = Instant::now();
    while t0.elapsed().as_secs() < 90 && named_events(&dir, "guide_response").is_empty() { tokio::time::sleep(Duration::from_millis(500)).await; }
    let corr = named_events(&dir, "guide_correction");
    assert!(!corr.is_empty(), "a correction was logged");
    assert!(corr[0]["pulse"]["expected_px"].is_array() && corr[0]["offset_px"].is_array(), "{}", corr[0]);
    let resp = named_events(&dir, "guide_response");
    assert!(!resp.is_empty(), "a response was logged");
    assert!(resp[0]["gain_along"].is_number() || resp[0]["why"].is_string(), "{}", resp[0]);
    assert!(resp[0]["flicker"]["lost_found_transitions"].is_number() && resp[0]["flicker"]["dead_reckoning_s"].is_number(), "{}", resp[0]);
    assert!(resp[0]["overlapped_by_next_correction"].is_boolean(), "{}", resp[0]);
    let _ = std::fs::remove_dir_all(dir);
}

/// Sets up a sync of the Sun on whatever mount `connect` connects (the way `a_sync_corrects_the_mounts_idea_of_where_the_sun_is` does): the site where
/// it is about eleven in the morning by the Sun, the camera and optics, the Sun found in the picture, the simulated sky pointed at it. With `goto` the mount
/// is also sent there and waited for (the simulator mount; a mock mount cannot).
async fn sun_sync_ready(connect: Command, goto: bool) -> (Handle, SimSky, std::path::PathBuf) {
    let (h, sky, dir) = start().await;
    h.call(connect).await.unwrap();
    let utc_h = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() % 86400.0 / 3600.0;
    let lon = (((11.0 - utc_h) * 15.0 + 180.0).rem_euclid(360.0)) - 180.0;
    h.call(Command::SetSite { latitude: 20.0, longitude: lon }).await.unwrap();
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::SetProfile { id: "sun_ha".into() }).await.unwrap();
    h.call(Command::SetOptics { focal_length_mm: Some(242.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await.unwrap();
    if goto { h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap(); } // a mock mount cannot say its rate
    wait_for(&h, 15.0, "the Sun is found", |s| s.sun.is_some()).await;
    if goto {
        h.call(Command::MountGoto { target: "sun".into(), allow_unsynced_clock: true, allow_below_horizon: false }).await.unwrap();
        wait_for(&h, 20.0, "the Go to is done", |s| s.goto.is_none() && s.mount.as_ref().is_some_and(|m| m.slewing != Some(true))).await;
        tokio::time::sleep(Duration::from_secs(1)).await;
    } else {
        let (ra, dec) = skyctl_tracking::solar::sun_equatorial(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64());
        skyctl_mount::simulator::set_sim_pointing(&sky, ra, dec);
        wait_for(&h, 15.0, "the Sun is in the middle of the picture", |s| s.sun.is_some()).await;
    }
    (h, sky, dir)
}

fn sun_sync() -> Command { Command::MountSync { target: "sun".into(), allow_unsynced_clock: true, centred: false } }

/// A sync no longer holds the engine thread for the mount's read-back (it slept 400 ms): a command sent after it is answered first, the sync's own
/// reply (with the read-back in it) follows, and it is the same reply as before.
#[tokio::test]
async fn a_sync_does_not_hold_the_engine_while_it_waits_for_the_read_back() {
    let _turn = crate::engine::real_time_turn().await;
    let _g = SOLVE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
    let (h, sky, dir) = sun_sync_ready(Command::ConnectMount { driver: "simulator".into(), device: None }, true).await;
    let (ra, dec) = skyctl_tracking::solar::sun_equatorial(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64());
    skyctl_mount::simulator::set_sim_pointing(&sky, ra + 0.01, dec);
    // the sync is queued first (polling its future once sends it), then a command that needs no mount: the engine answers the second while the
    // first waits; with the old sleep both answers were ready together and the sync's came first
    let mut sync = Box::pin(h.call(sun_sync()));
    tokio::select! { biased; _ = &mut sync => panic!("the sync answered before the engine took the next command"), _ = std::future::ready(()) => {} }
    let cheap = h.call(Command::SetEclipse { mode: None, trace: None });
    tokio::pin!(cheap);
    let first = tokio::select! { biased; _ = &mut sync => "sync", _ = &mut cheap => "cheap" };
    assert_eq!(first, "cheap", "the engine took the next command while the sync waited for its read-back");
    let r = sync.await.unwrap();
    assert!(r["before_arcmin"].as_f64().unwrap() > 0.0 && r["after_arcmin"].as_f64().unwrap() < 1.0, "the reply still carries the read-back: {r}");
    assert!(h.status.borrow().notices.iter().any(|n| n.text.contains("The mount is synced to the Sun")));
    let _ = std::fs::remove_dir_all(dir);
}

/// A command that moves the mount, arriving while a sync waits for its read-back, finds the read-back done first (as with the old blocking sleep,
/// nothing touched the mount in that window): the sync's answer comes before the Go to's and measures the mount where the sync left it, and each
/// event carries the request that made it (the read-back's `mount_sync` the sync's, the `goto` the Go to's).
#[tokio::test]
async fn a_go_to_sent_right_after_a_sync_finds_the_read_back_done_first() {
    let _turn = crate::engine::real_time_turn().await;
    let _g = SOLVE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
    let (h, sky, dir) = sun_sync_ready(Command::ConnectMount { driver: "simulator".into(), device: None }, true).await;
    let (ra, dec) = skyctl_tracking::solar::sun_equatorial(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64());
    skyctl_mount::simulator::set_sim_pointing(&sky, ra + 0.01, dec);
    let since = h.journal.head();
    let mut sync = Box::pin(crate::idempotency::REQUEST_ID.scope("req-sync".to_string(), h.call(sun_sync())));
    tokio::select! { biased; _ = &mut sync => panic!("the sync answered at once"), _ = std::future::ready(()) => {} }
    // the Go to goes somewhere else (the Sun's place): if it ran before the read-back, the mount would be moving and not where the sync left it
    let goto = crate::idempotency::REQUEST_ID.scope("req-goto".to_string(), h.call(Command::MountGoto { target: "sun".into(), allow_unsynced_clock: true, allow_below_horizon: true }));
    tokio::pin!(goto);
    let first = tokio::select! { biased; r = &mut sync => Some(r), _ = &mut goto => None };
    let r = first.expect("the read-back was completed before the Go to ran").unwrap();
    assert!(r["after_arcmin"].as_f64().unwrap() < 1.0, "the read-back measured the mount where the sync left it: {r}");
    let _ = goto.await;
    let events = h.journal.since(since, 4000).events;
    let id_of = |kind: &str| events.iter().find(|e| e["event"] == kind).and_then(|e| e.get("request_id").cloned());
    assert_eq!(id_of("mount_sync"), Some(serde_json::json!("req-sync")), "{events:?}");
    assert_eq!(id_of("goto"), Some(serde_json::json!("req-goto")), "the Go to's event keeps its request (it lost it after a read-back)");
    let _ = std::fs::remove_dir_all(dir);
}

/// The quiet window, structurally: after the sync's command nothing reaches the mount (no read of its state, no pulse watch, no stop, no site and time
/// write) until the read-back, at least 400 ms later, and the first call after the sync is the read-back itself.
#[tokio::test]
async fn nothing_reaches_the_mount_between_a_sync_and_its_read_back() {
    use crate::stopwatch::test_support::*;
    let _turn = crate::engine::real_time_turn().await;
    let _g = SOLVE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
    let script = Arc::new(std::sync::Mutex::new(Script { can_sync: true, ..Script::default() }));
    put("quiet-window-mock", Box::new(Stubborn(script.clone())));
    let (h, _sky, dir) = sun_sync_ready(Command::ConnectMount { driver: "quiet-window-mock".into(), device: None }, false).await;
    // the mount's polls are going (state, pulse watch): let them be seen before the sync
    let t0 = Instant::now();
    while !script.lock().unwrap().calls.iter().any(|(c, _)| *c == "state") {
        assert!(t0.elapsed().as_secs_f64() < 20.0 * crate::engine::test_slack(), "the mount was never polled");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let sync = h.call(sun_sync()).await;
    assert!(sync.is_ok(), "{sync:?}");
    let calls = script.lock().unwrap().calls.clone();
    let i = calls.iter().position(|(c, _)| *c == "sync_equatorial").expect("the sync reached the mount");
    let (_, synced_at) = calls[i];
    let (what, at) = calls[i + 1];
    assert_eq!(what, "equatorial", "the first call after the sync is its read-back: {:?}", calls[i..].iter().take(5).map(|c| c.0).collect::<Vec<_>>());
    assert!(at.duration_since(synced_at) >= Duration::from_millis(390), "the read-back came {:?} after the sync", at.duration_since(synced_at));
    let _ = std::fs::remove_dir_all(dir);
}
