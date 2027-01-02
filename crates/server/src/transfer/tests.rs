//! The copy and move job on temporary folders standing in for drives. A drive is "unplugged" by dropping it from the device list; faults are
//! injected through the hooks. Every wait is for a condition, never for a time.

use super::*;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};

static N: AtomicU64 = AtomicU64::new(0);

fn tmp(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("skyctl-transfer-{tag}-{}-{}", std::process::id(), N.fetch_add(1, SeqCst)));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn until(what: &str, mut cond: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs_f64(30.0 * crate::engine::test_slack());
    while !cond() {
        assert!(Instant::now() < deadline, "waited for: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

struct Drive {
    id: String,
    mount: PathBuf,
    present: bool,
    read_only: bool,
    fstype: &'static str,
    max_file: Option<u64>,
    free: u64,
    serial: Option<String>,
    uuid: String,
    reserve: u64,
}

struct Rig {
    root: PathBuf,
    hub: Arc<Hub>,
    drives: Arc<Mutex<Vec<Drive>>>,
    busy: Arc<AtomicBool>,
    events: Arc<Mutex<Vec<String>>>,
}

fn dev_of(d: &Drive) -> Device {
    Device {
        id: d.id.clone(),
        label: d.id.to_uppercase(),
        kind: "usb",
        fstype: Some(d.fstype.into()),
        total: Some(d.free * 2),
        free: Some(d.free),
        read_only: d.read_only,
        problem: None,
        capture: d.id == "a",
        folder: None,
        folder_used: None,
        max_file_bytes: d.max_file,
        link_mbps: None,
        removable: true,
        in_use_by: vec![],
        identity: Identity { uuid: Some(d.uuid.clone()), size: Some(1_000_000), usb_serial: d.serial.clone() },
        duplicate_id: false,
        reserve_bytes: d.reserve,
        cluster: 4096,
        mount: d.mount.clone(),
        root: d.mount.join("skyctl"),
    }
}

fn rig_in(root: PathBuf, block: usize) -> Rig {
    let drives = Arc::new(Mutex::new(vec![]));
    for name in ["a", "b"] {
        let mount = root.join(name);
        std::fs::create_dir_all(mount.join("skyctl")).unwrap();
        drives.lock().unwrap().push(Drive { id: name.into(), mount, present: true, read_only: false, fstype: "ext4", max_file: None, free: 10_000_000_000, serial: Some(format!("S{name}")), uuid: name.into(), reserve: 0 });
    }
    let busy = Arc::new(AtomicBool::new(false));
    let events: Arc<Mutex<Vec<String>>> = Default::default();
    let (d2, b2, e2) = (drives.clone(), busy.clone(), events.clone());
    let env = Env {
        devices: Arc::new(move || d2.lock().unwrap().iter().filter(|d| d.present).map(dev_of).collect()),
        busy: Arc::new(move || b2.load(SeqCst)),
        sink: Arc::new(move |n, _| e2.lock().unwrap().push(n.to_string())),
        protected: Arc::new(|_| false),
        config_file: root.join("state").join("cfg.json"),
    };
    std::fs::create_dir_all(root.join("state")).unwrap();
    Rig { hub: Hub::new(env, block), root, drives, busy, events }
}

fn rig(tag: &str) -> Rig {
    rig_in(tmp(tag), 4096)
}

impl Rig {
    fn a(&self) -> PathBuf {
        self.root.join("a/skyctl")
    }
    fn b(&self) -> PathBuf {
        self.root.join("b/skyctl")
    }
    fn put(&self, rel: &str, bytes: usize, seed: u8) -> PathBuf {
        let p = self.a().join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        let data: Vec<u8> = (0..bytes).map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed)).collect();
        std::fs::write(&p, data).unwrap();
        let f = std::fs::OpenOptions::new().write(true).open(&p).unwrap();
        f.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(1_700_000_000 + seed as u64)).unwrap();
        p
    }
    fn req(&self, op: &str, paths: &[&str]) -> PlanReq {
        PlanReq { op: op.into(), from: FromSide { device: "a".into(), paths: paths.iter().map(|s| s.to_string()).collect() }, to: ToSide { device: "b".into() }, with_stacks: true, with_calibration: true }
    }
    fn plan_start(&self, op: &str, paths: &[&str]) -> Value {
        let p = self.hub.plan(self.req(op, paths)).unwrap();
        assert_eq!(p["can_start"], json!(true), "{p}");
        self.hub.start(p["token"].as_str().unwrap(), op).unwrap()
    }
    fn state(&self) -> String {
        let l = self.hub.list_json();
        l["job"]["state"].as_str().map(str::to_string).or_else(|| l["last"][0]["state"].as_str().map(str::to_string)).unwrap_or_default()
    }
    fn finished(&self) -> Value {
        until("the job ends", || self.hub.list_json()["job"].is_null());
        self.hub.list_json()["last"][0].clone()
    }
    fn set(&self, id: &str, f: impl FnOnce(&mut Drive)) {
        f(self.drives.lock().unwrap().iter_mut().find(|d| d.id == id).unwrap());
    }
}

