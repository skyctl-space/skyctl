use super::super::*;

fn engine(name: &str) -> (Handle, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("skyctl-focuser-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
    (h, dir)
}

async fn status(h: &Handle) -> crate::status::FocuserStatus {
    h.status.borrow().focuser.clone().expect("a focuser is open")
}

async fn settled(h: &Handle) -> crate::status::FocuserStatus {
    for _ in 0..80 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let f = status(h).await;
        if !f.moving { return f; }
    }
    panic!("the focuser never stopped");
}

/// `status.mount.pointing` is the one position of the mount (there is no `ra_hours` beside it, issue #248): it appears after connecting and has an age.
#[tokio::test]
async fn the_mount_position_is_status_mount_pointing() {
    let (h, dir) = engine("pointing");
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    let t0 = Instant::now();
    while h.status.borrow().mount.as_ref().and_then(|m| m.pointing.as_ref()).is_none() && t0.elapsed() < Duration::from_secs(5) { tokio::time::sleep(Duration::from_millis(50)).await; }
    let st = h.status.borrow().clone();
    let p = st.mount.as_ref().unwrap().pointing.as_ref().expect("pointing is filled");
    assert!(p.ra_hours.is_finite() && p.dec_deg.is_finite() && p.age_s >= 0.0 && p.age_s < 5.0);
    let j = serde_json::to_value(&st).unwrap();
    assert!(j["mount"]["pointing"]["ra_hours"].is_number());
    assert!(j["mount"].get("ra_hours").is_none(), "one position, in pointing");
    let _ = dir;
}

