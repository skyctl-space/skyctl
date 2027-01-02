//! PHD2 parity (docs/project/phd2-parity-plan-2027-01-01.md): what is ported from PHD2 and what reads its files.
//!
//! * [`log`] (stage 1.3) reads PHD2's guide-log text format; it holds no PHD2 code.
//! * [`algo`] (stages 2.1 and 2.2) is the guide algorithms' trait and the Identity, Hysteresis, Resist Switch, Low-pass, Low-pass 2 and ZFilter algorithms.
//! * [`stats`] (stage 2.2) is PHD2's windowed statistics, the running sums Low-pass and Low-pass 2 fit a line to.
//! * [`zfilter_design`] (stage 2.3) derives ZFilter's Bessel and Butterworth filters from their definitions (SkyCtl's own, no PHD2 table).
//! * [`calcheck`] (stage 3) is PHD2's calibration sanity checks (advice, never a refusal), the calibration distance and its step calculator.
//! * [`smartmove`] (stage 4) is the smart default minimum move and PHD2's Guiding Assistant recommendation of it.
//! * [`dither`] (stage 6) is the square-spiral dither, the mount-to-camera transform of a lock move and the four reflections that keep the lock in the frame.
//! * [`subframe`] (stage 7) is the box the guide camera reads around the star (PHD2's `GetBoundingBox`), aligned to the driver's limits, and the
//!   decision of when the whole frame is read instead.
//! * [`output`] (stage 2.1) is the output stage: the camera-to-mount transform, `floor(x + 0.5)`, the cap per axis, the Dec guide
//!   mode and the limit counter.
//!
//! The ported files carry PHD2's notice (BSD-3-Clause, `LICENSE.phd2` at the repository root; SkyCtl is not affiliated with or
//! endorsed by the PHD2 project). They are pure: no clock, no I/O, PHD2's units at the boundary (pixels in, pixels out, integer
//! milliseconds).

pub mod algo;
pub mod calcheck;
pub mod dither;
pub mod log;
pub mod mutant;
pub mod output;
pub mod smartmove;
pub mod stats;
pub mod subframe;
pub mod zfilter_design;
