//! Windows stand-in for `stackbridge.rs`: there is no link to a stacker yet (stage 0 of
//! docs/project/windows-support-proposal-2026-12-24.md), so it never connects and the recorder works as it does without a stacker.

use serde_json::Value;
use skyctl_ring::RingHandle;
use std::path::Path;

#[allow(dead_code)] // never made here; the engine matches on them
pub enum Event {
    Connected,
    Disconnected,
    /// A `done` message from the stacker.
    Done(Value),
}

#[derive(Clone)]
pub struct Bridge;

impl Bridge {
    pub fn start(_path: &Path) -> Bridge { Bridge }
    pub fn connected(&self) -> bool { false }
    pub fn send_ring(&self, _ring_no: u64, _handle: &RingHandle) -> bool { false }
    pub fn release_ring(&self, _ring_no: u64) -> bool { false }
    pub fn pid(&self) -> Option<u32> { None }
    pub fn send_yield(&self, _percent: u32) -> bool { false }
    pub fn send_burst(&self, _msg: &Value) -> bool { false }
    pub fn drain(&self) -> Vec<Event> { Vec::new() }
}
