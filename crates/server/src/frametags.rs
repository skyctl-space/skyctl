//! Frame tags of a night run: a frame taken while something was off carries a tag (`docs/reference/frame-tags.md`). The FITS writer puts them in the
//! `SKYFLAGS` card (`skyctl_capture::FrameTags`); the run journal's `frame_accepted` line repeats them as `flags`, read back from the file, so the journal and the
//! file never disagree. Raw data is the product: a doubtful frame is kept and tagged, never dropped.
//!
//! A **level** tag is switched on by an event and off by another (`focus_suspect`, `pointing_unverified`); each switch is a `tag` line of the journal.
//! A **once** tag is raised while a frame is being taken and belongs to it (`tracking_gap`, `unguided`, `guide_snr_low`, `mount_unknown`,
//! `cooler_off_target`): it is read from the status at each look of the runner (four times a second), so it marks a frame when it held at any moment
//! of that frame's exposure.

use crate::engine::Handle;
use crate::night::Night;
use crate::status::Status;
use serde_json::json;

/// An autofocus failed (also after its second try) and none has worked since: the frames are at a focus nobody checked.
pub const FOCUS_SUSPECT: &str = "focus_suspect";
/// The mount was seen not tracking for a moment and tracking came back before the run gave the frame up.
pub const TRACKING_GAP: &str = "tracking_gap";
/// The run guides and the guider had no lock while the frame was exposed.
pub const UNGUIDED: &str = "unguided";
/// The guider was locked but its star was faint (its SNR under the guider's own minimum): the corrections of that frame are poor.
pub const GUIDE_SNR_LOW: &str = "guide_snr_low";
/// A flip or a target's centring could not be confirmed by a solve: the frames are at the Go to's aim.
pub const POINTING_UNVERIFIED: &str = "pointing_unverified";
/// The link to the mount was down: its state is not known.
pub const MOUNT_UNKNOWN: &str = "mount_unknown";
/// The cooler is on and the sensor is more than a degree from its target.
pub const COOLER_OFF_TARGET: &str = "cooler_off_target";

/// A degree: how far the sensor may be from the cooler's target before the frame is tagged.
pub const COOLER_TOLERANCE_C: f64 = 1.0;

/// Switches a level tag and says so in the run journal when that changed it.
pub fn set_level(engine: &Handle, night: &Night, tag: &str, on: bool) {
    if engine.frame_tags.set_level(tag, on) {
        crate::nightrun::note(night, "tag", json!({"tag": tag, "on": on}));
    }
}

/// The guide tag for a run that guides: `state` is the star guider's state (`None`: no guider at all) and `snr` its star's last SNR.
fn guide_tag(state: Option<&str>, snr: Option<f64>) -> Option<&'static str> {
    match state {
        Some("guiding") => snr.filter(|s| *s > 0.0 && *s < skyctl_tracking::starguide::FindParams::default().min_snr).map(|_| GUIDE_SNR_LOW),
        _ => Some(UNGUIDED),
    }
}

/// `cooler_off_target`: the cooler is on and the sensor is more than `COOLER_TOLERANCE_C` from its target.
fn cooler_tag(c: &crate::status::CoolerView) -> Option<&'static str> {
    if !(c.available && c.on) { return None }
    let (t, target) = (c.temp_c?, c.target_c?);
    ((t - target).abs() > COOLER_TOLERANCE_C).then_some(COOLER_OFF_TARGET)
}

/// What is off in the status right now, for the frame being exposed. `guide_wanted`: the run guides (a run without a guider is not "unguided").
pub fn once_from_status(st: &Status, guide_wanted: bool) -> Vec<&'static str> {
    let mut out = Vec::new();
    if guide_wanted { out.extend(guide_tag(st.guide.as_ref().map(|g| g.state), st.guide.as_ref().and_then(|g| g.snr))); }
    if crate::mountwatch::link_up(st) == Some(false) { out.push(MOUNT_UNKNOWN); }
    out.extend(st.camera.as_ref().and_then(|c| cooler_tag(&c.cooler)));
    out
}

/// One look while a frame is exposed: raises the once tags the status shows.
pub fn watch(engine: &Handle, st: &Status, guide_wanted: bool) {
    for t in once_from_status(st, guide_wanted) { engine.frame_tags.raise_once(t); }
}

/// A run begins or is over: nothing of it stays on for a frame taken by hand afterwards.
pub fn clear(engine: &Handle) { engine.frame_tags.clear(); }

/// The tags a frame file carries, read from its FITS header; empty for any other file.
pub fn of_file(data_dir: &std::path::Path, rel: &str) -> Vec<String> {
    if !rel.to_ascii_lowercase().ends_with(".fits") { return vec![]; }
    skyctl_capture::fits::read_flags(&data_dir.join(rel))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guide_tags_follow_the_guider_and_its_star() {
        assert_eq!(guide_tag(None, None), Some(UNGUIDED), "a run that guides and has no guider");
        assert_eq!(guide_tag(Some("lost"), None), Some(UNGUIDED));
        assert_eq!(guide_tag(Some("calibrating"), None), Some(UNGUIDED));
        assert_eq!(guide_tag(Some("guiding"), Some(40.0)), None);
        assert_eq!(guide_tag(Some("guiding"), Some(3.0)), Some(GUIDE_SNR_LOW));
        assert_eq!(guide_tag(Some("guiding"), None), None, "no reading is no tag");
    }

    #[test]
    fn the_cooler_is_off_target_only_when_it_is_on_and_more_than_a_degree_away() {
        let c = |on: bool, temp: f64| crate::status::CoolerView { available: true, on, target_c: Some(-10.0), temp_c: Some(temp), ..Default::default() };
        assert_eq!(cooler_tag(&c(true, -10.5)), None);
        assert_eq!(cooler_tag(&c(true, -8.0)), Some(COOLER_OFF_TARGET));
        assert_eq!(cooler_tag(&c(false, 15.0)), None, "a cooler that is off is the person's choice");
        assert_eq!(cooler_tag(&crate::status::CoolerView::default()), None, "an uncooled camera");
    }

    #[test]
    fn a_status_with_nothing_wrong_raises_nothing() {
        let st = Status::default();
        assert!(once_from_status(&st, false).is_empty());
        assert_eq!(once_from_status(&st, true), vec![UNGUIDED]);
    }
}
