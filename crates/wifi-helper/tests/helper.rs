//! The helper against a fake Pi: validation at the door, the plan/apply/confirm/revert state machine, kills between steps, a reboot during a trial,
//! the rescue, dual mode with the virtual interface, the no-routing setup, and that no password ever reaches a command line, a log or an answer.
#![cfg(unix)] // as the helper is: Windows manages the network there

use serde_json::{json, Value};
use skyctl_wifi_helper::error::HelperError;
use skyctl_wifi_helper::model::Request;
use skyctl_wifi_helper::ops::run_verb;
use skyctl_wifi_helper::state::{load_config, load_state};
use skyctl_wifi_helper::sys::{Ctx, Paths};
use skyctl_wifi_helper::testing::Fake;
use std::path::PathBuf;

const HOME_PW: &str = "home-wifi-secret-77";
const HOTSPOT_PW: &str = "hotspot-secret-88";

struct T {
    _dir: tempfile_lite::Dir,
    fake: Fake,
    logs: std::cell::RefCell<Vec<String>>,
}

/// A tiny temporary folder (no extra crate).
mod tempfile_lite {
    pub struct Dir(pub std::path::PathBuf);
    impl Dir {
        pub fn new(tag: &str) -> Dir {
            let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
            let p = std::env::temp_dir().join(format!("skyctl-wifi-test-{tag}-{}-{n}", std::process::id()));
            std::fs::create_dir_all(&p).unwrap();
            Dir(p)
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

fn t(tag: &str) -> T {
    let dir = tempfile_lite::Dir::new(tag);
    let fake = Fake::pi(&dir.0);
    T { _dir: dir, fake, logs: Default::default() }
}

impl T {
    fn ctx(&self) -> Ctx<'_> {
        Ctx::new(self.fake.paths(), &self.fake, &self.fake)
    }
    fn paths(&self) -> Paths {
        self.fake.paths()
    }
    fn run(&self, verb: &str, body: Value) -> Result<Value, HelperError> {
        let mut b = body;
        b["v"] = json!(1);
        b["verb"] = json!(verb);
        let r: Request = serde_json::from_value(b).unwrap();
        let ctx = self.ctx();
        let res = run_verb(&ctx, verb, Some(&r));
        self.logs.borrow_mut().extend(ctx.logs.borrow().iter().cloned());
        res
    }
    fn run_bare(&self, verb: &str) -> Result<Value, HelperError> {
        let ctx = self.ctx();
        let res = run_verb(&ctx, verb, None);
        self.logs.borrow_mut().extend(ctx.logs.borrow().iter().cloned());
        res
    }
    /// The revert timer's moment: the trial's five minutes pass on the monotonic clock, then systemd starts the verb.
    fn fire_revert_timer(&self) -> Result<Value, HelperError> {
        self.fake.mono.set(self.fake.mono.get() + 301_000);
        self.run_bare("revert-timer")
    }
    fn nm(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.paths().nm_dir().join(format!("{name}.nmconnection"))).ok()
    }
    fn trial_pending(&self) -> bool {
        load_state(&self.paths()).trial.is_some()
    }
    /// Everything on disk and everything that was run, as one text (for the "no password anywhere" checks).
    fn everything_but_keyfiles(&self) -> String {
        let mut s = self.fake.calls().join("\n") + &self.logs.borrow().join("\n");
        s += &self.fake.w.borrow().stdins.join("\n");
        fn walk(p: &std::path::Path, out: &mut String, skip: &[PathBuf]) {
            if skip.iter().any(|k| p.starts_with(k)) {
                return;
            }
            if let Ok(rd) = std::fs::read_dir(p) {
                for e in rd.flatten() {
                    let path = e.path();
                    if path.is_dir() {
                        walk(&path, out, skip);
                    } else if let Ok(t) = std::fs::read_to_string(&path) {
                        out.push_str(&t);
                    }
                }
            }
        }
        let root = self.paths().root.clone();
        // the NetworkManager keyfiles and the last-known-good copies are the root-only places a password lives
        walk(&root, &mut s, &[self.paths().nm_dir(), self.paths().lkg_dir()]);
        s
    }
}

fn home_plan() -> Value {
    json!({"mode": "client", "network": {"ssid": "HomeNet", "password": HOME_PW}})
}

fn both_plan(lock: bool) -> Value {
    json!({"mode": "both", "lock_24": lock,
        "network": {"ssid": "HomeNet", "password": HOME_PW},
        "hotspot": {"ssid": "SkyCtl-box", "password": HOTSPOT_PW, "start_rule": "manual"}})
}

fn apply_home(x: &T) -> Value {
    x.fake.w.borrow_mut().ethernet = true; // never locked out in the plain cases
    x.run("apply", json!({"id": "r1", "plan": home_plan()})).unwrap()
}

fn net_name() -> String {
    skyctl_wifi_helper::keyfile::client_profile_name("HomeNet")
}

// ---- the request file --------------------------------------------------------------------------------------------------------

mod request_file {
    use super::*;
    use skyctl_wifi_helper::request::{read_request_file, run_dir_owner};
    use std::os::unix::fs::{symlink, PermissionsExt};

    fn uid() -> u32 {
        unsafe { libc::geteuid() }
    }