fn same(a: &Path, b: &Path) -> bool {
    std::fs::read(a).unwrap() == std::fs::read(b).unwrap()
}

fn mtime(p: &Path) -> u64 {
    mtime_secs(&std::fs::metadata(p).unwrap())
}

fn parts_in(root: &Path) -> Vec<PathBuf> {
    fn walk(d: &Path, out: &mut Vec<PathBuf>) {
        if let Ok(rd) = std::fs::read_dir(d) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if e.file_name().to_string_lossy().ends_with(PART_SUFFIX) {
                    out.push(p);
                }
            }
        }
    }
    let mut v = vec![];
    walk(root, &mut v);
    v
}

const SESSION: &str = "2026-12-27/jupiter_cam_setup";

#[test]
fn a_copy_is_checked_by_reading_it_back_and_keeps_names_paths_and_times() {
    let r = rig("copy");
    let ser = r.put(&format!("{SESSION}/burst_001.ser"), 50_000, 1);
    r.put(&format!("{SESSION}/burst_001.json"), 300, 2);
    r.plan_start("copy", &["2026-12-27"]);
    let job = r.finished();
    assert_eq!(job["state"], json!("done"), "{job}");
    let dst = r.b().join(SESSION).join("burst_001.ser");
    assert!(same(&ser, &dst));
    assert_eq!(mtime(&ser), mtime(&dst), "modification times are kept");
    assert!(r.a().join(SESSION).join("burst_001.json").exists(), "a copy leaves the original");
    assert!(parts_in(&r.root).is_empty(), "no part file is left");
    // the record on the destination holds every file with its checksum
    let rec = job["record"].as_str().unwrap();
    let rec: Value = serde_json::from_str(&std::fs::read_to_string(r.b().join(rec)).unwrap()).unwrap();
    let want = blake3::hash(&std::fs::read(&ser).unwrap()).to_hex().to_string();
    assert!(rec["files"].as_array().unwrap().iter().any(|f| f["blake3"] == json!(want)), "{rec}");
    assert!(r.events.lock().unwrap().iter().any(|e| e == "transfer_done"));
}

#[test]
fn a_move_deletes_a_recording_only_after_every_file_of_it_is_checked() {
    let r = rig("move");
    let ser = r.put(&format!("{SESSION}/burst_001.ser"), 40_000, 3);
    let note = r.put(&format!("{SESSION}/burst_001.json"), 200, 4);
    let part2 = r.put(&format!("{SESSION}/burst_001_part2.ser"), 9_000, 5);
    // at the moment each file is read back, the originals are all still there
    let (a, seen) = (r.a(), Arc::new(Mutex::new(vec![])));
    let seen2 = seen.clone();
    r.hub.hooks.lock().unwrap().after_flush = Some(Arc::new(move |_p| seen2.lock().unwrap().push(a.join(SESSION).read_dir().map(|d| d.count()).unwrap_or(0))));
    r.plan_start("move", &["2026-12-27"]);
    let job = r.finished();
    assert_eq!(job["state"], json!("done"), "{job}");
    assert!(seen.lock().unwrap().iter().all(|n| *n >= 3), "originals were deleted before the last file was checked: {:?}", seen.lock().unwrap());
    for p in [&ser, &note, &part2] {
        assert!(!p.exists(), "{} is moved", p.display());
        assert!(r.b().join(p.strip_prefix(r.a()).unwrap()).exists());
    }
    assert!(!r.a().join("2026-12-27").exists(), "the empty day folder goes");
    assert!(r.events.lock().unwrap().iter().any(|e| e == "transfer_unit_moved"));
}

