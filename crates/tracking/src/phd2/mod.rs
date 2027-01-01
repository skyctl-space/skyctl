//! PHD2 parity (docs/project/phd2-parity-plan-2027-01-01.md): what is ported from PHD2 and what reads its files.
//!
//! * [`log`] (stage 1.3) reads PHD2's guide-log text format; it holds no PHD2 code.
//! * [`algo`] (stage 2.1) is the guide algorithms' trait and the Identity, Hysteresis and Resist Switch algorithms.
//! * [`output`] (stage 2.1) is the output stage: the camera-to-mount transform, `floor(x + 0.5)`, the cap per axis, the Dec guide
//!   mode and the limit counter.
//!
//! The ported files carry PHD2's notice (BSD-3-Clause, `LICENSE.phd2` at the repository root; SkyCtl is not affiliated with or
//! endorsed by the PHD2 project). They are pure: no clock, no I/O, PHD2's units at the boundary (pixels in, pixels out, integer
//! milliseconds).

pub mod algo;
pub mod log;
pub mod output;
pub mod mutant;
