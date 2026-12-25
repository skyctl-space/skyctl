//! The ToupTek driver against a FAKE `libtoupcam` (a cdylib built here from `tests/fake_toupcam/lib.rs`), loaded by the driver's own loader
//! (`SKYCTL_TOUPCAM_LIB`): the real loader, the signatures and, on Windows, the wide-character names and ids of `toupcam.h`. No ToupTek
//! camera was involved, and this is not ToupTek's library.
#![cfg(feature = "toupcam")]

use skyctl_camera::toupcam::{self, ToupcamDriver};
use skyctl_core::camera::*;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

#[test]
fn the_toupcam_driver_against_the_fake_library() {
    let tmp = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("faketoupcam-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let so = tmp.join(format!("libfaketoupcam.{}", std::env::consts::DLL_EXTENSION));
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake_toupcam/lib.rs");
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let st = Command::new(rustc).args(["--crate-type", "cdylib", "--edition", "2021", "-O", "--crate-name", "faketoupcam", "-o"]).arg(&so).arg(&src).status().expect("rustc runs");
    assert!(st.success(), "the fake libtoupcam builds");
    // set before anything loads the library; the test binary runs this one test
    std::env::set_var("SKYCTL_TOUPCAM_LIB", &so);

    assert_eq!(toupcam::sdk_error(), None);
    assert_eq!(toupcam::sdk_status().version.as_deref(), Some("9.9.9"));
    let list = ToupcamDriver.enumerate().unwrap();
    assert_eq!(list.iter().map(|c| (c.id.as_str(), c.name.as_str())).collect::<Vec<_>>(), [("fake-id-1", "Fake ASTRO 290M")]);
    let mut cam = ToupcamDriver.open("fake-id-1").unwrap();
    assert_eq!(cam.sensor_size(), Some((64, 48)));
    let f = cam.capture(Duration::from_secs(5)).unwrap();
    assert_eq!((f.width, f.height, f.data.len()), (64, 48, 64 * 48 * 2));
}