#[test]
fn a_checksum_mismatch_is_copied_once_more_then_fails_and_the_original_stays() {
    let r = rig("mismatch");
    let ser = r.put(&format!("{SESSION}/burst_001.ser"), 30_000, 6);
    let note = r.put(&format!("{SESSION}/burst_001.json"), 100, 7);
    let tries = Arc::new(AtomicU64::new(0));
    let t2 = tries.clone();
    // the drive keeps something other than what was written: the .ser is changed after it is flushed, every time
    r.hub.hooks.lock().unwrap().after_flush = Some(Arc::new(move |p| {
        if p.to_string_lossy().contains("burst_001.ser") {
            t2.fetch_add(1, SeqCst);
            let mut b = std::fs::read(p).unwrap();
            b[100] ^= 0xff;
            std::fs::write(p, b).unwrap();
        }
    }));
    r.plan_start("move", &["2026-12-27"]);
    let job = r.finished();
    assert_eq!(job["state"], json!("done_with_problems"), "{job}");
    assert_eq!(tries.load(SeqCst), 2, "one more try, then it fails");
    assert!(ser.exists() && note.exists(), "nothing of a recording that did not check is deleted, its note included");
    assert!(!r.b().join(SESSION).join("burst_001.ser").exists(), "a bad copy never gets its name");
    assert!(parts_in(&r.root).is_empty());
    assert!(r.events.lock().unwrap().iter().filter(|e| *e == "transfer_file_mismatch").count() == 2);
}

#[test]
fn a_file_that_is_there_and_identical_is_skipped_and_one_that_differs_is_refused_and_listed() {
    let r = rig("clash");
    let same_a = r.put(&format!("{SESSION}/same.ser"), 8_000, 8);
    let diff_a = r.put(&format!("{SESSION}/diff.ser"), 8_000, 9);
    let size_a = r.put(&format!("{SESSION}/size.ser"), 8_000, 10);
    let fresh_a = r.put(&format!("{SESSION}/fresh.ser"), 8_000, 11);
    let dir = r.b().join(SESSION);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(&same_a, dir.join("same.ser")).unwrap();
    std::fs::write(dir.join("diff.ser"), vec![7u8; 8_000]).unwrap(); // same size, other contents
    std::fs::write(dir.join("size.ser"), vec![7u8; 100]).unwrap(); // another size
    let before = (std::fs::read(dir.join("diff.ser")).unwrap(), std::fs::read(dir.join("size.ser")).unwrap());
    let plan = r.hub.plan(r.req("copy", &["2026-12-27"])).unwrap();
    let refused: Vec<&str> = plan["refused"].as_array().unwrap().iter().map(|x| x["path"].as_str().unwrap()).collect();
    assert_eq!(refused.len(), 2, "{plan}");
    assert!(refused.iter().any(|p| p.ends_with("diff.ser")) && refused.iter().any(|p| p.ends_with("size.ser")));
    assert!(plan["skipped"].as_array().unwrap().iter().any(|x| x["path"].as_str().unwrap().ends_with("same.ser")));
    assert_eq!(plan["refused"][0]["reason_key"], json!("transfer.refuse.clash"));
    r.hub.start(plan["token"].as_str().unwrap(), "copy").unwrap();
    let job = r.finished();
    assert_eq!(job["state"], json!("done"), "{job}");
    assert!(same(&fresh_a, &dir.join("fresh.ser")));
    assert_eq!(before.0, std::fs::read(dir.join("diff.ser")).unwrap(), "never overwritten");
    assert_eq!(before.1, std::fs::read(dir.join("size.ser")).unwrap(), "never overwritten");
    assert!(diff_a.exists() && size_a.exists());
    assert!(std::fs::read_dir(&dir).unwrap().count() == 4, "never renamed, no copy under another name");
}

#[test]
fn a_clash_found_by_the_job_is_refused_the_same_way() {
    // the destination gains the name between the plan and the start of that file: the final rename never replaces it
    let r = rig("clash_late");
    let a = r.put(&format!("{SESSION}/late.ser"), 20_000, 12);
    let target = r.b().join(SESSION).join("late.ser");
    let t2 = target.clone();
    r.hub.hooks.lock().unwrap().after_flush = Some(Arc::new(move |_| {
        std::fs::create_dir_all(t2.parent().unwrap()).unwrap();
        std::fs::write(&t2, b"somebody else wrote this").unwrap();
    }));
    r.plan_start("copy", &["2026-12-27"]);
    let job = r.finished();
    assert_eq!(job["state"], json!("done_with_problems"), "{job}");
    assert_eq!(std::fs::read(&target).unwrap(), b"somebody else wrote this");
    assert!(a.exists() && parts_in(&r.root).is_empty());
}

