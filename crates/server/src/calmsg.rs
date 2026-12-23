//! Which message says why a guiding calibration failed or is trying again (ADR 0053): the choice by reason, kept apart from the engine so
//! it is tested alone. The engine calls these where it raises the messages (`engine/guide.rs`, `calibration_failure_text` and the
//! `CalEvent::Retry` arm).

use skyctl_tracking::{CalCause, CalFailure, CalNoRetry, CalRetryReason};

/// The text of a failed calibration with its numbers, the body (`noun`, a term id) and what to try. `moon` picks the advice that names a crater.
pub fn failure_text(f: CalFailure, moon: bool, noun: String) -> String {
    let noun = ("noun", noun);
    match f {
        CalFailure::Residual { moved_px, back_px, percent, limit_percent, attempts, no_retry, moved, recovered, drift_px_s, scatter_px } => {
            let px = |v: Option<f64>| v.map_or("?".to_string(), |v| format!("{v:.0}"));
            if let Some((key, out, back)) = short_axis(moved, recovered) {
                return crate::msg::keyed(key, &[noun, ("moved", format!("{out:.0}")), ("back", format!("{back:.0}")), ("percent", format!("{:.0}", back / out * 100.0)), ("tries", attempts.to_string())])
            }
            if let Some(CalNoRetry::SteadyMove { scatter_px: steady, .. }) = no_retry {
                let scatter = format!("{:.1}", scatter_px.unwrap_or(steady));
                let (moved, back, percent, limit, tries) = (format!("{moved_px:.0}"), format!("{back_px:.0}"), format!("{percent:.0}"), format!("{limit_percent:.0}"), attempts.to_string());
                return match drift_px_s {
                    Some(d) => crate::msg::keyed("error.calibration_failed_steady_drift", &[noun, ("moved", moved), ("back", back), ("percent", percent), ("limit", limit), ("tries", tries), ("scatter", scatter), ("drift", format!("{d:.1}"))]),
                    None => crate::msg::keyed("error.calibration_failed_steady", &[noun, ("moved", moved), ("back", back), ("percent", percent), ("limit", limit), ("tries", tries), ("scatter", scatter)]),
                };
            }
            let key = if moon { "error.calibration_failed_unsteady_moon" } else { "error.calibration_failed_unsteady" };
            crate::msg::keyed(key, &[noun, ("back", format!("{back_px:.0}")), ("moved", format!("{moved_px:.0}")), ("percent", format!("{percent:.0}")), ("limit", format!("{limit_percent:.0}")), ("tries", attempts.to_string()), ("moved1", format!("{:.0}", moved[0])), ("back1", px(recovered[0])), ("moved2", format!("{:.0}", moved[1])), ("back2", px(recovered[1]))])
        }
        CalFailure::TooLittle { axis, moved_px, attempts, cut, .. } => {
            let key = if cut { "error.calibration_failed_small_move_cut" } else { "error.calibration_failed_small_move" };
            crate::msg::keyed(key, &[noun, ("moved", format!("{moved_px:.1}")), ("axis", axis.to_string()), ("tries", attempts.to_string())])
        }
    }
}

/// Below this share of its way out an axis came back short; from [`CAME_BACK`] on it came back.
const SHORT: f64 = 0.6;
const CAME_BACK: f64 = 0.7;

/// The likely cause, from how much of its way out each axis came back (axis 0 is RA, 1 is Dec): play in the gears loses the start of the move
/// that reverses, so it shows on one axis. The message's key with the pixels out and back of the axis it is about (the worse one when both are
/// short). `None` when the recovery does not say (the drift or unsteady texts stand).
fn short_axis(moved: [f64; 2], recovered: [Option<f64>; 2]) -> Option<(&'static str, f64, f64)> {
    let [Some(ra), Some(dec)] = recovered else { return None };
    if !(moved[0] > 0.0 && moved[1] > 0.0) { return None; }
    let f_ra = ra / moved[0];
    let f_dec = dec / moved[1];
    if f_dec < SHORT && f_ra >= CAME_BACK { Some(("error.calibration_failed_dec_backlash", moved[1], dec)) }
    else if f_ra < SHORT && f_dec >= CAME_BACK { Some(("error.calibration_failed_ra_play", moved[0], ra)) }
    else if f_ra < SHORT && f_dec < SHORT {
        let (m, r) = if f_ra < f_dec { (moved[0], ra) } else { (moved[1], dec) };
        Some(("error.calibration_failed_both_short", m, r))
    } else { None }
}

/// The text of a calibration ended at once because what it measured cannot be true (the tracker followed something else).
pub fn cause_text(c: CalCause, noun: String) -> String {
    match c {
        CalCause::MoveTooBig { axis, moved_px, expected_px } => crate::msg::keyed("error.calibration_failed_move_too_big", &[("noun", noun), ("axis", axis.to_string()), ("moved", format!("{moved_px:.0}")), ("expected", format!("{expected_px:.0}"))]),
        CalCause::AxisRatio { dec_px, ra_px } => crate::msg::keyed("error.calibration_failed_axis_ratio", &[("noun", noun), ("dec", format!("{dec_px:.0}")), ("ra", format!("{ra_px:.0}"))]),
    }
}

