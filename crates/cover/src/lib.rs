//! Flat cover drivers (a motorised cap over the telescope, with or without a flat light). Add one by implementing `FlatCoverDriver` /
//! `FlatCover` from `skyctl-core` and registering it in [`drivers`].

pub mod gemini;
pub mod simulator;

use skyctl_core::FlatCoverDriver;

/// All drivers compiled into this build.
pub fn drivers() -> Vec<Box<dyn FlatCoverDriver>> {
    vec![Box::new(gemini::GeminiCoverDriver), Box::new(simulator::SimulatorDriver)]
}