#[test]
fn a_fat32_drive_refuses_a_file_over_its_limit_with_the_reason_and_nothing_is_split() {
    let r = rig("fat");
    r.set("b", |d| {
        d.fstype = "vfat";
        d.max_file = Some(10_000);
    });
    r.put(&format!("{SESSION}/big.ser"), 12_000, 13);
    let ok = r.put(&format!("{SESSION2}/small.ser"), 5_000, 14);
    let plan = r.hub.plan(r.req("copy", &["2026-12-27"])).unwrap();
    let refused = plan["refused"].as_array().unwrap();
    assert_eq!(refused.len(), 1, "{plan}");
    assert_eq!(refused[0]["reason_key"], json!("transfer.refuse.fat32"));
    assert!(refused[0]["path"].as_str().unwrap().ends_with("big.ser"));
    assert_eq!(plan["units"].as_array().unwrap().len(), 1, "the other recording still goes");
    r.hub.start(plan["token"].as_str().unwrap(), "copy").unwrap();
    r.finished();
    assert!(same(&ok, &r.b().join(SESSION2).join("small.ser")));
    assert!(!r.b().join(SESSION).exists(), "nothing of the refused recording, not even a piece");
}

const SESSION2: &str = "2026-12-27/saturn_cam_setup";

#[test]
fn a_destination_without_room_cannot_be_started_and_says_why() {
    let r = rig("room");
    r.put(&format!("{SESSION}/burst_001.ser"), 20_000, 15);
    r.set("b", |d| d.free = 100_000); // less than the margin
    let plan = r.hub.plan(r.req("copy", &["2026-12-27"])).unwrap();
    assert_eq!(plan["can_start"], json!(false));
    assert!(plan["checks"].as_array().unwrap().iter().any(|c| c["key"] == json!("transfer.check.room") && c["level"] == json!("block")), "{plan}");
    let e = r.hub.start(plan["token"].as_str().unwrap(), "copy");
    // an internal drive keeps its reserve on top
    r.set("b", |d| {
        d.free = 300_000_000;
        d.reserve = 200_000_000;
    });
    let plan = r.hub.plan(r.req("copy", &["2026-12-27"])).unwrap();
    assert_eq!(plan["can_start"], json!(false), "the reserve counts: {plan}");
    let _ = e;
}

#[test]
fn a_recording_or_plan_that_runs_blocks_the_plan_and_the_start() {
    let r = rig("busy");
    r.put(&format!("{SESSION}/burst_001.ser"), 20_000, 16);
    let plan = r.hub.plan(r.req("copy", &["2026-12-27"])).unwrap();
    r.busy.store(true, SeqCst);
    let err = r.hub.start(plan["token"].as_str().unwrap(), "copy").unwrap_err();
    assert_eq!((err.status, err.key), (409, "error.transfer.recording"));
    let again = r.hub.plan(r.req("copy", &["2026-12-27"])).unwrap();
    assert_eq!(again["can_start"], json!(false));
    assert!(again["checks"].as_array().unwrap().iter().any(|c| c["key"] == json!("transfer.check.recording")));
}

#[test]
fn a_recording_that_starts_pauses_the_job_and_it_carries_on_by_itself_afterwards() {
    let r = rig("pause");
    let ser = r.put(&format!("{SESSION}/burst_001.ser"), 200_000, 17);
    let busy = r.busy.clone();
    let armed = Arc::new(AtomicBool::new(true));
    let a2 = armed.clone();
    // the recording starts while the file is half written
    r.hub.hooks.lock().unwrap().on_write = Some(Arc::new(move |_, at| {
        if at >= 40_000 && a2.load(SeqCst) {
            busy.store(true, SeqCst);
        }
        None
    }));
    r.plan_start("copy", &["2026-12-27"]);
    until("the job pauses", || r.state() == "paused");
    let l = r.hub.list_json();
    assert_eq!(l["job"]["reason_key"], json!("recording"));
    assert!(!r.b().join(SESSION).join("burst_001.ser").exists(), "nothing is renamed into place while paused");
    // it does not carry on while the recording runs
    let frozen = r.hub.list_json()["job"]["bytes_done"].clone();
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(r.hub.list_json()["job"]["bytes_done"], frozen);
    armed.store(false, SeqCst);
    r.busy.store(false, SeqCst);
    let job = r.finished();
    assert_eq!(job["state"], json!("done"), "{job}");
    assert!(same(&ser, &r.b().join(SESSION).join("burst_001.ser")));
    let ev = r.events.lock().unwrap().clone();
    assert!(ev.iter().any(|e| e == "transfer_paused") && ev.iter().any(|e| e == "transfer_resumed"));
}

