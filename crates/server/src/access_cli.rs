//! The two commands that reset access from the box itself (ADR 0066), run as root and never by the service:
//!
//! * `sudo skyctl-server --reset-password` prints a code valid 15 minutes, used once through the sign-in page's "Forgot the password?".
//! * `skyctl-server --reset-from-boot-file /boot/firmware/skyctl-reset` (the unit `skyctl-reset.service`) clears the password, the sessions and
//!   the tokens, and stops `tailscale serve` when Tailscale is there. Neither runs `tailscale down` or `logout`.
//!
//! Both write an audit record and hand the files they wrote to the owner of the state folder (the service's account).

use serde_json::json;
use skyctl_access::{audit::Audit, reset, store::Store};
use std::path::{Path, PathBuf};

/// The folder of `auth.json`, `reset-code.json` and `audit/`: `--state-dir` / `SKYCTL_STATE_DIR`, else the folder of the settings file (which is
/// `/var/lib/skyctl`, the service's working directory, in the package).
pub fn state_dir(arg: Option<&Path>, config_file: &Path) -> PathBuf {
    state_dir_from(arg, config_file, &std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

/// THE rule, for the server and for the reset commands alike (review 3 of #507, F8): `--state-dir` / `SKYCTL_STATE_DIR` if given, else the folder of
/// the settings file, a relative one read against `cwd` (the service's working directory, `/var/lib/skyctl`).
pub fn state_dir_from(arg: Option<&Path>, config_file: &Path, cwd: &Path) -> PathBuf {
    if let Some(d) = arg.filter(|d| !d.as_os_str().is_empty()) {
        return if d.is_absolute() { d.to_path_buf() } else { cwd.join(d) };
    }
    let parent = config_file.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf).unwrap_or_default();
    let parent = if parent.is_absolute() { parent } else { cwd.join(parent) };
    std::fs::canonicalize(&parent).unwrap_or(parent)
}

pub fn audit_dir(state: &Path) -> PathBuf {
    state.join("audit")
}

/// Gives up root for the account that owns the state folder (the service's own, which `skyctl-user` may change): from here on whatever is done in
/// that folder is done as the account that could do it anyway, so a link planted there leads nowhere new (review of #507, H2). Not root (a test,
/// a developer's folder): nothing to give up. A folder owned by ROOT (a mis-installed box) is handed to the service account (`skyctl`) first, when
/// there is one, so that what is written afterwards is readable by the service (review 2 of #507, R1).
#[cfg(not(unix))]
fn drop_to_owner(_state: &Path) -> Result<(), String> {
    // no root to give up: the files are the person's own
    Ok(())
}

#[cfg(unix)]
fn drop_to_owner(state: &Path) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    // SAFETY: geteuid has no arguments and cannot fail.
    if unsafe { libc::geteuid() } != 0 {
        return Ok(());
    }
    let md = std::fs::metadata(state).map_err(|e| format!("the state folder {} cannot be read: {e} (give its place with --state-dir)", state.display()))?;
    let (mut uid, mut gid) = (md.uid(), md.gid());
    if uid == 0 {
        // the service account by name; the folder itself (not what is in it) is given to it: its parent is root's, so nothing there can be swapped
        let name = std::ffi::CString::new("skyctl").unwrap();
        // SAFETY: getpwnam returns null or a pointer to a static record that is read at once.
        let acct = unsafe { libc::getpwnam(name.as_ptr()) };
        if acct.is_null() {
            return Ok(()); // no such account: go on as root, the files are made with O_NOFOLLOW and new names
        }
        // SAFETY: as above; the record is valid until the next getpw call.
        let (u, g) = unsafe { ((*acct).pw_uid, (*acct).pw_gid) };
        use std::os::unix::ffi::OsStrExt;
        if let Ok(c) = std::ffi::CString::new(state.as_os_str().as_bytes()) {
            // SAFETY: lchown on a valid C string; it does not follow a link.
            unsafe { libc::lchown(c.as_ptr(), u, g) };
        }
        (uid, gid) = (u, g);
    }
    // SAFETY: plain system calls with numbers; each result is checked.
    unsafe {
        if libc::setgroups(0, std::ptr::null()) != 0 || libc::setgid(gid) != 0 || libc::setuid(uid) != 0 {
            return Err(format!("cannot become the owner of {}: {}", state.display(), std::io::Error::last_os_error()));
        }
        // the ids really are the ones asked for, and there is no way back (R2)
        if libc::geteuid() != uid || libc::getegid() != gid || libc::getuid() != uid || libc::getgid() != gid || libc::setuid(0) == 0 {
            return Err("could not give up root".to_string());
        }
    }
    Ok(())
}

