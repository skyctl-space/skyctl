use super::*;

/// The target out of view this long after the slew and the flip stops waiting for it.
/// A camera that opened and failed without one picture this many times in a row is not reconnected any more (issue #329).
pub(super) const MAX_EMPTY_OPENS: u32 = 3;

/// The key of the saved read mode in the per-camera settings (`camera_controls`), beside the control values.
pub(super) const READ_MODE_KEY: &str = "read_mode";

/// The choices a camera offers for the status: its read modes as one select (none for a camera that has no read mode at all; one mode is listed too, and the page greys it).
pub(super) fn choices_of(cam: &dyn skyctl_core::Camera) -> Vec<skyctl_core::ChoiceDesc> {
    let modes = cam.read_modes();
    if modes.is_empty() {
        return vec![];
    }
    vec![skyctl_core::ChoiceDesc { id: skyctl_core::camera::CHOICE_READ_MODE.into(), label: "Read mode".into(), options: modes.into_iter().map(|m| m.name).collect(), value: cam.read_mode() }]
}
