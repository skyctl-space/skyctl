//! The open camera under the Deep sky profile (the first real night, 2026-12-22: the camera was still at the Sun's gain, offset and 8-bit output).
//! Two small things, and nothing else: 16-bit output is switched on (with a notice) while the profile is Deep sky and switched back when it is left,
//! and a gain or offset that was not set under Deep sky is pointed out. Nothing changes during a recording or a dark or flat run, gain and offset are
//! never written here, and the cooler is never touched.

use super::*;
use skyctl_core::camera::CTRL_HIGH_BIT_DEPTH;

/// Keys of the camera's entry in the saved per-camera settings, beside the control values.
const GAIN_PROFILE: &str = "gain_profile";
const DEEP_SKY_8BIT: &str = "deep_sky_8bit";
const BIT16_FOR_DEEP_SKY: &str = "bit16_for_deep_sky";

impl Engine {
    fn camera_entry(&self) -> Option<&serde_json::Map<String, Value>> {
        let c = self.out.status.camera.as_ref()?;
        self.cam.controls.get(&format!("{}/{}", c.driver, c.id))?.as_object()
    }

    fn camera_entry_mut(&mut self) -> Option<&mut serde_json::Map<String, Value>> {
        let c = self.out.status.camera.as_ref()?;
        let key = format!("{}/{}", c.driver, c.id);
        self.cam.controls.entry(key).or_insert_with(|| json!({})).as_object_mut()
    }

    /// What a person's own change of a control says about this camera: under which profile gain and offset were set, and whether 8-bit was chosen for Deep sky.
    pub(super) fn note_control_choice(&mut self, id: &str, value: f64) {
        let profile = self.profile;
        let Some(o) = self.camera_entry_mut() else { return };
        match id {
            "gain" | "offset" => {
                o.insert(GAIN_PROFILE.into(), json!(profile.as_str()));
            }
            CTRL_HIGH_BIT_DEPTH => {
                o.remove(BIT16_FOR_DEEP_SKY);
                if profile == Profile::DeepSky {
                    o.insert(DEEP_SKY_8BIT.into(), json!(value < 0.5));
                }
            }
            _ => return,
        }
        self.refresh_gain_check();
    }

    /// Called after a camera opens and after the profile changes. Does nothing while something records or calibrates.
    pub(super) fn apply_deep_sky_camera(&mut self) {
        self.refresh_gain_check();
        if self.require_idle().is_err() || self.require_not_calibrating().is_err() {
            return;
        }
        let Some(now) = self.out.status.camera.as_ref().and_then(|c| c.controls.iter().find(|x| x.id == CTRL_HIGH_BIT_DEPTH)).map(|x| x.value >= 0.5) else { return };
        let flag = |k: &str| self.camera_entry().and_then(|o| o.get(k)).and_then(Value::as_bool).unwrap_or(false);
        let (chose_8bit, ours) = (flag(DEEP_SKY_8BIT), flag(BIT16_FOR_DEEP_SKY));
        let want = match self.profile {
            Profile::DeepSky if !now && !chose_8bit => true,
            p if p != Profile::DeepSky && ours => false,
            _ => return,
        };
        if let Err(e) = self.cmd_set_control(CTRL_HIGH_BIT_DEPTH.into(), if want { 1.0 } else { 0.0 }) {
            log::warn!("camera: 16-bit output was not switched {}: {e}", if want { "on" } else { "off" });
            return;
        }
        if want {
            if let Some(o) = self.camera_entry_mut() {
                o.insert(BIT16_FOR_DEEP_SKY.into(), json!(true));
            }
            self.notice_key("info", "notice.sixteen_bit_on_for_deep_sky", &[]);
        }
    }

    /// `status.camera.gain_unchecked`: the profile is Deep sky and the camera holds a saved gain or offset that was last set under another profile
    /// (or by a version that did not say). A camera nobody has set anything on is not pointed at.
    pub(super) fn refresh_gain_check(&mut self) {
        let unchecked = self.profile == Profile::DeepSky
            && self.camera_entry().is_some_and(|o| {
                (o.contains_key("gain") || o.contains_key("offset")) && o.get(GAIN_PROFILE).and_then(Value::as_str) != Some(Profile::DeepSky.as_str())
            });
        if let Some(c) = self.out.status.camera.as_mut() {
            c.gain_unchecked = unchecked;
        }
    }
}
