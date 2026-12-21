//! Reading the request and writing the answer (ADR 0081, decision 3). The request is one file in a tmpfs folder that belongs to the service
//! account: opened without following a link, a regular file with one name, owned by that account, at most 8 KiB, read once and deleted.

use crate::error::{HelperError, Result};
use crate::model::{Request, MAX_REQUEST_BYTES};
use crate::sys::{write_atomic, Paths};
use std::io::Read;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;

/// The uid that owns the request folder: created by `systemd-tmpfiles` for the account the app runs as, so only root could have chosen it.
/// The folder must be a real folder, closed to everybody else (0700), and (in the real helper) not root's.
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
        Err(_) => return Err(HelperError::new("bad_request", "the request file cannot be opened (a link, or no access)")),
    };
    let md = f.metadata()?;
    // the file is removed whatever happens next: a refused request is not tried again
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

/// The request of this run, parsed (not yet validated against the verb). The text is dropped as soon as it is parsed.
pub fn load(paths: &Paths, forbid_root: bool) -> Result<(Option<Request>, u32)> {
    let uid = run_dir_owner(paths, forbid_root)?;
    let Some(text) = read_request_file(&paths.request(), uid)? else { return Ok((None, uid)) };
    let req: Request = serde_json::from_str(&text).map_err(|e| HelperError::new("bad_request", format!("the request does not match the schema: {}", schema_hint(&e))))?;
    Ok((Some(req), uid))
}

/// serde's message names the field or the unknown key, never the value of a string.
fn schema_hint(e: &serde_json::Error) -> String {
    let m = e.to_string();
    // "unknown field `x`, expected ..." and "missing field `x`" are safe; a type error can quote a value ("invalid type: string \"...\""): cut it
    if m.contains("invalid type") || m.contains("invalid value") {
        return "a value has the wrong type".into();
    }
    m
}

/// Writes the answer for the app (0600, the service account's), replacing the last one.
pub fn write_answer(paths: &Paths, owner: Option<u32>, value: &serde_json::Value) -> Result<()> {
    let path = paths.answer();
    write_atomic(&path, &value.to_string(), 0o600)?;
    if let Some(uid) = owner {
        let c = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).map_err(|_| HelperError::new("io", "bad path"))?;
        // best effort: a test as a plain user owns the file already
        unsafe { libc::chown(c.as_ptr(), uid, u32::MAX) };
    }
    Ok(())
}
