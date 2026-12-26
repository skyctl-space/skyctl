use super::super::*;

fn engine(name: &str) -> (Handle, PathBuf) {
    let dir = std::env::temp_dir().join(format!("skyctl-calload-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    (spawn_in(&dir), dir)
}

fn spawn_in(dir: &std::path::Path) -> Handle {
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default())).0
}

async fn until<F: Fn(&Status) -> bool>(h: &Handle, secs: f64, what: &str, f: F) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{what}: not within {secs} s");
}

fn write_master(dir: &std::path::Path, rel: &str) {
    let path = dir.join("data").join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let m = Frame::new(4, 4, skyctl_core::PixelFormat::Mono16, vec![0x10; 32]);
    write_png(&path, &m).unwrap();
}

fn saved_dark(rel: &str) -> String {
    json!({ "calibration": { "simulator/sim0": { "dark": { "master": rel, "enabled": true, "exposure_us": 1000.0, "gain": 1.0 } } } }).to_string()
}

fn fresh_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("skyctl-calload-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// 2026-12-08: the drive was away when the camera was reopened, the saved dark failed to load and nothing tried again.
#[tokio::test]
async fn a_saved_master_that_cannot_be_read_is_loaded_when_the_drive_is_back() {
    let dir = fresh_dir("pending");
    let rel = "calibration/darks/test_master.png";
    std::fs::write(dir.join("cfg.json"), saved_dark(rel)).unwrap();
    let h = spawn_in(&dir);
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    // a file that is not there (a new drive) is a calm state on the line, not a warning
    until(&h, 5.0, "not on this drive", |s| s.darks.not_on_drive).await;
    let s = h.status.borrow().clone();
    assert!(!s.darks.available);
    assert!(s.darks.load_error.is_some(), "the readout says why");
    assert!(!s.notices.iter().any(|n| n.level == "warning"), "no warning for a master that is simply not on this drive");

    // the drive comes back: the dark is loaded by itself and the owner is told
    write_master(&dir, rel);
    until(&h, 20.0, "the dark loads", |s| s.darks.available).await;
    until(&h, 5.0, "the info notice", |s| s.notices.iter().any(|n| n.level == "info" && n.text.contains("Your dark was loaded"))).await;
    let s = h.status.borrow().clone();
    assert_eq!(s.darks.name.as_deref(), Some(rel));
    assert!(s.darks.load_error.is_none());
    let _ = std::fs::remove_dir_all(dir);
}

/// A file that is there and cannot be read is a real problem: it still warns (and is not "not on this drive").
#[tokio::test]
async fn a_saved_master_that_is_there_but_unreadable_still_warns() {
    let dir = fresh_dir("corrupt");
    let rel = "calibration/darks/bad_master.png";
    std::fs::write(dir.join("cfg.json"), saved_dark(rel)).unwrap();
    let path = dir.join("data").join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"not a picture").unwrap();
    let h = spawn_in(&dir);
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    until(&h, 5.0, "the warning", |s| s.notices.iter().any(|n| n.level == "warning" && n.text.contains("Your dark could not be loaded"))).await;
    assert!(!h.status.borrow().darks.not_on_drive);
    let _ = std::fs::remove_dir_all(dir);
}

/// A live master is not thrown away because reloading the saved one failed (the camera was reopened, or the binning changed).
#[tokio::test]
async fn a_live_master_survives_a_failed_reload_of_the_same_camera() {
    let dir = fresh_dir("live");
    let rel = "calibration/darks/live_master.png";
    write_master(&dir, rel);
    std::fs::write(dir.join("cfg.json"), saved_dark(rel)).unwrap();
    let h = spawn_in(&dir);
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    assert!(h.status.borrow().darks.available, "loaded at open");
    // the drive goes away, the camera is reopened
    std::fs::remove_file(dir.join("data").join(rel)).unwrap();
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    let s = h.status.borrow().clone();
    assert!(s.darks.available, "the live dark is kept");
    assert!(s.darks.load_error.is_none(), "nothing is missing: the live master is the saved one");
    let _ = std::fs::remove_dir_all(dir);
}

