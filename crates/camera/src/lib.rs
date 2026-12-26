//! Camera drivers. Add a new camera by implementing `CameraDriver` / `Camera`
//! from `skyctl-core` and registering it in [`drivers`].

pub mod simulator;
mod sdkguard;
pub mod stamped;
#[cfg(all(feature = "playerone", not(any(windows, target_os = "macos"))))]
pub mod playerone;
// Windows and macOS load Player One's library at run time (ADR 0094). Test builds elsewhere compile that path too (with `asi`, for libloading:
// the `playerone` feature links the maker's library, which a developer's computer may not be able to run), to test it against a fake library.
#[cfg(all(feature = "playerone", any(windows, target_os = "macos")))]
#[path = "playerone_dll.rs"]
pub mod playerone;
#[cfg(all(test, feature = "asi", not(windows), not(all(target_os = "macos", feature = "playerone"))))]
#[allow(dead_code)] // only its tests run here
mod playerone_dll;
#[cfg(feature = "asi")]
pub mod asi;
#[cfg(feature = "toupcam")]
pub mod toupcam;
#[cfg(feature = "qhy")]
pub mod qhy;
#[cfg(feature = "svbony")]
pub mod svbony;

use skyctl_core::{sim::SimSky, CameraDriver};

/// What to call a camera on the screen and in the logs: its model. The serial number stays out of the screen, the folder names and the logs; only when
/// two cameras of the same model are plugged in, the last four characters of the serial tell them apart ("Apollo-M MINI (...1109)").
pub fn display_name(model: &str, serial: &str, same_model: usize) -> String {
    let model = model.trim();
    if same_model < 2 { return model.to_string(); }
    let tail: String = serial.trim().chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
    if tail.is_empty() { model.to_string() } else { format!("{model} (...{tail})") }
}

#[cfg(test)]
mod name_tests {
    use super::display_name;

    #[test]
    fn a_camera_is_called_by_its_model_and_the_serial_only_tells_two_of_a_kind_apart() {
        assert_eq!(display_name("Apollo-M MINI", "CAMP52B1611112109000", 1), "Apollo-M MINI");
        assert_eq!(display_name("Apollo-M MINI ", "CAMP52B1611112109000", 0), "Apollo-M MINI");
        assert_eq!(display_name("Apollo-M MINI", "CAMP52B1611112109000", 2), "Apollo-M MINI (...9000)");
        assert_eq!(display_name("Apollo-M MINI", "", 2), "Apollo-M MINI");
        assert!(!display_name("Apollo-M MINI", "CAMP52B1611112109000", 1).contains("CAMP"));
    }
}

/// All drivers compiled into this build.
pub fn drivers(sky: SimSky) -> Vec<Box<dyn CameraDriver>> {
    let mut v: Vec<Box<dyn CameraDriver>> = Vec::new();
    #[cfg(feature = "playerone")]
    v.push(Box::new(playerone::PlayerOneDriver));
    #[cfg(feature = "asi")]
    v.push(Box::new(asi::AsiDriver));
    #[cfg(feature = "toupcam")]
    v.push(Box::new(toupcam::ToupcamDriver));
    #[cfg(feature = "qhy")]
    v.push(Box::new(qhy::QhyDriver));
    #[cfg(feature = "svbony")]
    v.push(Box::new(svbony::SvbonyDriver));
    v.push(Box::new(simulator::SimulatorDriver::new(sky)));
    // every camera stamps the START of its exposure (see `stamped`)
    v.into_iter().map(|d| Box::new(stamped::StartStampedDriver(d)) as Box<dyn CameraDriver>).collect()
}
