//! Windows stand-in for `map.rs`: there is no ring yet (stage 0 of docs/project/windows-support-proposal-2026-12-24.md). Creating or opening
//! one says so, and nothing else happens. Stage 1 replaces this with a pagefile-backed section.

use crate::{RingHandle, RingHandleRef};

/// Never constructed: both constructors fail.
pub enum Mapping {}

fn unsupported() -> std::io::Error { std::io::Error::new(std::io::ErrorKind::Unsupported, "the shared frame ring is not available on Windows yet") }

impl Mapping {
    pub fn ptr(&self) -> *mut u8 { match *self {} }
    pub fn len(&self) -> usize { match *self {} }
    pub fn create(_len: usize) -> std::io::Result<(RingHandle, Mapping)> { Err(unsupported()) }
    pub fn from_fd(_handle: RingHandleRef<'_>) -> std::io::Result<Mapping> { Err(unsupported()) }
}
