//! Focuser drivers. Add a new focuser by implementing `FocuserDriver` / `Focuser` from `rustflare-core` and registering it in [`drivers`].

pub mod gemini;
pub mod qfocuser;
pub mod simulator;
#[cfg(feature = "eaf")]
pub mod eaf;

use rustflare_core::FocuserDriver;

/// All drivers compiled into this build.
pub fn drivers() -> Vec<Box<dyn FocuserDriver>> {
    let mut v: Vec<Box<dyn FocuserDriver>> = Vec::new();
    #[cfg(feature = "eaf")]
    v.push(Box::new(eaf::EafDriver));
    v.push(Box::new(gemini::GeminiDriver));
    v.push(Box::new(qfocuser::QFocuserDriver));
    v.push(Box::new(simulator::SimulatorDriver));
    v
}
