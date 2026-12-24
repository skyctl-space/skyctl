//! Lucky-imaging stacker for SkyCtl recordings. See `docs/project/proposal-onboard-stacking.md`.

pub mod align;
pub mod calib;
pub mod colour;
pub mod disc;
pub mod fft2;
pub mod fits;
pub mod image;
pub mod live;
pub mod master;
pub mod measure;
pub mod multipoint;
pub mod output;
pub mod priority;
pub mod quilt;
pub mod ser;
#[cfg(windows)]
mod winfile;
pub mod seeing;
#[cfg_attr(windows, path = "serve_windows.rs")]
pub mod serve;
pub mod session;
pub mod simd;
pub mod source;
pub mod stack;
pub mod telemetry;
pub mod watch;
