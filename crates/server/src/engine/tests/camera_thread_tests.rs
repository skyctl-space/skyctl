//! The camera thread (PR 27a), at the level of the port: the same calls, the same frames, and the rendezvous.

use super::super::camera_port::CameraPort;
use super::super::*;
use skyctl_core::{ControlDesc, ReadMode, Roi, RoiLimits};
use std::sync::atomic::{AtomicU64, Ordering};

/// A simulated camera that counts the captures it was asked for.
struct Counting {
    inner: Box<dyn Camera>,
    captures: Arc<AtomicU64>,
    /// While set, `capture` does not return (a vendor library that hangs); it goes on when the flag is cleared.
    hang: Arc<std::sync::atomic::AtomicBool>,
}

impl Camera for Counting {
    fn info(&self) -> skyctl_core::CameraInfo { self.inner.info() }
    fn controls(&mut self) -> skyctl_core::Result<Vec<ControlDesc>> { self.inner.controls() }
    fn set_control(&mut self, id: &str, value: f64) -> skyctl_core::Result<()> { self.inner.set_control(id, value) }
    fn capture(&mut self, timeout: Duration) -> skyctl_core::Result<Frame> {
        self.captures.fetch_add(1, Ordering::SeqCst);
        while self.hang.load(Ordering::SeqCst) { std::thread::sleep(Duration::from_millis(5)); }
        self.inner.capture(timeout)
    }
    fn bayer(&self) -> Option<skyctl_core::BayerPattern> { self.inner.bayer() }
    fn sensor_size(&self) -> Option<(u32, u32)> { self.inner.sensor_size() }
    fn roi(&self) -> Option<Roi> { self.inner.roi() }
    fn roi_limits(&self) -> RoiLimits { self.inner.roi_limits() }
    fn read_modes(&self) -> Vec<ReadMode> { self.inner.read_modes() }
    fn read_mode(&self) -> usize { self.inner.read_mode() }
    fn set_read_mode(&mut self, i: usize) -> skyctl_core::Result<()> { self.inner.set_read_mode(i) }
    fn binning_modes(&self) -> Vec<u32> { self.inner.binning_modes() }
    fn binning(&self) -> u32 { self.inner.binning() }
    fn set_binning(&mut self, bin: u32) -> skyctl_core::Result<()> { self.inner.set_binning(bin) }
    fn set_roi(&mut self, roi: Roi) -> skyctl_core::Result<()> { self.inner.set_roi(roi) }
}

/// A port with a counting simulated camera open, on the engine thread (`threaded` false) or on a camera thread (true). The receiver is the inbox
/// the camera thread posts into.
fn port(threaded: bool) -> (CameraPort, mpsc::Receiver<Input>, Arc<()>, Arc<AtomicU64>) {
    let (tx, rx) = mpsc::channel::<Input>();
    let alive = Arc::new(());
    let mut p = if threaded { CameraPort::closed_threaded(tx, Arc::downgrade(&alive)) } else { CameraPort::closed() };
    let captures = Arc::new(AtomicU64::new(0));
    let c2 = captures.clone();
    p.open_with(move || {
        let mut inner = skyctl_camera::simulator::SimulatorDriver::new(skyctl_core::sim::SimSky::new()).open("sim0").map_err(|e| e.to_string())?;
        // the flat scene: the Sun scene drifts with the clock, the flat is a function of the frame's number alone, so two runs can be compared byte for byte
        inner.set_control("sim_scene", 1.0).map_err(|e| e.to_string())?;
        Ok((Box::new(Counting { inner, captures: c2, hang: Default::default() }) as Box<dyn Camera>, ()))
    }).unwrap();
    (p, rx, alive, captures)
}

/// The next frame, in either mode: on the engine thread the call itself, with a camera thread the `go` token and the inbox.
fn next_frame(p: &mut CameraPort, rx: &mpsc::Receiver<Input>) -> Frame {
    let wait = Duration::from_secs(5);
    if !p.threaded() { return p.poll_frame(wait).expect("a frame") }
    p.go(wait);
    loop {
        match rx.recv_timeout(Duration::from_secs((30.0 * test_slack()) as u64)).expect("the camera thread posts a frame") {
            Input::CameraFrame { thread, result } => { if let Some(r) = p.accept(thread, result) { return r.expect("a frame") } }
            _ => {}
        }
    }
}