/// Stop with nothing capturing, writing or stacking is still an error; while the buffer drains it is accepted, nothing is lost.
#[tokio::test]
async fn stop_works_while_the_buffer_drains_and_answers_when_idle() {
    let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
    let (h, dir) = engine("stop");
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    assert!(h.call(Command::CaptureStop).await.unwrap_err().contains("nothing is being captured"));
    let t0 = Instant::now();
    loop {
        match h.call(Command::CaptureBursts { name: Some("stopdrain".into()), frames: Some(100_000), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: None, home_when_done: false, until_stopped: false, filter: None }).await {
            Ok(_) => break,
            Err(e) if e.contains("no frame received yet") && t0.elapsed().as_secs() < 15 => tokio::time::sleep(Duration::from_millis(200)).await,
            Err(e) => panic!("{e}"),
        }
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    h.call(Command::CaptureStop).await.unwrap();
    // a second Stop is accepted while the buffer is still being written, and refused cleanly once everything is saved
    match h.call(Command::CaptureStop).await {
        Ok(v) => assert_eq!(v["waiting"], true),
        Err(e) => assert!(e.contains("nothing is being captured"), "{e}"),
    }
    until(&h, 20.0, "saved", |s| s.capture.state == "idle" && s.capture.stopping.is_none()).await;
    let sers: Vec<_> = walk(&dir.join("data")).into_iter().filter(|p| p.extension().is_some_and(|e| e == "ser")).collect();
    assert!(!sers.is_empty() && sers.iter().all(|p| std::fs::metadata(p).map_or(0, |m| m.len()) > 178), "the recording is on disk");
    let _ = std::fs::remove_dir_all(dir);
}

/// Issue #289: a dark at the flat's own exposure, linked to the flat, found for it, not made the live dark, and the imaging exposure restored.
#[tokio::test]
async fn flat_darks_are_taken_at_the_flats_exposure_linked_to_it_and_found_for_the_live_flat() {
    let (h, dir) = engine("flatdark");
    std::fs::create_dir_all(dir.join("data")).unwrap();
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    until(&h, 15.0, "a frame", |s| s.camera.as_ref().is_some_and(|c| c.width > 0)).await;
    h.call(Command::StopTracking).await.unwrap();
    h.call(Command::SetControl { id: "sim_scene".into(), value: 1.0 }).await.unwrap(); // the simulator's flat field
    h.call(Command::SetControl { id: CTRL_EXPOSURE_US.into(), value: 300.0 }).await.unwrap();
    let t0 = Instant::now();
    loop {
        match h.call(Command::CaptureFlats { name: None, frames: 3, level: Some(0.5) }).await {
            Ok(_) => break,
            Err(e) if e.contains("no frame received yet") && t0.elapsed().as_secs() < 15 => tokio::time::sleep(Duration::from_millis(200)).await,
            Err(e) => panic!("{e}"),
        }
    }
    until(&h, 60.0, "the flats", |s| s.capture.state == "idle" && s.flats.available).await;
    let imaging = h.status.borrow().camera.as_ref().unwrap().controls.iter().find(|c| c.id == CTRL_EXPOSURE_US).unwrap().value;
    let s = h.status.borrow().clone();
    assert!(s.flats.flat_dark.is_none(), "a flat without a flat dark says so");
    let flat_png = s.flats.name.clone().unwrap();
    // the note: the key carries the restored imaging exposure, the details the one the flat used
    let flat_note: Value = serde_json::from_slice(&std::fs::read(dir.join("data").join(flat_png.replace("_master.png", ".json"))).unwrap()).unwrap();
    let used = flat_note["details"]["exposure_us"].as_f64().unwrap();
    assert_eq!(flat_note["calibration_key"]["exposure_us"].as_f64().unwrap(), imaging);

    assert!(h.call(Command::CaptureFlatDarks { flat: Some("calibration/none/flats/x.ser".into()), frames: Some(2) }).await.unwrap_err().contains("not a flat"));
    h.call(Command::CaptureFlatDarks { flat: None, frames: Some(2) }).await.unwrap();
    until(&h, 60.0, "the flat darks", |s| s.capture.state == "idle" && s.flats.flat_dark.is_some()).await;
    let s = h.status.borrow().clone();
    assert!(!s.darks.available, "a flat dark does not become the live dark");
    let now = s.camera.as_ref().unwrap().controls.iter().find(|c| c.id == CTRL_EXPOSURE_US).unwrap().value;
    assert_eq!(now, imaging, "the imaging exposure is put back");
    let dark_png = s.flats.flat_dark.clone().unwrap();
    let dark_note: Value = serde_json::from_slice(&std::fs::read(dir.join("data").join(dark_png.replace("_master.png", ".json"))).unwrap()).unwrap();
    // the flat is named by its library file, which is its master now that the frames are not kept (ADR 0033)
    assert_eq!(dark_note["details"]["flat_for"], json!(flat_png.replace("_master.png", "_master.fits")));
    assert_eq!(dark_note["calibration_key"]["exposure_us"].as_f64().unwrap(), used, "its key is the flat's own exposure, so it is an ordinary dark of those settings");
    assert!(dark_png.contains("/darks/"), "{dark_png}");
    // the library lists the match beside the flat
    let lib = h.call(Command::CalibrationLibrary).await.unwrap();
    let flat = lib["files"].as_array().unwrap().iter().find(|f| f["kind"] == "flat").unwrap().clone();
    assert_eq!(flat["flat_dark"]["match"], "exact");
    assert_eq!(flat["flat_exposure_us"].as_f64().unwrap(), used);
    // the frames are gone, the float masters are there with their frame counts, and the library says so
    let data = dir.join("data");
    assert!(walk(&data).iter().all(|p| p.extension().map_or(true, |e| e != "ser" || p.to_string_lossy().contains("/burst"))), "no raw calibration frames are left");
    assert_eq!((flat["master"].as_str(), flat["frames"].as_u64(), flat["frames_kept"].clone()), (Some(flat_png.replace("_master.png", "_master.fits").as_str()), Some(3), json!(false)));
    assert!(flat["file"].as_str().unwrap().ends_with("_master.fits"));
    let m = skyctl_stack::master::read(&data.join(flat_png.replace("_master.png", "_master.fits"))).unwrap();
    assert_eq!((m.frames(), m.rejected(), m.card("IMAGETYP")), (Some(3), Some(0), Some("Master Flat")));
    let dm = skyctl_stack::master::read(&data.join(dark_png.replace("_master.png", "_master.fits"))).unwrap();
    assert_eq!((dm.frames(), dm.card("FLATFOR").is_some()), (Some(2), true));
    assert_eq!(lib["keep_frames"], json!(false));
    let _ = std::fs::remove_dir_all(dir);
}

/// ADR 0033: the setting that keeps the frames, and an older library (frames and a picture only) next to a new master.
#[tokio::test]
async fn the_setting_keeps_the_frames_and_an_older_library_of_frames_still_lists() {
    let (h, dir) = engine("keepframes");
    let data = dir.join("data");
    std::fs::create_dir_all(&data).unwrap();
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    until(&h, 15.0, "a frame", |s| s.camera.as_ref().is_some_and(|c| c.width > 0)).await;
    h.call(Command::StopTracking).await.unwrap();
    assert_eq!(h.call(Command::SetKeepCalibrationFrames { enabled: true }).await.unwrap()["keep_frames"], json!(true));
    let t0 = Instant::now();
    loop {
        match h.call(Command::CaptureDarks { name: None, frames: Some(3) }).await {
            Ok(_) => break,
            Err(e) if e.contains("no frame received yet") && t0.elapsed().as_secs() < 15 => tokio::time::sleep(Duration::from_millis(200)).await,
            Err(e) => panic!("{e}"),
        }
    }
    until(&h, 60.0, "the darks", |s| s.capture.state == "idle" && s.darks.available).await;
    let files = walk(&data);
    let ext = |e: &str| files.iter().filter(|p| p.to_string_lossy().contains("/darks/") && p.to_string_lossy().ends_with(e)).count();
    assert_eq!((ext(".ser"), ext("_master.fits"), ext("_master.png"), ext(".json")), (1, 1, 1, 1), "frames kept beside the master, picture and note: {files:?}");
    // an older library: raw frames, a note and a picture, no master FITS (copied from the new one, which is then removed)
    let ser = files.iter().find(|p| p.to_string_lossy().contains("/darks/") && p.extension().is_some_and(|e| e == "ser")).unwrap().clone();
    let old = ser.with_file_name("dark_old.ser");
    for (from, to) in [(ser.clone(), old.clone()), (ser.with_extension("json"), old.with_extension("json"))] {
        std::fs::copy(from, to).unwrap();
    }
    let lib = h.call(Command::CalibrationLibrary).await.unwrap();
    assert_eq!(lib["keep_frames"], json!(true));
    let darks: Vec<&Value> = lib["files"].as_array().unwrap().iter().filter(|f| f["kind"] == "dark").collect();
    assert_eq!(darks.len(), 2);
    let new = darks.iter().find(|f| f["master"].is_string()).unwrap();
    let older = darks.iter().find(|f| f["master"].is_null()).unwrap();
    assert_eq!((new["frames"].as_u64(), new["frames_kept"].clone(), new["file"].as_str().unwrap().ends_with("_master.fits")), (Some(3), json!(true), true));
    assert_eq!((older["frames"].as_u64(), older["frames_kept"].clone(), older["file"].as_str().unwrap().ends_with("dark_old.ser")), (Some(3), json!(true), true), "a library of frames alone works as before");
    let _ = std::fs::remove_dir_all(dir);
}

/// Issue #436: a stopped run with enough frames becomes a master marked as interrupted, one with too few leaves no file, and an
/// old raw file with no master and no note is removed at start-up.
#[tokio::test]
async fn a_stopped_calibration_run_makes_a_master_or_leaves_no_raw_file() {
    let (h, dir) = engine("stoppedruns");
    let data = dir.join("data");
    std::fs::create_dir_all(&data).unwrap();
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    until(&h, 15.0, "a frame", |s| s.camera.as_ref().is_some_and(|c| c.width > 0)).await;
    h.call(Command::StopTracking).await.unwrap();
    let start = |frames: u32| {
        let h = h.clone();
        async move {
            let t0 = Instant::now();
            loop {
                match h.call(Command::CaptureDarks { name: None, frames: Some(frames) }).await {
                    Ok(_) => break,
                    Err(e) if e.contains("no frame received yet") && t0.elapsed().as_secs() < 15 => tokio::time::sleep(Duration::from_millis(200)).await,
                    Err(e) => panic!("{e}"),
                }
            }
        }
    };
    // stopped after the first frames: too few, so the raw file is removed and the notice says so
    start(500).await;
    until(&h, 30.0, "a first frame", |s| s.capture.state == "flats" && s.capture.done >= 1).await;
    h.call(Command::CaptureStop).await.unwrap();
    until(&h, 30.0, "idle", |s| s.capture.state == "idle").await;
    let cal = |ext: &str| walk(&data).into_iter().filter(|p| p.to_string_lossy().contains("/darks/") && p.to_string_lossy().ends_with(ext)).count();
    assert_eq!((cal(".ser"), cal("_master.fits")), (0, 0), "a few frames leave nothing: {:?}", walk(&data));
    assert!(h.status.borrow().notices.iter().any(|n| n.text.contains("too few for a master")), "the notice says so");
    // stopped with enough frames: a master from them, marked, and the raw frames deleted after the check
    start(500).await;
    let need = crate::calmaster::MIN_INTERRUPTED_FRAMES;
    until(&h, 60.0, "enough frames", |s| s.capture.state == "flats" && s.capture.done >= need).await;
    h.call(Command::CaptureStop).await.unwrap();
    until(&h, 30.0, "idle", |s| s.capture.state == "idle").await;
    assert_eq!((cal(".ser"), cal("_master.fits")), (0, 1), "{:?}", walk(&data));
    let fits = walk(&data).into_iter().find(|p| p.to_string_lossy().ends_with("_master.fits")).unwrap();
    let m = skyctl_stack::master::read(&fits).unwrap();
    assert!(m.frames().unwrap() >= need, "the master is the mean of the frames taken");
    let note: Value = serde_json::from_slice(&std::fs::read(skyctl_stack::master::note_path(&fits)).unwrap()).unwrap();
    assert_eq!(note["details"]["interrupted"], json!(true));
    assert!(note["details"]["interrupted_note"].as_str().unwrap().starts_with("interrupted, "));
    assert_eq!(note["details"]["frames_kept"], json!(false));
    // an old orphan raw file is swept when the engine starts, a master-less young one is not
    let folder = fits.parent().unwrap().to_path_buf();
    let old = folder.join("dark_old_orphan.ser");
    let young = folder.join("dark_young_orphan.ser");
    std::fs::write(&old, b"x").unwrap();
    std::fs::write(&young, b"x").unwrap();
    std::fs::File::options().write(true).open(&old).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(3 * 86400)).unwrap();
    let h2 = spawn_in(&dir);
    until(&h2, 15.0, "the sweep", |_| !old.exists()).await;
    assert!(young.exists() && fits.exists());
    let _ = std::fs::remove_dir_all(dir);
}

