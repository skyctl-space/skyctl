//! Engine tests of the rotator on the simulators (`engine/rotator.rs`, ADR 0045).

use super::*;

fn engine_in(name: &str, pre: impl FnOnce(&std::path::Path)) -> (Handle, PathBuf) {
    let dir = std::env::temp_dir().join(format!("skyctl-rotator-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    pre(&dir);
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
    (h, dir)
}

async fn until(h: &Handle, secs: f64, what: &str, f: impl Fn(&Status) -> bool) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * crate::engine::test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{what}: not within {secs} s; rotator {:?}", h.status.borrow().rotator.as_ref().map(|r| (r.id.clone(), r.angle_deg, r.moving)));
}

fn rot(h: &Handle) -> crate::status::RotatorStatus { h.status.borrow().rotator.clone().expect("a rotator is open") }
fn open_sim(id: &str) -> Command { Command::OpenRotator { driver: "simulator".into(), id: id.into() } }
fn mv(to: Option<f64>, by: Option<f64>, sky: Option<f64>) -> Command { Command::RotatorMove { to, by, sky } }
async fn arrived(h: &Handle, deg: f64) {
    until(h, 10.0, "it arrives", |s| s.rotator.as_ref().is_some_and(|r| !r.moving && (r.angle_deg - deg).abs() < 0.06)).await;
}

async fn start_recording(h: &Handle, frames: Option<u32>, format: &str) {
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    let t0 = Instant::now();
    loop {
        match h.call(Command::CaptureBursts { name: Some("rot".into()), frames, seconds: None, interval_s: None, bursts: None, format: Some(format.into()), on_full: Some("drop".into()), home_when_done: false, until_stopped: false, filter: None }).await {
            Ok(_) => return,
            Err(e) if e.contains("no frame received yet") && t0.elapsed().as_secs() < 15 => tokio::time::sleep(Duration::from_millis(200)).await,
            Err(e) => panic!("starting the recording: {e}"),
        }
    }
}

#[tokio::test]
async fn the_rotator_opens_moves_to_an_angle_by_an_amount_and_to_a_sky_angle_and_halts() {
    let (h, _dir) = engine_in("moves", |_| {});
    assert!(h.status.borrow().rotator.is_none(), "no rotator open: null in the status");
    let list = h.call(Command::ListRotators).await.unwrap();
    assert!(list.as_array().unwrap().iter().any(|r| r["driver"] == "simulator" && r["id"] == "0"), "{list}");
    h.call(open_sim("0")).await.unwrap();
    let r = rot(&h);
    assert_eq!((r.angle_deg, r.sky_pa_deg, r.moving, r.stuck, r.min_deg, r.max_deg), (0.0, 0.0, false, false, 0.0, 360.0));
    assert_eq!(r.identity.as_deref(), Some("simulator-rot-0"));
    h.call(mv(Some(18.0), None, None)).await.unwrap(); // 0.2 s
    assert!(rot(&h).moving && rot(&h).target_deg == Some(18.0));
    arrived(&h, 18.0).await;
    // two quick presses of +9 add up (the second starts from where the first was sent)
    h.call(mv(None, Some(9.0), None)).await.unwrap();
    h.call(mv(None, Some(9.0), None)).await.unwrap();
    arrived(&h, 36.0).await;
    // exactly one of to / by / sky, and finite
    for bad in [mv(None, None, None), mv(Some(1.0), Some(1.0), None), mv(Some(f64::NAN), None, None)] {
        assert!(h.call(bad).await.is_err());
    }
    // the end stops: 361 and a move below 0 are refused with the range in words
    let e = h.call(mv(Some(361.0), None, None)).await.unwrap_err();
    assert!(e.contains("range") && e.contains("0.0 to 360.0"), "{e}");
    assert!(h.call(mv(None, Some(-100.0), None)).await.is_err(), "36 - 100 is below 0");
    // a sky angle is the angle minus the offset: sync at 36 to 100 -> offset 64; sky 10 is mechanical 306
    h.call(Command::RotatorSync { sky_deg: 100.0 }).await.unwrap();
    let r = rot(&h);
    assert_eq!((r.offset_deg, r.sky_pa_deg, r.angle_deg), (64.0, 100.0, 36.0));
    h.call(mv(None, None, Some(10.0))).await.unwrap(); // 270 degrees: 3 s
    assert_eq!(rot(&h).target_deg, Some(306.0));
    // a sync while it moves is refused; a halt stops it where it is
    assert!(h.call(Command::RotatorSync { sky_deg: 0.0 }).await.unwrap_err().contains("stopped"));
    tokio::time::sleep(Duration::from_millis(400)).await;
    h.call(Command::RotatorHalt).await.unwrap();
    until(&h, 5.0, "it stopped", |s| s.rotator.as_ref().is_some_and(|r| !r.moving && r.target_deg.is_none())).await;
    let a = rot(&h).angle_deg;
    assert!(a > 36.0 && a < 306.0, "{a}");
    // closing: the block is null again
    h.call(Command::CloseRotator).await.unwrap();
    assert!(h.status.borrow().rotator.is_none());
    assert!(h.call(Command::RotatorHalt).await.is_err());
}

#[tokio::test]
async fn each_rotator_keeps_its_own_offset_direction_and_name_and_gets_them_back() {
    let (h, dir) = engine_in("per-identity", |_| {});
    h.call(open_sim("0")).await.unwrap();
    h.call(Command::RotatorSync { sky_deg: 45.0 }).await.unwrap(); // at 0: offset 45
    h.call(Command::RotatorSettings { reverse: Some(true), label: Some("  Main camera  ".into()) }).await.unwrap();
    let r = rot(&h);
    assert_eq!((r.offset_deg, r.reverse, r.label.as_deref()), (45.0, Some(true), Some("Main camera")));
    // a second rotator starts with nothing
    h.call(open_sim("1")).await.unwrap();
    let r = rot(&h);
    assert_eq!((r.offset_deg, r.reverse, r.label.clone(), r.identity.as_deref()), (0.0, Some(false), None, Some("simulator-rot-1")));
    h.call(Command::RotatorSync { sky_deg: 300.0 }).await.unwrap();
    // the first one gets its own back (a new simulated rotator is at 0 and not reversed: the direction is written into it again)
    h.call(open_sim("0")).await.unwrap();
    let r = rot(&h);
    assert_eq!((r.offset_deg, r.reverse, r.label.as_deref(), r.sky_pa_deg), (45.0, Some(true), Some("Main camera"), 45.0));
    h.call(open_sim("1")).await.unwrap();
    assert_eq!(rot(&h).offset_deg, 300.0);
    // saved by identity, one entry each
    let saved = crate::config::read(&dir.join("cfg.json")).get("rotator").cloned().unwrap();
    assert_eq!(saved["simulator-rot-0"]["offset_deg"], json!(45.0));
    assert_eq!(saved["simulator-rot-0"]["label"], json!("Main camera"));
    assert_eq!(saved["simulator-rot-1"]["offset_deg"], json!(300.0));
    // an empty name clears it; the direction is refused while it moves
    h.call(open_sim("0")).await.unwrap();
    h.call(Command::RotatorSettings { reverse: None, label: Some(" ".into()) }).await.unwrap();
    assert_eq!(rot(&h).label, None);
    h.call(mv(Some(90.0), None, None)).await.unwrap();
    assert!(h.call(Command::RotatorSettings { reverse: Some(false), label: None }).await.unwrap_err().contains("moves"));
}

#[tokio::test]
async fn the_rotator_does_not_move_during_a_recording_but_can_be_halted() {
    let (h, _dir) = engine_in("recording", |_| {});
    h.call(open_sim("0")).await.unwrap();
    start_recording(&h, Some(100_000), "ser").await;
    until(&h, 20.0, "the recording runs", |s| s.capture.state != "idle").await;
    let e = h.call(mv(None, Some(10.0), None)).await.unwrap_err();
    assert!(e.contains("rotator does not turn while a recording runs"), "{e}");
    assert_eq!(rot(&h).angle_deg, 0.0);
    h.call(Command::RotatorHalt).await.unwrap(); // a stop is never refused
    // the angle can still be synced (it moves nothing)
    h.call(Command::RotatorSync { sky_deg: 20.0 }).await.unwrap();
    h.call(Command::CaptureStop).await.unwrap();
    until(&h, 20.0, "the recording is over", |s| s.capture.state == "idle").await;
    h.call(mv(None, Some(10.0), None)).await.unwrap(); // allowed again
}

#[tokio::test]
async fn a_rotator_that_is_plugged_in_again_under_another_id_is_found_by_its_serial_without_a_second_notice() {
    skyctl_rotator::simulator::flaky::arm();
    let first = skyctl_rotator::simulator::flaky::current_id();
    let (h, dir) = engine_in("reconnect", |d| {
        // remembered from an earlier run: the engine opens it by itself at the start
        crate::config::set(&d.join("cfg.json"), "startup", json!({ "enabled": true, "rotator": ["simulator", first], "rotator_identity": "simulator-flaky" })).unwrap();
        crate::config::set(&d.join("cfg.json"), "rotator", json!({ "simulator-flaky": { "offset_deg": 30.0, "label": "Bench" } })).unwrap();
    });
    until(&h, 10.0, "it is opened at the start", |s| s.rotator.is_some()).await;
    let r = rot(&h);
    assert_eq!((r.id.as_str(), r.offset_deg, r.label.as_deref()), (first.as_str(), 30.0, Some("Bench")));
    // the USB link drops: it is dropped with one notice
    skyctl_rotator::simulator::flaky::unplug();
    until(&h, 10.0, "it is dropped", |s| s.rotator.is_none()).await;
    let n1 = h.status.borrow().notices.iter().filter(|n| n.text.contains("stopped answering")).count();
    assert_eq!(n1, 1);
    // it is back under another id: found again by the serial, with its settings
    let second = skyctl_rotator::simulator::flaky::replug();
    assert_ne!(first, second);
    until(&h, 20.0, "it is found again", |s| s.rotator.is_some()).await;
    let r = rot(&h);
    assert_eq!((r.id.as_str(), r.offset_deg, r.label.as_deref()), (second.as_str(), 30.0, Some("Bench")));
    // the remembered id was updated
    let su = crate::config::read(&dir.join("cfg.json")).get("startup").cloned().unwrap();
    assert_eq!(su["rotator"], json!(["simulator", second]));
    // it drops again at once: no second notice (the log and the events have it)
    skyctl_rotator::simulator::flaky::unplug();
    until(&h, 10.0, "it is dropped again", |s| s.rotator.is_none()).await;
    let n2 = h.status.borrow().notices.iter().filter(|n| n.text.contains("stopped answering")).count();
    assert_eq!(n2, 1, "a rotator that comes and goes says it once");
    // closing on purpose is not undone by the reconnection
    let third = skyctl_rotator::simulator::flaky::replug();
    until(&h, 20.0, "it is found again", |s| s.rotator.is_some()).await;
    assert_eq!(rot(&h).id, third);
    h.call(Command::CloseRotator).await.unwrap();
    tokio::time::sleep(Duration::from_secs(7)).await;
    assert!(h.status.borrow().rotator.is_none(), "closed on purpose: not reopened");
}

#[tokio::test]
async fn the_note_and_the_fits_header_of_a_recording_carry_the_angles() {
    let (h, dir) = engine_in("note", |_| {});
    h.call(open_sim("0")).await.unwrap();
    h.call(mv(Some(18.0), None, None)).await.unwrap();
    arrived(&h, 18.0).await;
    h.call(Command::RotatorSync { sky_deg: 100.0 }).await.unwrap(); // offset 82
    start_recording(&h, Some(3), "fits").await;
    until(&h, 30.0, "the recording is over", |s| s.capture.state == "idle").await;
    fn walk(d: &std::path::Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() { walk(&p, out) } else { out.push(p) }
        }
    }
    let mut files = vec![];
    walk(&dir.join("data"), &mut files);
    let fits = files.iter().find(|p| p.extension().is_some_and(|x| x == "fits")).expect("a FITS file");
    let head = String::from_utf8_lossy(&std::fs::read(fits).unwrap()[..2880]).to_string();
    assert!(head.contains("ROTATANG=") && head.contains("18.00") && head.contains("OBJCTROT=") && head.contains("100.00"), "{head}");
    let note = files.iter().filter(|p| p.extension().is_some_and(|x| x == "json")).find_map(|p| serde_json::from_slice::<Value>(&std::fs::read(p).ok()?).ok().filter(|v| v.get("rotator").is_some_and(|r| !r.is_null()))).expect("a note with the rotator");
    assert_eq!((note["rotator"]["angle_deg"].as_f64(), note["rotator"]["sky_pa_deg"].as_f64(), note["rotator"]["offset_deg"].as_f64()), (Some(18.0), Some(100.0), Some(82.0)));
}

/// Stop motion (#481, PR 20b): `MountStop` halts a moving rotator too, and the answer stays the mount's.
#[tokio::test]
async fn stop_motion_halts_the_rotator_as_well_as_the_mount() {
    let (h, dir) = engine_in("stop-motion", |_| {});
    h.call(open_sim("0")).await.unwrap();
    h.call(mv(Some(300.0), None, None)).await.unwrap();
    assert!(rot(&h).moving);
    let e = h.call(Command::MountStop).await.unwrap_err();
    assert!(e.contains("no mount connected"), "{e}");
    until(&h, 5.0, "it stopped", |s| s.rotator.as_ref().is_some_and(|r| !r.moving && r.target_deg.is_none())).await;
    assert!(rot(&h).angle_deg < 300.0, "{}", rot(&h).angle_deg);
    let _ = std::fs::remove_dir_all(dir);
}