/// The same N frames, in the same order, with the same bytes, whether the camera is read on the engine thread or on a camera thread of its own.
#[test]
fn the_frames_are_the_same_in_both_modes() {
    let n = 12;
    let mut runs: Vec<Vec<(u64, u32, u32, Vec<u8>)>> = Vec::new();
    for threaded in [false, true] {
        let (mut p, rx, _alive, _c) = port(threaded);
        let frames: Vec<_> = (0..n).map(|_| { let f = next_frame(&mut p, &rx); (f.seq, f.width, f.height, f.data) }).collect();
        runs.push(frames);
    }
    let seqs = |r: &Vec<(u64, u32, u32, Vec<u8>)>| r.iter().map(|f| f.0).collect::<Vec<_>>();
    assert_eq!(seqs(&runs[0]), (1..=n as u64).collect::<Vec<_>>(), "the simulated camera numbers its frames from 1");
    assert_eq!(seqs(&runs[0]), seqs(&runs[1]), "the same frame numbers, in the same order");
    for (a, b) in runs[0].iter().zip(&runs[1]) {
        assert_eq!((a.1, a.2), (b.1, b.2));
        assert!(a.3 == b.3, "frame {} differs byte for byte between the engine thread and the camera thread", a.0);
    }
}

/// The rendezvous: the camera thread never captures without a `go`. After each delivered frame, a call that runs on the camera thread (and so between
/// two captures) sees exactly as many captures as frames delivered.
#[test]
fn the_camera_never_captures_without_a_go() {
    let (mut p, rx, _alive, captures) = port(true);
    for k in 1..=5u64 {
        let f = next_frame(&mut p, &rx);
        assert_eq!(f.seq, k);
        // the camera thread is idle now: let it run a call, which it does between captures, and count what it has captured so far
        let seen = captures.clone();
        let n = p.query_for_test(move |_| seen.load(Ordering::SeqCst)).unwrap();
        assert_eq!(n, k, "one capture per go, none ahead of it");
    }
}

/// A setting changed through the port is seen by the next frame and by the snapshot the engine reads: set a binning, take a frame.
#[test]
fn a_setting_lands_between_the_same_two_captures_and_the_snapshot_follows() {
    for threaded in [false, true] {
        let (mut p, rx, _alive, _c) = port(threaded);
        let before = next_frame(&mut p, &rx);
        assert_eq!(p.binning(), Some(1));
        p.set_binning(2).unwrap();
        assert_eq!(p.binning(), Some(2), "threaded={threaded}: the snapshot follows the change");
        let after = next_frame(&mut p, &rx);
        assert_eq!((after.width, after.height), (before.width / 2, before.height / 2), "threaded={threaded}: the next frame is binned");
        assert_eq!(after.seq, before.seq + 1, "threaded={threaded}: no frame was lost or repeated by the change");
    }
}

/// Closing a camera on its thread waits for the thread, and the port is closed after it; a later open starts a new thread.
#[test]
fn close_and_open_again() {
    let (mut p, rx, _alive, _c) = port(true);
    next_frame(&mut p, &rx);
    assert!(p.is_open());
    p.close();
    assert!(!p.is_open());
    assert!(p.controls().is_err(), "a closed port answers like no camera");
    p.open_with(|| { let c = skyctl_camera::simulator::SimulatorDriver::new(skyctl_core::sim::SimSky::new()).open("sim0").map_err(|e| e.to_string())?; Ok((c, ())) }).unwrap();
    assert_eq!(next_frame(&mut p, &rx).seq, 1, "a new camera numbers its frames again");
}

// ---------------------------------------------------------------------------------------------------------------------------------
// PR 27b: a camera that hangs.

fn engine_with_hanging_camera() -> (Handle, Arc<std::sync::atomic::AtomicBool>, std::path::PathBuf) {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!("skyctl-camstall-test-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let hang: Arc<std::sync::atomic::AtomicBool> = Default::default();
    let h2 = hang.clone();
    super::super::scenarios::wrap_camera(storage.dir(), move |inner| Box::new(Counting { inner, captures: Default::default(), hang: h2.clone() }));
    let (h, _jh) = spawn_with_camera_thread(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()), skyctl_core::sim::SimSky::new(), true);
    (h, hang, dir)
}

async fn until<F: Fn(&Handle) -> bool>(h: &Handle, secs: f64, what: &str, f: F) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(h) { return; }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    panic!("{what}: not within {secs} s");
}

fn events(h: &Handle, kind: &str) -> usize { h.journal.since(0, 2000).events.iter().filter(|e| e["event"] == kind).count() }

