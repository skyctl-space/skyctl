use super::super::*;

/// An engine in a fresh folder; `pre` writes files (settings, a plan) before it starts. A short wait before a resume, so a test is quick.
fn engine_in(name: &str, pre: impl FnOnce(&std::path::Path)) -> (Handle, PathBuf) {
    let dir = std::env::temp_dir().join(format!("skyctl-seqresume-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    crate::config::set(&dir.join("cfg.json"), "sequence_resume", json!({ "enabled": true, "delay_s": 0.5 })).unwrap();
    pre(&dir);
    (spawn_at(&dir), dir)
}

fn spawn_at(dir: &std::path::Path) -> Handle {
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default())).0
}

async fn until(h: &Handle, secs: f64, what: &str, f: impl Fn(&Status) -> bool) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{what}: not within {secs} s; capture {:?}", h.status.borrow().capture.resume_pending.as_ref().map(|p| (p.after, p.waiting_for.clone())));
}

async fn open(h: &Handle) {
    let t0 = Instant::now();
    loop {
        match h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await {
            Ok(_) => return,
            Err(e) if e.contains("still writing") && t0.elapsed().as_secs() < 20 => tokio::time::sleep(Duration::from_millis(100)).await,
            Err(e) => panic!("opening the camera: {e}"),
        }
    }
}

/// A burst of 1 s every 3 s, 100 of them, 40 frames at most.
fn bursts(name: &str) -> Command {
    Command::CaptureBursts { name: Some(name.into()), frames: None, seconds: Some(1.0), interval_s: Some(3.0), bursts: Some(100), format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, until_stopped: false, filter: None }
}

async fn start(h: &Handle, cmd: impl Fn() -> Command) {
    let t0 = Instant::now();
    loop {
        match h.call(cmd()).await {
            Ok(_) => return,
            Err(e) if (e.contains("no frame received yet") || e.contains("still writing")) && t0.elapsed().as_secs() < 20 => tokio::time::sleep(Duration::from_millis(200)).await,
            Err(e) => panic!("starting the recording: {e}"),
        }
    }
}

fn notes(dir: &std::path::Path) -> Vec<(PathBuf, Value)> {
    fn walk(d: &std::path::Path, out: &mut Vec<(PathBuf, Value)>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() { walk(&p, out); }
            else if p.extension().is_some_and(|x| x == "json") {
                if let Some(v) = std::fs::read(&p).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|v| v.get("details").cloned()).filter(|d| d.get("burst").is_some()) { out.push((p, v)); }
            }
        }
    }
    let mut v = vec![];
    walk(&dir.join("data"), &mut v);
    v.sort_by_key(|(_, v)| v["burst"].as_u64());
    v
}

fn plan_on_file(dir: &std::path::Path) -> Option<crate::seqplan::Plan> {
    match crate::seqplan::load(&crate::seqplan::path(&dir.join("cfg.json"))) { crate::seqplan::Loaded::Plan(p) => Some(*p), _ => None }
}

fn a_plan(burst_no: u32, alive_ago_s: u64, resumes: Vec<u64>) -> crate::seqplan::Plan {
    let now = unix_now();
    crate::seqplan::Plan {
        version: crate::seqplan::new_version(),
        spec: ResumeSpec::Bursts { name: Some("restartrun".into()), frames: None, seconds: Some(1.0), interval_s: Some(3.0), bursts: Some(100), format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, filter: None, until_stopped: false },
        lanes_dir: None, burst_no, bursts_total: Some(100), started_unix: now - 600, last_burst_unix: now - alive_ago_s, alive_unix: now - alive_ago_s, resumes,
    }
}

async fn open_wheel_named(h: &Handle) {
    h.call(Command::OpenFilterWheel { driver: "simulator".into(), id: "0".into() }).await.unwrap();
    h.call(Command::FilterWheelSettings { names: Some(vec!["L".into(), "Ha".into(), "OIII".into(), "SII".into(), "R".into()]), slots: None }).await.unwrap();
}

async fn wheel_status(h: &Handle) -> crate::status::FilterWheelStatus { h.status.borrow().filter_wheel.clone().unwrap() }

fn saved_wheels(dir: &std::path::Path) -> Value { crate::config::read(&dir.join("cfg.json")).get("filter_wheel").cloned().unwrap() }

