//! The install, the way back, pin and the boot check against a fake apt and a fake system, on a virtual clock (nothing waits for real time).
#![cfg(unix)]

use skyctl_update_helper::keep;
use skyctl_update_helper::model::Request;
use skyctl_update_helper::settings;
use skyctl_update_helper::sys::{Ctx, Output, Paths, Probe, Runner, Timing};
use skyctl_update_helper::run_verb;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Behaviour {
    Good,
    /// installed, but never answers
    Silent,
    /// answers, then its unit restarts
    Crashes,
    /// answers, then stops answering
    Drops,
}

struct World {
    installed: BTreeMap<String, String>,
    repo: BTreeMap<String, Vec<String>>,
    /// what each app version (as Debian writes it) does after it is installed
    behaviour: BTreeMap<String, Behaviour>,
    running: Option<String>,
    calls: Vec<Vec<String>>,
    /// text apt answers an install with, and its exit code
    install_fail: Option<(i32, &'static str)>,
    holds: Vec<String>,
    unit_calls: u32,
    answered_after: u32,
}

struct Sim {
    w: RefCell<World>,
    root: PathBuf,
    base: Instant,
    off: Cell<Duration>,
}

fn app_of_deb(v: &str) -> String {
    skyctl_update_helper::pkgs::app_of_deb(v)
}

impl Sim {
    fn new(name: &str, installed: &[(&str, &str)], repo: &[(&str, &[&str])]) -> Sim {
        let root = std::env::temp_dir().join(format!("skyctl-uhi-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("run/skyctl-update")).unwrap();
        std::fs::create_dir_all(root.join("var/lib/skyctl/captures")).unwrap();
        std::fs::create_dir_all(root.join("var/lib/skyctl/logs")).unwrap();
        std::fs::create_dir_all(root.join("var/lib/skyctl/updates")).unwrap();
        std::fs::create_dir_all(root.join("var/lib/skyctl/plans")).unwrap();
        let inst: BTreeMap<String, String> = installed.iter().map(|(p, v)| (p.to_string(), v.to_string())).collect();
        let running = inst.get("skyctl").map(|v| app_of_deb(v));
        Sim {
            w: RefCell::new(World { installed: inst, repo: repo.iter().map(|(p, v)| (p.to_string(), v.iter().map(|x| x.to_string()).collect())).collect(), behaviour: BTreeMap::new(), running, calls: Vec::new(), install_fail: None, holds: Vec::new(), unit_calls: 0, answered_after: 0 }),
            root,
            base: Instant::now(),
            off: Cell::new(Duration::ZERO),
        }
    }
    fn paths(&self) -> Paths {
        Paths { root: self.root.clone() }
    }
    fn state(&self, rel: &str) -> PathBuf {
        self.root.join("var/lib/skyctl").join(rel)
    }
    fn write_state(&self, rel: &str, text: &str) {
        let p = self.state(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    fn read_state(&self, rel: &str) -> String {
        std::fs::read_to_string(self.state(rel)).unwrap_or_default()
    }
    fn behave(&self, deb_version: &str, b: Behaviour) {
        self.w.borrow_mut().behaviour.insert(deb_version.to_string(), b);
    }
    fn installed(&self) -> BTreeMap<String, String> {
        self.w.borrow().installed.clone()
    }
    fn calls_of(&self, prog: &str) -> Vec<Vec<String>> {
        self.w.borrow().calls.iter().filter(|c| c[0] == prog).cloned().collect()
    }
    fn last_json(&self) -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(self.paths().last()).unwrap()).unwrap()
    }
    fn ctx<'a>(&'a self) -> Ctx<'a> {
        let mut c = Ctx::new(self.paths(), self);
        c.probe = self;
        c.timing = Timing { answer: Duration::from_secs(240), stable: Duration::from_secs(60), poll: Duration::from_secs(2) };
        c
    }
}

impl Runner for Sim {
    fn run(&self, prog: &str, args: &[&str], limit: Duration) -> Output {
        self.run_in(&self.root, prog, args, limit)
    }
    fn run_in(&self, dir: &Path, prog: &str, args: &[&str], _limit: Duration) -> Output {
        let mut w = self.w.borrow_mut();
        let mut call = vec![prog.to_string()];
        call.extend(args.iter().map(|a| a.to_string()));
        w.calls.push(call);
        let ok = |s: String| Output { status: 0, stdout: s, ..Default::default() };
        match (prog, args.first().copied()) {
            ("dpkg-query", _) => ok(w.installed.iter().map(|(p, v)| format!("{p} {v} {} \n", if w.holds.contains(p) { "hi" } else { "ii" })).collect()),
            ("apt-cache", Some("madison")) => {
                let p = args[1];
                let mut s = String::new();
                for v in w.repo.get(p).cloned().unwrap_or_default() {
                    s += &format!("{p} | {v} | https://apt.skyctl.app stable/main arm64 Packages\n");
                }
                if let Some(v) = w.installed.get(p) {
                    s += &format!("{p} | {v} | /var/lib/dpkg/status\n");
                }
                ok(s)
            }
            ("apt-get", Some("download")) => {
                let spec = args.last().unwrap();
                let (p, v) = spec.split_once('=').unwrap();
                if w.install_fail.is_some_and(|(c, _)| c == 100) && false {
                    return Output { status: 100, ..Default::default() };
                }
                std::fs::write(dir.join(format!("{p}_{v}_arm64.deb")), format!("deb:{p}:{v}")).unwrap();
                ok(String::new())
            }
            ("apt-get", Some("install")) => {
                if let Some((code, text)) = w.install_fail {
                    return Output { status: code, stderr: text.into(), ..Default::default() };
                }
                let mut specs: Vec<(String, String)> = Vec::new();
                let mut i = 1;
                while i < args.len() {
                    let a = args[i];
                    if a == "-o" {
                        i += 2;
                        continue;
                    }
                    if a.starts_with('-') {
                        i += 1;
                        continue;
                    }
                    if a.contains('/') {
                        let t = std::fs::read_to_string(a).unwrap();
                        let mut it = t.split(':').skip(1);
                        specs.push((it.next().unwrap().to_string(), it.next().unwrap().to_string()));
                    } else {
                        let (p, v) = a.split_once('=').unwrap();
                        specs.push((p.to_string(), v.to_string()));
                    }
                    i += 1;
                }
                for (p, v) in &specs {
                    w.installed.insert(p.clone(), v.clone());
                }
                // what the new version's postinst does: restart the app; and what a new version does to the settings: it migrates them
                let app = w.installed.get("skyctl").cloned().unwrap();
                w.running = Some(app_of_deb(&app));
                w.unit_calls = 0;
                w.answered_after = 0;
                drop(w);
                if app == NEW {
                    std::fs::write(self.state("skyctl.json"), format!("{{\"box\":{{\"mode\":\"migrated-by-{app}\"}}}}")).unwrap();
                }
                ok(String::new())
            }
            ("apt-mark", Some(verb)) => {
                if verb == "hold" {
                    w.holds = args[1..].iter().map(|s| s.to_string()).collect();
                } else {
                    w.holds.clear();
                }
                ok(String::new())
            }
            _ => ok(String::new()),
        }
    }
}

impl Probe for Sim {
    fn hello_version(&self) -> Option<String> {
        let mut w = self.w.borrow_mut();
        let app = w.installed.get("skyctl")?.clone();
        let b = w.behaviour.get(&app).copied().unwrap_or(Behaviour::Good);
        w.answered_after += 1;
        match b {
            Behaviour::Silent => None,
            Behaviour::Drops if w.answered_after > 3 => None,
            _ => w.running.clone(),
        }
    }
    fn unit(&self, _r: &dyn Runner) -> (bool, u32) {
        let mut w = self.w.borrow_mut();
        w.unit_calls += 1;
        let app = w.installed.get("skyctl").cloned().unwrap_or_default();
        let crash = w.behaviour.get(&app).copied() == Some(Behaviour::Crashes) && w.unit_calls > 2;
        (true, if crash { 1 } else { 0 })
    }
    fn sleep(&self, d: Duration) {
        self.off.set(self.off.get() + d);
    }
    fn now(&self) -> Instant {
        self.base + self.off.get()
    }
}

fn req(json: &str) -> Request {
    serde_json::from_str(json).unwrap()
}

const OLD: &str = "1.0.1-1";
const NEW: &str = "1.0.2-1";

fn sim(name: &str) -> Sim {
    let s = Sim::new(name, &[("skyctl", OLD), ("skyctl-driver-zwo", "1.2-1"), ("skyctl-sky-colour", "3-1")], &[("skyctl", &[NEW, OLD, "1.0.0-1", "0.30.0-1"]), ("skyctl-driver-zwo", &["1.2-1"])]);
    s.write_state("skyctl.json", "{\"box\":{\"mode\":\"solar\"},\"power\":{\"a\":1}}");
    s.write_state("plans/p1.json", "{\"p\":1}");
    s.write_state("captures/big.ser", "recording");
    s.write_state("logs/day.log", "log");
    s.write_state("updates/history.json", "{\"note\":1}");
    s
}

fn update_req() -> Request {
    req(&format!(r#"{{"v":1,"verb":"install","id":"i-1","mode":"update","targets":[{{"package":"skyctl","version":"{NEW}"}}],"good":["1.0.0-1"]}}"#))
}

#[test]
fn an_update_copies_the_settings_keeps_the_installer_installs_and_checks() {
    let s = sim("ok");
    let a = run_verb(&s.ctx(), "install", Some(&update_req())).unwrap();
    assert_eq!(a["result"], "done");
    assert_eq!(s.installed()["skyctl"], NEW);
    // the copy is named after the version LEFT and holds the settings, never the recordings, logs or the update history
    let copy = settings::newest_of(&s.paths(), "1.0.1").expect("a copy of 1.0.1");
    let dir = s.paths().settings_dir().join(&copy.name).join("files");
    assert!(dir.join("skyctl.json").exists() && dir.join("plans/p1.json").exists());
    assert!(!dir.join("captures").exists() && !dir.join("logs").exists() && !dir.join("updates").exists());
    // the running app's installer (and its driver, not the colour picture) is kept, with its hash recorded
    assert!(keep::kept_path(&s.paths(), "skyctl", OLD).is_some());
    assert!(keep::kept_path(&s.paths(), "skyctl-driver-zwo", "1.2-1").is_some());
    assert!(keep::kept_path(&s.paths(), "skyctl-sky-colour", "3-1").is_none());
    // the end is written for the app, and nothing is left pending
    let last = s.last_json();
    assert_eq!((last["result"].as_str(), last["from"].as_str(), last["to"].as_str()), (Some("done"), Some("1.0.1"), Some("1.0.2")));
    assert!(!s.paths().pending().exists());
    // apt was asked with --no-remove and --force-confold, and without --allow-downgrades
    let inst = &s.calls_of("apt-get").into_iter().find(|c| c[1] == "install").unwrap();
    assert!(inst.contains(&"--no-remove".to_string()) && inst.contains(&"Dpkg::Options::=--force-confold".to_string()));
    assert!(!inst.contains(&"--allow-downgrades".to_string()));
    // the index the app reads says which copies and kept versions there are, and holds no contents
    let idx: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(s.paths().copies_index()).unwrap()).unwrap();
    assert_eq!(idx["kept"], serde_json::json!(["1.0.1-1"]));
    assert!(idx["copies"][0]["files"]["skyctl.json"]["sections"]["power"].is_string());
    assert!(!std::fs::read_to_string(s.paths().copies_index()).unwrap().contains("solar"));
}

#[test]
fn a_new_version_that_never_answers_is_replaced_by_the_old_one_with_its_settings() {
    for b in [Behaviour::Silent, Behaviour::Crashes, Behaviour::Drops] {
        let s = sim(&format!("bad-{b:?}"));
        s.behave(NEW, b);
        let a = run_verb(&s.ctx(), "install", Some(&update_req())).unwrap();
        assert_eq!(a["result"], "went_back", "{b:?}");
        assert_eq!(a["reason"], match b { Behaviour::Silent => "no_answer", Behaviour::Crashes => "crashed", _ => "unstable" });
        assert_eq!(s.installed()["skyctl"], OLD, "{b:?}");
        // the settings are the copy taken before the update, not what the new version migrated them to
        assert!(s.read_state("skyctl.json").contains("\"solar\""), "{b:?}: {}", s.read_state("skyctl.json"));
        // the way back used the kept installer and allowed the downgrade; the notes and recordings were never touched
        let installs: Vec<_> = s.calls_of("apt-get").into_iter().filter(|c| c[1] == "install").collect();
        assert_eq!(installs.len(), 2);
        assert!(installs[1].contains(&"--allow-downgrades".to_string()));
        assert!(installs[1].iter().any(|a| a.ends_with(".deb") && a.contains("skyctl-updates/keep")), "{b:?}: {:?}", installs[1]);
        assert_eq!(s.read_state("updates/history.json"), "{\"note\":1}");
        assert_eq!(s.read_state("captures/big.ser"), "recording");
        let last = s.last_json();
        assert_eq!((last["result"].as_str(), last["back_ok"].as_bool()), (Some("went_back"), Some(true)));
        assert!(last["reason"].is_string());
    }
}

#[test]
fn the_check_is_four_minutes_and_sixty_seconds_of_staying_up() {
    let s = sim("timing");
    s.behave(NEW, Behaviour::Silent);
    let t0 = s.now();
    let _ = run_verb(&s.ctx(), "install", Some(&update_req())).unwrap();
    // the silent version was waited for 240 virtual seconds (and the old one answered at once)
    assert!(s.now() - t0 >= Duration::from_secs(240));
    let s2 = sim("timing-good");
    let t1 = s2.now();
    let _ = run_verb(&s2.ctx(), "install", Some(&update_req())).unwrap();
    let took = s2.now() - t1;
    assert!(took >= Duration::from_secs(60) && took < Duration::from_secs(80), "{took:?}");
}

#[test]
fn going_back_puts_back_the_copy_of_that_version_or_keeps_todays_settings() {
    for (restore, expect) in [("copy", "\"solar\""), ("keep", "deepsky")] {
        let s = sim(&format!("back-{restore}"));
        // update first, so there is a copy named 1.0.1, then go back
        assert_eq!(run_verb(&s.ctx(), "install", Some(&update_req())).unwrap()["result"], "done");
        // the person changes a setting on 1.0.2
        s.write_state("skyctl.json", "{\"box\":{\"mode\":\"deepsky\"}}");
        let r = req(&format!(r#"{{"v":1,"verb":"install","id":"b-1","mode":"go_back","restore":"{restore}","targets":[{{"package":"skyctl","version":"{OLD}"}}]}}"#));
        let a = run_verb(&s.ctx(), "install", Some(&r)).unwrap();
        assert_eq!(a["result"], "done", "{restore}");
        assert_eq!(s.installed()["skyctl"], OLD);
        let now = s.read_state("skyctl.json");
        if restore == "copy" {
            assert!(now.contains(expect), "{now}");
        } else {
            // today's settings stay, as the person left them on 1.0.2
            assert!(now.contains(expect), "{now}");
        }
        // today's settings were copied first in either case, named after the version being left
        assert!(settings::newest_of(&s.paths(), "1.0.2").is_some());
        let installs: Vec<_> = s.calls_of("apt-get").into_iter().filter(|c| c[1] == "install").collect();
        assert!(installs.last().unwrap().contains(&"--allow-downgrades".to_string()));
        // the app was stopped before the old settings were put back
        if restore == "copy" {
            assert!(s.calls_of("systemctl").iter().any(|c| c[1] == "stop"));
        }
    }
}

#[test]
fn a_request_that_is_not_ours_is_refused_before_anything_is_touched() {
    let s = sim("refuse");
    let ctx = s.ctx();
    let cases = [
        (r#"{"v":1,"verb":"install","mode":"update","targets":[{"package":"openssh-server","version":"1.0.2-1"}]}"#, "invalid"),
        (r#"{"v":1,"verb":"install","mode":"update","targets":[{"package":"skyctl","version":"1.0;rm -rf /"}]}"#, "invalid"),
        (r#"{"v":1,"verb":"install","mode":"update","targets":[{"package":"skyctl","version":"9.9.9-1"}]}"#, "unknown_version"),
        (r#"{"v":1,"verb":"install","mode":"update","targets":[{"package":"skyctl-driver-zwo","version":"1.2-1"}]}"#, "invalid"),
        (r#"{"v":1,"verb":"install","mode":"update","targets":[{"package":"skyctl","version":"1.0.2-1"},{"package":"skyctl","version":"1.0.0-1"}]}"#, "invalid"),
        (r#"{"v":1,"verb":"install","mode":"update","targets":[{"package":"skyctl","version":"1.0.1-1"}]}"#, "same_version"),
        (r#"{"v":1,"verb":"install","mode":"go_back","targets":[{"package":"skyctl","version":"1.0.0-1"}]}"#, "invalid"),
        (r#"{"v":1,"verb":"install","mode":"update","restore":"copy","targets":[{"package":"skyctl","version":"1.0.2-1"}]}"#, "invalid"),
        (r#"{"v":1,"verb":"install","mode":"sideways","targets":[{"package":"skyctl","version":"1.0.2-1"}]}"#, "invalid"),
        (r#"{"v":1,"verb":"install","mode":"update","targets":[]}"#, "invalid"),
        (r#"{"v":1,"verb":"install","mode":"update","targets":[{"package":"skyctl","version":"1.0.2-1"}],"good":["$(x)"]}"#, "invalid"),
    ];
    for (j, code) in cases {
        let e = run_verb(&ctx, "install", Some(&req(j))).unwrap_err();
        assert_eq!(e.code, code, "{j}");
    }
    // none of them ran apt-get install, copied anything or wrote a pending file
    assert!(s.calls_of("apt-get").iter().all(|c| c[1] != "install"));
    assert!(!s.paths().settings_dir().exists() && !s.paths().pending().exists());
    // unknown keys never parse at all
    assert!(serde_json::from_str::<Request>(r#"{"v":1,"verb":"install","shell":"rm"}"#).is_err());
    assert!(serde_json::from_str::<Request>(r#"{"v":1,"verb":"install","targets":[{"package":"skyctl","version":"1.0.2-1","url":"http://x"}]}"#).is_err());
}

#[test]
fn apt_refusing_to_remove_packages_is_named_and_leaves_the_old_set() {
    let s = sim("noremove");
    s.w.borrow_mut().install_fail = Some((100, "E: Packages need to be removed but remove is disabled."));
    let r = req(r#"{"v":1,"verb":"install","mode":"go_back","restore":"keep","targets":[{"package":"skyctl","version":"0.30.0-1"}]}"#);
    let e = run_verb(&s.ctx(), "install", Some(&r)).unwrap_err();
    assert_eq!(e.code, "needs_removal");
    assert_eq!(s.installed()["skyctl"], OLD);
    assert_eq!(s.last_json()["result"], "failed");
    assert!(!s.paths().pending().exists());
}

#[test]
fn offline_is_named() {
    let s = sim("offline");
    s.w.borrow_mut().install_fail = Some((100, "E: Failed to fetch https://apt.skyctl.app/pool/x.deb  Temporary failure resolving 'apt.skyctl.app'"));
    let e = run_verb(&s.ctx(), "install", Some(&update_req())).unwrap_err();
    assert_eq!(e.code, "offline");
}

#[test]
fn pin_holds_the_installed_skyctl_packages_and_unpin_releases_them() {
    let s = sim("pin");
    let p = req(r#"{"v":1,"verb":"pin"}"#);
    let a = run_verb(&s.ctx(), "pin", Some(&p)).unwrap();
    assert_eq!(a["result"], "pinned");
    let mut h = s.w.borrow().holds.clone();
    h.sort();
    assert_eq!(h, ["skyctl", "skyctl-driver-zwo", "skyctl-sky-colour"]);
    let a = run_verb(&s.ctx(), "unpin", Some(&req(r#"{"v":1,"verb":"unpin"}"#))).unwrap();
    assert_eq!(a["result"], "unpinned");
    assert!(s.w.borrow().holds.is_empty());
}

#[test]
fn a_tampered_kept_installer_is_never_used_and_a_tampered_copy_is_never_restored() {
    let s = sim("tamper");
    assert_eq!(run_verb(&s.ctx(), "install", Some(&update_req())).unwrap()["result"], "done");
    let kept = keep::kept_path(&s.paths(), "skyctl", OLD).unwrap();
    std::fs::write(&kept, "deb:skyctl:6.6.6-1").unwrap();
    assert!(keep::kept_path(&s.paths(), "skyctl", OLD).is_none());
    let copy = settings::newest_of(&s.paths(), "1.0.1").unwrap();
    std::fs::write(s.paths().settings_dir().join(&copy.name).join("files/skyctl.json"), "{}").unwrap();
    let e = settings::restore(&s.ctx(), &copy).unwrap_err();
    assert_eq!(e.code, "copy_unreadable");
}

#[test]
fn only_the_last_three_versions_and_the_good_ones_keep_their_installers() {
    let s = Sim::new("prune", &[("skyctl", "1.0.0-1")], &[("skyctl", &["1.0.4-1", "1.0.3-1", "1.0.2-1", "1.0.1-1", "1.0.0-1", "0.31.0-1"])]);
    s.write_state("skyctl.json", "{}");
    let mut stamp = 0;
    for v in ["0.31.0-1", "1.0.0-1", "1.0.1-1", "1.0.2-1", "1.0.3-1"] {
        s.w.borrow_mut().installed.insert("skyctl".into(), v.to_string());
        let ctx = s.ctx();
        keep::keep_set(&ctx, &[("skyctl".into(), v.to_string())]).unwrap();
        // the index sorts by when a file was kept: make the order of this loop the order of time
        let mut idx = keep::load(&s.paths());
        stamp += 1;
        for k in idx.iter_mut().filter(|k| k.version == v) {
            k.at = format!("2027010{stamp}T000000Z");
        }
        let text: Vec<serde_json::Value> = idx.iter().map(|k| serde_json::json!({"package": k.package, "version": k.version, "with": k.with, "file": k.file, "sha256": k.sha256, "at": k.at})).collect();
        std::fs::write(s.paths().keep_dir().join("index.json"), serde_json::json!({"v": 1, "files": text}).to_string()).unwrap();
    }
    keep::prune(&s.ctx(), &["0.31.0-1".to_string()]).unwrap();
    let mut left: Vec<String> = keep::load(&s.paths()).into_iter().map(|k| k.version).collect();
    left.sort();
    assert_eq!(left, ["0.31.0-1", "1.0.1-1", "1.0.2-1", "1.0.3-1"]);
    // the files of the others are gone from the disk
    let debs: Vec<String> = std::fs::read_dir(s.paths().keep_dir()).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.ends_with(".deb")).collect();
    assert_eq!(debs.len(), 4, "{debs:?}");
}

#[test]
fn the_boot_check_finishes_or_undoes_an_install_that_a_power_cut_stopped() {
    // nothing pending: nothing happens
    let s = sim("boot-none");
    assert_eq!(run_verb(&s.ctx(), "boot-check", None).unwrap()["result"], "nothing_pending");
    // the power went before apt unpacked anything: the old set is there, and it says so
    let pending = |from: &str, to: &str| serde_json::json!({"v":1,"id":"p-1","mode":"update","from":[{"package":"skyctl","version":from}],"to":[{"package":"skyctl","version":to}],"copy":null,"started_at":"x"}).to_string();
    std::fs::create_dir_all(s.paths().state_dir()).unwrap();
    std::fs::write(s.paths().pending(), pending(OLD, NEW)).unwrap();
    let a = run_verb(&s.ctx(), "boot-check", None).unwrap();
    assert_eq!((a["result"].as_str(), a["reason"].as_str()), (Some("failed"), Some("power_cut")));
    assert!(!s.paths().pending().exists());
    // the new set was unpacked and answers: done
    let s = sim("boot-good");
    s.w.borrow_mut().installed.insert("skyctl".into(), NEW.into());
    s.w.borrow_mut().running = Some("1.0.2".into());
    std::fs::create_dir_all(s.paths().state_dir()).unwrap();
    std::fs::write(s.paths().pending(), pending(OLD, NEW)).unwrap();
    assert_eq!(run_verb(&s.ctx(), "boot-check", None).unwrap()["result"], "done");
    assert!(s.calls_of("dpkg").iter().any(|c| c.contains(&"--configure".to_string())));
    // the new set is there and silent: the old one comes back
    let s = sim("boot-bad");
    s.w.borrow_mut().installed.insert("skyctl".into(), NEW.into());
    s.behave(NEW, Behaviour::Silent);
    std::fs::create_dir_all(s.paths().state_dir()).unwrap();
    std::fs::write(s.paths().pending(), pending(OLD, NEW)).unwrap();
    let a = run_verb(&s.ctx(), "boot-check", None).unwrap();
    assert_eq!(a["result"], "went_back");
    assert_eq!(s.installed()["skyctl"], OLD);
}

#[test]
fn a_pending_file_names_only_packages_and_versions_of_the_lists() {
    let s = sim("boot-evil");
    std::fs::create_dir_all(s.paths().state_dir()).unwrap();
    let p = serde_json::json!({"v":1,"id":"p","mode":"update","from":[{"package":"openssh-server","version":"1"}],"to":[{"package":"skyctl","version":"1;rm"}],"copy":"../../etc","started_at":"x"});
    std::fs::write(s.paths().pending(), p.to_string()).unwrap();
    let a = run_verb(&s.ctx(), "boot-check", None).unwrap();
    assert_eq!(a["result"], "nothing_pending");
    assert!(s.calls_of("apt-get").is_empty());
}