#[tokio::test]
async fn autofocus_sweeps_finds_the_peak_goes_there_from_below_and_refuses_what_it_should() {
    let (h, dir) = engine("af");
    assert!(h.call(Command::AutofocusStart { span: None, points: None, bursts: None, mode: None }).await.is_err());
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    // a tracking mount keeps the Sun in the scoring window (untracked, the simulated Sun drifts out of it in seconds)
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    let _focus = crate::seq_tests::FOCUS_TURN.lock().await;
    h.call(Command::OpenFocuser { driver: "simulator".into(), id: "sim_eaf".into() }).await.unwrap();
    // the simulated telescope is in focus at 4300; the focuser starts at 4000. On a loaded machine the simulated Sun can leave the scoring window
    // part way through a sweep (the scores then only fall, and the sharpest point is the first): that is the machine, not the sweep, so the sweep
    // gets three tries from 4000 and only fails when none of them finds the peak.
    let mut tries = vec![];
    let (a, best) = 'attempts: loop {
        h.call(Command::AutofocusStart { span: Some(500), points: Some(9), bursts: None, mode: None }).await.unwrap();
        if tries.is_empty() {
            // while it runs, moving by hand is refused
            assert!(h.call(Command::FocuserMove { to: Some(4100), by: None }).await.unwrap_err().contains("autofocus is running"));
            assert!(h.call(Command::AutofocusStart { span: None, points: None, bursts: None, mode: None }).await.unwrap_err().contains("already running"));
        }
        let mut last = None;
        for _ in 0..600 {
            tokio::time::sleep(Duration::from_millis(250)).await;
            let a = status(&h).await.autofocus.clone().unwrap();
            if a.state != "running" { last = Some(a); break; }
        }
        let a = last.expect("the sweep ended");
        let best = a.best.map(|b| b as i64);
        if a.state == "done" && best.is_some_and(|b| (b - 4300).abs() <= 60) { break 'attempts (a, best.unwrap()); }
        tries.push(format!("{}: found {best:?}: {} points {:?}", a.state, a.message, a.points));
        if tries.len() >= 3 { panic!("no sweep found the peak at 4300 in three tries: {tries:#?}"); }
        let _ = settled(&h).await;
        h.call(Command::FocuserMove { to: Some(4000), by: None }).await.unwrap();
        let _ = settled(&h).await;
    };
    assert_eq!(a.points.len(), 9);
    let f = settled(&h).await;
    assert!((f.position as i64 - best).abs() <= 2, "the focuser went to the peak: {} vs {best}", f.position);
    h.call(Command::CloseFocuser).await.unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// A Stop, and a failure, put the focuser back where the run started, and say so (a key with its parameters, ADR 0053).
#[tokio::test]
async fn a_stopped_autofocus_goes_back_to_where_it_started() {
    let (h, dir) = engine("af-stop");
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    let _focus = crate::seq_tests::FOCUS_TURN.lock().await;
    h.call(Command::OpenFocuser { driver: "simulator".into(), id: "sim_eaf".into() }).await.unwrap();
    let start = settled(&h).await.position;
    h.call(Command::AutofocusStart { span: Some(500), points: Some(9), bursts: None, mode: None }).await.unwrap();
    // wait until the sweep has moved the focuser away from where it started
    for _ in 0..200 {
        tokio::time::sleep(Duration::from_millis(50)).await;
        if (status(&h).await.position as i64 - start as i64).abs() > 150 { break; }
    }
    assert!((status(&h).await.position as i64 - start as i64).abs() > 150, "the sweep moved the focuser");
    h.call(Command::AutofocusStop).await.unwrap();
    let mut last = None;
    for _ in 0..300 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let f = status(&h).await;
        let a = f.autofocus.clone().unwrap();
        if a.state != "running" { last = Some((f, a)); break; }
    }
    let (f, a) = last.expect("the stopped run ended");
    assert_eq!(a.state, "stopped", "{}", a.message);
    assert_eq!(f.position, start, "back where it started");
    assert_eq!(a.message_key.as_deref(), Some("autofocus.stopped_back"));
    assert_eq!(a.message_params.as_ref().and_then(|p| p["start"].as_str()), Some(start.to_string().as_str()));
    assert!(a.message.contains(&start.to_string()), "{}", a.message);
    // a Stop with nothing running is refused
    assert!(h.call(Command::AutofocusStop).await.is_err());
    h.call(Command::CloseFocuser).await.unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_failed_autofocus_goes_back_to_where_it_started_and_says_why() {
    let (h, dir) = engine("af-fail");
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    let _focus = crate::seq_tests::FOCUS_TURN.lock().await;
    h.call(Command::OpenFocuser { driver: "simulator".into(), id: "sim_eaf".into() }).await.unwrap();
    let start = settled(&h).await.position;
    h.call(Command::AutofocusStart { span: Some(500), points: Some(9), bursts: None, mode: None }).await.unwrap();
    for _ in 0..200 {
        tokio::time::sleep(Duration::from_millis(50)).await;
        if (status(&h).await.position as i64 - start as i64).abs() > 150 { break; }
    }
    // the camera goes away part way through the sweep
    h.call(Command::CloseCamera).await.unwrap();
    let mut last = None;
    for _ in 0..300 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let f = status(&h).await;
        let a = f.autofocus.clone().unwrap();
        if a.state != "running" { last = Some((f, a)); break; }
    }
    let (f, a) = last.expect("the failed run ended");
    assert_eq!(a.state, "failed", "{}", a.message);
    assert_eq!(f.position, start, "back where it started");
    assert_eq!(a.message_key.as_deref(), Some("autofocus.failed.camera_off"));
    assert!(a.message.contains(&start.to_string()), "{}", a.message);
    h.call(Command::CloseFocuser).await.unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_analysis_finds_a_peak_between_points_and_says_when_there_is_none() {
    // a parabola peaking at 4300, measured every 100 steps
    let pts: Vec<[f64; 3]> = (0..9).map(|i| { let x = 3900.0 + 100.0 * i as f64; [x, 10.0 - (x - 4310.0).powi(2) / 20_000.0, 0.1] }).collect();
    let (t, msg) = analyse_sweep(&pts, 4000);
    let msg = msg.0;
    assert!((t.unwrap() as i64 - 4310).abs() <= 3, "{t:?} {msg}");
    // the peak at the end of the sweep says so
    let rising: Vec<[f64; 3]> = (0..9).map(|i| [3900.0 + 100.0 * i as f64, 1.0 + i as f64, 0.1]).collect();
    let (t, msg) = analyse_sweep(&rising, 4000);
    let msg = msg.0;
    assert_eq!(t, Some(4700));
    assert!(msg.contains("end of the sweep"), "{msg}");
    // flat scores: no peak, back to the start
    let flat: Vec<[f64; 3]> = (0..9).map(|i| [3900.0 + 100.0 * i as f64, 5.0, 0.1]).collect();
    let (t, msg) = analyse_sweep(&flat, 4000);
    let msg = msg.0;
    assert_eq!(t, None);
    assert!(msg.contains("No clear peak"), "{msg}");
}

/// The automatic sweep after a flip moves only on a clear verdict, and the verdict compares repeated measurements, never one.
#[test]
fn the_automatic_sweep_moves_only_on_a_clear_verdict() {
    let step = |i: usize| 3950.0 + 200.0 / 3.0 * i as f64;
    // a clear peak at 4300 inside a sweep round 4150, the sweep's point at the start agreeing with the baseline
    let curve = |x: f64| 10.0 - (x - 4300.0).powi(2) / 20_000.0;
    let pts: Vec<[f64; 3]> = (0..7).map(|i| [step(i), curve(step(i)), 0.1]).collect();
    let base = [4150.0, curve(4150.0), 0.1];
    let t = judge_auto_sweep(&pts, 4150, base).expect("a clear peak");
    assert!((t as i64 - 4300).abs() <= 15, "{t}");
    // seeing or cloud changed during the sweep: the start measured again disagrees with the baseline, so it stays
    assert_eq!(judge_auto_sweep(&pts, 4150, [4150.0, curve(4150.0) * 1.4, 0.1]), Err("notice.flip_autofocus_kept_changed"));
    // the peak at the end of the sweep: the true focus may lie beyond it, so it stays
    let rising: Vec<[f64; 3]> = (0..7).map(|i| [step(i), 1.0 + i as f64, 0.1]).collect();
    assert_eq!(judge_auto_sweep(&rising, 4150, [4150.0, 4.0, 0.1]), Err("notice.flip_autofocus_kept_edge"));
    // flat: no peak
    let flat: Vec<[f64; 3]> = (0..7).map(|i| [step(i), 5.0, 0.1]).collect();
    assert_eq!(judge_auto_sweep(&flat, 4150, [4150.0, 5.0, 0.1]), Err("notice.flip_autofocus_kept_no_peak"));
    // a peak smaller than the noise of the best point: it stays
    let noisy: Vec<[f64; 3]> = (0..7).map(|i| [step(i), if i == 4 { 7.0 } else { 5.0 }, 1.5]).collect();
    assert_eq!(judge_auto_sweep(&noisy, 4150, [4150.0, 5.0, 1.5]), Err("notice.flip_autofocus_kept_noise"));
    // the check at the chosen position: worse than the start beyond the noise of both means back; within it, kept
    assert!(verified([4150.0, 8.0, 0.1], [4300.0, 9.5, 0.1]));
    assert!(verified([4150.0, 8.0, 0.2], [4300.0, 7.8, 0.2]), "within the noise");
    assert!(!verified([4150.0, 8.0, 0.1], [4300.0, 6.0, 0.1]), "clearly worse");
    // every approach ends with an upward move (backlash): from above it goes a margin below first
    assert_eq!(approach(4300, 4150, 30).into_iter().collect::<Vec<_>>(), vec![4050, 4150]);
    assert_eq!(approach(4100, 4150, 300).into_iter().collect::<Vec<_>>(), vec![4150]);
}

#[tokio::test]
async fn the_simulated_focuser_opens_moves_stops_and_keeps_its_settings() {
    let (h, dir) = engine("sim");
    let list = h.call(Command::ListFocusers).await.unwrap();
    // a real CH340 port on the machine running the tests is listed too (as the Gemini driver's candidate): look for the simulator
    assert!(list.as_array().unwrap().iter().any(|f| f["id"] == "sim_eaf"), "{list}");
    assert!(h.call(Command::FocuserMove { to: Some(100), by: None }).await.unwrap_err().contains("no focuser open"));
    let _focus = crate::seq_tests::FOCUS_TURN.lock().await;
    h.call(Command::OpenFocuser { driver: "simulator".into(), id: "sim_eaf".into() }).await.unwrap();
    let f = status(&h).await;
    assert_eq!((f.position, f.max_step, f.hardware_max_step, f.moving), (4000, 8000, 65_000, false));

    // to a position, and the status follows the move to the end
    let r = h.call(Command::FocuserMove { to: Some(4200), by: None }).await.unwrap();
    assert_eq!(r["target"], 4200);
    assert!(status(&h).await.moving);
    let f = settled(&h).await;
    assert_eq!(f.position, 4200);

    // by a number of steps, inward; and clamped at the ends instead of refused
    h.call(Command::FocuserMove { to: None, by: Some(-150) }).await.unwrap();
    assert_eq!(settled(&h).await.position, 4050);
    let r = h.call(Command::FocuserMove { to: None, by: Some(20_000) }).await.unwrap();
    assert_eq!(r["target"], 8000, "by is clamped to the maximum");
    h.call(Command::FocuserHalt).await.unwrap();
    let held = settled(&h).await;
    assert!(held.position < 8000 && held.target.is_none());

    // beyond the maximum is refused; both or neither of to and by is refused
    assert!(h.call(Command::FocuserMove { to: Some(9000), by: None }).await.unwrap_err().contains("beyond the maximum"));
    assert!(h.call(Command::FocuserMove { to: None, by: None }).await.unwrap_err().contains("where to"));
    assert!(h.call(Command::FocuserMove { to: Some(1), by: Some(1) }).await.unwrap_err().contains("where to"));

    // settings: the maximum, backlash and direction are kept; a new zero is refused while moving and applied when still
    h.call(Command::FocuserSettings { max_step: Some(12_000), backlash: Some(40), reverse: Some(true), beep: None, position: None }).await.unwrap();
    let f = status(&h).await;
    assert_eq!((f.max_step, f.backlash, f.reverse), (12_000, 40, true));
    assert!(h.call(Command::FocuserSettings { max_step: Some(70_000), backlash: None, reverse: None, beep: None, position: None }).await.is_err());
    h.call(Command::FocuserSettings { max_step: None, backlash: None, reverse: None, beep: None, position: Some(0) }).await.unwrap();
    assert_eq!(status(&h).await.position, 0);

    // the position is remembered for the active optical setup, and only when there is one
    assert!(h.call(Command::FocuserSavePosition).await.unwrap_err().contains("no optical setup is active"));
    h.call(Command::SaveSetup { name: "Test train".into(), body: json!({}) }).await.unwrap();
    h.call(Command::FocuserMove { to: Some(1234), by: None }).await.unwrap();
    settled(&h).await;
    h.call(Command::FocuserSavePosition).await.unwrap();
    let f = status(&h).await;
    assert_eq!((f.setup.as_deref(), f.setup_position), (Some("Test train"), Some(1234)));
    // updating the setup keeps it
    h.call(Command::SaveSetup { name: "Test train".into(), body: json!({ "notes": "x" }) }).await.unwrap();
    assert_eq!(status(&h).await.setup_position, Some(1234));

    h.call(Command::CloseFocuser).await.unwrap();
    assert!(h.status.borrow().focuser.is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_simulated_focuser_is_not_remembered_for_the_next_start() {
    let (h, dir) = engine("startup");
    let _focus = crate::seq_tests::FOCUS_TURN.lock().await;
    h.call(Command::OpenFocuser { driver: "simulator".into(), id: "sim_eaf".into() }).await.unwrap();
    let cfg = std::fs::read_to_string(dir.join("cfg.json")).unwrap_or_default();
    assert!(!cfg.contains("sim_eaf"), "{cfg}");
    let _ = std::fs::remove_dir_all(dir);
}

/// Stop motion (#481, PR 20b): `MountStop` halts the focuser too, and the answer stays the mount's ("no mount connected" here).
#[tokio::test]
async fn stop_motion_halts_the_focuser_as_well_as_the_mount() {
    let (h, dir) = engine("stop-motion");
    let _focus = crate::seq_tests::FOCUS_TURN.lock().await;
    h.call(Command::OpenFocuser { driver: "simulator".into(), id: "sim_eaf".into() }).await.unwrap();
    h.call(Command::FocuserMove { to: None, by: Some(20_000) }).await.unwrap();
    assert!(status(&h).await.moving);
    let e = h.call(Command::MountStop).await.unwrap_err();
    assert!(e.contains("no mount connected"), "{e}");
    let held = settled(&h).await;
    assert!(held.position < 8000 && held.target.is_none(), "the focuser was halted at {}", held.position);
    let _ = std::fs::remove_dir_all(dir);
}

/// A sweep never takes a single point that stands out from its neighbours with a very different noise (a frame at another exposure): the artefact of
/// 2026-12-27, where the first point scored 3.2 against about 1 for the rest and the sweep "peaked at the end".
#[test]
fn a_lonely_point_with_another_noise_is_not_the_best() {
    let mut pts: Vec<[f64; 3]> = (0..9).map(|i| { let x = 20_320.0 + 20.0 * i as f64; [x, 1.06 - (x - 20_410.0).powi(2) / 15_000.0, 0.05] }).collect();
    pts[0] = [20_320.0, 3.20, 0.30];
    pts[1][2] = 1.0;
    pts[2][2] = 1.2;
    let (t, msg) = analyse_sweep(&pts, 20_400);
    let t = t.expect("a peak") as i64;
    assert!((t - 20_410).abs() <= 25, "{t} {}", msg.0);
    assert_ne!(msg.1.as_deref(), Some("autofocus.found_edge"), "{}", msg.0);
    // a real peak, twice its neighbours with the same noise, is kept
    let real: Vec<[f64; 3]> = vec![[0.0, 1.0, 0.1], [100.0, 1.2, 0.1], [200.0, 5.0, 0.1], [300.0, 1.1, 0.1], [400.0, 1.0, 0.1]];
    assert_eq!(without_outliers(&real).len(), 5);
}

/// While a lane recording is paused the camera is left at its last lane's exposure: a sweep takes the shortest lane that is not masked, and puts the
/// exposure back at the end.
#[tokio::test]
async fn an_autofocus_in_a_paused_lane_recording_takes_the_reference_lane_exposure_and_gives_it_back() {
    let (h, dir) = engine("af-lanes");
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    let _focus = crate::seq_tests::FOCUS_TURN.lock().await;
    h.call(Command::OpenFocuser { driver: "simulator".into(), id: "sim_eaf".into() }).await.unwrap();
    let t0 = Instant::now();
    while !h.status.borrow().camera.as_ref().is_some_and(|c| c.width > 0) && t0.elapsed() < Duration::from_secs(20) { tokio::time::sleep(Duration::from_millis(50)).await; }
    let lane = |name: &str, us: f64, mask: bool| LaneSpec { name: name.into(), exposure_us: us, gain: None, frames: Some(3), seconds: None, mask_disc: mask, filter: None };
    let lanes = vec![lane("disc", 7114.0, false), lane("prominence", 56912.0, true)];
    h.call(Command::CaptureLanes { name: Some("lanes".into()), kind: None, cycle_interval_s: None, lanes, cycles: None, format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false }).await.unwrap();
    h.call(Command::CapturePause).await.unwrap();
    // the camera is left at the last lane's exposure
    h.call(Command::SetControl { id: CTRL_EXPOSURE_US.into(), value: 56912.0 }).await.unwrap();
    let exposure = || h.status.borrow().camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == CTRL_EXPOSURE_US).map(|c| c.value)).unwrap_or(0.0);
    assert!((exposure() - 56912.0).abs() < 1.0);
    h.call(Command::AutofocusStart { span: Some(80), points: Some(5), bursts: Some(1), mode: None }).await.unwrap();
    assert!((exposure() - 7114.0).abs() < 1.0, "the sweep runs at the disc lane's exposure: {}", exposure());
    h.call(Command::AutofocusStop).await.unwrap();
    for _ in 0..300 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        if status(&h).await.autofocus.as_ref().is_some_and(|a| a.state != "running") { break; }
    }
    assert!((exposure() - 56912.0).abs() < 1.0, "what was there is put back: {}", exposure());
    h.call(Command::CloseFocuser).await.unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// The width of the bell is where the score falls to 75 % of its peak: about 60 steps for the numbers of the real session of 2026-12-27.
#[test]
fn the_bell_width_is_where_the_score_falls_to_three_quarters() {
    let bell = |x: f64| 0.66 + (1.14 - 0.66) * (-((x - 4282.0) / 67.0).powi(2)).exp();
    let pts: Vec<[f64; 3]> = (-3..=3).map(|i| { let x = 4282.0 + 67.0 * i as f64; [x, bell(x), 0.03] }).collect();
    let w = bell_width(&pts, 4282.0).expect("the score falls");
    assert!((45..=75).contains(&w), "{w}");
    // a flat curve never falls to it
    let flat: Vec<[f64; 3]> = (0..7).map(|i| [4000.0 + 50.0 * i as f64, 1.0, 0.03]).collect();
    assert_eq!(bell_width(&flat, 4150.0), None);
}

async fn simulated_rig(name: &str) -> (Handle, std::path::PathBuf, tokio::sync::MutexGuard<'static, ()>) {
    let (h, dir) = engine(name);
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    let g = crate::seq_tests::FOCUS_TURN.lock().await;
    h.call(Command::OpenFocuser { driver: "simulator".into(), id: "sim_eaf".into() }).await.unwrap();
    (h, dir, g)
}

async fn run_to_the_end(h: &Handle) -> (crate::status::FocuserStatus, crate::status::AutofocusStatus) {
    for _ in 0..2400 {
        tokio::time::sleep(Duration::from_millis(250)).await;
        let f = status(h).await;
        if let Some(a) = f.autofocus.clone() { if a.state != "running" && !f.moving { return (f, a); } }
    }
    panic!("the run did not end: {:?}", status(h).await.autofocus.map(|a| a.message));
}

/// Find focus: a wide pass, then a fine pass round its result, then a check; it learns the width, and Undo goes back to where it started.
#[tokio::test]
async fn find_focus_runs_two_passes_learns_the_width_and_can_be_undone() {
    let (h, dir, _g) = simulated_rig("af-find").await;
    let start = settled(&h).await.position;
    // the simulated telescope is in focus at 4300; the focuser starts at 4000
    h.call(Command::AutofocusStart { span: None, points: None, bursts: None, mode: None }).await.unwrap();
    let a = status(&h).await.autofocus.unwrap();
    assert_eq!((a.mode.as_str(), a.pass, a.passes), ("find", 1, 2));
    let mut saw_fine = false;
    let (f, a) = loop {
        tokio::time::sleep(Duration::from_millis(250)).await;
        let f = status(&h).await;
        let a = f.autofocus.clone().unwrap();
        saw_fine |= a.pass == 2;
        if a.state != "running" && !f.moving { break (f, a); }
    };
    assert!(saw_fine, "the fine pass ran by itself");
    assert_eq!(a.state, "done", "{}", a.message);
    assert_eq!(a.points.len(), 18, "nine points in each pass: {:?}", a.points);
    assert!((f.position as i64 - 4300).abs() <= 60, "near the simulated focus: {}", f.position);
    assert_eq!(a.message_key.as_deref(), Some("autofocus.find_done"));
    assert!(a.score_before.is_some() && a.score_after.is_some());
    let found = f.found.clone().expect("what was found is kept");
    assert_eq!((found.mode.as_str(), found.position), ("find", f.position));
    assert_eq!(f.undo_to, Some(start));
    // Undo goes back to where it started, once
    h.call(Command::AutofocusUndo).await.unwrap();
    assert_eq!(settled(&h).await.position, start);
    assert!(h.call(Command::AutofocusUndo).await.is_err());
    h.call(Command::CloseFocuser).await.unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Refocus: the careful run with a narrow range; its range is the one set, else the width learned, else 100.
#[tokio::test]
async fn refocus_checks_its_result_and_takes_its_range_from_the_setting_the_width_or_the_default() {
    let (h, dir, _g) = simulated_rig("af-refocus").await;
    assert_eq!(status(&h).await.ranges.refocus, 100, "the default before a Find focus");
    h.call(Command::SetFocusRanges { find: None, refocus: Some(60) }).await.unwrap();
    let r = status(&h).await.ranges;
    assert_eq!((r.refocus, r.refocus_set, r.find), (60, true, 400));
    assert!(h.call(Command::SetFocusRanges { find: None, refocus: Some(5) }).await.is_err());
    h.call(Command::SetFocusRanges { find: None, refocus: Some(0) }).await.unwrap();
    h.call(Command::FocuserMove { to: Some(4280), by: None }).await.unwrap();
    let _ = settled(&h).await;
    h.call(Command::AutofocusStart { span: None, points: Some(5), bursts: Some(2), mode: Some("refocus".into()) }).await.unwrap();
    let a = status(&h).await.autofocus.unwrap();
    assert_eq!((a.mode.as_str(), a.passes), ("refocus", 1));
    let (f, a) = run_to_the_end(&h).await;
    assert!(a.state == "done" || a.state == "kept", "{}: {}", a.state, a.message);
    assert!(a.score_before.is_some(), "it measured where it started first");
    assert!((f.position as i64 - 4300).abs() <= 120, "never worse than it started: {}", f.position);
    assert!(h.call(Command::AutofocusStart { span: None, points: None, bursts: None, mode: Some("nonsense".into()) }).await.unwrap_err().contains("autofocus mode"));
    h.call(Command::CloseFocuser).await.unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