#[test]
fn an_unplugged_destination_pauses_with_its_reason_and_waits_for_resume_then_copies_the_file_again() {
    let r = rig("unplug");
    let ser = r.put(&format!("{SESSION}/burst_001.ser"), 200_000, 18);
    let other = r.put(&format!("{SESSION2}/burst_002.ser"), 20_000, 19);
    let drives = r.drives.clone();
    r.hub.hooks.lock().unwrap().on_write = Some(Arc::new(move |rel, at| {
        if rel.contains("burst_001") && at >= 40_000 {
            drives.lock().unwrap().iter_mut().find(|d| d.id == "b").unwrap().present = false;
            return Some(std::io::Error::from(std::io::ErrorKind::NotFound));
        }
        None
    }));
    r.plan_start("copy", &["2026-12-27"]);
    until("the job pauses", || r.state() == "paused");
    let l = r.hub.list_json();
    assert_eq!(l["job"]["reason_key"], json!("device_gone"), "{l}");
    assert_eq!(l["job"]["reason_label"], json!("B"));
    // Resume needs the drive: refused while it is out
    let err = r.hub.resume().unwrap_err();
    assert_eq!((err.status, err.key), (409, "transfer.paused.device_gone"));
    assert!(parts_in(&r.root).is_empty(), "the unfinished file was removed");
    assert!(ser.exists() && other.exists());
    // it comes back (a new mount point would do: it is found by its identity); the job still waits for Resume
    r.hub.hooks.lock().unwrap().on_write = None;
    r.set("b", |d| d.present = true);
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(r.state(), "paused", "a drive that comes back does not resume the job by itself");
    r.hub.resume().unwrap();
    let job = r.finished();
    assert_eq!(job["state"], json!("done"), "{job}");
    assert!(same(&ser, &r.b().join(SESSION).join("burst_001.ser")), "copied again from the start");
    assert!(same(&other, &r.b().join(SESSION2).join("burst_002.ser")));
}

#[test]
fn a_destination_that_is_another_drive_than_the_planned_one_pauses_with_identity_changed() {
    let r = rig("identity");
    let ser = r.put(&format!("{SESSION}/burst_001.ser"), 100_000, 20);
    let drives = r.drives.clone();
    r.hub.hooks.lock().unwrap().on_write = Some(Arc::new(move |_, at| {
        if at >= 20_000 {
            // another drive came up under the same name: another serial number
            drives.lock().unwrap().iter_mut().find(|d| d.id == "b").unwrap().serial = Some("OTHER".into());
            return Some(std::io::Error::from(std::io::ErrorKind::NotFound));
        }
        None
    }));
    r.plan_start("copy", &["2026-12-27"]);
    until("the job pauses", || r.state() == "paused");
    assert_eq!(r.hub.list_json()["job"]["reason_key"], json!("identity_changed"));
    let err = r.hub.resume().unwrap_err();
    assert_eq!(err.key, "transfer.paused.identity_changed");
    r.hub.cancel().unwrap();
    assert_eq!(r.finished()["state"], json!("cancelled"));
    assert!(ser.exists());
}

#[test]
fn a_full_destination_pauses_with_full_and_resumes_when_there_is_room() {
    let r = rig("full");
    let ser = r.put(&format!("{SESSION}/burst_001.ser"), 100_000, 21);
    let fails = Arc::new(AtomicBool::new(true));
    let f2 = fails.clone();
    r.hub.hooks.lock().unwrap().on_write = Some(Arc::new(move |_, at| (at >= 20_000 && f2.load(SeqCst)).then(|| std::io::Error::from_raw_os_error(libc::ENOSPC))));
    r.plan_start("copy", &["2026-12-27"]);
    until("the job pauses", || r.state() == "paused");
    assert_eq!(r.hub.list_json()["job"]["reason_key"], json!("full"));
    assert!(parts_in(&r.root).is_empty(), "the part file is deleted");
    fails.store(false, SeqCst);
    r.hub.resume().unwrap();
    assert_eq!(r.finished()["state"], json!("done"));
    assert!(same(&ser, &r.b().join(SESSION).join("burst_001.ser")));
}

