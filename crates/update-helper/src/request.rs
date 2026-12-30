//! Reading the request and writing the answer (ADR 0098, decision 4; the same rules as the Wi-Fi helper, ADR 0081 decision 3): one file in a tmpfs folder that
//! belongs to the service account, opened without following a link, a regular file with one name, owned by that account, at most 8 KiB, read once, deleted.

use crate::error::{HelperError, Result};
use crate::model::{Request, MAX_REQUEST_BYTES};
use crate::sys::{write_atomic_owned, Paths};
use std::io::Read;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;

/// The uid that owns the request folder: made by systemd (`RuntimeDirectory=` of skyctl.service) for the account the app runs as, so only root could have
/// chosen it. A real folder, closed to everybody else (0700), and in the real helper not root's.
pub fn run_dir_owner(paths: &Paths, forbid_root: bool) -> Result<u32> {
    let dir = paths.run_dir();
    let md = std::fs::symlink_metadata(&dir).map_err(|_| HelperError::new("no_request_dir", "the request folder does not exist"))?;
    if !md.is_dir() {
        return Err(HelperError::new("bad_request_dir", "the request folder is not a folder"));
    }
    if md.mode() & 0o077 != 0 {
        return Err(HelperError::new("bad_request_dir", "the request folder is open to other accounts"));
    }
    if forbid_root && md.uid() == 0 {
        return Err(HelperError::new("bad_request_dir", "the request folder belongs to root, not to the service account"));
    }
    Ok(md.uid())
}

/// Reads and deletes the request file. `Ok(None)` when there is none.
pub fn read_request_file(path: &Path, expected_uid: u32) -> Result<Option<String>> {
    let f = match std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => {
            // a link or a file we cannot read: unlinking never follows a link, so what is in the way is gone for the next request
            let _ = std::fs::remove_file(path);
            return Err(HelperError::new("bad_request", "the request file cannot be opened (a link, or no access)"));
        }
    };
    let md = f.metadata()?;
    // removed whatever happens next: a refused request is not tried again
    let result = (|| {
        if !md.is_file() {
            return Err(HelperError::new("bad_request", "the request is not a plain file"));
        }
        if md.uid() != expected_uid {
            return Err(HelperError::new("bad_request", "the request file belongs to another account"));
        }
        if md.nlink() != 1 {
            return Err(HelperError::new("bad_request", "the request file has more than one name"));
        }
        if md.len() > MAX_REQUEST_BYTES {
            return Err(HelperError::new("bad_request", "the request is too large"));
        }
        let mut s = String::new();
        f.take(MAX_REQUEST_BYTES + 1).read_to_string(&mut s).map_err(|_| HelperError::new("bad_request", "the request is not text"))?;
        if s.len() as u64 > MAX_REQUEST_BYTES {
            return Err(HelperError::new("bad_request", "the request is too large"));
        }
        Ok(s)
    })();
    let _ = std::fs::remove_file(path);
    result.map(Some)
}

/// The request of this run, parsed and checked against the verb.
pub fn load(paths: &Paths, verb: &str, forbid_root: bool) -> Result<(Option<Request>, u32)> {
    let uid = run_dir_owner(paths, forbid_root)?;
    let Some(text) = read_request_file(&paths.request(), uid)? else { return Ok((None, uid)) };
    let req: Request = serde_json::from_str(&text).map_err(|e| HelperError::new("bad_request", format!("the request does not match the schema: {}", schema_hint(&e))))?;
    req.validate(verb)?;
    Ok((Some(req), uid))
}

/// serde's message names the field or the unknown key, never the value of a string.
fn schema_hint(e: &serde_json::Error) -> String {
    let m = e.to_string();
    if m.contains("invalid type") || m.contains("invalid value") {
        return "a value has the wrong type".into();
    }
    m
}

/// Writes the answer for the app (0600, the service account's), replacing the last one.
pub fn write_answer(paths: &Paths, owner: Option<u32>, value: &serde_json::Value) -> Result<()> {
    write_atomic_owned(&paths.answer(), &value.to_string(), 0o600, owner)?;
    Ok(())
}