/// The camera hangs inside `capture`. The engine keeps turning (its heartbeat, its status), a mount STOP is answered at once, a call for the camera
/// fails instead of waiting, `camera.stalled_s` rises and the app says so once; when the camera comes back, all of it clears and the pictures go on.
#[tokio::test]
async fn a_hung_camera_stalls_the_camera_and_not_the_engine() {
    let _turn = crate::engine::real_time_turn().await;
    let (h, hang, dir) = engine_with_hanging_camera();
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    until(&h, 15.0, "pictures", |h| h.status.borrow().camera.as_ref().is_some_and(|c| c.frames > 3 && c.stalled_s.is_none())).await;
    hang.store(true, Ordering::SeqCst);
    // while the camera is stuck: the engine's heartbeat stays young and a STOP is answered, at every look, until the status says the camera is stalled
    let t0 = Instant::now();
    let mut looks = 0;
    while h.status.borrow().camera.as_ref().is_some_and(|c| c.stalled_s.is_none()) {
        assert!(t0.elapsed().as_secs_f64() < 30.0 * test_slack(), "the status never said the camera was stalled");
        assert!(h.heartbeat.age() < Duration::from_secs(2), "the engine stopped turning while the camera hung");
        let t = Instant::now();
        h.call(Command::MountStop).await.unwrap();
        assert!(t.elapsed() < Duration::from_secs(2), "a STOP waited for the hung camera ({:?})", t.elapsed());
        looks += 1;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(looks >= 3, "the engine was observed {looks} times while the camera hung");
    assert!(h.status_now().engine_stalled_s.is_none(), "the ENGINE is not stalled, the camera is");
    // a call for the stalled camera fails at once with a reason
    let t = Instant::now();
    let e = h.call(Command::SetControl { id: "gain".into(), value: 50.0 }).await.unwrap_err();
    assert!(e.contains("not answering") && t.elapsed() < Duration::from_secs(2), "{e} after {:?}", t.elapsed());
    // the number rises, and it is told once
    let first = h.status.borrow().camera.as_ref().unwrap().stalled_s.unwrap();
    until(&h, 20.0, "stalled_s rises", |h| h.status.borrow().camera.as_ref().and_then(|c| c.stalled_s).is_some_and(|s| s >= first + 1.0)).await;
    assert_eq!(events(&h, "camera_stalled"), 1, "the stall is told once");
    assert!(h.status.borrow().notices.iter().any(|n| n.key.as_deref() == Some("notice.camera_stalled")), "and the status bar says it");
    // the camera comes back
    hang.store(false, Ordering::SeqCst);
    until(&h, 20.0, "the stall clears", |h| h.status.borrow().camera.as_ref().is_some_and(|c| c.stalled_s.is_none())).await;
    let n = h.status.borrow().camera.as_ref().unwrap().frames;
    until(&h, 20.0, "pictures again", |h| h.status.borrow().camera.as_ref().is_some_and(|c| c.frames > n + 2)).await;
    until(&h, 10.0, "the recovery is told", |h| events(h, "camera_unstalled") == 1).await;
    h.call(Command::SetControl { id: "gain".into(), value: 50.0 }).await.unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

/// A camera that stays stuck for longer than any camera may stay silent (twice the exposure and ten seconds) is a camera that stopped answering, as a
/// timeout would have said: it is closed (without waiting for the thread that is stuck), the error is told, and the engine goes on.
#[tokio::test]
async fn a_camera_stuck_for_good_is_failed_like_one_that_stopped_answering() {
    let _turn = crate::engine::real_time_turn().await;
    let (h, hang, dir) = engine_with_hanging_camera();
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    until(&h, 15.0, "pictures", |h| h.status.borrow().camera.as_ref().is_some_and(|c| c.frames > 3)).await;
    hang.store(true, Ordering::SeqCst);
    until(&h, 60.0, "the camera is failed", |h| h.status.borrow().camera.is_none() && h.status.borrow().error.is_some()).await;
    assert!(h.status.borrow().error.as_deref().unwrap_or("").contains("camera error"));
    assert!(h.status_now().engine_stalled_s.is_none());
    hang.store(false, Ordering::SeqCst); // the thread that was left behind ends
    // the engine opens a camera again
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    until(&h, 15.0, "pictures from the new camera", |h| h.status.borrow().camera.as_ref().is_some_and(|c| c.frames > 3)).await;
    let _ = std::fs::remove_dir_all(dir);
}

/// The camera thread is the default; only an explicit "no" reads the camera on the engine thread.
#[test]
fn the_camera_thread_is_on_unless_switched_off() {
    use super::super::boot::camera_thread_setting;
    for on in [None, Some(""), Some("1"), Some("true"), Some("on")] { assert!(camera_thread_setting(on), "{on:?}") }
    for off in [Some("0"), Some("false"), Some("off"), Some("no"), Some(" OFF ")] { assert!(!camera_thread_setting(off), "{off:?}") }
}