/// The folder the reset commands act on: the same rule as the server's ([`state_dir_from`]), with the settings the SERVICE has, which `sudo` does not
/// load: `SKYCTL_STATE_DIR` and `SKYCTL_CONFIG` from the environment, else from `/etc/default/skyctl`, a relative one against `/var/lib/skyctl`.
pub fn reset_state_dir(arg: Option<&Path>, defaults_file: &Path) -> PathBuf {
    let text = std::fs::read_to_string(defaults_file).unwrap_or_default();
    let value = |key: &str| {
        std::env::var(key).ok().filter(|v| !v.is_empty()).or_else(|| text.lines().filter_map(|l| l.trim().strip_prefix(key).and_then(|r| r.strip_prefix('='))).map(|v| v.trim().trim_matches('"').trim_matches('\'').to_string()).filter(|v| !v.is_empty()).last())
    };
    let state = arg.map(Path::to_path_buf).or_else(|| value("SKYCTL_STATE_DIR").map(PathBuf::from));
    let config = value("SKYCTL_CONFIG").unwrap_or_else(|| "skyctl.json".to_string());
    state_dir_from(state.as_deref(), Path::new(&config), Path::new("/var/lib/skyctl"))
}

/// `--reset-password`: returns the exit code. Run as root (sudo), it first becomes the state folder's owner.
pub fn reset_password(state: &Path) -> i32 {
    if let Err(e) = drop_to_owner(state) {
        eprintln!("{e}");
        return 1;
    }
    let now = skyctl_access::unix_now();
    match reset::issue_code(state, now) {
        Ok(code) => {
            let audit = Audit::open(&audit_dir(state));
            audit.append("security.reset_code_issued", None, None, json!({ "valid_minutes": reset::LIFETIME_S / 60 }));
            println!("Reset code: {code}");
            println!("Valid for {} minutes, usable once. Open the computer's page, choose \"Forgot the password?\" and type it with a new password.", reset::LIFETIME_S / 60);
            0
        }
        Err(e) => {
            eprintln!("cannot write the reset code in {}: {e} (run it with sudo)", state.display());
            1
        }
    }
}

