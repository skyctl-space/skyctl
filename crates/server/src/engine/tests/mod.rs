mod dark_tests;
#[cfg(test)]
mod stack_left_tests;
#[cfg(test)]
mod stack_backlog_tests;
#[cfg(test)]
mod lane_calibration_tests;
#[cfg(test)]
mod dark_series_tests;
#[cfg(test)]
mod wrap_tests;
#[cfg(test)]
mod auto_send_tests;
#[cfg(test)]
mod roi_tests;
#[cfg(test)]
mod focuser_tests;
#[cfg(test)]
mod collimation_tests;
#[cfg(test)]
mod refocus_recording_tests;
#[cfg(test)]
mod poweroff_tests;
#[cfg(test)]
mod camera_drop_tests;
mod guide_camera_tests;
/// Alt-az mounts: what is refused, and the calibration that has no side of the pier.
#[cfg(test)]
mod altaz_tests;
mod star_guide_tests;
mod guide_subframe_tests;
/// Persistent sequences (issue #299): a sequence carries on after a camera drop or an app restart, the numbering continues, nothing is renamed.
#[cfg(test)]
mod sequence_resume_tests;
#[cfg(test)]
mod pointing_rate_tests;
#[cfg(test)]
mod resume_record_tests;
#[cfg(test)]
mod power_tests;
#[cfg(test)]
mod calibration_doubt_tests;
mod calibration_return_tests;
#[cfg(test)]
mod calibration_load_and_stop_tests;
#[cfg(test)]
mod cooler_restore_tests;
#[cfg(test)]
mod cooler_warmup_tests;
#[cfg(test)]
mod awb_restart_tests;
/// #771: a restart keeps the binning and region, Still mode, "power off when done" and the tracker's anchor.
#[cfg(test)]
mod restart_keeps_tests;
mod controls_saved_tests;
mod deep_sky_camera_tests;
/// A mount that takes its position at power-on (Sky-Watcher) after its link was lost: Home and Go to wait for a sync or the owner's word (issue #600).
#[cfg(test)]
mod power_on_doubt_tests;
/// What the status says about the tracking rate after a restart: read, set, the app's record, or unknown (issues #368 and #585).
#[cfg(test)]
mod rate_known_tests;
mod goto_speed_tests;
#[cfg(test)]
mod publish_tests;

mod camera_thread_tests;
#[cfg(test)]
mod still_mode_tests;
/// Park, unpark and the park position (ADR 0074).
#[cfg(test)]
mod park_tests;
/// No frame of a recording or of a focus frame is one exposed while the filter wheel moved.
#[cfg(test)]
mod wheel_exposure_tests;
mod until_stop_tests;
#[cfg(test)]
mod speed_test_tests;
