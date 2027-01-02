//! A camera, filter wheel or focuser that "stopped answering" and was found again by the automatic reconnect says so (issue #1300, item 5): the bottom
//! messages told when a device was lost and then nothing when it was back, only an INFO line in the log.
//!
//! What was lost is remembered when the "stopped answering" notice is raised; when the automatic reconnect (not a person pressing Open) opens the device
//! again the matching notice goes out and the mark is cleared. A person opening it by hand, or closing it on purpose, clears the mark in silence.

use super::*;

impl Engine {
    /// The device `what` (`camera`, `wheel`, `focuser`) stopped answering and is being looked for again.
    pub(super) fn note_device_lost(&mut self, what: &'static str) {
        if !self.hk.lost_devices.contains(&what) {
            self.hk.lost_devices.push(what);
        }
    }

    /// The person dealt with the device (opened or closed it by hand): nothing is said when it is back.
    pub(super) fn forget_device_lost(&mut self, what: &'static str) {
        self.hk.lost_devices.retain(|w| *w != what);
    }

    /// The automatic reconnect opened the device `what` called `name`: say so when it had stopped answering.
    pub(super) fn say_device_back(&mut self, what: &'static str, name: String) {
        if !self.hk.lost_devices.contains(&what) {
            return;
        }
        self.forget_device_lost(what);
        self.event("device_back", json!({ "device": what, "name": name }));
        let key = match what {
            "camera" => "notice.the_camera_is_back",
            "wheel" => "notice.the_filter_wheel_is_back",
            _ => "notice.the_focuser_is_back",
        };
        // the earlier "stopped answering" notice is over: it must not lead the bar while the device is back
        self.ack_notices_with_prefix(match what {
            "camera" => "notice.camera_stopped_answering",
            "wheel" => "notice.the_filter_wheel_stopped_answering_it",
            _ => "notice.the_focuser_stopped_answering_it_is",
        });
        self.notice_key("info", key, &[("name", name)]);
    }
}