#[test]
fn after_a_restart_the_job_waits_for_resume_checks_again_and_copies_an_unfinished_file_again() {
    let root = tmp("restart");
    let r = rig_in(root.clone(), 4096);
    let note = r.put(&format!("{SESSION}/burst_001.json"), 3_000, 22);
    let ser = r.put(&format!("{SESSION}/burst_001.ser"), 120_000, 23);
    let drives = r.drives.clone();
    // the note is copied and checked; the recording is cut half way: the job is left paused, with the original of nothing deleted yet
    r.hub.hooks.lock().unwrap().on_write = Some(Arc::new(move |rel, at| {
        if rel.ends_with("burst_001.ser") && at >= 40_000 {
            drives.lock().unwrap().iter_mut().find(|d| d.id == "b").unwrap().present = false;
            return Some(std::io::Error::from_raw_os_error(libc::EIO));
        }
        None
    }));
    let started = r.plan_start("move", &["2026-12-27"]);
    let id = started["id"].as_str().unwrap().to_string();
    until("the job pauses", || r.state() == "paused");
    r.set("b", |d| d.present = true);
    // the part file of the cut file is still on the drive, and the drive changed the checked file behind the job's back
    let leftover = r.b().join(SESSION).join(part_name("burst_001.ser", &id));
    std::fs::write(&leftover, b"half").unwrap();
    let checked = r.b().join(SESSION).join("burst_001.json");
    assert!(same(&note, &checked));
    std::fs::write(&checked, vec![1u8; 3_000]).unwrap();
    // restart: a new hub reads the journal
    let drives2 = r.drives.clone();
    let env2 = Env {
        devices: Arc::new(move || drives2.lock().unwrap().iter().filter(|d| d.present).map(dev_of).collect()),
        busy: Arc::new(|| false),
        sink: Arc::new(|_, _| {}),
        protected: Arc::new(|_| false),
        config_file: root.join("state").join("cfg.json"),
    };
    let h2 = Hub::new(env2, 4096);
    let l = h2.list_json();
    assert_eq!((l["job"]["state"].clone(), l["job"]["reason_key"].clone()), (json!("interrupted"), json!("restart")), "{l}");
    assert_eq!(h2.status_json().unwrap()["state"], json!("interrupted"));
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(h2.list_json()["job"]["state"], json!("interrupted"), "nothing resumes by itself");
    assert!(note.exists() && ser.exists(), "nothing was deleted");
    h2.resume().unwrap();
    until("the job ends", || h2.list_json()["job"].is_null());
    let job = h2.list_json()["last"][0].clone();
    assert_eq!(job["state"], json!("done"), "{job}");
    assert!(!leftover.exists() && parts_in(&root).is_empty());
    assert_eq!(std::fs::read(r.b().join(SESSION).join("burst_001.ser")).unwrap().len(), 120_000);
    assert_eq!(std::fs::read(&checked).unwrap().len(), 3_000);
    assert_ne!(std::fs::read(&checked).unwrap(), vec![1u8; 3_000], "the file the drive changed was copied again");
    assert!(!note.exists() && !ser.exists(), "moved, once every file was checked again");
    // let the first hub's worker end
    r.hub.cancel().ok();
}

#[test]
fn cancel_keeps_what_was_checked_removes_the_unfinished_file_and_deletes_nothing() {
    let r = rig("cancel");
    let first = r.put(&format!("{SESSION}/burst_001.ser"), 20_000, 24);
    let second = r.put(&format!("{SESSION2}/burst_002.ser"), 200_000, 25);
    let busy = r.busy.clone();
    r.hub.hooks.lock().unwrap().on_write = Some(Arc::new(move |rel, at| {
        if rel.contains("burst_002") && at >= 40_000 {
            busy.store(true, SeqCst);
        }
        None
    }));
    r.plan_start("move", &["2026-12-27"]);
    until("the job pauses", || r.state() == "paused");
    r.hub.cancel().unwrap();
    let job = r.finished();
    assert_eq!(job["state"], json!("cancelled"));
    assert!(parts_in(&r.root).is_empty());
    assert!(r.b().join(SESSION).join("burst_001.ser").exists(), "what was checked stays on the destination");
    assert!(!r.b().join(SESSION2).join("burst_002.ser").exists());
    // a move that was cancelled: the first recording was already moved and checked, the second was not touched
    assert!(!first.exists());
    assert!(second.exists());
}

