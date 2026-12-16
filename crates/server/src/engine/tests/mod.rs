mod dark_tests;
#[cfg(test)]
mod stack_left_tests;
#[cfg(test)]
mod wrap_tests;
#[cfg(test)]
mod auto_send_tests;
#[cfg(test)]
mod roi_tests;
#[cfg(test)]
mod focuser_tests;
#[cfg(test)]
mod poweroff_tests;
#[cfg(test)]
mod camera_drop_tests;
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
mod calibration_return_tests;
#[cfg(test)]
mod calibration_load_and_stop_tests;
#[cfg(test)]
mod cooler_restore_tests;
#[cfg(test)]
mod controls_saved_tests;
/// A mount that takes its position at power-on (Sky-Watcher) after its link was lost: Home and Go to wait for a sync or the owner's word (issue #600).
#[cfg(test)]
mod power_on_doubt_tests;
