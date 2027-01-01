//! Hardware-independent types and traits shared by every SkyCtl crate.
//!
//! The `Camera` and `Mount` traits are the extension points for new hardware
//! (see ADR 0005). Mount types are adapted from Vidoxide (MIT).
//!
//! The feature `native` (serial port, `dlopen`, macOS USB) is off for the sky maths so they build for WebAssembly; drivers and the server turn it on.

pub mod camera;
pub mod clock;
pub mod cover;
pub mod durable;
pub mod error;
pub mod filterwheel;
pub mod focuser;
pub mod frame;
pub mod geom;
pub mod mount;
pub mod powerout;
pub mod rotator;
#[cfg(feature = "native")]
pub mod serial;
#[cfg(all(feature = "native", target_os = "macos"))]
pub mod macusb;
pub mod sim;
pub mod text;
#[cfg(feature = "native")]
pub mod vendorlib;

pub use camera::{centred_roi, fit_roi, Camera, CameraDriver, CameraInfo, ChoiceDesc, ControlDesc, ReadMode, CoolerRequest, CoolerStatus, Roi, RoiLimits};
pub use cover::{CapState, FlatCover, FlatCoverDriver, FlatCoverInfo, FlatCoverState};
pub use error::{Error, Result};
pub use filterwheel::{FilterWheel, FilterWheelDriver, FilterWheelInfo};
pub use focuser::{Focuser, FocuserDriver, FocuserInfo, FocuserSettings, FocuserState};
pub use frame::{BayerPattern, ChannelStats, Frame, FrameMeta, FrameStats, PixelFormat, SourceId};
pub use geom::{Mat2, Vec2};
pub use text::{clean_text, TextLimit};
pub use powerout::{OutputState, PowerOutputs};
pub use rotator::{Rotator, RotatorDriver, RotatorInfo, RotatorState};
pub use mount::{pulse_speeds, GotoPreview, GotoSpeed, Axis, LinkInfo, Mount, MountNote, MountSiteTime, NativePark, MountState, ParkState, RadPerSec, SpeedTestReading, SiteTime, SlewSpeed, TrackingRate, SIDEREAL_RATE};