    #[test]
    fn read_once_and_deleted() {
        let x = t("req");
        let p = x.paths().request();
        std::fs::write(&p, r#"{"v":1,"verb":"status"}"#).unwrap();
        assert!(read_request_file(&p, uid()).unwrap().is_some());
        assert!(!p.exists());
        assert!(read_request_file(&p, uid()).unwrap().is_none());
    }

    #[test]
    fn a_link_is_refused_and_not_followed() {
        let x = t("link");
        let target = x.paths().run_dir().join("elsewhere");
        std::fs::write(&target, "{}").unwrap();
        symlink(&target, x.paths().request()).unwrap();
        assert_eq!(read_request_file(&x.paths().request(), uid()).unwrap_err().code, "bad_request");
        assert!(target.exists(), "the target of the link is untouched");
    }

    #[test]
    fn size_owner_and_names() {
        let x = t("size");
        let p = x.paths().request();
        std::fs::write(&p, "x".repeat(8193)).unwrap();
        assert_eq!(read_request_file(&p, uid()).unwrap_err().detail, "the request is too large");
        assert!(!p.exists(), "a refused request is deleted too");
        std::fs::write(&p, "{}").unwrap();
        assert_eq!(read_request_file(&p, uid() + 1).unwrap_err().detail, "the request file belongs to another account");
        std::fs::write(&p, "{}").unwrap();
        std::fs::hard_link(&p, x.paths().run_dir().join("second-name")).unwrap();
        assert_eq!(read_request_file(&p, uid()).unwrap_err().detail, "the request file has more than one name");
    }

    #[test]
    fn the_folder_must_be_closed_to_others() {
        let x = t("dir");
        let d = x.paths().run_dir();
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(run_dir_owner(&x.paths(), false).is_ok());
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(run_dir_owner(&x.paths(), false).unwrap_err().code, "bad_request_dir");
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::remove_dir(&d).unwrap();
        let other = x.paths().root.join("other");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::set_permissions(&other, std::fs::Permissions::from_mode(0o700)).unwrap();
        symlink(&other, &d).unwrap();
        assert!(run_dir_owner(&x.paths(), false).is_err(), "a link in place of the folder is refused");
    }

    #[test]
    fn the_schema_is_closed_and_errors_do_not_echo_values() {
        let e = serde_json::from_str::<Request>(r#"{"v":1,"verb":"apply","password":12345678}"#).unwrap_err().to_string();
        assert!(e.contains("invalid type"));
        // main's hint cuts it; the unknown key is reported by name only
        assert!(serde_json::from_str::<Request>(r#"{"v":1,"verb":"apply","argv":["rm"]}"#).is_err());
    }
}

// ---- the state machine --------------------------------------------------------------------------------------------------------

#[test]
fn apply_schedules_the_way_back_before_changing_anything() {
    let x = t("order");
    let a = apply_home(&x);
    assert_eq!(a["changed"], true);
    let calls = x.fake.calls();
    let timer = calls.iter().position(|c| c.starts_with("systemd-run")).expect("a timer");
    let up = calls.iter().position(|c| c.starts_with("nmcli connection up")).expect("the network is brought up");
    let reload = calls.iter().position(|c| c.starts_with("nmcli connection reload")).unwrap();
    assert!(timer < reload && timer < up, "the way back is scheduled first: {calls:?}");
    let (secs, target) = x.fake.timer("skyctl-wifi-revert").unwrap();
    assert_eq!((secs, target.as_str()), (300, "skyctl-wifi@revert-timer.service"));
    assert!(x.trial_pending());
    // during the trial the profile does not join by itself
    assert!(x.nm(&net_name()).unwrap().contains("autoconnect=false"));
    assert!(x.paths().lkg_dir().join("manifest.json").exists());
}

#[test]
fn keep_makes_it_final() {
    let x = t("keep");
    let a = apply_home(&x);
    let id = a["trial"]["id"].as_str().unwrap().to_string();
    let k = x.run("confirm", json!({"trial_id": id})).unwrap();
    assert_eq!(k["kept"], true);
    assert!(!x.trial_pending());
    assert!(x.nm(&net_name()).unwrap().contains("autoconnect=true"));
    assert!(x.fake.timer("skyctl-wifi-revert").is_none(), "the revert timer is stopped");
    assert!(!x.paths().lkg_dir().exists());
    assert_eq!(load_config(&x.paths()).client.unwrap().ssid, "HomeNet");
    assert_eq!(load_state(&x.paths()).last.unwrap().kind, "kept");
    // nothing to keep any more
    assert_eq!(x.run("confirm", json!({})).unwrap_err().code, "no_trial");
}

#[test]
fn go_back_restores_and_deletes_what_the_trial_made() {
    let x = t("back");
    x.fake.w.borrow_mut().active.push(("Wired".into(), "eth0".into()));
    x.fake.w.borrow_mut().ethernet = true;
    let before = "[connection]\nid=old\n";
    std::fs::write(x.paths().nm_dir().join(format!("{}.nmconnection", net_name())), before).unwrap();
    x.run("apply", json!({"id": "r1", "plan": home_plan()})).unwrap();
    assert!(!x.nm(&net_name()).unwrap().contains("HomeNet")); // the ssid is written as bytes
    let r = x.fire_revert_timer().unwrap();
    assert_eq!(r["reverted"], true);
    assert_eq!(x.nm(&net_name()).unwrap(), before, "the file that existed is back as it was");
    assert!(!x.trial_pending());
    assert_eq!(load_state(&x.paths()).last.unwrap().by, "timer");
    // a second go back is a no-op
    assert_eq!(x.run("revert", json!({})).unwrap()["reverted"], false);
}

#[test]
fn go_back_deletes_a_profile_that_did_not_exist() {
    let x = t("back2");
    apply_home(&x);
    assert!(x.nm(&net_name()).is_some());
    x.run("revert", json!({"who": "person"})).unwrap();
    assert!(x.nm(&net_name()).is_none());
    assert_eq!(load_state(&x.paths()).last.unwrap().by, "person");
    assert!(x.fake.timer("skyctl-wifi-revert").is_none());
}

#[test]
fn a_change_that_fails_half_way_goes_back_at_once() {
    let x = t("half");
    x.fake.w.borrow_mut().ethernet = true;
    x.fake.fail("nmcli connection up", None);
    let e = x.run("apply", json!({"id": "r1", "plan": home_plan()})).unwrap_err();
    assert_eq!(e.code, "command_failed");
    assert!(!x.trial_pending());
    assert!(x.nm(&net_name()).is_none(), "the new profile is gone");
    assert!(x.fake.timer("skyctl-wifi-revert").is_none());
    assert_eq!(load_state(&x.paths()).last.unwrap().by, "error");
}

#[test]
fn killed_between_any_two_steps_the_way_back_still_works() {
    // the helper dies after step N of an apply; then the timer fires (or the box restarts): the old network is back, every time
    let mut finished_without_crash = false;
    for n in 0..40 {
        let x = t("crash");
        x.fake.w.borrow_mut().ethernet = true;
        let before = "[connection]\nid=old\n";
        std::fs::write(x.paths().nm_dir().join(format!("{}.nmconnection", net_name())), before).unwrap();
        let ctx = x.ctx();
        *ctx.crash_after.borrow_mut() = Some(n);
        let mut b = json!({"id": "r1", "plan": home_plan(), "v": 1, "verb": "apply"});
        b["v"] = json!(1);
        let r: Request = serde_json::from_value(b).unwrap();
        let res = run_verb(&ctx, "apply", Some(&r));
        match res {
            Err(e) if e.code == "crashed" => {
                // recovery by the timer
                let rv = x.fire_revert_timer().unwrap();
                if x.paths().state().exists() || rv["reverted"] == true {
                    assert!(!x.trial_pending(), "crash at {n}: still a trial");
                }
                assert_eq!(x.nm(&net_name()).unwrap(), before, "crash at step {n}: the old profile is not back");
                assert!(x.fake.timer("skyctl-wifi-revert").is_none(), "crash at {n}: the timer is left");
                // the same crash, and then a restart instead of the timer
                let y = t("crash-boot");
                y.fake.w.borrow_mut().ethernet = true;
                std::fs::write(y.paths().nm_dir().join(format!("{}.nmconnection", net_name())), before).unwrap();
                let c2 = y.ctx();
                *c2.crash_after.borrow_mut() = Some(n);
                let _ = run_verb(&c2, "apply", Some(&r));
                y.fake.reboot();
                y.run_bare("boot").unwrap();
                assert_eq!(y.nm(&net_name()).unwrap(), before, "crash at {n} then a reboot: the old profile is not back");
                assert!(!y.trial_pending());
            }
            Ok(_) => {
                finished_without_crash = true;
                break;
            }
            Err(e) => panic!("step {n}: {e}"),
        }
    }
    assert!(finished_without_crash, "the loop must reach a run with no crash");
}

#[test]
fn killed_during_keep_is_not_kept() {
    for n in 0..8 {
        let x = t("keepcrash");
        let a = apply_home(&x);
        let ctx = x.ctx();
        *ctx.crash_after.borrow_mut() = Some(n);
        let r: Request = serde_json::from_value(json!({"v": 1, "verb": "confirm", "trial_id": a["trial"]["id"]})).unwrap();
        match run_verb(&ctx, "confirm", Some(&r)) {
            Err(e) if e.code == "crashed" => {
                // before the state was written the trial is still pending and the timer reverts it; after it, the timer finds nothing to do
                x.fire_revert_timer().unwrap();
                assert!(!x.trial_pending());
                let kept = load_state(&x.paths()).last.map(|l| l.kind) == Some("kept".into());
                assert_eq!(x.nm(&net_name()).is_some(), kept, "step {n}: kept means the profile stays, not kept means it goes");
            }
            Ok(_) => break,
            Err(e) => panic!("{e}"),
        }
    }
}

#[test]
fn a_reboot_during_the_trial_counts_as_not_kept() {
    let x = t("reboot");
    apply_home(&x);
    assert!(x.trial_pending());
    x.fake.reboot();
    let n_before = x.fake.calls().len();
    let b = x.run_bare("boot").unwrap();
    assert_eq!(b["reverted_at_boot"], true);
    assert!(!x.trial_pending());
    assert!(x.nm(&net_name()).is_none());
    assert_eq!(load_state(&x.paths()).last.unwrap().by, "boot");
    // the boot check never calls NetworkManager (it is not up yet)
    assert!(!x.fake.calls()[n_before..].iter().any(|c| c.starts_with("nmcli")));
}

#[test]
fn the_boot_check_leaves_a_trial_of_this_boot_alone() {
    let x = t("sameboot");
    apply_home(&x);
    let b = x.run_bare("boot").unwrap();
    assert_eq!(b["reverted_at_boot"], false);
    assert!(x.trial_pending());
}

#[test]
fn keep_after_the_deadline_goes_back_instead() {
    let x = t("late");
    let a = apply_home(&x);
    x.fake.mono.set(x.fake.mono.get() + 301_000);
    let e = x.run("confirm", json!({"trial_id": a["trial"]["id"]})).unwrap_err();
    assert_eq!(e.code, "no_trial");
    assert!(!x.trial_pending());
    assert!(x.nm(&net_name()).is_none());
}

#[test]
fn the_wall_clock_is_never_read() {
    // the deadline survives a jump of the wall clock because only the monotonic clock and the boot id are used
    let src = include_str!("../src/ops.rs");
    assert!(!src.contains("SystemTime") && !src.contains("Utc") && !src.contains("chrono"));
    let sys = include_str!("../src/sys.rs");
    assert!(sys.contains("CLOCK_MONOTONIC") && !sys.contains("SystemTime"));
}

#[test]
fn keep_checks_the_connection_is_really_up() {
    let x = t("notup");
    let a = apply_home(&x);
    let id = a["trial"]["id"].clone();
    x.fake.w.borrow_mut().active.clear(); // the network dropped
    let e = x.run("confirm", json!({"trial_id": id})).unwrap_err();
    assert_eq!(e.code, "not_up");
    assert!(x.trial_pending());
    let k = x.run("confirm", json!({"trial_id": id, "force": true})).unwrap();
    assert_eq!(k["kept"], true);
}

#[test]
fn only_one_trial_at_a_time() {
    let x = t("two");
    apply_home(&x);
    let e = x.run("apply", json!({"id": "r2", "plan": home_plan()})).unwrap_err();
    assert_eq!(e.code, "trial_pending");
}

#[test]
fn the_same_request_twice_is_one_change() {
    let x = t("idem");
    let a = apply_home(&x);
    x.run("confirm", json!({"trial_id": a["trial"]["id"]})).unwrap();
    let n = x.fake.calls().len();
    let again = x.run("apply", json!({"id": "r1", "plan": home_plan()})).unwrap();
    assert_eq!(again["repeat"], true);
    assert_eq!(x.fake.calls().len(), n, "nothing was run again");
    // a new request that asks for what already is: nothing to change, no trial
    let same = x.run("apply", json!({"id": "r2", "plan": {"mode": "client", "network": {"ssid": "HomeNet"}}})).unwrap();
    assert_eq!(same["changed"], false);
    assert!(!x.trial_pending());
}

// ---- never locked out ---------------------------------------------------------------------------------------------------------

#[test]
fn a_plan_with_no_way_in_is_refused() {
    let x = t("lock");
    let e = x.run("apply", json!({"plan": {"mode": "off"}})).unwrap_err();
    assert_eq!(e.code, "would_lock_out");
    let e = x.run("apply", json!({"plan": {"mode": "client", "network": {"ssid": "HomeNet", "password": HOME_PW, "autoconnect": false}}})).unwrap_err();
    assert_eq!(e.code, "would_lock_out");
    assert!(!x.trial_pending() && x.nm(&net_name()).is_none());
    // Ethernet is a way in
    x.fake.w.borrow_mut().ethernet = true;
    assert!(x.run("apply", json!({"plan": {"mode": "off"}})).is_ok());
}

// ---- dual mode, the virtual interface, the no-routing setup -----------------------------------------------------------------

fn the_hotspot(x: &T) -> String {
    x.nm(skyctl_wifi_helper::keyfile::HOTSPOT_PROFILE).unwrap()
}

#[test]
fn dual_mode_creates_ap0_waits_for_it_and_follows_the_client() {
    let x = t("dual");
    let a = x.run("apply", json!({"id": "d1", "plan": both_plan(true)})).unwrap();
    assert_eq!(a["changed"], true);
    let calls = x.fake.calls();
    let add = calls.iter().position(|c| c == "iw dev wlan0 interface add ap0 type __ap").expect("ap0 is created on the managed radio");
    let up = calls.iter().position(|c| c.starts_with("nmcli connection up id skyctl-hotspot-ap")).unwrap();
    assert!(calls[add..up].iter().filter(|c| c.starts_with("nmcli -t -f DEVICE,TYPE,STATE device")).count() >= 2, "it waited until NetworkManager listed ap0 as disconnected");
    assert!(calls[up].ends_with("ifname ap0"));
    assert!(x.fake.w.borrow().ap0_delay.get() == 0);
    let h = the_hotspot(&x);
    assert!(h.contains("interface-name=ap0") && h.contains("channel=11") && h.contains("mode=ap"));
    // the client was locked to 2.4 GHz
    assert!(x.nm(&net_name()).unwrap().contains("band=bg"));
    // the box is not a router
    assert!(h.contains("method=manual") && h.contains("never-default=true") && !h.contains("method=shared"));
    let conf = std::fs::read_to_string(x.paths().dhcp_dir().join("dnsmasq.conf")).unwrap();
    assert!(conf.contains("interface=ap0") && conf.contains("port=0") && conf.contains("\ndhcp-option=3\n") && conf.contains("\ndhcp-option=6\n"));
    assert!(!conf.contains("dhcp-option=3,") && !conf.contains("dhcp-option=6,") && !conf.contains("dhcp-option=option:router"));
    let nft = x.fake.w.borrow().stdins.last().unwrap().clone();
    assert!(nft.contains("iifname \"ap0\" drop") && nft.contains("oifname \"ap0\" drop") && nft.contains("hook forward"));
    assert!(x.fake.w.borrow().services.contains(&"skyctl-wifi-dhcp.service".to_string()));
    assert_eq!(load_state(&x.paths()).hotspot.unwrap().iface, "ap0");
    // find me
    let fm = a["find_me"].as_array().unwrap();
    assert!(fm.iter().any(|f| f["kind"] == "hotspot" && f["address"] == "10.42.0.1"));
    // going back removes ap0 it created and the DHCP and the forwarding drop
    x.run("revert", json!({})).unwrap();
    assert!(!x.fake.w.borrow().ap0 && !x.fake.w.borrow().nft_table);
    assert!(!x.fake.w.borrow().services.contains(&"skyctl-wifi-dhcp.service".to_string()));
    assert!(x.nm(skyctl_wifi_helper::keyfile::HOTSPOT_PROFILE).is_none());
}

#[test]
fn dual_mode_is_for_a_raspberry_pi_only() {
    let x = t("notpi");
    std::fs::write(x.paths().device_tree_model(), b"Some Laptop\0").unwrap();
    let e = x.run("plan", json!({"plan": both_plan(true)})).unwrap_err();
    assert_eq!((e.code, e.detail.as_str()), ("dual_not_available", "not_a_pi"));
    std::fs::remove_file(x.paths().device_tree_model()).unwrap(); // an x86 box has no device tree
    assert_eq!(x.run("plan", json!({"plan": both_plan(true)})).unwrap_err().detail, "not_a_pi");
}

#[test]
fn dual_mode_needs_the_radio_to_offer_both_jobs() {
    let x = t("nocomb");
    x.fake.w.borrow_mut().phy_info = "\tSupported interface modes:\n\t\t * managed\n\t\t * AP\n\tvalid interface combinations:\n\t\t * #{ managed } <= 1,\n\t\t   total <= 1, #channels <= 1\n".into();
    assert_eq!(x.run("plan", json!({"plan": both_plan(true)})).unwrap_err().detail, "combination_not_offered");
    x.fake.w.borrow_mut().phy_info = "\tSupported interface modes:\n\t\t * managed\n".into();
    assert_eq!(x.run("plan", json!({"plan": both_plan(true)})).unwrap_err().code, "no_ap_mode");
    x.fake.w.borrow_mut().phy_info = String::new();
    // iw failing is told apart: unknown capability
    x.fake.fail("iw phy phy0 info", None);
    assert!(x.run("plan", json!({"plan": both_plan(true)})).is_err());
}

#[test]
fn a_radar_channel_refuses_the_hotspot_with_a_plain_reason() {
    let x = t("dfs");
    x.fake.w.borrow_mut().client_channel = Some((60, 5300));
    x.fake.w.borrow_mut().active.push(("old".into(), "wlan0".into()));
    let e = x.run("plan", json!({"plan": both_plan(false)})).unwrap_err();
    assert_eq!(e.code, "ap_channel_not_allowed");
    assert!(e.detail.contains("channel 60") && e.detail.contains("radar"), "{}", e.detail);
    // locking the network to 2.4 GHz makes it possible
    assert!(x.run("plan", json!({"plan": both_plan(true)})).is_ok());
}

#[test]
fn the_supplicants_refusal_is_turned_into_our_error() {
    let x = t("dfs2");
    x.fake.w.borrow_mut().ethernet = true;
    // the client lands on channel 60 although it was asked for 2.4 GHz (the fake's up-command puts a band=bg client on 11, so use no lock and a client already there)
    x.fake.w.borrow_mut().client_channel = Some((60, 5300));
    x.fake.w.borrow_mut().phy_info = skyctl_wifi_helper::testing::PHY_INFO_PI.replace("(no IR, radar detection)", "");
    let e = x.run("apply", json!({"plan": both_plan(false)})).unwrap_err();
    assert_eq!(e.code, "ap_channel_not_allowed");
    assert!(!x.trial_pending(), "and it went back");
}

#[test]
fn the_hotspot_needs_a_country() {
    let x = t("cc");
    x.fake.w.borrow_mut().country = "00".into();
    x.fake.w.borrow_mut().ethernet = true;
    let e = x.run("apply", json!({"plan": both_plan(true)})).unwrap_err();
    assert_eq!(e.code, "country_unset");
    // a plan with no hotspot is fine
    assert!(x.run("apply", json!({"plan": home_plan()})).is_ok());
}

#[test]
fn the_hotspot_alone_on_the_radio() {
    let x = t("solo");
    x.fake.w.borrow_mut().active.push(("Wired-wifi".into(), "wlan0".into()));
    let plan = json!({"mode": "hotspot", "hotspot": {"ssid": "SkyCtl-box", "password": HOTSPOT_PW}});
    let a = x.run("apply", json!({"id": "h1", "plan": plan})).unwrap();
    assert_eq!(a["changed"], true);
    let h = the_hotspot(&x);
    assert!(h.contains("mac-address=2c:cf:67:aa:bb:cc") && !h.contains("interface-name"), "bound to the radio's permanent MAC");
    assert_eq!(load_state(&x.paths()).hotspot.unwrap().previous.as_deref(), Some("Wired-wifi"));
    assert!(!x.fake.called("iw dev wlan0 interface add"), "no virtual interface without dual mode");
}

#[test]
fn a_second_radio_is_never_touched() {
    let x = t("two-radios");
    x.fake.w.borrow_mut().second_radio = true;
    x.fake.w.borrow_mut().ethernet = true;
    let s = x.run_bare("status").unwrap();
    assert_eq!(s["other_radios"], json!(["wlan1"]));
    x.run("apply", json!({"plan": both_plan(true)})).unwrap();
    assert!(!x.fake.calls().iter().any(|c| c.contains("wlan1") && !c.starts_with("iw dev")));
    for n in ["skyctl-hotspot-ap", &net_name()] {
        assert!(!x.nm(n).unwrap().contains("wlan1"));
    }
}

// ---- the hotspot's own duration, extend, rescue ---------------------------------------------------------------------------

fn make_hotspot_and_keep(x: &T, mode: &str) {
    x.fake.w.borrow_mut().ethernet = true;
    let plan = if mode == "both" { both_plan(true) } else { json!({"mode": "client", "network": {"ssid": "HomeNet", "password": HOME_PW}, "hotspot": {"ssid": "SkyCtl-box", "password": HOTSPOT_PW}}) };
    let a = x.run("apply", json!({"id": "mk", "plan": plan})).unwrap();
    x.run("confirm", json!({"trial_id": a["trial"]["id"]})).unwrap();
}

#[test]
fn hotspot_for_a_duration_goes_off_by_itself_and_the_network_comes_back() {
    let x = t("dur");
    make_hotspot_and_keep(&x, "client");
    assert!(load_state(&x.paths()).hotspot.is_none());
    x.fake.w.borrow_mut().active = vec![(net_name(), "wlan0".into())];
    let on = x.run("hotspot-on", json!({"minutes": 30})).unwrap();
    assert!(on["trial"].is_null(), "a duration is its own way back: no Keep");
    assert_eq!(x.fake.timer("skyctl-wifi-hotspot").unwrap(), (1800, "skyctl-wifi@hotspot-expire.service".into()));
    assert!(x.fake.w.borrow().active.iter().any(|(n, d)| n == "skyctl-hotspot-ap" && d == "wlan0"));
    // not due yet
    assert_eq!(x.run_bare("hotspot-expire").unwrap()["expired"], false);
    // extend
    let e = x.run("hotspot-extend", json!({"minutes": 15})).unwrap();
    assert_eq!(e["seconds_left"], 2700);
    assert_eq!(x.fake.timer("skyctl-wifi-hotspot").unwrap().0, 2700);
    // time passes on the monotonic clock
    x.fake.mono.set(x.fake.mono.get() + 2_701_000);
    assert_eq!(x.run_bare("hotspot-expire").unwrap()["expired"], true);
    assert!(load_state(&x.paths()).hotspot.is_none());
    assert!(x.fake.w.borrow().active.iter().any(|(n, _)| n == &net_name()), "the network is joined again");
    assert!(!x.fake.w.borrow().nft_table);
}

#[test]
fn hotspot_until_turned_off_without_dual_mode_is_a_trial() {
    let x = t("untiloff");
    make_hotspot_and_keep(&x, "client");
    x.fake.w.borrow_mut().active = vec![(net_name(), "wlan0".into())];
    let on = x.run("hotspot-on", json!({})).unwrap();
    assert!(on["trial"]["id"].is_string(), "it takes the radio off its network: it needs a way back");
    assert!(x.trial_pending());
    x.fire_revert_timer().unwrap();
    assert!(load_state(&x.paths()).hotspot.is_none());
    assert!(x.fake.w.borrow().active.iter().any(|(n, _)| n == &net_name()));
}

#[test]
fn off_and_extend_edge_cases() {
    let x = t("edges");
    make_hotspot_and_keep(&x, "client");
    assert_eq!(x.run("hotspot-extend", json!({"minutes": 5})).unwrap_err().code, "no_hotspot");
    assert_eq!(x.run("hotspot-off", json!({})).unwrap()["was_on"], false);
    x.run("hotspot-on", json!({"minutes": 10})).unwrap();
    assert!(x.run("hotspot-off", json!({})).unwrap()["was_on"].as_bool().unwrap());
    assert!(x.fake.timer("skyctl-wifi-hotspot").is_none());
}

#[test]
fn rescue_hotspot_comes_up_ninety_seconds_after_boot_when_nothing_is_connected() {
    let x = t("rescue");
    make_hotspot_and_keep(&x, "client");
    x.fake.reboot();
    x.run_bare("boot").unwrap();
    x.fake.w.borrow_mut().ethernet = false;
    x.fake.w.borrow_mut().join_error = Some("Error: Connection activation failed: (53) The Wi-Fi network could not be found.".into()); // out of range
    let r = x.run_bare("start").unwrap();
    assert_eq!(r["rescue"], true);
    assert!(x.fake.mono.get() >= 90_000, "it waited for the 90 seconds");
    let run = load_state(&x.paths()).hotspot.unwrap();
    assert!(run.rescue && run.deadline_ms.is_some());
    assert_eq!(x.fake.timer("skyctl-wifi-hotspot").unwrap().0, 1800);
    // when the rescue ends it repeats
    x.fake.mono.set(x.fake.mono.get() + 1_801_000);
    x.run_bare("hotspot-expire").unwrap();
    assert_eq!(x.fake.timer("skyctl-wifi-rescue").unwrap().1, "skyctl-wifi@start.service");
}

#[test]
fn no_rescue_when_a_connection_is_up_or_the_rescue_is_off() {
    let x = t("norescue");
    make_hotspot_and_keep(&x, "client");
    x.fake.reboot();
    x.run_bare("boot").unwrap();
    x.fake.w.borrow_mut().ethernet = true;
    assert_eq!(x.run_bare("start").unwrap()["started"], false);
    // the person turned the rescue off
    x.fake.w.borrow_mut().ethernet = false;
    let plan = json!({"mode": "client", "rescue": false, "network": {"ssid": "HomeNet"}});
    x.fake.w.borrow_mut().ethernet = true;
    let a = x.run("apply", json!({"id": "nr", "plan": plan})).unwrap();
    x.run("confirm", json!({"trial_id": a["trial"]["id"]})).unwrap();
    x.fake.w.borrow_mut().ethernet = false;
    x.fake.w.borrow_mut().active = vec![(net_name(), "wlan0".into())];
    x.fake.w.borrow_mut().client_channel = Some((11, 2462));
    assert_eq!(x.run_bare("start").unwrap()["started"], false);
}

#[test]
fn dual_mode_starts_with_the_box_and_recreates_ap0() {
    let x = t("dualboot");
    make_hotspot_and_keep(&x, "both");
    assert!(x.fake.w.borrow().ap0);
    x.fake.reboot(); // ap0 is not persistent
    x.run_bare("boot").unwrap();
    // the client joins by itself (autoconnect), then the start unit runs
    x.fake.w.borrow_mut().active = vec![(net_name(), "wlan0".into())];
    x.fake.w.borrow_mut().client_channel = Some((11, 2462));
    let r = x.run_bare("start").unwrap();
    assert_eq!(r["started"], true);
    assert!(x.fake.w.borrow().ap0 && load_state(&x.paths()).hotspot.is_some());
    // a firmware crash that makes ap0 vanish: the next start recreates it
    x.fake.w.borrow_mut().ap0 = false;
    let mut st = load_state(&x.paths());
    st.hotspot = None;
    skyctl_wifi_helper::state::save_state(&x.paths(), &st).unwrap();
    x.run_bare("start").unwrap();
    assert!(x.fake.w.borrow().ap0);
}

// ---- adopting the old hotspot, passwords ------------------------------------------------------------------------------------

const OLD_HOTSPOT: &str = "[connection]\nid=SkyCtl-hotspot\ntype=wifi\nautoconnect=false\n\n[wifi]\nmode=ap\nssid=OldBox\nband=bg\n\n[wifi-security]\nkey-mgmt=wpa-psk\npsk=old-hotspot-pass\n\n[ipv4]\nmethod=shared\n";

#[test]
fn the_old_hotspot_is_adopted_with_its_name_and_password() {
    let x = t("adopt");
    std::fs::write(x.paths().nm_dir().join("SkyCtl-hotspot.nmconnection"), OLD_HOTSPOT).unwrap();
    std::fs::write(x.paths().nm_dir().join("Home.nmconnection"), "[connection]\nid=Home\n[wifi]\nmode=infrastructure\nssid=Home\n").unwrap();
    let s = x.run_bare("status").unwrap();
    assert_eq!(s["adoptable"], json!([{"profile": "SkyCtl-hotspot", "ssid": "OldBox"}]));
    assert_eq!(x.run("adopt", json!({"profile": "Home"})).unwrap_err().code, "not_editable");
    assert_eq!(x.run("adopt", json!({"profile": "../Home"})).unwrap_err().code, "invalid");
    let a = x.run("adopt", json!({"id": "ad1", "profile": "SkyCtl-hotspot"})).unwrap();
    let h = the_hotspot(&x);
    assert!(h.contains("psk=old-hotspot-pass") && h.contains("method=manual") && !h.contains("shared"));
    assert_eq!(skyctl_wifi_helper::keyfile::ssid_of(&h).as_deref(), Some("OldBox"));
    assert!(x.nm("SkyCtl-hotspot").is_none());
    // not kept: the old file is back untouched
    x.run("revert", json!({})).unwrap();
    assert_eq!(x.nm("SkyCtl-hotspot").unwrap(), OLD_HOTSPOT);
    assert!(x.nm("skyctl-hotspot-ap").is_none());
    let _ = a;
}

#[test]
fn password_change_reveal_and_the_qr() {
    let x = t("pw");
    make_hotspot_and_keep(&x, "client");
    let r = x.run("reveal", json!({})).unwrap();
    assert_eq!(r["password"], HOTSPOT_PW);
    assert_eq!(r["qr"], format!("WIFI:T:WPA;S:SkyCtl-box;P:{HOTSPOT_PW};;"));
    // not running: written at once, the new one is answered once
    let p = x.run("password", json!({"id": "p1", "password": "brand-new-pass"})).unwrap();
    assert_eq!(p["password"], "brand-new-pass");
    assert!(the_hotspot(&x).contains("psk=brand-new-pass"));
    let again = x.run("password", json!({"id": "p1", "password": "brand-new-pass"})).unwrap();
    assert!(again.get("password").is_none(), "a repeat does not show it again");
    // generated: 10 characters
    let g = x.run("password", json!({"id": "p2"})).unwrap();
    assert_eq!(g["password"].as_str().unwrap().len(), 10);
    // running: it is a trial (the phones will have to join again)
    x.run("hotspot-on", json!({"minutes": 20})).unwrap();
    let t2 = x.run("password", json!({"id": "p3", "password": "third-new-pass"})).unwrap();
    assert!(t2["trial"]["id"].is_string());
    x.fire_revert_timer().unwrap();
    assert!(!the_hotspot(&x).contains("third-new-pass"));
}

#[test]
fn no_password_in_any_command_log_answer_or_state() {
    let x = t("secrets");
    x.fake.w.borrow_mut().ethernet = true;
    let a = x.run("apply", json!({"id": "s1", "plan": both_plan(true)})).unwrap();
    x.run("confirm", json!({"trial_id": a["trial"]["id"]})).unwrap();
    let p = x.run("password", json!({"id": "s2", "password": "another-secret-99"})).unwrap();
    let _ = x.run("reveal", json!({})).unwrap();
    // a failing command's text must not carry the secret either
    x.fake.fail("nmcli connection up", None);
    let _ = x.run("apply", json!({"id": "s3", "plan": {"mode": "client", "network": {"ssid": "Other", "password": "third-secret-123"}}}));
    let all = x.everything_but_keyfiles() + &a.to_string() + &p.to_string().replace("another-secret-99", "");
    for s in [HOME_PW, HOTSPOT_PW, "third-secret-123"] {
        assert!(!all.contains(s), "the password {s} leaked");
    }
    // the generated answer of `password` is the only place the new one is (the app reads it from the 0600 answer file)
    assert!(p["password"] == "another-secret-99");
    // ... and the keyfiles hold the passwords, root-only
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(x.paths().nm_dir().join(format!("{}.nmconnection", net_name()))).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let lkg_mode = std::fs::metadata(x.paths().state_dir()).map(|m| m.permissions().mode()).unwrap_or(0);
    let _ = lkg_mode;
}

#[test]
fn the_redactor_blanks_every_secret_in_a_log_line() {
    let x = t("redact");
    let ctx = x.ctx();
    ctx.add_secrets(vec!["hunter2hunter2".into()]);
    ctx.log("failed with hunter2hunter2 inside");
    assert_eq!(ctx.logs.borrow()[0], "failed with *** inside");
    assert_eq!(ctx.redact("x hunter2hunter2"), "x ***");
}

// ---- smaller verbs ------------------------------------------------------------------------------------------------------------

#[test]
fn country_scan_unblock_and_status() {
    let x = t("misc");
    assert_eq!(x.run("country", json!({"country": "DE"})).unwrap()["country"], "DE");
    assert_eq!(x.fake.w.borrow().country, "DE");
    assert_eq!(x.run("country", json!({"country": "de"})).unwrap_err().code, "invalid");
    assert_eq!(x.run("country", json!({"country": "00"})).unwrap_err().code, "invalid");
    assert_eq!(x.run("country", json!({})).unwrap_err().code, "invalid");
    x.fake.w.borrow_mut().raspi_config = true;
    x.run("country", json!({"country": "US"})).unwrap();
    assert!(x.fake.called("raspi-config nonint do_wifi_country US"));
    let sc = x.run("scan", json!({})).unwrap();
    let n = sc["networks"].as_array().unwrap();
    assert_eq!(n.len(), 2, "a hidden network with no name is left out");
    assert_eq!(n[0]["ssid"], "Home:Net");
    assert!(x.run("unblock", json!({})).unwrap()["ok"].as_bool().unwrap());
    let s = x.run_bare("status").unwrap();
    assert_eq!(s["radio"]["iface"], "wlan0");
    assert_eq!(s["radio"]["mac"], "2c:cf:67:aa:bb:cc");
    assert_eq!(s["radio"]["builtin"], true);
    assert_eq!(s["dual"]["available"], true);
    assert_eq!(s["country"], "US");
    assert!(s["trial"].is_null());
}

#[test]
fn every_value_is_validated_before_anything_is_run() {
    let x = t("validate");
    x.fake.w.borrow_mut().ethernet = true;
    let bad: Vec<Value> = vec![
        json!({"mode": "client", "network": {"ssid": "", "password": HOME_PW}}),
        json!({"mode": "client", "network": {"ssid": "x".repeat(33)}}),
        json!({"mode": "client", "network": {"ssid": "A", "password": "short"}}),
        json!({"mode": "hotspot", "hotspot": {"ssid": "A", "password": "x".repeat(64)}}),
        json!({"mode": "hotspot", "hotspot": {"ssid": "A", "password": "12345678", "band": "ax"}}),
        json!({"mode": "client", "network": {"ssid": "A", "address": {"address": "10.0.0.5/33", "gateway": "10.0.0.1"}}}),
        json!({"mode": "client", "network": {"ssid": "A", "address": {"address": "10.0.0.5/24", "gateway": "10.1.0.1"}}}),
        json!({"mode": "client", "confirm_minutes": 7, "network": {"ssid": "A"}}),
    ];
    for p in bad {
        let e = x.run("apply", json!({"plan": p.clone()})).unwrap_err();
        assert!(matches!(e.code, "invalid" | "ap_channel_not_allowed"), "{p} -> {e}");
    }
    assert!(x.fake.calls().is_empty(), "nothing was run for a refused request: {:?}", x.fake.calls());
    // a verb that does not match the request
    let r: Request = serde_json::from_value(json!({"v": 1, "verb": "apply"})).unwrap();
    assert_eq!(run_verb(&x.ctx(), "revert", Some(&r)).unwrap_err().code, "invalid");
    assert_eq!(run_verb(&x.ctx(), "format-disk", None).unwrap_err().code, "not_a_verb");
}

#[test]
fn a_fixed_address_is_written_with_its_gateway_dns_and_duplicate_detection() {
    let x = t("fixed");
    x.fake.w.borrow_mut().ethernet = true;
    let plan = json!({"mode": "client", "network": {"ssid": "iPhone", "password": "phone-pass-123",
        "address": {"address": "172.20.10.14/28", "gateway": "172.20.10.1", "dns": ["172.20.10.1"]}}});
    let a = x.run("apply", json!({"plan": plan})).unwrap();
    let name = skyctl_wifi_helper::keyfile::client_profile_name("iPhone");
    let f = x.nm(&name).unwrap();
    assert!(f.contains("address1=172.20.10.14/28,172.20.10.1") && f.contains("dns=172.20.10.1;") && f.contains("dad-timeout"));
    assert_eq!(a["find_me"][0]["address"], "172.20.10.14");
}

#[test]
fn the_real_runner_runs_no_shell_and_a_clean_environment() {
    use skyctl_wifi_helper::sys::{RealRunner, Runner};
    let r = RealRunner;
    let o = r.run("echo", &["a;b", "$HOME", "`id`"], None);
    assert_eq!(o.stdout.trim(), "a;b $HOME `id`");
    let o = r.run("env", &[], None);
    let vars: Vec<&str> = o.stdout.lines().filter(|l| !l.starts_with("_=") && !l.starts_with("PWD=") && !l.starts_with("SHLVL=")).collect();
    assert!(vars.iter().all(|l| l.starts_with("PATH=") || l.starts_with("LC_ALL=")), "{vars:?}");
    assert_eq!(r.run("definitely-not-a-program", &[], None).status, 127);
}

// ---- the review of PR 846 ------------------------------------------------------------------------------------------------------

#[test]
fn the_answer_is_owned_through_the_open_file_never_by_path() {
    // a link planted where the answer goes is replaced, never followed, and the helper source has no path-based chown/chmod in the app's folder
    let x = t("answer");
    let target = x.paths().root.join("victim");
    std::fs::write(&target, "precious").unwrap();
    std::os::unix::fs::symlink(&target, x.paths().answer()).unwrap();
    skyctl_wifi_helper::request::write_answer(&x.paths(), Some(unsafe { libc::geteuid() }), &json!({"ok": true})).unwrap();
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "precious");
    let md = std::fs::symlink_metadata(x.paths().answer()).unwrap();
    assert!(md.is_file() && !md.file_type().is_symlink());
    for f in ["../src/request.rs", "../src/sys.rs", "../src/ops.rs", "../src/main.rs"] {
        let src = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(f)).unwrap();
        assert!(!src.contains("libc::chown(") && !src.contains("libc::chmod(") && !src.contains("set_permissions"), "{f} uses a path-based owner or mode change");
    }
    let sys = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/sys.rs")).unwrap();
    assert!(sys.contains("libc::fchown(f.as_raw_fd()"), "the owner is set on the descriptor");
}

#[test]
fn dual_mode_with_the_network_out_of_range_serves_the_hotspot_on_the_radio() {
    let x = t("field");
    make_hotspot_and_keep(&x, "both");
    x.fake.reboot();
    x.run_bare("boot").unwrap();
    x.fake.w.borrow_mut().ethernet = false; // nothing at all: the home network is out of range
    x.fake.w.borrow_mut().join_error = Some("Error: Connection activation failed: (53) The Wi-Fi network could not be found.".into()); // out of range
    let r = x.run_bare("start").unwrap();
    assert_eq!((r["started"].clone(), r["rescue"].clone()), (json!(true), json!(true)));
    let run = load_state(&x.paths()).hotspot.unwrap();
    assert_eq!((run.profile.as_str(), run.iface.as_str(), run.rescue), ("skyctl-hotspot-radio", "wlan0", true));
    assert!(run.deadline_ms.is_some());
    let f = x.nm("skyctl-hotspot-radio").unwrap();
    assert!(f.contains("mac-address=2c:cf:67:aa:bb:cc") && f.contains(&format!("psk={HOTSPOT_PW}")) && f.contains("method=manual"));
    assert!(x.fake.w.borrow().nft_table && x.fake.w.borrow().services.contains(&"skyctl-wifi-dhcp.service".to_string()));
    // the rescue repeats when it ends
    x.fake.mono.set(x.fake.mono.get() + 1_801_000);
    x.run_bare("hotspot-expire").unwrap();
    assert!(x.fake.timer("skyctl-wifi-rescue").is_some());
}

#[test]
fn the_helpers_transient_units_never_take_a_packaged_unit_name() {
    let pk = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging");
    for n in [skyctl_wifi_helper::infra::REVERT_TIMER, skyctl_wifi_helper::infra::HOTSPOT_TIMER, skyctl_wifi_helper::infra::RESCUE_TIMER] {
        assert!(!pk.join(format!("{n}.service")).exists() && !pk.join(format!("{n}.timer")).exists(), "{n}");
    }
    // and the fake systemd refuses such a name, so a collision would have failed a test
    let x = t("collide");
    let o = skyctl_wifi_helper::sys::Runner::run(&x.fake, "systemd-run", &["--unit=skyctl-wifi-start", "--on-active=60s", "x"], None);
    assert!(!o.ok());
}

#[test]
fn a_failure_to_schedule_is_logged_not_swallowed() {
    let x = t("sched");
    make_hotspot_and_keep(&x, "client");
    x.run("hotspot-on", json!({"minutes": 10})).unwrap();
    x.fake.fail("systemd-run", None);
    let ctx = x.ctx();
    let e = skyctl_wifi_helper::infra::schedule(&ctx, "skyctl-wifi-rescue", 60, "start").unwrap_err();
    assert_eq!(e.code, "command_failed");
    assert!(ctx.logs.borrow().iter().any(|l| l.contains("could not schedule")));
}

#[test]
fn the_radio_is_found_while_the_hotspot_sits_on_it() {
    let x = t("apkind");
    make_hotspot_and_keep(&x, "client");
    x.fake.w.borrow_mut().active = vec![(net_name(), "wlan0".into())];
    x.run("hotspot-on", json!({"minutes": 30})).unwrap();
    assert!(skyctl_wifi_helper::sys::Runner::run(&x.fake, "iw", &["dev"], None).stdout.contains("type AP"));
    let s = x.run_bare("status").unwrap();
    assert_eq!(s["radio"]["iface"], "wlan0", "the radio does not vanish while it serves the hotspot");
    // and a plan can still be made from the hotspot (the main field flow)
    assert!(x.run("plan", json!({"plan": {"mode": "client", "network": {"ssid": "HomeNet"}}})).is_ok());
    // a hotspot on the radio is not an uplink
    x.fake.w.borrow_mut().ethernet = false;
    assert!(!skyctl_wifi_helper::infra::any_uplink(&x.ctx()));
}

#[test]
fn no_usb_radio_is_ever_managed_on_a_pi() {
    let x = t("dongle");
    {
        let mut w = x.fake.w.borrow_mut();
        w.no_builtin = true;
        w.second_radio = true;
        w.ethernet = true;
    }
    // the second radio sits on the USB bus
    let usb = x.paths().root.join("sys/bus/usb");
    std::fs::create_dir_all(&usb).unwrap();
    let net = x.paths().root.join("sys/class/net/wlan1/device");
    std::fs::create_dir_all(&net).unwrap();
    std::os::unix::fs::symlink(&usb, net.join("subsystem")).unwrap();
    assert!(x.run_bare("status").unwrap()["radio"].is_null(), "a Pi with only a dongle has no managed radio");
    assert_eq!(x.run("apply", json!({"plan": home_plan()})).unwrap_err().code, "no_radio");
    assert!(!x.fake.calls().iter().any(|c| c.starts_with("nmcli connection")));
}

#[test]
fn a_revert_starts_an_earlier_hotspot_again_with_its_dhcp_drop_state_and_time() {
    let x = t("revert-hotspot");
    make_hotspot_and_keep(&x, "client");
    x.fake.w.borrow_mut().active = vec![(net_name(), "wlan0".into())];
    x.run("hotspot-on", json!({"minutes": 30})).unwrap();
    // a new network is tried while the hotspot is on; it is not kept
    let a = x.run("apply", json!({"id": "n2", "plan": {"mode": "client", "network": {"ssid": "Other", "password": "other-pass-123"}}})).unwrap();
    assert_eq!(a["changed"], true);
    assert!(load_state(&x.paths()).hotspot.is_none() && !x.fake.w.borrow().nft_table);
    x.fire_revert_timer().unwrap();
    let run = load_state(&x.paths()).hotspot.expect("the hotspot is running again");
    assert_eq!(run.profile, "skyctl-hotspot-ap");
    assert!(x.fake.w.borrow().nft_table, "the forwarding drop is back");
    assert!(x.fake.w.borrow().services.contains(&"skyctl-wifi-dhcp.service".to_string()), "and its DHCP");
    assert!(x.fake.timer("skyctl-wifi-hotspot").is_some(), "and its expiry");
    assert!(run.deadline_ms.is_some());
}

#[test]
fn the_start_unit_waits_before_it_takes_the_lock() {
    let x = t("prewait");
    make_hotspot_and_keep(&x, "client");
    x.fake.reboot();
    x.run_bare("boot").unwrap();
    x.fake.w.borrow_mut().ethernet = false;
    x.fake.slept.set(false);
    x.fake.slept_with_lock.set(false);
    x.run_bare("start").unwrap();
    assert!(x.fake.slept.get(), "it did wait for the 90 seconds");
    assert!(!x.fake.slept_with_lock.get(), "and held no lock while it waited: the app's verbs are never blocked by it");
    // dual mode: the wait for the client's channel is also outside the lock
    let y = t("prewait2");
    make_hotspot_and_keep(&y, "both");
    y.fake.reboot();
    y.run_bare("boot").unwrap();
    y.fake.slept.set(false);
    y.fake.slept_with_lock.set(false);
    y.run_bare("start").unwrap();
    assert!(y.fake.slept.get() && !y.fake.slept_with_lock.get());
}

#[test]
fn the_hotspot_answers_dns_for_the_boxs_own_names_only_and_only_once_they_are_set() {
    let x = t("own-names");
    x.fake.w.borrow_mut().ethernet = true;
    let a = x.run("apply", json!({"id": "o1", "plan": both_plan(true)})).unwrap();
    x.run("confirm", json!({"trial_id": a["trial"]["id"]})).unwrap();
    let conf = || std::fs::read_to_string(x.paths().dhcp_dir().join("dnsmasq.conf")).unwrap();
    assert!(conf().contains("port=0") && !conf().contains("address="), "off by default: no DNS");
    // not a name of the box: refused, nothing written
    for bad in ["captive.apple.com", "a.b.skyctl.link", "x.skyctl.link\nserver=1.1.1.1"] {
        assert_eq!(x.run("own-names", json!({"names": [bad]})).unwrap_err().code, "invalid", "{bad}");
    }
    assert!(!x.paths().own_names().exists());
    let a = x.run("own-names", json!({"names": ["abc123def456.skyctl.link"]})).unwrap();
    assert_eq!(a["changed"], true);
    assert_eq!(a["restarted"], true, "the running hotspot picks it up");
    let c = conf();
    assert!(c.contains("port=53\n") && !c.contains("port=0") && c.contains("address=/abc123def456.skyctl.link/10.42.0.1\n"), "{c}");
    assert!(c.contains("interface=ap0") && c.contains("no-resolv") && c.contains("no-hosts") && c.contains("dhcp-ignore-names"));
    assert!(!c.contains("\nserver=") && !c.contains("dhcp-option=3,") && c.contains("\ndhcp-option=3\n"), "no upstream and still no router: {c}");
    assert!(c.contains("dhcp-option=6,10.42.0.1\n"));
    // the same names again change nothing
    assert_eq!(x.run("own-names", json!({"names": ["abc123def456.skyctl.link"]})).unwrap()["changed"], false);
    // a hotspot started later reads them; with none, it is as it was
    x.run("hotspot-off", json!({})).unwrap();
    x.run("hotspot-on", json!({})).unwrap();
    assert!(conf().contains("address=/abc123def456.skyctl.link/10.42.0.1"));
    x.run("own-names", json!({"names": []})).unwrap();
    assert!(conf().contains("port=0") && !conf().contains("address="));
}

#[test]
fn without_nft_or_dnsmasq_a_hotspot_is_refused_before_anything_changes() {
    let x = t("tools");
    x.fake.w.borrow_mut().ethernet = true;
    x.fake.w.borrow_mut().missing_tools = true;
    let e = x.run("apply", json!({"plan": both_plan(true)})).unwrap_err();
    assert_eq!(e.code, "tools_missing");
    assert!(e.detail.contains("dnsmasq-base") && e.detail.contains("nftables"));
    assert!(!x.trial_pending() && x.nm(&net_name()).is_none() && x.nm("skyctl-hotspot-ap").is_none());
    assert!(!x.fake.called("systemd-run") && !x.fake.called("nmcli connection"));
    // a plan with no hotspot needs neither
    assert!(x.run("apply", json!({"plan": home_plan()})).is_ok());
}

#[test]
fn removing_the_package_during_a_trial_puts_the_keyfiles_back_and_touches_no_live_network() {
    let x = t("prerm");
    let before = "[connection]\nid=old\n";
    std::fs::write(x.paths().nm_dir().join(format!("{}.nmconnection", net_name())), before).unwrap();
    apply_home(&x);
    let n = x.fake.calls().len();
    let r = x.run_bare("revert-files").unwrap();
    assert_eq!(r["reverted"], true);
    assert_eq!(x.nm(&net_name()).unwrap(), before);
    assert!(!x.trial_pending());
    assert!(!x.fake.calls()[n..].iter().any(|c| c.starts_with("nmcli") || c.starts_with("iw")), "{:?}", &x.fake.calls()[n..]);
    // with nothing pending it does nothing
    assert_eq!(x.run_bare("revert-files").unwrap()["reverted"], false);
}

#[test]
fn keyfiles_that_networkmanager_rewrote_are_still_handled() {
    use skyctl_wifi_helper::keyfile::{get, psk_of, set};
    // NetworkManager drops default-valued keys: no autoconnect line, no wifi-security section
    let rewritten = "[connection]\nid=x\ntype=wifi\n\n[wifi]\nssid=abc\n\n[ipv4]\nmethod=auto\n";
    let t1 = set(rewritten, "connection", "autoconnect", "false");
    assert_eq!(get(&t1, "connection", "autoconnect").as_deref(), Some("false"));
    assert!(t1.contains("[wifi]\nssid=abc") && t1.contains("[ipv4]\nmethod=auto"), "the rest is kept: {t1}");
    let t2 = set(rewritten, "wifi-security", "psk", "newpassword");
    assert_eq!(psk_of(&t2).as_deref(), Some("newpassword"));
    // a key at the end of the last section, with and without a trailing newline
    assert_eq!(get(&set("[connection]\nid=x", "connection", "autoconnect", "true"), "connection", "autoconnect").as_deref(), Some("true"));
    // set twice: one line
    assert_eq!(set(&t1, "connection", "autoconnect", "true").matches("autoconnect=").count(), 1);
    // end to end: the trial copy of a profile with no autoconnect line does not join by itself, and Keep writes the final value
    let x = t("rewritten");
    x.fake.w.borrow_mut().ethernet = true;
    std::fs::write(x.paths().nm_dir().join(format!("{}.nmconnection", net_name())), rewritten).unwrap();
    let a = x.run("apply", json!({"id": "w1", "plan": {"mode": "client", "network": {"ssid": "HomeNet", "password": HOME_PW}}})).unwrap();
    assert!(x.nm(&net_name()).unwrap().contains("autoconnect=false"));
    x.run("confirm", json!({"trial_id": a["trial"]["id"]})).unwrap();
    assert!(x.nm(&net_name()).unwrap().contains("autoconnect=true"));
}

#[test]
fn an_early_run_of_the_revert_timer_changes_nothing() {
    let x = t("early");
    apply_home(&x);
    let r = x.run_bare("revert-timer").unwrap();
    assert_eq!(r["early"], true);
    assert!(x.trial_pending() && x.nm(&net_name()).is_some());
    // when its time has come it reverts
    assert_eq!(x.fire_revert_timer().unwrap()["reverted"], true);
}

#[test]
fn a_lost_state_file_does_not_forget_a_pending_trial() {
    let x = t("corrupt");
    apply_home(&x);
    std::fs::write(x.paths().state(), "{ not json").unwrap();
    assert!(!x.trial_pending());
    let b = x.run_bare("boot").unwrap();
    assert_eq!(b["reverted_at_boot"], true, "the snapshot says a change was in progress");
    assert!(x.nm(&net_name()).is_none());
}

#[test]
fn extending_the_hotspot_is_capped() {
    let x = t("cap");
    make_hotspot_and_keep(&x, "client");
    x.run("hotspot-on", json!({"minutes": 30})).unwrap();
    assert_eq!(x.run("hotspot-extend", json!({"minutes": 24 * 60})).unwrap_err().code, "invalid");
    assert!(x.run("hotspot-extend", json!({"minutes": 60})).is_ok());
}

#[test]
fn the_forwarding_drop_is_in_before_the_access_point_and_out_after_it() {
    let x = t("order2");
    x.fake.w.borrow_mut().ethernet = true;
    let a = x.run("apply", json!({"id": "o1", "plan": both_plan(true)})).unwrap();
    let c = x.fake.calls();
    let nft = c.iter().position(|l| l == "nft -f -").unwrap();
    let up = c.iter().position(|l| l.starts_with("nmcli connection up id skyctl-hotspot-ap")).unwrap();
    assert!(nft < up, "the drop comes first: {c:?}");
    x.run("confirm", json!({"trial_id": a["trial"]["id"]})).unwrap();
    let n = x.fake.calls().len();
    x.run("hotspot-off", json!({})).unwrap();
    let c = x.fake.calls();
    let down = c[n..].iter().position(|l| l.starts_with("nmcli connection down id skyctl-hotspot-ap")).unwrap();
    let del = c[n..].iter().position(|l| l.starts_with("nft delete table")).unwrap();
    assert!(down < del, "the access point goes down before its drop is removed");
}

// ---- dual mode: the hotspot follows the network ------------------------------------------------------------------------------

mod follow {
    use super::*;
    use skyctl_wifi_helper::ops::{tick, Memo, Tick};
    use skyctl_wifi_helper::state::Waiting;

    const HS: &str = "skyctl-hotspot-ap";

    /// Dual mode kept: the network on channel 11, the hotspot beside it.
    fn dual(tag: &str) -> T {
        let x = t(tag);
        x.fake.w.borrow_mut().phy_info.push_str("\t\t\t* 5220.0 MHz [44] (20.0 dBm)\n\t\t\t* 5785.0 MHz [157] (20.0 dBm)\n");
        x.run("apply", json!({"id": "r1", "plan": both_plan(false)})).unwrap();
        x.run("confirm", json!({})).unwrap();
        x
    }

    /// One look every ten seconds for `secs`; the answers that were not "nothing to do".
    fn looks(x: &T, memo: &mut Memo, secs: u64) -> Vec<Tick> {
        let mut seen = vec![];
        for _ in 0..=secs / 10 {
            let ctx = x.ctx();
            let r = tick(&ctx, memo).unwrap();
            if r != Tick::Idle {
                seen.push(r);
            }
            x.fake.mono.set(x.fake.mono.get() + 10_000);
        }
        seen
    }

    fn roam(x: &T, channel: u32, mhz: u32) {
        x.fake.w.borrow_mut().client_channel = Some((channel, mhz));
    }

    fn hotspot_profile(x: &T) -> String {
        x.nm(HS).unwrap()
    }

    fn client_calls(x: &T, from: usize) -> Vec<String> {
        let net = net_name();
        x.fake.calls()[from..].iter().filter(|c| c.contains(&net) || c.contains("wlan0 interface") || c.starts_with("nmcli connection down id skyctl-net")).filter(|c| !c.contains("interface add ap0")).cloned().collect()
    }

    fn ap_up(x: &T) -> bool {
        x.fake.w.borrow().active.iter().any(|(n, _)| n == HS)
    }

    #[test]
    fn a_dual_hotspot_starts_the_follower_and_it_looks_without_changing_anything() {
        let x = dual("follow-start");
        assert!(x.fake.called("systemctl --no-block restart skyctl-wifi-follow.service"));
        assert_eq!(load_state(&x.paths()).hotspot.unwrap().channel, Some(11));
        let before = x.fake.calls().len();
        let mut memo = Memo::default();
        assert!(looks(&x, &mut memo, 120).is_empty());
        assert!(!x.fake.calls()[before..].iter().any(|c| c.starts_with("nmcli connection") && !c.contains("show")));
    }

    #[test]
    fn a_roam_that_holds_moves_the_hotspot_and_band_and_leaves_the_network_alone() {
        let x = dual("follow-roam");
        let mut memo = Memo::default();
        roam(&x, 157, 5785);
        let before = x.fake.calls().len();
        assert!(looks(&x, &mut memo, 20).is_empty(), "too soon");
        assert_eq!(looks(&x, &mut memo, 10), vec![Tick::Moved(157)]);
        let p = hotspot_profile(&x);
        assert!(p.contains("channel=157\n") && p.contains("band=a\n"), "{p}");
        let run = load_state(&x.paths()).hotspot.unwrap();
        assert_eq!((run.channel, run.rechannelled), (Some(157), 1));
        assert!(client_calls(&x, before).is_empty(), "{:?}", client_calls(&x, before));
        assert!(ap_up(&x));
        // and back: band bg again
        roam(&x, 1, 2412);
        assert_eq!(looks(&x, &mut memo, 40), vec![Tick::Moved(1)]);
        assert!(hotspot_profile(&x).contains("band=bg\n"));
    }

    #[test]
    fn a_passing_roam_changes_nothing() {
        let x = dual("follow-flap");
        let mut memo = Memo::default();
        for _ in 0..6 {
            roam(&x, 157, 5785);
            assert!(looks(&x, &mut memo, 10).is_empty());
            roam(&x, 44, 5220);
            assert!(looks(&x, &mut memo, 10).is_empty());
        }
        roam(&x, 11, 2462);
        assert!(looks(&x, &mut memo, 100).is_empty());
    }

    #[test]
    fn a_network_that_moves_often_is_followed_more_slowly() {
        let x = dual("follow-mesh");
        let mut memo = Memo::default();
        for (c, f) in [(1, 2412), (11, 2462), (1, 2412), (11, 2462)] {
            roam(&x, c, f);
            assert_eq!(looks(&x, &mut memo, 40), vec![Tick::Moved(c)]);
        }
        roam(&x, 44, 5220);
        assert!(looks(&x, &mut memo, 200).is_empty());
        assert_eq!(looks(&x, &mut memo, 100), vec![Tick::Moved(44)]);
    }

    #[test]
    fn a_radar_channel_takes_the_hotspot_down_and_it_comes_back() {
        let x = dual("follow-dfs");
        let mut memo = Memo::default();
        roam(&x, 60, 5300);
        let before = x.fake.calls().len();
        assert_eq!(looks(&x, &mut memo, 10), vec![Tick::Waits(Waiting::Channel)]);
        assert!(!ap_up(&x) && !x.fake.w.borrow().ap0 && !x.fake.w.borrow().nft_table);
        assert!(client_calls(&x, before).is_empty(), "{:?}", client_calls(&x, before));
        let st = load_state(&x.paths());
        assert!(st.hotspot.is_none());
        assert_eq!(st.suspended.as_ref().map(|s| (s.reason, s.channel)), Some((Waiting::Channel, Some(60))));
        let status = x.run("status", json!({})).unwrap();
        assert_eq!(status["hotspot_waiting"], json!({"reason": "channel", "channel": 60}));
        assert!(looks(&x, &mut memo, 300).is_empty());
        roam(&x, 44, 5220);
        assert_eq!(looks(&x, &mut memo, 30), vec![Tick::Back(44)]);
        assert!(ap_up(&x) && x.fake.w.borrow().nft_table);
        assert!(load_state(&x.paths()).suspended.is_none());
    }

    #[test]
    fn turning_it_off_ends_the_waiting_too() {
        let x = dual("follow-off");
        let mut memo = Memo::default();
        roam(&x, 60, 5300);
        looks(&x, &mut memo, 10);
        assert_eq!(x.run("hotspot-off", json!({})).unwrap()["was_on"], json!(true));
        roam(&x, 44, 5220);
        assert_eq!(looks(&x, &mut memo, 0), vec![Tick::Done]);
        assert!(!ap_up(&x));
    }

    #[test]
    fn nothing_happens_while_a_change_waits_for_keep() {
        let x = dual("follow-trial");
        x.run("password", json!({"id": "p1"})).unwrap();
        assert!(x.trial_pending());
        let mut memo = Memo::default();
        roam(&x, 157, 5785);
        let before = x.fake.calls().len();
        assert!(looks(&x, &mut memo, 120).is_empty());
        assert_eq!(x.fake.calls().len(), before);
    }

    #[test]
    fn a_network_that_does_not_come_back_gets_the_radio_for_a_minute_once() {
        let x = dual("follow-lost");
        let mut memo = Memo::default();
        x.fake.w.borrow_mut().active.retain(|(_, d)| d != "wlan0");
        assert!(looks(&x, &mut memo, 50).is_empty());
        assert_eq!(looks(&x, &mut memo, 10), vec![Tick::Waits(Waiting::Client)]);
        assert!(!ap_up(&x));
        // it did not come back: the hotspot returns on its own channel and stays
        assert_eq!(looks(&x, &mut memo, 60), vec![Tick::Back(11)]);
        assert!(ap_up(&x));
        assert!(looks(&x, &mut memo, 300).is_empty());
    }

    #[test]
    fn a_waiting_hotspot_returns_where_it_was_when_the_network_is_gone() {
        let x = dual("follow-gone-dfs");
        let mut memo = Memo::default();
        roam(&x, 60, 5300);
        looks(&x, &mut memo, 10);
        x.fake.w.borrow_mut().active.retain(|(_, d)| d != "wlan0");
        x.fake.w.borrow_mut().client_channel = None;
        assert!(looks(&x, &mut memo, 40).is_empty());
        assert_eq!(looks(&x, &mut memo, 20), vec![Tick::Back(11)]);
        assert!(ap_up(&x) && hotspot_profile(&x).contains("channel=11\n"));
    }

    #[test]
    fn a_hotspot_that_will_not_start_waits_and_is_tried_again() {
        let x = dual("follow-fail");
        let mut memo = Memo::default();
        roam(&x, 157, 5785);
        x.fake.fail("nmcli connection up id skyctl-hotspot-ap", Some(1));
        assert_eq!(looks(&x, &mut memo, 30), vec![Tick::Waits(Waiting::Failed)]);
        assert!(!ap_up(&x) && load_state(&x.paths()).suspended.is_some());
        assert_eq!(looks(&x, &mut memo, 100), vec![Tick::Back(157)]);
    }

    #[test]
    fn the_time_the_hotspot_was_given_still_ends_it() {
        let x = dual("follow-time");
        x.run("hotspot-off", json!({})).unwrap();
        x.run("hotspot-on", json!({"minutes": 30})).unwrap();
        let mut memo = Memo::default();
        roam(&x, 60, 5300);
        looks(&x, &mut memo, 10);
        x.fake.mono.set(x.fake.mono.get() + 31 * 60_000);
        assert_eq!(looks(&x, &mut memo, 0), vec![Tick::Done]);
        assert!(load_state(&x.paths()).suspended.is_none());
    }

    #[test]
    fn a_boot_with_the_network_on_a_radar_channel_waits() {
        let x = dual("follow-boot");
        x.fake.reboot();
        x.fake.w.borrow_mut().active.push((net_name(), "wlan0".into()));
        roam(&x, 60, 5300);
        x.run_bare("boot").unwrap();
        let r = x.run_bare("start").unwrap();
        assert_eq!(r["waiting"], json!(true));
        assert!(load_state(&x.paths()).suspended.is_some());
        let mut memo = Memo::default();
        roam(&x, 11, 2462);
        assert_eq!(looks(&x, &mut memo, 30), vec![Tick::Back(11)]);
    }
}

// ---- a way back brings the hotspot back (the owner's Pi, 2026-12-25) ------------------------------------------------------------

mod a_way_back {
    use super::*;
    use skyctl_wifi_helper::ops::{tick, Memo, Tick};
    use skyctl_wifi_helper::state::{Suspended, Waiting};

    /// Dual mode, kept: the box on its network locked to 2.4 GHz, the hotspot on `ap0`; then the lock is taken off and applied, not kept.
    fn unlock_not_kept(tag: &str) -> T {
        let x = t(tag);
        x.run("apply", json!({"id": "r1", "plan": both_plan(true)})).unwrap();
        x.run("confirm", json!({"force": true})).unwrap();
        x.fake.w.borrow_mut().spare_network = true;
        x.run("apply", json!({"id": "r2", "plan": both_plan(false)})).unwrap();
        assert!(x.trial_pending());
        x
    }

    fn hotspot_is_on(x: &T) -> bool {
        let st = load_state(&x.paths());
        let w = x.fake.w.borrow();
        st.hotspot.is_some() && st.suspended.is_none() && w.ap0 && w.active.iter().any(|(_, d)| d == "ap0") && w.services.iter().any(|s| s == "skyctl-wifi-dhcp.service")
    }

    fn waiting(x: &T) -> Option<Waiting> {
        load_state(&x.paths()).suspended.map(|s: Suspended| s.reason)
    }

    #[test]
    fn nothing_else_uses_the_radio_while_the_network_is_put_back() {
        let x = unlock_not_kept("back-clean");
        let before = x.fake.calls().len();
        x.fire_revert_timer().unwrap();
        assert_eq!(x.fake.w.borrow().crashes, 0, "a second client beside the network crashes the radio");
        assert!(hotspot_is_on(&x));
        assert!(x.fake.w.borrow().active.iter().any(|(n, d)| n == &net_name() && d == "wlan0"));
        let calls = x.fake.calls().split_off(before);
        let gone = calls.iter().position(|c| c == "iw dev ap0 del").expect("ap0 is removed");
        let reload = calls.iter().position(|c| c == "nmcli connection reload").unwrap();
        assert!(gone < reload, "before NetworkManager reads the profiles again");
    }

    #[test]
    fn a_firmware_crash_during_the_way_back_still_ends_with_the_network_and_the_hotspot() {
        let x = unlock_not_kept("back-crash");
        x.fake.w.borrow_mut().crash_next_client_up = Some(8_000);
        x.fire_revert_timer().unwrap();
        assert_eq!(x.fake.w.borrow().crashes, 1);
        assert!(x.fake.w.borrow().active.iter().any(|(n, _)| n == &net_name()), "the client's exit 4 is tried again");
        assert!(hotspot_is_on(&x));
    }

    #[test]
    fn an_apply_tries_the_hotspot_again_instead_of_going_back() {
        let x = t("apply-roam");
        x.fake.w.borrow_mut().spare_network = true;
        x.fake.fail("nmcli connection up id skyctl-hotspot-ap", Some(1));
        x.fake.fail("nmcli connection up id", Some(0));
        x.run("apply", json!({"id": "r1", "plan": both_plan(false)})).unwrap();
        assert!(x.trial_pending() && hotspot_is_on(&x));
        assert_eq!(x.fake.w.borrow().crashes, 0);
        let calls = x.fake.calls();
        let add = calls.iter().position(|c| c.starts_with("iw dev wlan0 interface add")).unwrap();
        let up = calls.iter().position(|c| c.ends_with("ifname ap0")).unwrap();
        assert!(!calls[add..up].iter().any(|c| c == "nmcli connection reload"), "no reload while ap0 is free");
    }

    #[test]
    fn a_radio_crash_during_an_apply_is_ridden_out() {
        let x = t("apply-crash");
        x.fake.w.borrow_mut().crash_next_client_up = Some(3_000);
        x.run("apply", json!({"id": "r1", "plan": both_plan(false)})).unwrap();
        assert!(x.trial_pending() && hotspot_is_on(&x));
    }

    #[test]
    fn a_radio_that_stays_away_is_said_and_the_hotspot_comes_back_with_it() {
        let x = unlock_not_kept("back-late");
        x.fake.w.borrow_mut().crash_next_client_up = Some(600_000);
        x.fire_revert_timer().unwrap();
        assert!(!x.trial_pending());
        assert_eq!(waiting(&x), Some(Waiting::Restore));
        assert!(x.fake.w.borrow().services.iter().any(|s| s == "skyctl-wifi-follow.service"));
        let mut memo = Memo::default();
        let ctx = x.ctx();
        for _ in 0..100 {
            tick(&ctx, &mut memo).unwrap();
            x.fake.mono.set(x.fake.mono.get() + 10_000);
        }
        assert!(hotspot_is_on(&x), "{:?}", load_state(&x.paths()).suspended);
    }

    #[test]
    fn a_hotspot_that_keeps_failing_is_tried_until_it_starts() {
        let x = unlock_not_kept("back-fails");
        x.fake.fail("nmcli connection up id skyctl-hotspot-ap", None);
        x.fire_revert_timer().unwrap();
        assert_eq!(waiting(&x), Some(Waiting::Restore));
        let mut memo = Memo::default();
        let ctx = x.ctx();
        for _ in 0..60 {
            tick(&ctx, &mut memo).unwrap();
            x.fake.mono.set(x.fake.mono.get() + 10_000);
        }
        assert_eq!(waiting(&x), Some(Waiting::Restore), "still said, still waiting");
        x.fake.clear_fail();
        for _ in 0..20 {
            tick(&ctx, &mut memo).unwrap();
            x.fake.mono.set(x.fake.mono.get() + 10_000);
        }
        assert!(hotspot_is_on(&x));
    }

    #[test]
    fn a_waiting_hotspot_can_be_turned_off() {
        let x = unlock_not_kept("back-off");
        x.fake.fail("nmcli connection up id skyctl-hotspot-ap", None);
        x.fire_revert_timer().unwrap();
        x.run("hotspot-off", json!({})).unwrap();
        assert_eq!(waiting(&x), None);
        assert_eq!(tick(&x.ctx(), &mut Memo::default()).unwrap(), Tick::Done);
    }

    #[test]
    fn a_hotspot_on_the_radio_itself_is_tried_until_it_starts_too() {
        let x = t("back-radio");
        x.run("apply", json!({"id": "r1", "plan": {"mode": "hotspot", "hotspot": {"ssid": "SkyCtl-box", "password": HOTSPOT_PW}}})).unwrap();
        x.run("confirm", json!({"force": true})).unwrap();
        x.run("apply", json!({"id": "r2", "plan": home_plan()})).ok();
        assert!(x.trial_pending());
        x.fake.fail("nmcli connection up id skyctl-hotspot-ap", None);
        x.fire_revert_timer().unwrap();
        assert_eq!(waiting(&x), Some(Waiting::Restore));
        let mut memo = Memo::default();
        let ctx = x.ctx();
        assert_eq!(tick(&ctx, &mut memo).unwrap(), Tick::Waits(Waiting::Restore));
        x.fake.clear_fail();
        x.fake.mono.set(x.fake.mono.get() + 61_000);
        assert!(matches!(tick(&ctx, &mut memo).unwrap(), Tick::Back(_)));
        assert!(load_state(&x.paths()).hotspot.is_some() && waiting(&x).is_none());
    }

    #[test]
    fn a_reboot_during_the_trial_tries_a_hotspot_that_does_not_start_at_boot() {
        let x = unlock_not_kept("back-boot");
        x.fake.reboot();
        x.run_bare("boot").unwrap();
        x.fake.w.borrow_mut().active.push((net_name(), "wlan0".into()));
        x.fake.w.borrow_mut().client_channel = Some((11, 2462));
        x.fake.fail("nmcli connection up id skyctl-hotspot-ap", Some(1));
        let r = x.run_bare("start").unwrap();
        assert_eq!(r["waiting"], true);
        assert_eq!(waiting(&x), Some(Waiting::Restore));
        let mut memo = Memo::default();
        let ctx = x.ctx();
        for _ in 0..20 {
            tick(&ctx, &mut memo).unwrap();
            x.fake.mono.set(x.fake.mono.get() + 10_000);
        }
        assert!(hotspot_is_on(&x));
    }
}

// ---- the installer's hotspot, handed over by the base layer (Nightbase layer contract) --------------------------------------

const BASE_PSK: &str = "installer-secret-99";
const BASE_HOTSPOT: &str = "[connection]\nid=nightbase-hotspot\nuuid=8c0e6c5e-4c8e-4e55-9d2b-6e6967687462\ntype=wifi\ninterface-name=wlan0\nautoconnect=false\n\n[wifi]\nmode=ap\nssid=Box-From-Installer\nband=a\nchannel=36\n\n[wifi-security]\nkey-mgmt=wpa-psk\nproto=rsn\npairwise=ccmp\ngroup=ccmp\npsk=installer-secret-99\n\n[ipv4]\nmethod=manual\naddress1=10.42.0.1/24\nnever-default=true\n";

fn hand_over(x: &T, handed: bool) {
    let p = x.paths().nightbase_hotspot_switch();
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, if handed { "false\n" } else { "true\n" }).unwrap();
}

fn base_profile(x: &T) {
    std::fs::write(x.paths().nm_dir().join("nightbase-hotspot.nmconnection"), BASE_HOTSPOT).unwrap();
}

#[test]
fn the_installers_hotspot_is_adopted_once_and_starts() {
    let x = t("installer");
    hand_over(&x, true);
    base_profile(&x);
    let r = x.run_bare("start").unwrap();
    assert_eq!(r["started"], true);
    let cfg = load_config(&x.paths());
    let h = cfg.hotspot.clone().unwrap();
    assert_eq!((h.ssid.as_str(), h.band.as_str(), h.start_rule), ("Box-From-Installer", "a", skyctl_wifi_helper::model::StartRule::Boot));
    assert_eq!(cfg.mode, skyctl_wifi_helper::model::Mode::Hotspot);
    let mine = the_hotspot(&x);
    assert!(mine.contains(&format!("psk={BASE_PSK}")) && mine.contains("channel=36") && mine.contains("method=manual") && !mine.contains("shared"));
    assert!(x.nm("nightbase-hotspot").is_none(), "never two hotspots");
    assert!(load_state(&x.paths()).hotspot.is_some() && x.fake.w.borrow().active.iter().any(|(n, _)| n == "skyctl-hotspot-radio" || n == "skyctl-hotspot-ap"));
    // the password is in the keyfile and nowhere else: not in a log, a command, a state file
    assert!(!x.everything_but_keyfiles().contains(BASE_PSK));
    // the person turns it off from Settings and the next boot does not bring the base request back
    x.run("hotspot-off", json!({})).unwrap();
    x.fake.reboot();
    x.run_bare("boot").unwrap();
    assert_eq!(x.run_bare("start").unwrap()["started"], true, "mode hotspot: at every boot");
    assert!(x.nm("nightbase-hotspot").is_none());
}

#[test]
fn nothing_is_adopted_when_the_base_keeps_its_hotspot_or_there_is_no_profile() {
    let x = t("installer-not-handed");
    hand_over(&x, false);
    base_profile(&x);
    x.run_bare("start").unwrap();
    assert!(load_config(&x.paths()).hotspot.is_none() && x.nm("nightbase-hotspot").is_some(), "the base layer owns the radio");
    let y = t("installer-no-switch");
    base_profile(&y);
    y.run_bare("start").unwrap();
    assert!(load_config(&y.paths()).hotspot.is_none() && y.nm("nightbase-hotspot").is_some());
    let z = t("installer-no-profile");
    hand_over(&z, true);
    assert_eq!(z.run_bare("start").unwrap()["started"], false);
    assert!(load_config(&z.paths()).hotspot.is_none() && z.nm("skyctl-hotspot-ap").is_none());
}

#[test]
fn nothing_is_adopted_when_this_box_already_has_a_hotspot() {
    let x = t("installer-has-own");
    make_hotspot_and_keep(&x, "client");
    let before = the_hotspot(&x);
    hand_over(&x, true);
    base_profile(&x);
    x.run_bare("start").unwrap();
    assert_eq!(the_hotspot(&x), before, "the person's own hotspot is untouched");
    assert_eq!(load_config(&x.paths()).hotspot.unwrap().ssid, "SkyCtl-box");
}

#[test]
fn a_base_profile_that_is_not_a_wpa2_access_point_is_left_alone() {
    let x = t("installer-bad");
    hand_over(&x, true);
    std::fs::write(x.paths().nm_dir().join("nightbase-hotspot.nmconnection"), BASE_HOTSPOT.replace("psk=installer-secret-99", "psk=short")).unwrap();
    x.run_bare("start").unwrap();
    assert!(load_config(&x.paths()).hotspot.is_none() && x.nm("nightbase-hotspot").is_some());
    assert!(!x.everything_but_keyfiles().contains("psk=short"));
}

// ---- home networks from the installer (Nightbase `nightbase-wifi-<n>`) and the hotspot that must not take the radio off them ---

const HOME_BASE_PSK: &str = "home-from-installer-11";
const HOME2_BASE_PSK: &str = "second-home-net-22";

fn base_home(x: &T, n: u32, ssid: &str, psk: &str) {
    let text = format!("[connection]\nid=nightbase-wifi-{n}\ntype=wifi\nautoconnect=true\n\n[wifi]\nmode=infrastructure\nssid={ssid}\n\n[wifi-security]\nkey-mgmt=wpa-psk\npsk={psk}\n\n[ipv4]\nmethod=auto\n");
    std::fs::write(x.paths().nm_dir().join(format!("nightbase-wifi-{n}.nmconnection")), text).unwrap();
}

#[test]
fn with_a_home_network_the_installers_hotspot_is_the_rescue_and_never_takes_the_radio_first() {
    use skyctl_wifi_helper::model::{Mode, StartRule};
    let x = t("installer-home");
    hand_over(&x, true);
    base_profile(&x);
    base_home(&x, 1, "HomeOne", HOME_BASE_PSK);
    base_home(&x, 2, "HomeTwo", HOME2_BASE_PSK);
    // the home network is joined by itself: the start finds an uplink and leaves the radio to it
    x.fake.w.borrow_mut().ethernet = true;
    assert_eq!(x.run_bare("start").unwrap()["started"], false);
    let cfg = load_config(&x.paths());
    assert_eq!(cfg.mode, Mode::Client);
    assert_eq!(cfg.client.as_ref().unwrap().ssid, "HomeOne", "Settings shows the first one as the saved network");
    let h = cfg.hotspot.unwrap();
    assert_eq!((h.ssid.as_str(), h.start_rule), ("Box-From-Installer", StartRule::NoKnown), "the helper's own rule: when no known Wi-Fi is found");
    assert!(load_state(&x.paths()).hotspot.is_none());
    // one profile per network, the helper's own, joined by itself; the base ones are gone
    assert!(x.nm("nightbase-wifi-1").is_none() && x.nm("nightbase-wifi-2").is_none() && x.nm("nightbase-hotspot").is_none());
    let one = x.nm(&skyctl_wifi_helper::keyfile::client_profile_name("HomeOne")).unwrap();
    assert!(one.contains(&format!("psk={HOME_BASE_PSK}")) && one.contains("autoconnect=true"));
    assert!(x.nm(&skyctl_wifi_helper::keyfile::client_profile_name("HomeTwo")).is_none(), "a box knows one network: only the first of the seed is adopted");
    assert!(x.logs.borrow().iter().any(|l| l.contains("1 more dropped")), "how many were dropped is logged");
    assert!(!x.everything_but_keyfiles().contains(HOME_BASE_PSK) && !x.everything_but_keyfiles().contains(HOME2_BASE_PSK) && !x.everything_but_keyfiles().contains(BASE_PSK));
    // the person changes nothing and the next boot with no network in reach: the rescue hotspot after 90 seconds
    x.fake.reboot();
    x.run_bare("boot").unwrap();
    x.fake.w.borrow_mut().ethernet = false;
    x.fake.w.borrow_mut().join_error = Some("Error: Connection activation failed: (53) The Wi-Fi network could not be found.".into()); // out of range
    let r = x.run_bare("start").unwrap();
    assert_eq!(r["rescue"], true);
    assert!(x.fake.mono.get() >= 90_000, "it waited for the home network first");
}

#[test]
fn home_networks_alone_are_adopted_as_saved_networks_and_nothing_else_changes() {
    use skyctl_wifi_helper::model::Mode;
    let x = t("installer-home-only");
    base_home(&x, 1, "HomeOne", HOME_BASE_PSK);
    x.run_bare("start").unwrap();
    let cfg = load_config(&x.paths());
    assert_eq!((cfg.mode, cfg.client.unwrap().ssid.as_str(), cfg.hotspot.is_none()), (Mode::Client, "HomeOne", true));
    // SkyCtl already has a saved network: a later base profile is not adopted over it
    let y = t("installer-home-has-own");
    make_hotspot_and_keep(&y, "client");
    base_home(&y, 1, "Other", HOME_BASE_PSK);
    y.run_bare("start").unwrap();
    assert_eq!(load_config(&y.paths()).client.unwrap().ssid, "HomeNet");
    assert!(y.nm("nightbase-wifi-1").is_none(), "a seed that comes later is dropped: a box knows one network");
    assert!(y.nm(&skyctl_wifi_helper::keyfile::client_profile_name("Other")).is_none());
    // once adopted, nothing comes back
    x.run_bare("start").unwrap();
    assert!(x.nm("nightbase-wifi-1").is_none());
}

// ---- a box knows ONE client network and its hotspot (ADR 0103); what the installer gave is only a seed -------------------------------

fn client_profiles(x: &T) -> Vec<String> {
    std::fs::read_dir(x.paths().nm_dir()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.starts_with("skyctl-net-")).collect()
}

fn other_plan() -> Value {
    json!({"mode": "client", "network": {"ssid": "OtherNet", "password": "other-net-secret-55"}})
}

#[test]
fn joining_another_network_replaces_the_profile_once_it_is_kept_and_leaves_the_hotspot_alone() {
    let x = t("one-replace");
    make_hotspot_and_keep(&x, "client");
    let hotspot_before = the_hotspot(&x);
    assert_eq!(client_profiles(&x).len(), 1);
    let a = x.run("apply", json!({"id": "r2", "plan": other_plan()})).unwrap();
    // during the trial the old one is still there (the way back needs it)
    assert!(x.nm(&net_name()).is_some());
    x.run("confirm", json!({"trial_id": a["trial"]["id"]})).unwrap();
    let other = skyctl_wifi_helper::keyfile::client_profile_name("OtherNet");
    assert_eq!(client_profiles(&x), vec![format!("{other}.nmconnection")], "exactly one client profile");
    assert!(x.nm(&net_name()).is_none(), "the old one is gone, not left for NetworkManager to join");
    assert_eq!(load_config(&x.paths()).client.unwrap().ssid, "OtherNet");
    assert_eq!(the_hotspot(&x), hotspot_before, "the hotspot's profile is never touched");
    assert!(!x.everything_but_keyfiles().contains("other-net-secret-55"));
}

#[test]
fn a_join_that_is_not_kept_or_fails_goes_back_to_the_old_network_untouched() {
    let x = t("one-back");
    make_hotspot_and_keep(&x, "client");
    let before = x.nm(&net_name()).unwrap();
    let hotspot_before = the_hotspot(&x);
    x.run("apply", json!({"id": "r2", "plan": other_plan()})).unwrap();
    x.fire_revert_timer().unwrap();
    assert_eq!(x.nm(&net_name()).unwrap(), before, "the old profile is as it was");
    assert!(client_profiles(&x).len() == 1 && x.nm(&skyctl_wifi_helper::keyfile::client_profile_name("OtherNet")).is_none());
    assert_eq!(load_config(&x.paths()).client.unwrap().ssid, "HomeNet");
    assert_eq!(the_hotspot(&x), hotspot_before);
    // Go back by the person, too
    x.run("apply", json!({"id": "r3", "plan": other_plan()})).unwrap();
    x.run("revert", json!({"who": "person"})).unwrap();
    assert_eq!(x.nm(&net_name()).unwrap(), before);
    assert_eq!(load_config(&x.paths()).client.unwrap().ssid, "HomeNet");
    // a Keep that cannot be honest (the new network is not up) deletes nothing
    let y = t("one-not-up");
    make_hotspot_and_keep(&y, "client");
    let a = y.run("apply", json!({"id": "r2", "plan": other_plan()})).unwrap();
    y.fake.w.borrow_mut().active.clear();
    assert_eq!(y.run("confirm", json!({"trial_id": a["trial"]["id"]})).unwrap_err().code, "not_up");
    assert!(y.nm(&net_name()).is_some(), "the old network stays until the new one is kept");
    assert!(!y.everything_but_keyfiles().contains("other-net-secret-55"));
}

#[test]
fn what_the_installer_gave_is_only_a_seed_and_settings_take_over_for_good() {
    use skyctl_wifi_helper::model::StartRule;
    let x = t("seed-only");
    hand_over(&x, true);
    base_profile(&x);
    base_home(&x, 1, "HomeOne", HOME_BASE_PSK);
    x.fake.w.borrow_mut().ethernet = true;
    x.run_bare("start").unwrap();
    assert_eq!(load_config(&x.paths()).client.unwrap().ssid, "HomeOne");
    // (b) and (c): the person joins another network and changes the hotspot (new name, started by hand only)
    let plan = json!({"mode": "client", "network": {"ssid": "OtherNet", "password": "other-net-secret-55"},
        "hotspot": {"ssid": "My-Own-Hotspot", "password": HOTSPOT_PW, "start_rule": "manual"}});
    let a = x.run("apply", json!({"id": "s1", "plan": plan})).unwrap();
    x.run("confirm", json!({"trial_id": a["trial"]["id"]})).unwrap();
    // (a) the installer's files come back (a reflash of the base layer, a restored backup) and the box restarts more than once
    for _ in 0..2 {
        hand_over(&x, true);
        base_profile(&x);
        base_home(&x, 1, "HomeOne", HOME_BASE_PSK);
        x.fake.reboot();
        x.run_bare("boot").unwrap();
        x.run_bare("start").unwrap();
        let cfg = load_config(&x.paths());
        assert_eq!(cfg.client.as_ref().unwrap().ssid, "OtherNet", "the seed is not re-applied over the person's network");
        let h = cfg.hotspot.unwrap();
        assert_eq!((h.ssid.as_str(), h.start_rule), ("My-Own-Hotspot", StartRule::Manual), "nor over the person's hotspot");
        assert!(load_state(&x.paths()).hotspot.is_none(), "a hotspot switched to by-hand stays off at boot");
        assert_eq!(client_profiles(&x).len(), 1);
        assert!(x.nm(&skyctl_wifi_helper::keyfile::client_profile_name("HomeOne")).is_none(), "the seed's network does not come back");
        assert!(the_hotspot(&x).contains("ssid=") && !the_hotspot(&x).contains(BASE_PSK));
    }
    assert!(!x.everything_but_keyfiles().contains(HOME_BASE_PSK) && !x.everything_but_keyfiles().contains("other-net-secret-55"));
}

// ---- the first boot: the home network is tried BEFORE the rescue hotspot may take the radio (found on a real box, 2027-01-02) ------------

/// A fresh card: the installer's home network and hotspot, the box has just booted (8 seconds), no Ethernet.
fn first_boot(name: &str) -> T {
    let x = t(name);
    hand_over(&x, true);
    base_profile(&x);
    base_home(&x, 1, "HomeOne", HOME_BASE_PSK);
    x.fake.mono.set(8_000);
    x
}

#[test]
fn on_the_first_boot_the_home_network_is_joined_and_the_hotspot_never_takes_the_radio() {
    let x = first_boot("first-join");
    let r = x.run_bare("start").unwrap();
    assert_eq!(r["started"], false, "a joined network leaves the radio alone");
    assert!(load_state(&x.paths()).hotspot.is_none());
    let home = skyctl_wifi_helper::keyfile::client_profile_name("HomeOne");
    assert!(x.fake.called(&format!("nmcli -w 15 connection up id {home}")), "the adopted network was asked for");
    assert!(!x.fake.called(&format!("nmcli connection up id {}", skyctl_wifi_helper::keyfile::HOTSPOT_PROFILE)), "no hotspot");
    assert!(load_state(&x.paths()).client_join.is_none());
    assert!(x.run_bare("status").unwrap()["client_join"].is_null());
    assert!(x.fake.mono.get() < 60_000, "a join that works is not held up by the rescue's 90 seconds");
}

#[test]
fn on_the_first_boot_a_home_network_that_fails_is_tried_for_a_while_then_the_rescue_starts_and_says_why() {
    for (err, reason) in [
        ("Error: Connection activation failed: (7) Secrets were required, but not provided.", "password"),
        ("Error: Connection activation failed: (53) The Wi-Fi network could not be found.", "not_found"),
        ("Error: Connection activation failed: (5) IP configuration could not be reserved (no available address, timeout, etc.).", "no_dhcp"),
        ("Error: something nobody has seen", "other"),
    ] {
        let x = first_boot(&format!("first-fail-{reason}"));
        x.fake.w.borrow_mut().join_error = Some(err.into());
        let r = x.run_bare("start").unwrap();
        assert_eq!((r["started"].clone(), r["rescue"].clone()), (json!(true), json!(true)), "{reason}: the hotspot comes up as the rescue");
        assert!(x.fake.mono.get() >= 90_000, "{reason}: the home network had until the 90th second");
        let home = skyctl_wifi_helper::keyfile::client_profile_name("HomeOne");
        let tries = x.fake.calls().iter().filter(|c| c.starts_with(&format!("nmcli -w 15 connection up id {home}"))).count();
        assert!(tries >= 3, "{reason}: tried again, not once ({tries})");
        // and the page can say why: the reason, no name, no password
        let st = x.run_bare("status").unwrap();
        assert_eq!(st["client_join"]["reason"], reason);
        assert_eq!(st["config"]["client"]["ssid"], "HomeOne");
        assert!(!x.everything_but_keyfiles().contains(HOME_BASE_PSK));
    }
}

#[test]
fn the_reason_goes_when_the_network_is_joined_or_the_person_changes_it_or_the_box_restarts() {
    let x = first_boot("first-fail-clears");
    x.fake.w.borrow_mut().join_error = Some("Error: Connection activation failed: (7) Secrets were required, but not provided.".into());
    x.run_bare("start").unwrap();
    assert_eq!(x.run_bare("status").unwrap()["client_join"]["reason"], "password");
    // the person fixes the password in Settings (the hotspot keeps the radio in the meantime)
    x.fake.w.borrow_mut().join_error = None;
    let plan = json!({"mode": "client", "network": {"ssid": "HomeOne", "password": "fixed-password-77"}});
    x.run("apply", json!({"id": "f1", "plan": plan})).unwrap();
    assert!(x.run_bare("status").unwrap()["client_join"].is_null(), "a new attempt is not the old news");
    // a restart forgets a reason of the boot before
    let y = first_boot("first-fail-reboot");
    y.fake.w.borrow_mut().join_error = Some("Error: (53) The Wi-Fi network could not be found.".into());
    y.run_bare("start").unwrap();
    y.fake.reboot();
    y.run_bare("boot").unwrap();
    assert!(y.run_bare("status").unwrap()["client_join"].is_null());
}

#[test]
fn the_seed_is_adopted_before_the_rescue_reads_its_start_rule() {
    // the bug itself: the waiting read the config BEFORE the seed was adopted (no hotspot yet, so no rescue rule, so no waiting at all)
    let x = first_boot("first-order");
    x.fake.w.borrow_mut().join_error = Some("Error: (53) The Wi-Fi network could not be found.".into());
    let r = x.run_bare("start").unwrap();
    assert_eq!(r["rescue"], true);
    assert!(x.fake.mono.get() >= 90_000, "the hotspot did not start at the 8th second");
}
