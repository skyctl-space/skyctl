//! The debug speed test (issue #367, `POST /api/debug/mount/speed-test`): each refusal sends the mount nothing, the stop of ours is always sent
//! afterwards (also when the driver's test failed, as it does when the link drops mid-move), and a mount that is not a Sky-Watcher is refused.
//! Mock mounts only: nothing here ever touches a real mount.
use super::super::*;
use super::super::cmd_mount::SpeedTestFacts;
use skyctl_core::{Axis, RadPerSec, SlewSpeed, SpeedTestReading};
use std::sync::Mutex;

#[derive(Default)]
struct Script {
    tests: Vec<(Axis, u32, f64)>,
    stops: u32,
    /// The driver's test fails (the link dropped mid-move).
    fail: bool,
    /// Whether it is a Sky-Watcher at all.
    skywatcher: bool,
    dead: bool,
    /// Readings of the state that still say "slewing" (a Go home that takes a few polls).
    moving_polls: u32,
    homes: u32,
}

struct M(Arc<Mutex<Script>>);

impl Mount for M {
    fn info(&self) -> String { "Mock Sky-Watcher".into() }
    fn position_starts_at_power_on(&self) -> bool { true }
    fn state(&mut self) -> skyctl_core::Result<MountState> {
        if self.0.lock().unwrap().dead { return Err(skyctl_core::Error::Mount("no answer".into())); }
        let mut s = self.0.lock().unwrap();
        let slewing = s.moving_polls > 0;
        s.moving_polls = s.moving_polls.saturating_sub(1);
        Ok(MountState { tracking: Some(false), slewing: Some(slewing), ..Default::default() })
    }
    fn go_home(&mut self) -> skyctl_core::Result<()> { let mut s = self.0.lock().unwrap(); s.homes += 1; s.moving_polls = 3; Ok(()) }
    fn can_speed_test(&self) -> bool { self.0.lock().unwrap().skywatcher }
    fn speed_test(&mut self, axis: Axis, multiple: u32, duration: Duration) -> skyctl_core::Result<SpeedTestReading> {
        let mut s = self.0.lock().unwrap();
        s.tests.push((axis, multiple, duration.as_secs_f64()));
        if s.fail { return Err(skyctl_core::Error::Mount("the speed test ended early: no reply".into())); }
        Ok(a_reading(axis, multiple, duration.as_secs_f64()))
    }
    fn set_tracking(&mut self, _enabled: bool) -> skyctl_core::Result<()> { Ok(()) }
    fn set_tracking_rate(&mut self, _rate: TrackingRate) -> skyctl_core::Result<()> { Ok(()) }
    fn guide(&mut self, _a1: RadPerSec, _a2: RadPerSec) -> skyctl_core::Result<()> { Ok(()) }
    fn pulse_guide(&mut self, _a1_ms: i32, _a2_ms: i32, _rate: RadPerSec) -> skyctl_core::Result<()> { Err(skyctl_core::Error::Unsupported("pulse_guide".into())) }
    fn slew(&mut self, _axis: Axis, _speed: SlewSpeed) -> skyctl_core::Result<()> { Ok(()) }
    fn slewing_speed_supported(&self, _speed: RadPerSec) -> bool { true }
    fn stop(&mut self) -> skyctl_core::Result<()> { self.0.lock().unwrap().stops += 1; Ok(()) }
}

fn a_reading(axis: Axis, multiple: u32, s: f64) -> SpeedTestReading {
    skyctl_mount::skywatcher::speed_test_reading(axis, multiple, s, s, 0.001, &[(0.0, 0), (s / 2.0, 100), (s, 300)], Some(310))
}

async fn until<F: Fn(&Status) -> bool>(h: &Handle, secs: f64, what: &str, f: F) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{what}: not within {secs} s");
}

