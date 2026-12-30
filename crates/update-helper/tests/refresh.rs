//! The helper against a fake `apt-get` (a Runner that answers from a script), in a temporary folder.
#![cfg(unix)]

use skyctl_update_helper::model::Request;
use skyctl_update_helper::sys::{Ctx, Output, Paths, Runner};
use skyctl_update_helper::{request, run_verb};
use std::cell::RefCell;
use std::time::Duration;

struct Fake {
    out: Output,
    calls: RefCell<Vec<Vec<String>>>,
}

impl Runner for Fake {
    fn run(&self, prog: &str, args: &[&str], _limit: Duration) -> Output {
        let mut v = vec![prog.to_string()];
        v.extend(args.iter().map(|a| a.to_string()));
        self.calls.borrow_mut().push(v);
        self.out.clone()
    }
}

fn root(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("skyctl-uh-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("etc/apt/sources.list.d")).unwrap();
    d
}

fn req() -> Request {
    serde_json::from_str(r#"{"v":1,"verb":"refresh","id":"r-1"}"#).unwrap()
}

#[test]
fn refresh_runs_apt_get_update_for_the_skyctl_source_alone() {
    let d = root("ok");
    std::fs::write(d.join("etc/apt/sources.list.d/skyctl.list"), "deb [arch=arm64] https://apt.skyctl.app stable main\n").unwrap();
    let f = Fake { out: Output { status: 0, stdout: "Hit:1 https://apt.skyctl.app stable InRelease\n".into(), ..Default::default() }, calls: Default::default() };
    let ctx = Ctx::new(Paths { root: d.clone() }, &f);
    let a = run_verb(&ctx, "refresh", Some(&req())).unwrap();
    assert_eq!(a["result"], "online");
    let calls = f.calls.borrow();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0][..2], ["apt-get".to_string(), "update".to_string()]);
    assert!(calls[0].iter().any(|a| a == "Dir::Etc::sourcelist=/dev/null"));
    assert!(calls[0].iter().any(|a| a.starts_with("Dir::Etc::sourceparts=") && a.contains("skyctl-updates/source")));
    std::fs::remove_dir_all(d).ok();
}

#[test]
fn offline_is_an_answer_not_an_error_even_when_apt_exits_0() {
    let d = root("off");
    std::fs::write(d.join("etc/apt/sources.list.d/skyctl.list"), "deb https://apt.skyctl.app stable main\n").unwrap();
    let f = Fake { out: Output { status: 0, stderr: "W: Failed to fetch https://apt.skyctl.app/dists/stable/InRelease  Temporary failure resolving 'apt.skyctl.app'\n".into(), ..Default::default() }, calls: Default::default() };
    let ctx = Ctx::new(Paths { root: d.clone() }, &f);
    assert_eq!(run_verb(&ctx, "refresh", Some(&req())).unwrap()["result"], "offline");
    std::fs::remove_dir_all(d).ok();
}

#[test]
fn a_box_without_the_source_and_a_bad_signature_are_refused_with_their_codes() {
    let d = root("nosrc");
    let f = Fake { out: Output::default(), calls: Default::default() };
    let ctx = Ctx::new(Paths { root: d.clone() }, &f);
    assert_eq!(run_verb(&ctx, "refresh", Some(&req())).unwrap_err().code, "no_source");
    assert!(f.calls.borrow().is_empty());
    std::fs::write(d.join("etc/apt/sources.list.d/skyctl.list"), "deb https://apt.skyctl.app stable main\n").unwrap();
    let bad = Fake { out: Output { status: 100, stderr: "W: GPG error: NO_PUBKEY 1234\n".into(), ..Default::default() }, calls: Default::default() };
    let ctx = Ctx::new(Paths { root: d.clone() }, &bad);
    assert_eq!(run_verb(&ctx, "refresh", Some(&req())).unwrap_err().code, "bad_signature");
    std::fs::remove_dir_all(d).ok();
}

#[test]
fn only_known_verbs_run_and_a_request_is_a_closed_schema() {
    let d = root("verbs");
    let f = Fake { out: Output::default(), calls: Default::default() };
    let ctx = Ctx::new(Paths { root: d.clone() }, &f);
    assert_eq!(run_verb(&ctx, "format-disk", Some(&req())).unwrap_err().code, "not_a_verb");
    assert_eq!(run_verb(&ctx, "refresh; rm -rf /", None).unwrap_err().code, "not_a_verb");
    // an unknown key, a wrong verb and a bad id are refused before anything runs
    assert!(serde_json::from_str::<Request>(r#"{"v":1,"verb":"refresh","cmd":"x"}"#).is_err());
    assert!(serde_json::from_str::<Request>(r#"{"v":1,"verb":"install"}"#).unwrap().validate("refresh").is_err());
    assert!(serde_json::from_str::<Request>(r#"{"v":1,"verb":"refresh","id":"a b"}"#).unwrap().validate("refresh").is_err());
    assert!(serde_json::from_str::<Request>(r#"{"v":2,"verb":"refresh"}"#).unwrap().validate("refresh").is_err());
    assert!(f.calls.borrow().is_empty());
    std::fs::remove_dir_all(d).ok();
}

#[test]
fn the_request_file_is_read_once_from_the_account_folder_only() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let d = root("file");
    let paths = Paths { root: d.clone() };
    let run = paths.run_dir();
    std::fs::create_dir_all(&run).unwrap();
    let uid = unsafe { libc::geteuid() };
    // a folder open to others is refused
    std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(request::load(&paths, "refresh", false).unwrap_err().code, "bad_request_dir");
    std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(request::load(&paths, "refresh", false).unwrap().0.is_none());
    std::fs::write(paths.request(), r#"{"v":1,"verb":"refresh"}"#).unwrap();
    let (r, owner) = request::load(&paths, "refresh", false).unwrap();
    assert!(r.is_some() && owner == uid);
    assert!(!paths.request().exists(), "read once");
    // a link is never followed
    std::fs::write(d.join("elsewhere.json"), r#"{"v":1,"verb":"refresh"}"#).unwrap();
    symlink(d.join("elsewhere.json"), paths.request()).unwrap();
    assert_eq!(request::load(&paths, "refresh", false).unwrap_err().code, "bad_request");
    // a request for another verb is refused
    std::fs::write(paths.request(), r#"{"v":1,"verb":"install"}"#).unwrap();
    assert_eq!(request::load(&paths, "refresh", false).unwrap_err().code, "invalid");
    std::fs::remove_dir_all(d).ok();
}