#[tokio::test]
async fn two_wheels_keep_their_own_names_and_slot_counts_and_a_wheel_gets_them_back() {
    let (h, dir) = engine_in("wheel-two", |_| {});
    let names = |v: &[&str]| Some(v.iter().map(|x| x.to_string()).collect::<Vec<_>>());
    h.call(Command::OpenFilterWheel { driver: "simulator".into(), id: "0".into() }).await.unwrap();
    assert_eq!(wheel_status(&h).await.identity.as_deref(), Some("simulator-0"));
    h.call(Command::FilterWheelSettings { names: names(&["L", "R", "G", "B", "Ha"]), slots: Some(7) }).await.unwrap();
    // a second wheel starts with nothing: not the first one's names, not its slot count
    h.call(Command::OpenFilterWheel { driver: "simulator".into(), id: "1".into() }).await.unwrap();
    let w = wheel_status(&h).await;
    assert_eq!((w.identity.as_deref(), w.slots, w.filters[0].as_str()), (Some("simulator-1"), 5, "Slot 1"));
    h.call(Command::FilterWheelSettings { names: names(&["Lum", "Red"]), slots: None }).await.unwrap();
    // back to the first: its own names and its 7 slots
    h.call(Command::OpenFilterWheel { driver: "simulator".into(), id: "0".into() }).await.unwrap();
    let w = wheel_status(&h).await;
    assert_eq!((w.slots, w.filters[..5].join(",")), (7, "L,R,G,B,Ha".to_string()));
    h.call(Command::OpenFilterWheel { driver: "simulator".into(), id: "1".into() }).await.unwrap();
    let w = wheel_status(&h).await;
    assert_eq!((w.slots, w.filters[..2].join(",")), (5, "Lum,Red".to_string()));
    // closed and opened again, and after a restart of the app: still there
    h.call(Command::CloseFilterWheel).await.unwrap();
    h.call(Command::OpenFilterWheel { driver: "simulator".into(), id: "1".into() }).await.unwrap();
    assert_eq!(wheel_status(&h).await.filters[0], "Lum");
    let saved = saved_wheels(&dir);
    assert_eq!(saved["simulator-0"]["names"][0], "L");
    assert_eq!(saved["simulator-0"]["slots"], 7);
    assert_eq!(saved["simulator-1"]["names"][1], "Red");
    assert!(saved.get("names").is_none(), "the new layout is a map by wheel");
}

#[tokio::test]
async fn the_names_saved_in_the_old_layout_go_to_the_first_wheel_opened_and_are_saved_in_the_new_layout() {
    let (h, dir) = engine_in("wheel-migrate", |d| {
        crate::config::set(&d.join("cfg.json"), "filter_wheel", json!({ "names": ["L", "Ha", "OIII"], "slots": 7 })).unwrap();
    });
    h.call(Command::OpenFilterWheel { driver: "simulator".into(), id: "0".into() }).await.unwrap();
    let w = wheel_status(&h).await;
    assert_eq!((w.slots, w.filters[..3].join(",")), (7, "L,Ha,OIII".to_string()));
    let saved = saved_wheels(&dir);
    assert_eq!(saved["simulator-0"]["names"][1], "Ha", "migrated at once: {saved}");
    assert!(saved.get("names").is_none() && saved.get("slots").is_none());
    // a wheel opened after that does not get them
    h.call(Command::OpenFilterWheel { driver: "simulator".into(), id: "1".into() }).await.unwrap();
    let w = wheel_status(&h).await;
    assert_eq!((w.slots, w.filters[0].as_str()), (5, "Slot 1"));
}

fn lane(name: &str, filter: Option<&str>) -> LaneSpec {
    LaneSpec { name: name.into(), exposure_us: 2000.0, gain: None, frames: Some(3), seconds: None, mask_disc: false, filter: filter.map(String::from) }
}

fn all_notes(dir: &std::path::Path) -> Vec<Value> {
    notes(dir).into_iter().map(|(_, v)| v).collect()
}

#[tokio::test]
async fn a_recording_through_a_filter_is_refused_without_a_wheel_or_with_a_filter_it_does_not_have() {
    let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
    let (h, _dir) = engine_in("filter-refuse", |_| {});
    open(&h).await;
    let go = |f: &str| Command::CaptureBursts { name: None, frames: Some(3), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, until_stopped: false, filter: Some(f.into()) };
    let e = h.call(go("Ha")).await.unwrap_err();
    assert!(e.contains("no filter wheel is connected"), "{e}");
    open_wheel_named(&h).await;
    let e = h.call(go("Luminance")).await.unwrap_err();
    assert!(e.contains("no filter called Luminance") && e.contains("OIII"), "{e}");
    assert_eq!(h.status.borrow().capture.state, "idle", "nothing started");
}

#[tokio::test]
async fn a_sequence_turns_the_wheel_before_its_first_frame_and_says_so_in_the_note_and_the_name() {
    let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
    let (h, dir) = engine_in("filter-seq", |_| {});
    open(&h).await;
    open_wheel_named(&h).await;
    // the wheel is at slot 1 (L); the recording asks for OIII, two slots away (0.8 s on the simulated wheel)
    start(&h, || Command::CaptureBursts { name: Some("moonrun".into()), frames: Some(3), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, until_stopped: false, filter: Some("oiii".into()) }).await;
    until(&h, 30.0, "done", |s| s.capture.state == "idle" && s.capture.last_file.is_some() || s.capture.state == "idle" && s.capture.phase.contains("captured")).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let n = all_notes(&dir);
    assert_eq!(n.len(), 1, "{n:?}");
    assert_eq!(n[0]["filter"], json!("OIII"), "{:?}", n[0]);
    assert!(n[0]["filter_turn_s"].as_f64().unwrap() >= 0.7, "the turn was waited for: {:?}", n[0]["filter_turn_s"]);
    assert!(n[0]["duration_s"].as_f64().unwrap() < 5.0, "its timing does not hold the turn");
    assert_eq!(h.status.borrow().filter_wheel.as_ref().unwrap().position, Some(2));
    let named: Vec<String> = notes(&dir).into_iter().map(|(p, _)| p.file_name().unwrap().to_string_lossy().to_string()).collect();
    assert!(named[0].contains("_OIII_moonrun"), "the filter is in the name: {named:?}");
    let note: Value = serde_json::from_slice(&std::fs::read(notes(&dir)[0].0.clone()).unwrap()).unwrap();
    assert_eq!(note["calibration_key"]["filter"], json!("OIII"));
}

