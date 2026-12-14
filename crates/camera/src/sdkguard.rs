//! Run calls into a vendor SDK so that a panic inside a wrapper crate becomes an error. Used by the Player One driver; always compiled so
//! that it is tested on every build.

#![cfg_attr(not(feature = "playerone"), allow(dead_code))]

use skyctl_core::{Error, Result};

/// The text of a panic payload (`&str` or `String`; anything else gets a fixed text).
fn panic_text(p: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = p.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = p.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic".to_string()
    }
}

/// Run a call into the SDK so that a panic inside the `playerone-sdk` crate becomes an error. The crate panics (`safe_error`) on any
/// non-OK return of a function it assumes cannot fail, e.g. "camera is not opened" after the camera dropped off the bus; uncaught that
/// ended the engine thread and the whole app. As an error it takes the engine's ordinary camera-drop path (stop, notice, reconnect).
/// This needs `panic = "unwind"` (the default; the release profile in Cargo.toml must not set `abort`). The default panic hook still
/// prints the message once to stderr (with its location), which is useful in the journal, so no hook is installed.
pub(crate) fn guard<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(r) => r,
        Err(p) => Err(Error::Camera(format!("Player One SDK: {}", panic_text(p.as_ref())))),
    }
}

/// The same for a call that has no error to return: a panic gives `None`.
pub(crate) fn guard_opt<T>(f: impl FnOnce() -> Option<T>) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_in_the_sdk_becomes_an_error() {
        let r: Result<u32> = guard(|| panic!("unexpected POA error: camera is not opened"));
        let msg = r.unwrap_err().to_string();
        assert!(msg.contains("Player One SDK: unexpected POA error: camera is not opened"), "{msg}");
        // a formatted (String) payload too
        let n = 3;
        let r: Result<()> = guard(|| panic!("bad {n}"));
        assert!(r.unwrap_err().to_string().contains("Player One SDK: bad 3"));
    }

    #[test]
    fn ok_and_errors_pass_through() {
        assert_eq!(guard(|| Ok(7)).unwrap(), 7);
        let r: Result<()> = guard(|| Err(Error::Timeout));
        assert!(matches!(r, Err(Error::Timeout)));
        assert_eq!(guard_opt(|| Some(1)), Some(1));
        assert_eq!(guard_opt::<u8>(|| panic!("x")), None);
    }
}
