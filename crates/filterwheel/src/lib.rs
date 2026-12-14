//! Filter wheel drivers. Add a new wheel by implementing `FilterWheelDriver` / `FilterWheel` from `rustflare-core` and registering it in
//! [`drivers`]. The QHY CFW3 in USB mode (`qhycfw3`) is a serial device and needs no SDK. The Player One wheel (`playerone`) loads libPlayerOnePW. The ToupTek EFW lives in the camera crate's `toupcam` module, as it is driven through the same vendor library.

#[cfg(feature = "efw")]
pub mod efw;
#[cfg(feature = "playerone-wheel")]
pub mod playerone;
pub mod qhycfw3;
pub mod simulator;

use rustflare_core::FilterWheelDriver;

/// All drivers compiled into this build.
pub fn drivers() -> Vec<Box<dyn FilterWheelDriver>> {
    let mut v: Vec<Box<dyn FilterWheelDriver>> = Vec::new();
    #[cfg(feature = "toupcam")]
    v.push(Box::new(rustflare_camera::toupcam::ToupWheelDriver));
    #[cfg(feature = "qhy")]
    v.push(Box::new(rustflare_camera::qhy::QhyWheelDriver));
    #[cfg(feature = "efw")]
    v.push(Box::new(efw::EfwDriver));
    #[cfg(feature = "playerone-wheel")]
    v.push(Box::new(playerone::PlayerOneWheelDriver));
    v.push(Box::new(qhycfw3::QhyCfw3Driver));
    v.push(Box::new(simulator::SimulatorDriver));
    v
}