// ---- the plan, the held settings, the progress and the journal (ADR 0033, addendum) ----

async fn start_when_ready(h: &Handle, c: impl Fn() -> Command) {
    let t0 = Instant::now();
    loop {
        match h.call(c()).await {
            Ok(_) => return,
            Err(e) if e.contains("no frame received yet") && t0.elapsed().as_secs() < 15 => tokio::time::sleep(Duration::from_millis(200)).await,
            Err(e) => panic!("{e}"),
        }
    }
}

async fn open_sim(h: &Handle) -> String {
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    until(h, 15.0, "a frame", |s| s.camera.as_ref().is_some_and(|c| c.width > 0)).await;
    h.call(Command::StopTracking).await.unwrap();
    h.status.borrow().camera.as_ref().unwrap().name.clone()
}

fn set_plan(dir: &std::path::Path, camera: &str, step: crate::catalog::Step, pick: crate::catalog::Pick) {
    crate::config::update(&dir.join("cfg.json"), |m| {
        let plans = crate::catalog::Plans::from_config(m);
        m.insert("calibration_plan".into(), plans.with(camera, "sun_ha", step, &pick));
    })
    .unwrap();
}

fn events(h: &Handle, name: &str) -> Vec<Value> {
    h.journal.since(0, 1000).events.into_iter().filter(|e| e["event"] == name).collect()
}