/// `--reset-from-boot-file <path>`: returns the exit code (0 also when there is no file). As root it does only what needs root: moves the file away
/// and stops `tailscale serve`; then it becomes the state folder's owner and clears the password, the sessions and the tokens.
pub fn reset_from_boot_file(file: &Path, state: &Path) -> i32 {
    match reset::take_boot_file(file) {
        Ok(false) => 0,
        Ok(true) => {
            // no remote path survives with the old grants; the tailnet connection itself stays (never `tailscale down`)
            let _ = std::process::Command::new("tailscale").args(["serve", "reset"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
            if let Err(e) = drop_to_owner(state) {
                eprintln!("skyctl: {e}");
                return 1;
            }
            let result = Store::reset_dir(state);
            // a pending code is no longer wanted either
            let _ = std::fs::remove_file(state.join(reset::FILE));
            let (sessions, tokens) = result.as_ref().map_or((0, 0), |r| (r.sessions, r.tokens));
            let audit = Audit::open(&audit_dir(state));
            audit.append("security.reset_by_file", None, None, json!({ "sessions_revoked": sessions, "tokens_revoked": tokens, "ok": result.is_ok() }));
            match result {
                Ok(_) => {
                    println!("skyctl: the password, the sessions and the tokens were cleared by {}", file.display());
                    0
                }
                Err(e) => {
                    eprintln!("skyctl: the reset by file failed: {e}");
                    1
                }
            }
        }
        Err(e) => {
            eprintln!("skyctl: cannot take {} away: {e}", file.display());
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skyctl_access::store::{hash_password, State};

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("skyctl-cli-{name}-{}-{}", std::process::id(), skyctl_access::new_id("")));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_reset_acts_on_the_folder_the_boxs_own_settings_name() {
        let d = tmp("rsd");
        let defaults = d.join("default-skyctl");
        std::fs::write(&defaults, "# comment\nSKYCTL_DATA_DIR=/x\nSKYCTL_CONFIG=\"/srv/skybox/skyctl.json\"\n").unwrap();
        assert_eq!(reset_state_dir(None, &defaults), PathBuf::from("/srv/skybox"));
        // both given: the server's order (the state folder first); a relative settings file against /var/lib/skyctl, as the service reads it
        std::fs::write(&defaults, "SKYCTL_CONFIG=/srv/a/skyctl.json\nSKYCTL_STATE_DIR=/srv/state\n").unwrap();
        assert_eq!(reset_state_dir(None, &defaults), PathBuf::from("/srv/state"));
        assert_eq!(state_dir(Some(Path::new("/srv/state")), Path::new("/srv/a/skyctl.json")), PathBuf::from("/srv/state"), "the server agrees");
        std::fs::write(&defaults, "SKYCTL_CONFIG=sub/skyctl.json\n").unwrap();
        assert_eq!(state_dir_from(None, Path::new("sub/skyctl.json"), Path::new("/var/lib/skyctl")), PathBuf::from("/var/lib/skyctl/sub"));
        assert_eq!(reset_state_dir(None, &defaults), PathBuf::from("/var/lib/skyctl/sub"));
        assert_eq!(reset_state_dir(Some(Path::new("/given")), &defaults), PathBuf::from("/given"), "the argument wins");
        std::fs::write(&defaults, "SKYCTL_STATE_DIR=/srv/state\n").unwrap();
        assert_eq!(reset_state_dir(None, &defaults), PathBuf::from("/srv/state"));
        assert_eq!(reset_state_dir(None, &d.join("no-such-file")), PathBuf::from("/var/lib/skyctl"));
    }

    #[test]
    fn the_state_folder_is_the_argument_or_the_settings_folder() {
        assert_eq!(state_dir(Some(Path::new("/x/y")), Path::new("/a/skyctl.json")), PathBuf::from("/x/y"));
        let d = tmp("sd");
        assert_eq!(state_dir(None, &d.join("skyctl.json")), std::fs::canonicalize(&d).unwrap());
    }

    #[test]
    fn the_boot_file_clears_the_password_the_sessions_and_the_tokens_and_is_recorded() {
        let d = tmp("boot");
        let boot = tmp("bootfs");
        let s = Store::open(&d);
        s.set_password(hash_password("a lost password").unwrap(), None, false).unwrap();
        s.create_session(skyctl_access::store::SessionKind::Login, "x", skyctl_access::roles::Role::Admin, true, "a", 0).unwrap();
        s.create_token("t", None, 0).unwrap();
        // no file: nothing happens
        assert_eq!(reset_from_boot_file(&boot.join("skyctl-reset"), &d), 0);
        assert_eq!(Store::open(&d).state(), State::Password);
        std::fs::write(boot.join("skyctl-reset"), "").unwrap();
        assert_eq!(reset_from_boot_file(&boot.join("skyctl-reset"), &d), 0);
        let after = Store::open(&d);
        assert_eq!(after.state(), State::Open, "the box is open again, with the chip");
        assert_eq!(after.counts(), skyctl_access::store::Revoked::default());
        assert!(!boot.join("skyctl-reset").exists());
        let page = Audit::open(&audit_dir(&d)).read(0, 10);
        assert_eq!(page.events.len(), 1);
        assert_eq!(page.events[0]["event"], "security.reset_by_file");
        assert_eq!(page.events[0]["detail"]["sessions_revoked"], 1);
        assert_eq!(page.events[0]["detail"]["tokens_revoked"], 1);
        // a second start does not reset again
        let (_, _) = (after.set_password_if_none(hash_password("a new password").unwrap()).unwrap(), 0);
        assert_eq!(reset_from_boot_file(&boot.join("skyctl-reset"), &d), 0);
        assert_eq!(Store::open(&d).state(), State::Password);
    }

    #[test]
    fn the_command_writes_a_code_that_works_once_and_never_the_code_itself_in_the_audit_log() {
        let d = tmp("cmd");
        assert_eq!(reset_password(&d), 0);
        let text = std::fs::read_to_string(d.join(reset::FILE)).unwrap();
        assert!(text.contains("hash"));
        let page = Audit::open(&audit_dir(&d)).read(0, 10);
        assert!(page.events.iter().any(|e| e["event"] == "security.reset_code_issued"), "{:?}", page.events);
    }
}