#[tokio::test]
async fn each_lane_has_its_own_filter_and_the_wheel_turns_only_when_they_differ() {
    let (h, dir) = engine_in("filter-lanes", |_| {});
    open(&h).await;
    open_wheel_named(&h).await;
    // lane order: Ha, Ha (same filter: no turn), OIII (turn), with no filter on the last (it stays where it was)
    let cmd = || Command::CaptureLanes { name: None, kind: None, cycle_interval_s: None, lanes: vec![lane("a", Some("Ha")), lane("b", Some("Ha")), lane("c", Some("OIII")), lane("d", None)], cycles: Some(1), format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false };
    start(&h, cmd).await;
    until(&h, 60.0, "done", |s| s.capture.state == "idle").await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let n = all_notes(&dir);
    assert_eq!(n.len(), 4, "{n:?}");
    let f = |lane: &str| n.iter().find(|v| v["lane"] == json!(lane)).unwrap().clone();
    assert_eq!(f("a")["filter"], json!("Ha"));
    assert!(f("a")["filter_turn_s"].as_f64().is_some(), "the first lane turned the wheel from L");
    assert_eq!(f("b")["filter"], json!("Ha"));
    assert!(f("b")["filter_turn_s"].is_null(), "same filter as the lane before: no turn");
    assert_eq!(f("c")["filter"], json!("OIII"));
    assert!(f("c")["filter_turn_s"].as_f64().is_some());
    assert_eq!(f("d")["filter"], json!("OIII"), "no filter chosen: the wheel stays");
    assert!(f("d")["filter_turn_s"].is_null());
    let names: Vec<String> = notes(&dir).into_iter().map(|(p, _)| p.file_name().unwrap().to_string_lossy().to_string()).collect();
    assert!(names.iter().any(|x| x.starts_with("a_Ha_c001")) && names.iter().any(|x| x.starts_with("c_OIII_c001")) && names.iter().any(|x| x.starts_with("d_c001")), "{names:?}");
    let manifest: Value = serde_json::from_slice(&std::fs::read(notes(&dir)[0].0.parent().unwrap().parent().unwrap().join("session.json")).unwrap()).unwrap();
    assert_eq!(manifest["details"]["lanes"][2]["filter"], json!("OIII"));
}