#[test]
fn only_one_job_at_a_time() {
    let r = rig("one");
    r.put(&format!("{SESSION}/burst_001.ser"), 200_000, 26);
    let busy = r.busy.clone();
    let armed = Arc::new(AtomicBool::new(true));
    let a2 = armed.clone();
    r.hub.hooks.lock().unwrap().on_write = Some(Arc::new(move |_, at| {
        if at >= 20_000 && a2.load(SeqCst) {
            busy.store(true, SeqCst);
        }
        None
    }));
    r.plan_start("copy", &["2026-12-27"]);
    until("the job pauses", || r.state() == "paused");
    let plan = r.hub.plan(r.req("copy", &["2026-12-27"])).unwrap();
    let err = r.hub.start(plan["token"].as_str().unwrap(), "copy").unwrap_err();
    assert_eq!((err.status, err.key), (409, "error.transfer.one_at_a_time"));
    armed.store(false, SeqCst);
    r.busy.store(false, SeqCst);
    r.finished();
}

#[test]
fn a_plan_goes_stale_when_a_source_file_changes() {
    let r = rig("stale");
    let ser = r.put(&format!("{SESSION}/burst_001.ser"), 20_000, 27);
    let plan = r.hub.plan(r.req("copy", &["2026-12-27"])).unwrap();
    std::fs::write(&ser, vec![0u8; 20_001]).unwrap();
    let err = r.hub.start(plan["token"].as_str().unwrap(), "copy").unwrap_err();
    assert_eq!((err.status, err.key), (409, "error.transfer.stale_plan"));
    // and a copy is not a move
    let plan = r.hub.plan(r.req("copy", &["2026-12-27"])).unwrap();
    assert_eq!(r.hub.start(plan["token"].as_str().unwrap(), "move").unwrap_err().key, "error.transfer.bad_op");
}

#[test]
fn two_drives_with_one_id_are_refused() {
    let r = rig("clone");
    r.put(&format!("{SESSION}/burst_001.ser"), 2_000, 28);
    r.set("b", |d| d.id = "a".into());
    let e = r.hub.plan(PlanReq { op: "copy".into(), from: FromSide { device: "a".into(), paths: vec!["2026-12-27".into()] }, to: ToSide { device: "x".into() }, with_stacks: true, with_calibration: true }).unwrap_err();
    assert_eq!(e.status, 404);
    // both listed by a discovery are flagged
    let mut list: Vec<Device> = r.drives.lock().unwrap().iter().map(dev_of).collect();
    crate::devices::mark_duplicates(&mut list);
    assert!(list.iter().all(|d| d.duplicate_id));
}

#[test]
fn stacks_go_with_their_recordings_and_the_stackers_manifest_is_changed_through_its_writer() {
    let r = rig("stacks");
    let src = format!("{SESSION}/burst_001.ser");
    r.put(&src, 20_000, 29);
    r.put(&format!("{SESSION}/burst_001.json"), 100, 30);
    let stack = r.put("stacks/2026-12-27/jupiter_cam_setup/burst_001.fits", 5_000, 31);
    r.put("stacks/2026-12-27/jupiter_cam_setup/other.fits", 5_000, 32); // a stack of a recording that does not go
    let entry = |source: &str, output: &str| -> skyctl_stack::session::Entry {
        serde_json::from_value(json!({ "source": source, "output": output, "frames": 10, "kept": 5, "signal": 1.0, "shift_rms_px": 0.1, "refine_change_px": 0.0, "clipped_fraction": 0.0,
            "exposure_us": null, "gain": null, "dark_applied": false, "flat_applied": false, "notes": [], "seconds": 1.0 })).unwrap()
    };
    skyctl_stack::session::record(&r.a().join("stacks"), &entry(&src, "2026-12-27/jupiter_cam_setup/burst_001.fits")).unwrap();
    skyctl_stack::session::record(&r.a().join("stacks"), &entry("2026-12-27/jupiter_cam_setup/other.ser", "2026-12-27/jupiter_cam_setup/other.fits")).unwrap();
    let plan = r.hub.plan(r.req("move", &[&src])).unwrap();
    assert!(plan["units"].as_array().unwrap().iter().any(|u| u["kind"] == json!("stack")), "{plan}");
    r.hub.start(plan["token"].as_str().unwrap(), "move").unwrap();
    let job = r.finished();
    assert_eq!(job["state"], json!("done"), "{job}");
    assert!(r.b().join("stacks/2026-12-27/jupiter_cam_setup/burst_001.fits").exists());
    assert!(!stack.exists(), "the stack moves with its recording");
    assert!(r.a().join("stacks/2026-12-27/jupiter_cam_setup/other.fits").exists());
    let dst: Vec<String> = skyctl_stack::session::read_manifest(&r.b().join("stacks")).into_iter().map(|e| e.source).collect();
    let left: Vec<String> = skyctl_stack::session::read_manifest(&r.a().join("stacks")).into_iter().map(|e| e.source).collect();
    assert_eq!(dst, vec![src.clone()]);
    assert_eq!(left, vec!["2026-12-27/jupiter_cam_setup/other.ser".to_string()]);
}

