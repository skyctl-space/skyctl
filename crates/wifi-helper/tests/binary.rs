//! The built program itself: it takes one argument, a verb of its own, and nothing else; and it will not run as anybody but root.
#![cfg(unix)] // as the helper is: Windows manages the network there

use std::process::Command;

fn run(args: &[&str]) -> (i32, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_skyctl-wifi-helper")).args(args).env_clear().output().unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stderr).into_owned())
}

#[test]
fn anything_but_one_verb_is_refused_with_64() {
    for args in [vec![], vec!["apply", "extra"], vec!["format"], vec![""], vec!["Apply"], vec!["apply;id"], vec!["../apply"], vec!["-h"], vec!["--help"], vec!["revert", "apply"]] {
        let (code, err) = run(&args);
        assert_eq!(code, 64, "{args:?}");
        assert!(!err.is_empty(), "a refusal says one line");
    }
}

#[test]
fn a_verb_asks_for_root() {
    if unsafe { libc::geteuid() } == 0 {
        return; // (a container that runs the tests as root: the check cannot be shown)
    }
    for v in ["status", "apply", "confirm", "revert", "hotspot-on", "boot", "start", "revert-timer", "hotspot-expire"] {
        assert_eq!(run(&[v]).0, 77, "{v}");
    }
}