/// The plan decides which master the recorder applies: auto is the best fit, skip applies none, a chosen file applies that one while it
/// fits and otherwise none (never another one), for the library the sheet reads and for the catalog a recording gets.
#[tokio::test]
async fn the_plan_decides_which_master_the_recorder_applies() {
    let _turn = crate::engine::real_time_turn().await;
    let (h, dir) = engine("plan");
    let camera = open_sim(&h).await;
    // two darks at two gains: the second one fits the camera as it is left
    h.call(Command::SetControl { id: "gain".into(), value: 100.0 }).await.unwrap();
    start_when_ready(&h, || Command::CaptureDarks { name: None, frames: Some(3) }).await;
    until(&h, 60.0, "the first dark", |s| s.capture.state == "idle" && s.darks.available).await;
    let lib = h.call(Command::CalibrationLibrary).await.unwrap();
    let first = lib["dark"]["file"].as_str().unwrap().to_string();
    h.call(Command::SetControl { id: "gain".into(), value: 120.0 }).await.unwrap();
    start_when_ready(&h, || Command::CaptureDarks { name: None, frames: Some(3) }).await;
    until(&h, 60.0, "the second dark", |s| s.capture.state == "idle" && s.darks.available).await;
    let lib = h.call(Command::CalibrationLibrary).await.unwrap();
    let second = lib["dark"]["file"].as_str().unwrap().to_string();
    assert_ne!(first, second);
    // nothing stored: auto, and the library says so
    assert_eq!((lib["dark"]["match"].as_str(), lib["plan"]["dark"].clone(), lib["plan"]["flat"].clone()), (Some("exact"), json!("auto"), json!("auto")));

    // a recording: its catalog follows the plan (the call site of the recording's catalog)
    start_when_ready(&h, || Command::CaptureBursts { name: Some("plan".into()), frames: Some(5), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: None, home_when_done: false, until_stopped: false, filter: None }).await;
    until(&h, 60.0, "the burst", |s| s.capture.state == "idle" && s.capture.last_file.is_some()).await;
    let catalog = || -> Value {
        let p = walk(&dir.join("data")).into_iter().find(|p| p.file_name().is_some_and(|n| n == "catalog.json")).expect("a catalog.json");
        serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
    };
    let dark_of = |c: &Value| (c["recordings"][0]["dark"]["match"].as_str().unwrap().to_string(), c["recordings"][0]["dark"]["file"].as_str().map(|f| f.rsplit('/').next().unwrap().to_string()));
    assert_eq!(dark_of(&catalog()).0, "exact");

    // skip: none is applied, in the library and in the catalog (and the stacker's note says "skipped by choice", tested with the stacker)
    set_plan(&dir, &camera, crate::catalog::Step::Dark, crate::catalog::Pick::Skip);
    let lib = h.call(Command::CalibrationLibrary).await.unwrap();
    assert_eq!((lib["dark"]["file"].clone(), lib["dark"]["match"].as_str(), lib["plan"]["dark"].clone()), (Value::Null, Some("skipped"), json!("skip")));
    h.call(Command::RefreshCatalog { path: None }).await.unwrap();
    assert_eq!(dark_of(&catalog()), ("skipped".to_string(), None));
    assert_eq!(catalog()["recordings"][0]["flat"]["match"], "none", "the other steps are not touched");

    // a chosen master that fits is applied, even when another is newer ...
    set_plan(&dir, &camera, crate::catalog::Step::Dark, crate::catalog::Pick::File(second.clone()));
    let lib = h.call(Command::CalibrationLibrary).await.unwrap();
    assert_eq!((lib["dark"]["file"].as_str(), lib["dark"]["match"].as_str()), (Some(second.as_str()), Some("exact")));
    // ... and one that does not fit (another gain) applies NOTHING and says why: never a substitute
    set_plan(&dir, &camera, crate::catalog::Step::Dark, crate::catalog::Pick::File(first.clone()));
    let lib = h.call(Command::CalibrationLibrary).await.unwrap();
    assert_eq!((lib["dark"]["file"].clone(), lib["dark"]["match"].as_str(), lib["dark"]["chosen"].as_str(), lib["dark"]["differs"].clone()), (Value::Null, Some("pin_not_fitting"), Some(first.as_str()), json!(["gain"])));
    h.call(Command::RefreshCatalog { path: None }).await.unwrap();
    let c = catalog();
    assert_eq!((c["recordings"][0]["dark"]["match"].as_str(), c["recordings"][0]["dark"]["file"].clone()), (Some("pin_not_fitting"), Value::Null));
    // a chosen master that is gone
    set_plan(&dir, &camera, crate::catalog::Step::Dark, crate::catalog::Pick::File("calibration/x/darks/gone.ser".into()));
    assert_eq!(h.call(Command::CalibrationLibrary).await.unwrap()["dark"]["match"], "pin_missing");
    // back to auto: the best fit again
    set_plan(&dir, &camera, crate::catalog::Step::Dark, crate::catalog::Pick::Auto);
    assert_eq!(h.call(Command::CalibrationLibrary).await.unwrap()["dark"]["file"].as_str(), Some(second.as_str()));
    let _ = std::fs::remove_dir_all(dir);
}