#[test]
fn darks_and_flats_are_copied_never_moved_and_logs_are_copy_only_without_todays_open_ones() {
    let r = rig("cal");
    r.put(&format!("{SESSION}/burst_001.ser"), 10_000, 33);
    std::fs::write(r.a().join(SESSION).join("catalog.json"), serde_json::to_vec(&json!({ "recordings": [{ "dark": { "file": "../../../calibration/cam/darks/d_master.fits" }, "flat": { "file": null } }] })).unwrap()).unwrap();
    let master = r.put("calibration/cam/darks/d_master.fits", 6_000, 34);
    let master_note = r.put("calibration/cam/darks/d_master.json", 100, 35);
    r.put("calibration/cam/darks/unused_master.fits", 6_000, 36);
    let old_log = r.put("logs/2020-01-01/events.jsonl", 2_000, 37);
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    r.put(&format!("logs/{today}/events.jsonl"), 2_000, 38);
    // the recording's day, its catalog and the library it names, and the logs, in one move
    let plan = r.hub.plan(r.req("move", &["2026-12-27", "logs"])).unwrap();
    assert!(plan["skipped"].as_array().unwrap().iter().any(|s| s["reason_key"] == json!("transfer.skip.open_log")), "{plan}");
    r.hub.start(plan["token"].as_str().unwrap(), "move").unwrap();
    let job = r.finished();
    assert_eq!(job["state"], json!("done"), "{job}");
    assert!(master.exists() && master_note.exists(), "darks and flats are never moved");
    assert!(r.b().join("calibration/cam/darks/d_master.fits").exists() && r.b().join("calibration/cam/darks/d_master.json").exists());
    assert!(!r.b().join("calibration/cam/darks/unused_master.fits").exists(), "only the masters the catalogs name");
    assert!(old_log.exists(), "logs are copy-only");
    assert!(r.b().join("logs/2020-01-01/events.jsonl").exists());
    assert!(!r.b().join(format!("logs/{today}/events.jsonl")).exists(), "today's open log is left out");
    assert!(!r.a().join(SESSION).join("burst_001.ser").exists(), "the recording itself moved");
}

#[test]
fn the_pins_of_the_calibration_plans_are_checked_against_the_copied_library() {
    let dir = tmp("pins");
    let cfg = dir.join("cfg.json");
    std::fs::write(&cfg, serde_json::to_vec(&json!({ "calibration_plan": { "Cam|sun_ha": { "dark": { "file": "calibration/cam/darks/d_master.fits" }, "flat": "auto" } } })).unwrap()).unwrap();
    let root = dir.join("new");
    std::fs::create_dir_all(root.join("calibration/cam/darks")).unwrap();
    assert_eq!(check_pins(&cfg, &root)["missing"], json!(["calibration/cam/darks/d_master.fits"]));
    std::fs::write(root.join("calibration/cam/darks/d_master.fits"), b"x").unwrap();
    let c = check_pins(&cfg, &root);
    assert_eq!((c["pins"].clone(), c["missing"].clone()), (json!(1), json!([])));
}

#[test]
fn a_recording_is_one_unit_with_its_note_and_pieces() {
    for (a, b) in [("burst_001.ser", "burst_001.json"), ("burst_001.ser", "burst_001_part2.ser"), ("x_master.fits", "x_master.json"), ("x_master.fits", "x.ser")] {
        assert_eq!(group_key(a), group_key(b), "{a} {b}");
    }
    assert_ne!(group_key("burst_001.ser"), group_key("burst_002.ser"));
    assert_ne!(group_key("catalog.json"), group_key("burst_001.ser"));
}
