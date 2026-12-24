//! Windows stand-in for `serve.rs`: there is no frame ring or link to the recorder yet (stage 0 of
//! docs/project/windows-support-proposal-2026-12-24.md). The stacker still stacks recordings from the disk.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

/// Only one stack runs at a time.
pub static WORK: Mutex<()> = Mutex::new(());
/// The recorder is connected: never here.
pub static CONNECTED: AtomicBool = AtomicBool::new(false);

pub fn socket_path(state_dir: &Path) -> PathBuf { state_dir.join("stack.sock") }

/// Says once that stacking from memory is not available, and returns.
pub fn run(_state_dir: &Path, log: &(dyn Fn(&str) + Sync)) {
    log("stacking from memory is not available on Windows yet");
}