/// E2, E3 and E4 on a dark run: its settings are held, its progress is structured and rises, and the journal says what it left.
#[tokio::test]
async fn a_dark_run_holds_its_settings_reports_its_progress_and_journals_what_it_left() {
    let _turn = crate::engine::real_time_turn().await;
    let (h, dir) = engine("calrun");
    let _ = open_sim(&h).await;
    start_when_ready(&h, || Command::CaptureDarks { name: None, frames: Some(500) }).await;
    until(&h, 30.0, "a first frame", |s| s.capture.state == "flats" && s.capture.done >= 1).await;
    let p = h.status.borrow().capture.calibration.clone().expect("the run's progress");
    assert_eq!((p.kind, p.total, p.state), ("dark", 500, "taking"));
    // E2: what the master depends on is refused (exposure, gain, offset, bit depth), other controls are not
    for id in [CTRL_EXPOSURE_US, "gain", "offset", "high_bit_depth"] {
        let e = h.call(Command::SetControl { id: id.into(), value: 1.0 }).await.unwrap_err();
        assert!(e.contains("a dark or flat is being taken"), "{id}: {e}");
        assert_eq!(crate::msg::lookup(&e).unwrap().0, "error.not_while_a_dark_or_flat_is_being_taken");
    }
    h.call(Command::SetControl { id: "sim_scene".into(), value: 0.0 }).await.unwrap();
    let before = p.done;
    until(&h, 60.0, "the count rises", |s| s.capture.calibration.as_ref().is_some_and(|c| c.done > before.max(1))).await;
    h.call(Command::CaptureStop).await.unwrap();
    until(&h, 30.0, "idle", |s| s.capture.state == "idle").await;
    assert!(h.status.borrow().capture.calibration.is_none(), "no run, no progress");
    assert_eq!(events(&h, "calibration_discarded").len() + events(&h, "calibration_saved").len(), 1, "a stopped run is either saved (8 frames or more) or discarded, once");
    // outside a run the same change is accepted
    h.call(Command::SetControl { id: "gain".into(), value: 140.0 }).await.unwrap();

    // a run that finishes: a saved master, journaled with its name (no path), its frames and the settings it was taken with
    start_when_ready(&h, || Command::CaptureDarks { name: None, frames: Some(3) }).await;
    until(&h, 60.0, "the dark", |s| s.capture.state == "idle" && s.darks.available).await;
    let saved: Vec<Value> = events(&h, "calibration_saved").into_iter().filter(|e| e["detail"]["interrupted"] == false).collect();
    assert_eq!(saved.len(), 1, "{saved:?}");
    let d = &saved[0]["detail"];
    assert_eq!((d["kind"].as_str(), d["frames"].as_u64()), (Some("dark"), Some(3)));
    let master = d["master"].as_str().unwrap();
    assert!(master.ends_with("_master.fits") && !master.contains('/'), "a name, never a path: {master}");
    assert_eq!(d["settings"]["gain"].as_f64(), Some(140.0));
    let _ = std::fs::remove_dir_all(dir);
}