fn engine(name: &str) -> (Handle, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("skyctl-speed-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let (h, jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
    std::mem::forget(jh);
    (h, dir)
}

async fn connect(h: &Handle, driver: &str, sc: &Arc<Mutex<Script>>) {
    crate::stopwatch::test_support::put(driver, Box::new(M(sc.clone())));
    h.call(Command::ConnectMount { driver: driver.into(), device: None }).await.unwrap();
    until(h, 10.0, "the mount", |s| s.mount.is_some()).await;
}

fn test(multiple: i64, duration_s: f64, unloaded: bool) -> Command { Command::MountSpeedTest { axis: Axis::Primary, multiple, duration_s, unloaded } }

#[test]
fn each_fact_gives_its_refusal_and_the_first_one_wins() {
    assert_eq!(SpeedTestFacts::default().refusal(), None);
    let one = |f: fn(&mut SpeedTestFacts)| { let mut x = SpeedTestFacts::default(); f(&mut x); x.refusal() };
    assert_eq!(one(|f| f.recording = true), Some("error.speed_test.recording"));
    assert_eq!(one(|f| f.run = true), Some("error.speed_test.run"));
    assert_eq!(one(|f| f.guiding = true), Some("error.speed_test.guiding"));
    assert_eq!(one(|f| f.slewing = true), Some("error.speed_test.slewing"));
    assert_eq!(one(|f| f.tracking_target = true), Some("error.speed_test.tracking_target"));
    assert_eq!(one(|f| f.parked = true), Some("error.speed_test.parked"));
    assert_eq!(one(|f| f.doubt = true), Some("error.speed_test.doubt"));
    let all = SpeedTestFacts { recording: true, run: true, guiding: true, slewing: true, tracking_target: true, parked: true, doubt: true };
    assert_eq!(all.refusal(), Some("error.speed_test.recording"));
    // every refusal has its text
    for k in ["recording", "run", "guiding", "slewing", "tracking_target", "parked", "doubt", "not_skywatcher", "unloaded", "multiple", "duration"] {
        assert!(!crate::msg::keyed(&format!("error.speed_test.{k}"), &[("min", "1".into()), ("max", "2".into())]).is_empty());
    }
}

#[tokio::test]
async fn a_request_outside_its_limits_or_without_the_unloaded_word_moves_nothing() {
    let (h, dir) = engine("limits");
    let sc = Arc::new(Mutex::new(Script { skywatcher: true, ..Default::default() }));
    connect(&h, "speed-test-limits", &sc).await;
    let key = |e: String| crate::msg::lookup(&e).map(|(k, _)| k);
    assert_eq!(key(h.call(test(500, 1.0, false)).await.unwrap_err()).as_deref(), Some("error.speed_test.unloaded"));
    for bad in [-400, 0, 399, 801, 1000] {
        assert_eq!(key(h.call(test(bad, 1.0, true)).await.unwrap_err()).as_deref(), Some("error.speed_test.multiple"), "{bad}");
    }
    for bad in [0.0, 0.49, 3.01, 60.0, f64::NAN] {
        assert_eq!(key(h.call(test(500, bad, true)).await.unwrap_err()).as_deref(), Some("error.speed_test.duration"), "{bad}");
    }
    let s = sc.lock().unwrap();
    assert!(s.tests.is_empty() && s.stops == 0, "nothing was sent: {} tests, {} stops", s.tests.len(), s.stops);
    drop(s);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn no_mount_and_a_mount_that_is_not_a_sky_watcher_are_refused() {
    let (h, dir) = engine("kinds");
    let key = |e: String| crate::msg::lookup(&e).map(|(k, _)| k);
    assert_eq!(key(h.call(test(500, 1.0, true)).await.unwrap_err()).as_deref(), Some("error.no_mount_connected"));
    let sc = Arc::new(Mutex::new(Script { skywatcher: false, ..Default::default() }));
    connect(&h, "speed-test-other", &sc).await;
    assert_eq!(key(h.call(test(500, 1.0, true)).await.unwrap_err()).as_deref(), Some("error.speed_test.not_skywatcher"));
    assert!(sc.lock().unwrap().tests.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_mount_that_is_moving_by_the_pad_or_whose_position_is_in_doubt_is_refused_and_sent_nothing() {
    let (h, dir) = engine("busy");
    let sc = Arc::new(Mutex::new(Script { skywatcher: true, ..Default::default() }));
    connect(&h, "speed-test-busy-1", &sc).await;
    let key = |e: String| crate::msg::lookup(&e).map(|(k, _)| k);
    // the pad holds an axis
    h.call(Command::MountSlew { axis: Axis::Secondary, speed: 8.0, lease_ms: Some(5000), renew: false }).await.unwrap();
    assert_eq!(key(h.call(test(500, 1.0, true)).await.unwrap_err()).as_deref(), Some("error.speed_test.slewing"));
    h.call(Command::MountStop).await.unwrap();
    let stops_before = sc.lock().unwrap().stops;
    // the link drops and a board answers again: the position is in doubt
    sc.lock().unwrap().dead = true;
    until(&h, 30.0, "the link is lost", |s| s.mount.is_none()).await;
    let second = Arc::new(Mutex::new(Script { skywatcher: true, ..Default::default() }));
    connect(&h, "speed-test-busy-2", &second).await;
    until(&h, 10.0, "the doubt", |s| s.mount.as_ref().is_some_and(|m| m.power_on_doubt.is_some())).await;
    assert_eq!(key(h.call(test(500, 1.0, true)).await.unwrap_err()).as_deref(), Some("error.speed_test.doubt"));
    assert!(sc.lock().unwrap().tests.is_empty() && second.lock().unwrap().tests.is_empty(), "the driver was never asked to move");
    assert_eq!(second.lock().unwrap().stops, 0);
    assert!(stops_before >= 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn an_accepted_test_runs_through_the_driver_and_our_stop_follows_whether_it_worked_or_not() {
    let (h, dir) = engine("run");
    let sc = Arc::new(Mutex::new(Script { skywatcher: true, ..Default::default() }));
    connect(&h, "speed-test-run", &sc).await;
    let r = h.call(Command::MountSpeedTest { axis: Axis::Secondary, multiple: 650, duration_s: 1.5, unloaded: true }).await.unwrap();
    assert_eq!(r["requested_multiple"], json!(650));
    assert_eq!(r["counts_before"], json!(0));
    assert_eq!(r["counts_at_stop"], json!(300));
    assert!(r["average_multiple"].as_f64().unwrap() > 0.0 && r["steady_deg_per_s"].is_number());
    {
        let s = sc.lock().unwrap();
        assert_eq!(s.tests, vec![(Axis::Secondary, 650, 1.5)]);
        assert_eq!(s.stops, 1, "our stop was sent after the test");
    }
    // the driver's test fails (the link dropped in the middle of the move): the error is the driver's, and our stop is sent all the same
    sc.lock().unwrap().fail = true;
    let e = h.call(test(800, 3.0, true)).await.unwrap_err();
    assert!(e.contains("ended early"), "{e}");
    let s = sc.lock().unwrap();
    assert_eq!(s.tests.len(), 2);
    assert_eq!(s.stops, 2, "the stop is sent after a test that failed too");
    drop(s);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Going home opens a window of 60 s in which the engine refuses other moves; it ends when the move is seen finished, not a minute later.
#[tokio::test]
async fn a_move_is_accepted_as_soon_as_home_has_finished_not_a_minute_later() {
    let (h, dir) = engine("home");
    let sc = Arc::new(Mutex::new(Script { skywatcher: true, ..Default::default() }));
    connect(&h, "speed-test-home", &sc).await;
    let key = |e: String| crate::msg::lookup(&e).map(|(k, _)| k);
    h.call(Command::MountHome { switched_on_at_home: false }).await.unwrap();
    assert_eq!(sc.lock().unwrap().homes, 1);
    // right after the command the mount is going home: the speed test is refused
    assert_eq!(key(h.call(test(500, 1.0, true)).await.unwrap_err()).as_deref(), Some("error.speed_test.slewing"));
    // the mount arrives (the poll sees slewing, then not): the window goes with it, and the test runs well inside the 60 s of the window
    let t0 = Instant::now();
    loop {
        match h.call(test(500, 1.0, true)).await {
            Ok(_) => break,
            Err(e) => {
                assert_eq!(key(e).as_deref(), Some("error.speed_test.slewing"));
                assert!(t0.elapsed().as_secs_f64() < 40.0 * test_slack(), "still refused long after the mount arrived");
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        }
    }
    assert!(t0.elapsed().as_secs_f64() < 40.0 * test_slack());
    assert_eq!(sc.lock().unwrap().tests.len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}
