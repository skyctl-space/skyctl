//! Rotator drivers (camera angle adjusters, field rotators). Add a new one by implementing `RotatorDriver` / `Rotator` from `skyctl-core` and
//! registering it in [`drivers`].

#[cfg(feature = "caa")]
pub mod caa;
pub mod simulator;

use skyctl_core::RotatorDriver;

/// All drivers compiled into this build.
pub fn drivers() -> Vec<Box<dyn RotatorDriver>> {
    let mut v: Vec<Box<dyn RotatorDriver>> = Vec::new();
    #[cfg(feature = "caa")]
    v.push(Box::new(caa::CaaDriver));
    v.push(Box::new(simulator::SimulatorDriver));
    v
}