/// E3 and E4 on a flat run: the structured progress, the held settings, and a stopped run with enough frames journaled as an interrupted master.
#[tokio::test]
async fn a_flat_run_reports_its_progress_and_an_interrupted_master_is_journaled() {
    let _turn = crate::engine::real_time_turn().await;
    let (h, dir) = engine("calflat");
    let _ = open_sim(&h).await;
    h.call(Command::SetControl { id: "sim_scene".into(), value: 1.0 }).await.unwrap();
    start_when_ready(&h, || Command::CaptureFlats { name: None, frames: 400, level: Some(0.5) }).await;
    until(&h, 60.0, "taking", |s| s.capture.calibration.as_ref().is_some_and(|c| c.kind == "flat" && c.state == "taking" && c.done >= crate::calmaster::MIN_INTERRUPTED_FRAMES)).await;
    assert_eq!(h.status.borrow().capture.calibration.as_ref().unwrap().total, 400);
    assert!(h.call(Command::SetControl { id: "gain".into(), value: 130.0 }).await.is_err(), "held while the flat is taken");
    h.call(Command::CaptureStop).await.unwrap();
    until(&h, 30.0, "idle", |s| s.capture.state == "idle").await;
    let saved = events(&h, "calibration_saved");
    assert_eq!(saved.len(), 1, "{saved:?}");
    assert_eq!((saved[0]["detail"]["kind"].as_str(), saved[0]["detail"]["interrupted"].clone()), (Some("flat"), json!(true)));
    assert!(saved[0]["detail"]["frames"].as_u64().unwrap() >= crate::calmaster::MIN_INTERRUPTED_FRAMES as u64);
    let _ = std::fs::remove_dir_all(dir);
}

fn walk(d: &std::path::Path) -> Vec<PathBuf> {
    let mut out = vec![];
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() { out.extend(walk(&p)) } else { out.push(p) }
    }
    out
}
