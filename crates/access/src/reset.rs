//! A lost password is reset by someone at the box (ADR 0066).
//!
//! * `sudo skyctl-server --reset-password` calls [`issue_code`]: it writes `reset-code.json` (the SHA-256 of a code and its expiry, 0600, then
//!   handed to the service user) and the command prints the code. [`redeem_code`] (from `PUT /api/auth/password {reset_code}`) accepts it once,
//!   within 15 minutes.
//! * On a Pi an empty file `skyctl-reset` on the boot partition is handled by a root unit before the service starts: [`take_boot_file`] moves it
//!   away (so a failure never loops) and `Store::reset_dir` clears the password, the sessions and the tokens.
//!
//! Neither path touches recordings, settings, the box's name or id, or Tailscale's own connection (no `tailscale down`).

use crate::store::write_private;
use crate::{ct_eq, sha_hex};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const FILE: &str = "reset-code.json";
pub const LIFETIME_S: i64 = 15 * 60;
/// Letters and digits that cannot be mistaken for each other when read aloud or typed.
const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

#[derive(Serialize, Deserialize)]
struct CodeFile {
    hash: String,
    expires: i64,
}

fn path(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

/// The text a person types: upper case, no dashes and no spaces.
pub fn normalise(code: &str) -> String {
    code.chars().filter(|c| !c.is_whitespace() && *c != '-').collect::<String>().to_ascii_uppercase()
}

/// Makes a code valid for 15 minutes, writes its hash and returns the code as it is printed (`ABCD-EFGH-JKMN`: 60 bits).
pub fn issue_code(dir: &Path, now: i64) -> std::io::Result<String> {
    let bytes = crate::random_bytes::<12>();
    let raw: String = bytes.iter().map(|b| ALPHABET[(*b & 31) as usize] as char).collect();
    let code = format!("{}-{}-{}", &raw[0..4], &raw[4..8], &raw[8..12]);
    let f = CodeFile { hash: sha_hex(&raw), expires: now + LIFETIME_S };
    std::fs::create_dir_all(dir)?;
    write_private(&path(dir), serde_json::to_string(&f)?.as_bytes())?;
    Ok(code)
}

/// Is there a code waiting (not expired)? The page shows "I have a code" either way; this is for the audit and tests.
pub fn code_waiting(dir: &Path, now: i64) -> bool {
    read(dir).is_some_and(|f| f.expires > now)
}

fn read(dir: &Path) -> Option<CodeFile> {
    serde_json::from_str(&std::fs::read_to_string(path(dir)).ok()?).ok()
}

/// Is this the code that is waiting (valid, not expired)? Uses nothing up: [`redeem_code`] does that, after the new password is safely saved.
pub fn check_code(dir: &Path, typed: &str, now: i64) -> bool {
    let Some(f) = read(dir) else { return false };
    f.expires > now && ct_eq(f.hash.as_bytes(), sha_hex(&normalise(typed)).as_bytes())
}

/// Accepts the code once: true, and the code is gone. An expired code is removed whatever was typed.
pub fn redeem_code(dir: &Path, typed: &str, now: i64) -> bool {
    let Some(f) = read(dir) else { return false };
    if f.expires <= now {
        let _ = std::fs::remove_file(path(dir));
        return false;
    }
    if ct_eq(f.hash.as_bytes(), sha_hex(&normalise(typed)).as_bytes()) {
        let _ = std::fs::remove_file(path(dir));
        true
    } else {
        false
    }
}

/// Hands a file (or folder) to whoever owns `reference` (the state folder: the service's account, which `skyctl-user` may change), because
/// the reset commands run as root and the service must still read what they wrote. Quietly nothing when this is not root.
#[cfg(unix)]
pub fn give_like(path: &Path, reference: &Path) {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    let (Ok(m), Ok(p)) = (std::fs::metadata(reference), CString::new(path.as_os_str().as_bytes())) else { return };
    // SAFETY: chown gets a valid C string and plain numbers.
    unsafe {
        let _ = libc::chown(p.as_ptr(), m.uid(), m.gid());
    }
}

#[cfg(not(unix))]
pub fn give_like(_path: &Path, _reference: &Path) {}

/// [`give_like`] for a folder and everything in it.
pub fn give_tree_like(dir: &Path, reference: &Path) {
    give_like(dir, reference);
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            give_tree_like(&p, reference);
        } else {
            give_like(&p, reference);
        }
    }
}

/// The boot-file reset's first step: moves the file away (to `<name>.done` in the same folder) so that whatever happens next, it does not
/// run again. False when there is no such file.
pub fn take_boot_file(file: &Path) -> std::io::Result<bool> {
    if !file.exists() {
        return Ok(false);
    }
    let done = file.with_file_name(format!("{}.done", file.file_name().and_then(|n| n.to_str()).unwrap_or("skyctl-reset")));
    let _ = std::fs::remove_file(&done);
    match std::fs::rename(file, &done) {
        Ok(()) => Ok(true),
        Err(_) => {
            // a partition that refuses a rename: delete it
            std::fs::remove_file(file)?;
            Ok(true)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("skyctl-reset-{name}-{}-{}", std::process::id(), crate::new_id("")));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_code_works_once_within_fifteen_minutes() {
        let d = tmp("once");
        let code = issue_code(&d, 1000).unwrap();
        assert_eq!(code.len(), 14);
        assert!(code_waiting(&d, 1001));
        assert!(!redeem_code(&d, "AAAA-BBBB-CCCC", 1001), "a wrong code");
        assert!(redeem_code(&d, &code, 1001 + 60));
        assert!(!redeem_code(&d, &code, 1001 + 61), "it was used");
        assert!(!code_waiting(&d, 1002));
    }

    #[test]
    fn the_typed_form_may_be_lower_case_without_dashes() {
        let d = tmp("form");
        let code = issue_code(&d, 0).unwrap();
        assert!(redeem_code(&d, &code.replace('-', " ").to_lowercase(), 5));
    }

    #[test]
    fn a_code_ends_at_fifteen_minutes() {
        let d = tmp("expiry");
        let code = issue_code(&d, 0).unwrap();
        assert!(!redeem_code(&d, &code, LIFETIME_S));
        assert!(!path(&d).exists(), "the expired code is removed");
        let code = issue_code(&d, 0).unwrap();
        assert!(redeem_code(&d, &code, LIFETIME_S - 1));
    }

    #[test]
    fn a_new_code_replaces_the_old_one() {
        let d = tmp("replace");
        let a = issue_code(&d, 0).unwrap();
        let b = issue_code(&d, 0).unwrap();
        assert!(!redeem_code(&d, &a, 1));
        assert!(redeem_code(&d, &b, 1));
    }

    #[test]
    fn the_file_holds_only_a_hash_and_is_private() {
        let d = tmp("private");
        let code = issue_code(&d, 0).unwrap();
        let text = std::fs::read_to_string(path(&d)).unwrap();
        assert!(!text.contains(&code) && !text.contains(&normalise(&code)));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(path(&d)).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }

    #[test]
    fn the_boot_file_is_moved_away_first_and_only_once() {
        let d = tmp("boot");
        let f = d.join("skyctl-reset");
        assert!(!take_boot_file(&f).unwrap());
        std::fs::write(&f, "").unwrap();
        assert!(take_boot_file(&f).unwrap());
        assert!(!f.exists());
        assert!(d.join("skyctl-reset.done").exists());
        assert!(!take_boot_file(&f).unwrap(), "a second start does not reset again");
    }
}
