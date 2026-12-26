//! A wheel turned just before (autofocus, filter offsets, by hand) is still turning when the next command arrives: no frame exposed during the
//! turn may be recorded, saved or scored.
use super::super::*;

/// From slot 1 to slot 5 of the simulated wheel: four steps of 0.4 s.
const TURN_S: f64 = 1.6;

fn engine_in(name: &str) -> (Handle, PathBuf) {
    let dir = std::env::temp_dir().join(format!("skyctl-wheelexp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    (spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default())).0, dir)
}

async fn until(h: &Handle, secs: f64, what: &str, f: impl Fn(&Status) -> bool) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("{what}: not within {secs} s");
}

async fn ready(h: &Handle) {
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::OpenFilterWheel { driver: "simulator".into(), id: "0".into() }).await.unwrap();
    until(h, 20.0, "a picture", |s| s.camera.as_ref().is_some_and(|c| c.width > 0)).await;
}

/// Turns the wheel and returns the earliest moment (Unix seconds) it can be there.
async fn turn(h: &Handle) -> f64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
    h.call(Command::FilterWheelSelect { slot: Some(4), name: None }).await.unwrap();
    now + TURN_S
}

/// The start times (Unix seconds) of every frame of every SER file under `d`.
fn ser_times(d: &std::path::Path, out: &mut Vec<f64>) {
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() { ser_times(&p, out); continue; }
        if !p.extension().is_some_and(|x| x == "ser") { continue; }
        let b = std::fs::read(&p).unwrap();
        let word = |at: usize| i32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize;
        let (w, h, depth, n) = (word(26), word(30), word(34), word(38));
        let trailer = 178 + n * w * h * depth.div_ceil(8);
        for i in 0..n {
            let ticks = i64::from_le_bytes(b[trailer + 8 * i..trailer + 8 * i + 8].try_into().unwrap());
            out.push((ticks - 621_355_968_000_000_000) as f64 / 1e7);
        }
    }
}

#[tokio::test]
async fn a_recording_started_while_the_wheel_turns_has_no_frame_from_the_turn() {
    let _turn = crate::engine::real_time_turn().await;
    let (h, dir) = engine_in("record");
    ready(&h).await;
    let arrives = turn(&h).await;
    h.call(Command::CaptureBursts { name: Some("turning".into()), frames: Some(5), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: Some("wait".into()), home_when_done: false, until_stopped: false, filter: None }).await.unwrap();
    until(&h, 30.0, "the recording", |s| s.capture.state == "idle" && s.capture.last_file.is_some()).await;
    let mut times = vec![];
    let t0 = Instant::now();
    while times.len() < 5 && t0.elapsed().as_secs_f64() < 10.0 * test_slack() {
        tokio::time::sleep(Duration::from_millis(100)).await;
        times.clear();
        ser_times(&dir.join("data"), &mut times);
    }
    assert_eq!(times.len(), 5, "frames saved");
    let first = times.iter().copied().fold(f64::MAX, f64::min);
    assert!(first >= arrives - 0.05, "a frame began {:.2} s before the wheel arrived", arrives - first);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_still_exposure_asked_for_while_the_wheel_turns_is_the_one_after_it() {
    let _turn = crate::engine::real_time_turn().await;
    let (h, dir) = engine_in("still");
    ready(&h).await;
    h.call(Command::SetManualExposure { enabled: true }).await.unwrap();
    let t0 = Instant::now();
    turn(&h).await;
    h.call(Command::Expose).await.unwrap();
    until(&h, 30.0, "the picture", |s| s.camera.as_ref().is_some_and(|c| !c.exposing && c.picture_ready)).await;
    assert!(t0.elapsed().as_secs_f64() >= TURN_S - 0.05, "the picture was taken during the turn: {:.2} s", t0.elapsed().as_secs_f64());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn the_focus_score_does_not_move_while_the_wheel_turns() {
    let _turn = crate::engine::real_time_turn().await;
    let (h, dir) = engine_in("focus");
    ready(&h).await;
    h.call(Command::SetFocus { enabled: true, reset: false }).await.unwrap();
    until(&h, 30.0, "a score", |s| s.focus.live.is_some()).await;
    turn(&h).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    let mut seen = vec![];
    while h.status.borrow().filter_wheel.as_ref().is_some_and(|w| w.moving) {
        seen.push(h.status.borrow().focus.live.unwrap());
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(seen.len() >= 3, "the turn was seen: {seen:?}");
    assert!(seen.iter().all(|v| *v == seen[0]), "frames of the turn were scored: {seen:?}");
    // and it is scored again afterwards
    until(&h, 30.0, "scoring again", |s| s.focus.live.is_some_and(|v| v != seen[0])).await;
    let _ = std::fs::remove_dir_all(&dir);
}