#[tokio::test]
async fn a_camera_drop_mid_sequence_carries_on_with_the_numbering() {
    let (h, dir) = engine_in("drop", |_| {});
    open(&h).await;
    start(&h, || bursts("sunrun")).await;
    until(&h, 30.0, "burst 2", |s| s.capture.burst.unwrap_or(0) >= 2).await;
    assert!(plan_on_file(&dir).is_some(), "the plan is on the app's disk while it runs");
    h.call(Command::SimCameraDrop).await.unwrap();
    let cut = plan_on_file(&dir).expect("the drop keeps the plan").burst_no;
    assert!(cut >= 2);
    {
        let st = h.status.borrow();
        assert!(!matches!(st.capture.state, "bursts" | "sequence"), "{}", st.capture.state);
        let p = st.capture.resume_pending.as_ref().expect("a pending resume is shown");
        assert_eq!((p.after, p.burst), ("camera_drop", cut + 1));
        assert_eq!(p.waiting_for.as_deref(), Some("the camera"));
    }
    open(&h).await;
    until(&h, 30.0, "the sequence carries on", |s| s.capture.burst == Some(cut + 1)).await;
    let lr = h.status.borrow().capture.last_resume.clone().expect("the last resume is told");
    assert_eq!((lr.after, lr.burst), ("camera_drop", cut + 1));
    assert!(h.status.borrow().capture.resume_pending.is_none());
    assert_eq!(h.status.borrow().capture.resumes, 1);
    h.call(Command::CaptureStop).await.unwrap();
    until(&h, 20.0, "stopped", |s| s.capture.state == "idle").await;
    assert!(plan_on_file(&dir).is_none(), "a stop by the user clears the plan");
    let notes = notes(&dir);
    let numbers: Vec<u64> = notes.iter().map(|(_, v)| v["burst"].as_u64().unwrap()).collect();
    let mut uniq = numbers.clone();
    uniq.dedup();
    assert_eq!(numbers, uniq, "no burst number is used twice: {numbers:?}");
    assert!(numbers.contains(&(cut as u64 + 1)), "{numbers:?}");
    for (p, _) in &notes {
        let n = p.to_string_lossy();
        assert!(!n.contains("-resumed") && !n.contains("resumed"), "no suffix in names: {n}");
    }
    let after = notes.iter().find(|(_, v)| v["burst"].as_u64() == Some(cut as u64 + 1)).unwrap();
    assert_eq!(after.1["resumed_after"], json!("camera_drop"));
    assert!(after.1["gap_s"].as_f64().is_some_and(|g| g >= 0.0));
    let first = notes.iter().find(|(_, v)| v["burst"].as_u64() == Some(1)).unwrap();
    assert!(first.1["resumed_after"].is_null(), "bursts before the drop say nothing");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn an_interrupted_recording_keeps_the_filter_it_began_with_in_its_note() {
    let (h, dir) = engine_in("dropfilter", |_| {});
    open(&h).await;
    open_wheel_named(&h).await;
    let cmd = || Command::CaptureBursts { name: Some("ha".into()), frames: None, seconds: Some(30.0), interval_s: Some(40.0), bursts: Some(5), format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, until_stopped: false, filter: Some("Ha".into()) };
    start(&h, cmd).await;
    until(&h, 40.0, "frames in the first burst", |s| s.capture.state == "bursts" && s.capture.done >= 3).await;
    // the wheel is gone when the note is written (it hangs on the camera that dropped), then the camera drops
    h.call(Command::CloseFilterWheel).await.unwrap();
    assert!(h.status.borrow().filter_wheel.is_none());
    h.call(Command::SimCameraDrop).await.unwrap();
    until(&h, 30.0, "the recording to be cut", |s| !matches!(s.capture.state, "bursts" | "sequence")).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    fn top(d: &std::path::Path, out: &mut Vec<Value>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() { top(&p, out); }
            else if p.extension().is_some_and(|x| x == "json") {
                if let Some(v) = std::fs::read(&p).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).filter(|v| v["details"]["stopped_early"] == json!("camera error")) { out.push(v); }
            }
        }
    }
    let mut cut = vec![];
    top(&dir.join("data"), &mut cut);
    assert_eq!(cut.len(), 1, "one burst was cut: {cut:?}");
    assert_eq!(cut[0]["filter"], json!("Ha"), "the filter it began with, not null");
    assert_eq!(cut[0]["filter_wheel"]["slots"], json!(5));
    assert!(cut[0]["details"]["duration_s"].as_f64().is_some_and(|d| d > 0.0));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_camera_that_comes_back_by_itself_says_so_and_one_opened_by_hand_does_not() {
    let (h, dir) = engine_in("camback", |d| {
        crate::config::set(&d.join("cfg.json"), "startup", json!({ "enabled": true, "camera": ["simulator", "sim_cooled"] })).unwrap();
    });
    until(&h, 40.0, "the remembered camera opens by itself", |s| s.camera.as_ref().is_some_and(|c| c.width > 0)).await;
    let told = |h: &Handle, key: &str| h.status.borrow().notices.iter().filter(|n| n.key.as_deref() == Some(key)).count();
    assert_eq!(told(&h, "notice.the_camera_is_back"), 0, "the first opening after a start is not a return");
    h.call(Command::SimCameraDrop).await.unwrap();
    until(&h, 30.0, "the drop", |s| s.camera.is_none()).await;
    until(&h, 60.0, "the camera is looked for and found again", |s| s.notices.iter().any(|n| n.key.as_deref() == Some("notice.the_camera_is_back"))).await;
    assert_eq!(told(&h, "notice.the_camera_is_back"), 1);
    // the drop is one entry, with its own key, and it is cleared by the notice that ends it (owner, 2026-12-30)
    let (lost, open_lost): (Vec<_>, Vec<_>) = {
        let st = h.status.borrow();
        let l: Vec<_> = st.notices.iter().filter(|n| n.key.as_deref().is_some_and(|k| k.starts_with("notice.camera_stopped_answering"))).map(|n| n.acked).collect();
        (l.clone(), l.into_iter().filter(|a| !a).collect())
    };
    assert_eq!(lost.len(), 1, "one drop, one notice");
    assert!(open_lost.is_empty(), "the camera is back: the 'stopped answering' notice is acknowledged");
    // opened by hand after a drop: nothing to say
    h.call(Command::SimCameraDrop).await.unwrap();
    until(&h, 30.0, "the second drop", |s| s.camera.is_none()).await;
    open(&h).await;
    until(&h, 30.0, "the camera is open again", |s| s.camera.as_ref().is_some_and(|c| c.width > 0)).await;
    assert_eq!(told(&h, "notice.the_camera_is_back"), 1, "a person's own Open is not announced");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_user_stop_is_never_resumed_and_the_switch_and_cancel_work() {
    let (h, dir) = engine_in("stop", |_| {});
    open(&h).await;
    start(&h, || bursts("stopped")).await;
    until(&h, 30.0, "burst 1", |s| s.capture.burst.unwrap_or(0) >= 1).await;
    h.call(Command::CaptureStop).await.unwrap();
    until(&h, 20.0, "stopped", |s| s.capture.state == "idle").await;
    assert!(plan_on_file(&dir).is_none());
    h.call(Command::SimCameraDrop).await.unwrap();
    assert!(h.status.borrow().capture.resume_pending.is_none(), "nothing was running: nothing to resume");
    open(&h).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(h.status.borrow().capture.state, "idle");

    // a pending resume is cancelled: the plan goes, nothing starts
    start(&h, || bursts("cancelled")).await;
    until(&h, 30.0, "burst 1", |s| s.capture.burst.unwrap_or(0) >= 1).await;
    h.call(Command::SimCameraDrop).await.unwrap();
    assert!(h.status.borrow().capture.resume_pending.is_some());
    h.call(Command::CancelSequenceResume).await.unwrap();
    assert!(h.status.borrow().capture.resume_pending.is_none() && plan_on_file(&dir).is_none());
    open(&h).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(h.status.borrow().capture.state, "idle");
    assert!(h.call(Command::CancelSequenceResume).await.is_err(), "nothing is pending");

    // Stop while a resume is pending is a stop too
    start(&h, || bursts("stoppending")).await;
    until(&h, 30.0, "burst 1", |s| s.capture.burst.unwrap_or(0) >= 1).await;
    h.call(Command::SimCameraDrop).await.unwrap();
    h.call(Command::CaptureStop).await.unwrap();
    assert!(h.status.borrow().capture.resume_pending.is_none() && plan_on_file(&dir).is_none());

    // switched off: a drop leaves nothing to resume
    h.call(Command::SetSequenceResume { enabled: Some(false), window_min: Some(30) }).await.unwrap();
    assert_eq!((h.status.borrow().capture.auto_resume.enabled, h.status.borrow().capture.auto_resume.window_min), (false, 30));
    assert!(h.call(Command::SetSequenceResume { enabled: None, window_min: Some(0) }).await.is_err());
    open(&h).await;
    start(&h, || bursts("off")).await;
    until(&h, 30.0, "burst 1", |s| s.capture.burst.unwrap_or(0) >= 1).await;
    h.call(Command::SimCameraDrop).await.unwrap();
    assert!(h.status.borrow().capture.resume_pending.is_none() && plan_on_file(&dir).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_restart_with_a_plan_on_file_carries_on_after_it() {
    let (h, dir) = engine_in("restart", |d| {
        crate::seqplan::save(&crate::seqplan::path(&d.join("cfg.json")), &a_plan(44, 20, vec![])).unwrap();
    });
    open(&h).await;
    until(&h, 30.0, "b045", |s| s.capture.burst == Some(45)).await;
    let lr = h.status.borrow().capture.last_resume.clone().unwrap();
    assert_eq!(lr.after, "restart");
    assert!(lr.gap_s >= 19.0 && lr.gap_s < 120.0, "{}", lr.gap_s);
    assert_eq!(h.status.borrow().capture.bursts_total, Some(100), "the total of the plan is not made smaller");
    until(&h, 20.0, "b046", |s| s.capture.burst == Some(46)).await;
    h.call(Command::CaptureStop).await.unwrap();
    until(&h, 20.0, "stopped", |s| s.capture.state == "idle").await;
    assert!(plan_on_file(&dir).is_none());
    let notes = notes(&dir);
    let n45 = notes.iter().find(|(_, v)| v["burst"] == json!(45)).expect("b045 has its note");
    assert_eq!((n45.1["resumed_after"].clone(), n45.1["name"].clone()), (json!("restart"), json!("restartrun")));
    assert!(n45.0.to_string_lossy().contains("_b045"), "{:?}", n45.0);
    assert!(!notes.iter().any(|(p, _)| p.to_string_lossy().contains("resumed")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_stale_corrupt_or_overused_plan_is_ignored_with_a_notice() {
    for (name, pre, wants) in [
        ("stale", Box::new(|d: &std::path::Path| { crate::seqplan::save(&crate::seqplan::path(&d.join("cfg.json")), &a_plan(7, 3600, vec![])).unwrap(); }) as Box<dyn FnOnce(&std::path::Path)>, "last seen running"),
        ("corrupt", Box::new(|d: &std::path::Path| { std::fs::write(crate::seqplan::path(&d.join("cfg.json")), b"{ \"version\": 1, \"spec\": ").unwrap(); }), "damaged"),
        ("six", Box::new(|d: &std::path::Path| { let n = unix_now(); crate::seqplan::save(&crate::seqplan::path(&d.join("cfg.json")), &a_plan(7, 5, (1..=6).map(|i| n - i * 100).collect())).unwrap(); }), "6 times"),
    ] {
        let (h, dir) = engine_in(name, pre);
        open(&h).await;
        until(&h, 15.0, "a notice says why", |s| s.notices.iter().any(|n| n.text.contains(wants))).await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        assert_eq!(h.status.borrow().capture.state, "idle", "{name}: nothing was started");
        assert!(h.status.borrow().capture.resume_pending.is_none());
        assert!(!crate::seqplan::path(&dir.join("cfg.json")).exists(), "{name}: the file is gone");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Six resumes in an hour is the most: the seventh drop stops with an error notice (a camera that keeps dropping is to be reported).
#[tokio::test]
async fn the_seventh_drop_in_an_hour_is_not_resumed() {
    let (h, dir) = engine_in("limit", |_| {});
    open(&h).await;
    start(&h, || bursts("limit")).await;
    for i in 1..=6u32 {
        until(&h, 30.0, "running", |s| s.capture.state != "idle").await;
        until(&h, 30.0, "a burst", |s| s.capture.burst.unwrap_or(0) >= 1).await;
        h.call(Command::SimCameraDrop).await.unwrap();
        open(&h).await;
        until(&h, 30.0, "resumed", |s| s.capture.resumes == i && s.capture.state != "idle").await;
    }
    h.call(Command::SimCameraDrop).await.unwrap();
    open(&h).await;
    until(&h, 20.0, "the limit is said", |s| s.notices.iter().any(|n| n.level == "error" && n.text.contains("6 times"))).await;
    assert_eq!(h.status.borrow().capture.state, "idle");
    assert!(plan_on_file(&dir).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Issue #329: an engine that remembers the simulated camera (so it reconnects it by itself after a drop).
fn engine_remembering_camera(name: &str) -> (Handle, PathBuf) {
    engine_in(name, |d| {
        crate::config::set(&d.join("cfg.json"), "startup", json!({ "enabled": true, "camera": ["simulator", "sim_cooled"] })).unwrap();
    })
}

fn gave_up_notices(h: &Handle) -> usize {
    h.status.borrow().notices.iter().filter(|n| n.text.contains("not reconnected any more")).count()
}

/// The camera is open and has delivered a picture.
fn has_picture(s: &Status) -> bool { s.camera.as_ref().is_some_and(|c| c.width > 0) }

#[tokio::test]
async fn three_openings_without_a_picture_stop_the_reconnecting_and_a_manual_open_starts_the_count_again() {
    let (h, dir) = engine_remembering_camera("gaveup");
    h.call(Command::SimCameraSilent { on: true }).await.unwrap();
    open(&h).await;
    for i in 1..=2 {
        h.call(Command::SimCameraDrop).await.unwrap();
        assert!(h.status.borrow().camera.is_none(), "drop {i}");
        until(&h, 20.0, "the camera is reconnected by itself", |s| s.camera.is_some()).await;
    }
    assert_eq!(gave_up_notices(&h), 0);
    h.call(Command::SimCameraDrop).await.unwrap();
    {
        let st = h.status.borrow();
        let g = st.camera_gave_up.as_ref().expect("the status says it gave up");
        assert_eq!((g.tries, g.last_error.contains("simulated drop")), (3, true));
        assert!(st.camera.is_none());
    }
    assert_eq!(gave_up_notices(&h), 1);
    let text = h.status.borrow().notices.iter().find(|n| n.text.contains("not reconnected any more")).unwrap().text.clone();
    assert!(text.contains("simulated drop") && text.contains("any hub") && text.contains("Camera tab"), "{text}");
    assert_eq!(text.contains("usbfs_memory_mb"), cfg!(target_os = "linux"), "{text}");
    // it stays closed (the reconnecting looks every 5 s at first)
    tokio::time::sleep(Duration::from_secs(8)).await;
    assert!(h.status.borrow().camera.is_none(), "no reconnecting after it gave up");
    assert_eq!(gave_up_notices(&h), 1, "one notice, not one per try");
    // by hand: the count starts again, so two more empty openings are still reconnected
    open(&h).await;
    assert!(h.status.borrow().camera_gave_up.is_none());
    for _ in 0..2 {
        h.call(Command::SimCameraDrop).await.unwrap();
        until(&h, 20.0, "reconnected", |s| s.camera.is_some()).await;
    }
    assert!(h.status.borrow().camera_gave_up.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_camera_that_gives_pictures_between_its_drops_keeps_being_reconnected() {
    let (h, dir) = engine_remembering_camera("frames");
    open(&h).await;
    for i in 1..=4 {
        until(&h, 20.0, "a picture", has_picture).await;
        h.call(Command::SimCameraDrop).await.unwrap();
        until(&h, 20.0, &format!("reconnected after drop {i}"), |s| s.camera.is_some()).await;
    }
    assert!(h.status.borrow().camera_gave_up.is_none());
    assert_eq!(gave_up_notices(&h), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_sequence_is_not_resumed_into_a_camera_that_was_given_up() {
    let (h, dir) = engine_remembering_camera("gaveupseq");
    open(&h).await;
    start(&h, || bursts("gaveup")).await;
    until(&h, 30.0, "a burst", |s| s.capture.burst.unwrap_or(0) >= 1).await;
    h.call(Command::SimCameraSilent { on: true }).await.unwrap();
    h.call(Command::SimCameraDrop).await.unwrap(); // this camera had pictures: not counted
    assert!(h.status.borrow().capture.resume_pending.is_some());
    for _ in 0..2 {
        until(&h, 20.0, "reconnected", |s| s.camera.is_some()).await;
        h.call(Command::SimCameraDrop).await.unwrap();
    }
    until(&h, 20.0, "reconnected", |s| s.camera.is_some()).await;
    assert!(h.status.borrow().camera_gave_up.is_none());
    h.call(Command::SimCameraDrop).await.unwrap();
    {
        let st = h.status.borrow();
        assert!(st.camera_gave_up.is_some() && st.camera.is_none());
        assert!(st.capture.resume_pending.is_none(), "nothing waits to resume");
        assert!(st.notices.iter().any(|n| n.text.contains("was not started again") && n.text.contains("sent no picture")), "{:?}", st.notices.iter().map(|n| &n.text).collect::<Vec<_>>());
    }
    assert!(plan_on_file(&dir).is_none(), "the plan is forgotten");
    h.call(Command::SimCameraSilent { on: false }).await.unwrap();
    open(&h).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(h.status.borrow().capture.state, "idle", "a manual open does not start the sequence again");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The old pause and resume: the same name (no `-resumed`), the numbering carried on after the burst that was cut off.
#[tokio::test]
async fn pause_and_resume_keep_the_name_and_the_counter() {
    let (h, dir) = engine_in("pause", |_| {});
    open(&h).await;
    start(&h, || bursts("pausable")).await;
    until(&h, 30.0, "burst 2", |s| s.capture.burst.unwrap_or(0) >= 2).await;
    h.call(Command::CapturePause).await.unwrap();
    let cut = notes(&dir).iter().filter_map(|(_, v)| v["burst"].as_u64()).max().unwrap();
    assert!(plan_on_file(&dir).is_none(), "a pause by the user is not resumed by a restart");
    let t0 = Instant::now();
    while let Err(e) = h.call(Command::CaptureResume).await {
        // the buffer of the burst that was cut off is still being written: the same wait a person has before pressing Resume
        assert!(e.contains("still writing") && t0.elapsed().as_secs() < 20, "{e}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    until(&h, 30.0, "the counter carries on", |s| s.capture.burst == Some(cut as u32 + 1)).await;
    h.call(Command::CaptureStop).await.unwrap();
    until(&h, 20.0, "stopped", |s| s.capture.state == "idle").await;
    let notes = notes(&dir);
    assert!(!notes.iter().any(|(p, _)| p.to_string_lossy().contains("resumed")));
    let after = notes.iter().find(|(_, v)| v["burst"].as_u64() == Some(cut + 1)).unwrap();
    assert_eq!((after.1["resumed_after"].clone(), after.1["name"].clone()), (json!("pause"), json!("pausable")));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A single take (frames, no interval): what a night plan's step is to the engine, and what a solar `seq` is.
fn a_single_take_plan(name: &str, alive_ago_s: u64) -> crate::seqplan::Plan {
    let now = unix_now();
    crate::seqplan::Plan {
        version: crate::seqplan::new_version(),
        spec: ResumeSpec::Bursts { name: Some(name.into()), frames: Some(1_000_000), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, filter: None, until_stopped: false },
        lanes_dir: None, burst_no: 0, bursts_total: None, started_unix: now - 600, last_burst_unix: now - alive_ago_s, alive_unix: now - alive_ago_s, resumes: vec![],
    }
}

/// The bug of the design review (ADR 0034 amendment): a night plan's step was taken again from frame 1 after a restart, so frames were counted twice,
/// and none of the night's rules came with it. Now the mark `night.run` says the plan on file is a night's: it is dropped, nothing is taken, a notice says so.
#[tokio::test]
async fn a_restart_in_a_night_plan_step_does_not_take_the_step_again() {
    let (h, dir) = engine_in("night-restart", |d| {
        let cfg = d.join("cfg.json");
        crate::seqplan::save(&crate::seqplan::path(&cfg), &a_single_take_plan("night_L", 20)).unwrap();
        std::fs::write(crate::seqplan::night_mark(&cfg), b"night\n").unwrap();
    });
    open(&h).await;
    until(&h, 15.0, "the notice", |s| s.notices.iter().any(|n| n.key.as_deref() == Some("notice.night_plan_interrupted_by_restart"))).await;
    assert!(h.status.borrow().capture.resume_pending.is_none(), "no resume was pending");
    assert_eq!(h.status.borrow().capture.state, "idle");
    assert!(plan_on_file(&dir).is_none() && !crate::seqplan::path(&dir.join("cfg.json")).exists(), "the recording plan is gone");
    assert!(!crate::seqplan::night_mark(&dir.join("cfg.json")).exists(), "the mark is gone: the next start is clean");
    // a recording made after that is an ordinary one again
    start(&h, || Command::CaptureBursts { name: Some("after".into()), frames: Some(2), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, until_stopped: false, filter: None }).await;
    until(&h, 30.0, "taken", |s| s.capture.state == "idle" && s.capture.last_file.is_some()).await;
    assert!(h.status.borrow().capture.last_resume.is_none(), "nothing was resumed");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same single take with no mark (a solar sequence) is resumed as before: a night's rule must not change the solar product.
#[tokio::test]
async fn a_restart_in_a_plain_single_take_still_takes_it_again() {
    let (h, dir) = engine_in("single-restart", |d| {
        crate::seqplan::save(&crate::seqplan::path(&d.join("cfg.json")), &a_single_take_plan("solarseq", 20)).unwrap();
    });
    open(&h).await;
    until(&h, 30.0, "resumed", |s| s.capture.last_resume.as_ref().is_some_and(|l| l.after == "restart")).await;
    assert!(!h.status.borrow().notices.iter().any(|n| n.key.as_deref() == Some("notice.night_plan_interrupted_by_restart")));
    h.call(Command::CaptureStop).await.unwrap();
    until(&h, 20.0, "stopped", |s| s.capture.state == "idle").await;
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- "power off when done" across a camera drop that the sequence goes on from by itself: judged by how the run ends (ADR 0034, addendum of 2026-12-31)

fn powered_off(dir: &std::path::Path) -> bool { POWER_OFF_FROM.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|p| p.starts_with(dir)) }
fn armed(h: &Handle) -> bool { h.status.borrow().power_off.as_ref().is_some_and(|p| p.phase == "armed") }
fn disarm_notice(h: &Handle) -> bool { h.status.borrow().notices.iter().any(|n| n.text.contains("will not be powered off")) }

/// Two bursts of 1 s every 3 s.
fn two_bursts(name: &str) -> Command {
    Command::CaptureBursts { name: Some(name.into()), frames: None, seconds: Some(1.0), interval_s: Some(3.0), bursts: Some(3), format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, until_stopped: false, filter: None }
}

#[tokio::test]
async fn an_armed_sequence_that_loses_the_camera_resumes_and_finishes_powers_the_box_off() {
    let _turn = crate::engine::real_time_turn().await;
    let (h, dir) = engine_in("pwr-drop-finish", |_| {});
    open(&h).await;
    h.call(Command::SetPowerOff { enabled: true }).await.unwrap();
    start(&h, || two_bursts("armeddrop")).await;
    until(&h, 30.0, "burst 1", |s| s.capture.burst.unwrap_or(0) >= 1).await;
    h.call(Command::SimCameraDrop).await.unwrap();
    assert!(h.status.borrow().capture.resume_pending.is_some());
    assert!(armed(&h) && !disarm_notice(&h), "the drop that the sequence goes on from keeps the arm");
    open(&h).await;
    until(&h, 30.0, "the sequence carries on", |s| s.capture.last_resume.is_some() && s.capture.state != "idle").await;
    assert!(armed(&h), "still armed while the resumed run goes");
    let t0 = Instant::now();
    while !powered_off(&dir) {
        assert!(t0.elapsed().as_secs_f64() < 90.0 * test_slack(), "the box never powered off after the resumed run finished");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(!disarm_notice(&h));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn an_armed_sequence_whose_camera_never_comes_back_leaves_the_box_on_and_says_so() {
    let _turn = crate::engine::real_time_turn().await;
    let (h, dir) = engine_remembering_camera("pwr-drop-never");
    open(&h).await;
    h.call(Command::SetPowerOff { enabled: true }).await.unwrap();
    start(&h, || bursts("armednever")).await;
    until(&h, 30.0, "a burst", |s| s.capture.burst.unwrap_or(0) >= 1).await;
    h.call(Command::SimCameraSilent { on: true }).await.unwrap();
    h.call(Command::SimCameraDrop).await.unwrap();
    assert!(h.status.borrow().capture.resume_pending.is_some() && armed(&h), "kept while the sequence waits for the camera");
    for _ in 0..2 {
        until(&h, 20.0, "reconnected", |s| s.camera.is_some()).await;
        h.call(Command::SimCameraDrop).await.unwrap();
    }
    until(&h, 20.0, "reconnected", |s| s.camera.is_some()).await;
    h.call(Command::SimCameraDrop).await.unwrap();
    until(&h, 20.0, "the camera is given up", |s| s.camera_gave_up.is_some()).await;
    until(&h, 10.0, "the arm is dropped", |s| s.power_off.is_none()).await;
    assert!(disarm_notice(&h), "the notice says why");
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(!powered_off(&dir));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn an_armed_sequence_that_resumes_after_a_drop_and_is_then_stopped_leaves_the_box_on() {
    let _turn = crate::engine::real_time_turn().await;
    let (h, dir) = engine_in("pwr-drop-stop", |_| {});
    open(&h).await;
    h.call(Command::SetPowerOff { enabled: true }).await.unwrap();
    start(&h, || bursts("armedstop")).await;
    until(&h, 30.0, "burst 1", |s| s.capture.burst.unwrap_or(0) >= 1).await;
    h.call(Command::SimCameraDrop).await.unwrap();
    assert!(armed(&h));
    open(&h).await;
    until(&h, 30.0, "the sequence carries on", |s| s.capture.last_resume.is_some() && s.capture.state != "idle").await;
    assert!(armed(&h));
    h.call(Command::CaptureStop).await.unwrap();
    until(&h, 20.0, "stopped", |s| s.capture.state == "idle").await;
    assert!(h.status.borrow().power_off.is_none() && disarm_notice(&h));
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(!powered_off(&dir));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_single_recording_that_a_camera_drop_ends_without_a_resume_still_disarms() {
    let _turn = crate::engine::real_time_turn().await;
    let (h, dir) = engine_in("pwr-drop-off", |_| {});
    h.call(Command::SetSequenceResume { enabled: Some(false), window_min: None }).await.unwrap();
    open(&h).await;
    h.call(Command::SetPowerOff { enabled: true }).await.unwrap();
    start(&h, || bursts("armedoff")).await;
    until(&h, 30.0, "burst 1", |s| s.capture.burst.unwrap_or(0) >= 1).await;
    h.call(Command::SimCameraDrop).await.unwrap();
    until(&h, 10.0, "the arm is dropped", |s| s.power_off.is_none()).await;
    assert!(disarm_notice(&h) && !powered_off(&dir));
    let _ = std::fs::remove_dir_all(&dir);
}