/// The notice's key for a retry: "moved too little" only for a move that was too small; a return that missed says so.
pub fn retry_key(reason: CalRetryReason) -> &'static str {
    match reason {
        CalRetryReason::TooLittle => "notice.calibration_retry",
        CalRetryReason::Residual => "notice.calibration_retry_residual",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn residual(no_retry: Option<CalNoRetry>, drift: Option<f64>) -> CalFailure {
        CalFailure::Residual { moved_px: 40.0, back_px: 30.0, percent: 75.0, limit_percent: 50.0, attempts: 1, no_retry, moved: [40.0, 41.0], recovered: [Some(10.0), None], drift_px_s: drift, scatter_px: Some(0.8) }
    }

    #[test]
    fn a_steady_picture_that_did_not_return_names_the_drift_and_what_to_try() {
        let t = failure_text(residual(Some(CalNoRetry::SteadyMove { moved_px: 40.0, scatter_px: 0.8 }), Some(5.5)), true, "@moon".into());
        assert!(t.contains("5.5 px a second") && t.contains("polar alignment") && t.contains("Anchor") && t.contains("Barlow") && t.contains("scatter 0.8 px"), "{t}");
        assert!(t.contains("the Moon did not come back"), "{t}");
    }

    #[test]
    fn without_a_measured_drift_the_cause_is_listed_not_asserted() {
        let t = failure_text(residual(Some(CalNoRetry::SteadyMove { moved_px: 40.0, scatter_px: 0.8 }), None), false, "@sun".into());
        assert!(t.contains("a drift of the sky") && !t.contains("a second"), "{t}");
    }

    #[test]
    fn an_unsteady_residual_keeps_its_old_texts() {
        assert!(failure_text(residual(None, None), true, "@moon".into()).contains("Put the tracker on a crater"));
        assert!(failure_text(residual(None, Some(3.0)), false, "@sun".into()).contains("steadier air or light"));
        let small = CalFailure::TooLittle { axis: 2, moved_px: 1.5, attempts: 3, cut: false, no_retry: None };
        assert!(failure_text(small, false, "@sun".into()).contains("moved only 1.5 px on axis 2"));
    }

    #[test]
    fn an_axis_that_came_back_short_is_named_with_what_to_do() {
        let case = |moved: [f64; 2], back: [f64; 2]| failure_text(CalFailure::Residual { moved_px: 36.0, back_px: 21.0, percent: 58.0, limit_percent: 50.0, attempts: 2, no_retry: None, moved, recovered: [Some(back[0]), Some(back[1])], drift_px_s: Some(0.4), scatter_px: None }, false, "@sun".into());
        // 2026-12-23: Dec came back 15 of 36 px, RA came back
        let t = case([40.0, 36.0], [39.0, 15.0]);
        assert!(t.contains("15 of 36 px") && t.contains("42 percent") && t.contains("backlash") && t.contains("balance"), "{t}");
        let t = case([40.0, 36.0], [12.0, 35.0]);
        assert!(t.contains("RA axis") && t.contains("12 of 40 px") && t.contains("clutch"), "{t}");
        let t = case([40.0, 36.0], [10.0, 15.0]);
        assert!(t.contains("Both axes") && t.contains("10 of 40 px") && t.contains("loose"), "{t}");
        // both came back: the recovery does not say, the older text stands
        assert!(case([40.0, 36.0], [38.0, 35.0]).contains("steadier air or light"));
    }

    #[test]
    fn a_lost_feature_says_the_target_is_back() {
        let t = cause_text(CalCause::MoveTooBig { axis: 2, moved_px: 900.0, expected_px: 60.0 }, "@moon".into());
        assert!(t.contains("900 px on axis 2") && t.contains("60 px") && t.contains("brought back") && t.contains("Anchor"), "{t}");
        let t = cause_text(CalCause::AxisRatio { dec_px: 80.0, ra_px: 5.0 }, "@sun".into());
        assert!(t.contains("80 px") && t.contains("5 px") && t.contains("brought back"), "{t}");
    }

    #[test]
    fn the_retry_message_follows_the_reason() {
        assert_eq!(retry_key(CalRetryReason::TooLittle), "notice.calibration_retry");
        assert_eq!(retry_key(CalRetryReason::Residual), "notice.calibration_retry_residual");
        let r = crate::msg::render("notice.calibration_retry_residual", &[("secs", "60".into()), ("predicted", "80".into()), ("attempt", "2".into()), ("total", "3".into())]);
        assert!(!r.contains("too little") && r.contains("did not come back"), "{r}");
    }
}
