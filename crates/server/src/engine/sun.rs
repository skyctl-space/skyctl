use super::*;

/// What the kernel's memory manager was doing, for a `frame_gap` event: pages waiting to be written (`dirty_mb`) and being written
/// (`writeback_mb`), how long tasks have waited for memory in the last 10 s (`psi_some_avg10`: some task stalled, `psi_full_avg10`:
/// all of them), and the count of times a task had to free memory itself instead of getting it (`allocstall`, rising during a gap
/// means direct reclaim, which is a stall inside whatever thread needed the memory). Issue #86.
/// Is the picture far darker than it has been for the last minute (a shadow over the telescope, thick cloud), with the exposure unchanged?
/// Then the limb fit would only find edges in noise, so nothing is measured and the Sun is reported lost at once.
/// The mean light a picture of the usual scene gives at sensitivity `sens`, from the reference held per unit of sensitivity: proportional to it, but
/// no more than half of full scale (a picture saturates, and a Sun that fills the frame at a long exposure is not "dark" for being under 40 times the light).
pub(super) fn light_expected(per_sens: f64, sens: f64) -> f64 {
    (per_sens * sens).min(0.5)
}

/// The exposure raised to see the corona in totality (issue #134): the picture is then bright (the corona, 40 times the exposure) though the Sun is
/// still covered, and the light-level test cannot tell (it is capped, a saturating Sun is not dark). The picture stays dark while the sensitivity is
/// more than twice what it was when it turned dark; it is judged again when the exposure is brought back (then after the settling seconds). The
/// 2026-12-07 CI failures: the tracker fitted the corona (radius 316 for 298), and fitted noise the moment the exposure went down.
pub(super) fn hold_dark(was_dark: bool, sens: f64, sens_when_dark: f64) -> bool {
    was_dark && sens_when_dark > 0.0 && sens > 2.0 * sens_when_dark
}

/// The share of the usual light a picture must fall under to be called dark, and the share it must come back to: (fall, resume). The Sun's are a
/// quarter and 30 percent. On the Moon at a long focal length the frame is full of lunar surface, and its mean swings with WHAT is in the frame
/// (a mare against the bright highlands, the terminator, a limb with sky) by a factor of three or more, with nothing over the telescope: a quarter
/// called such a frame dark and raised `tracking_lost` with the Moon still in the field (#217). A cloud or a shadow takes the light away much
/// further than that (the 2026-11-26 shadow fell to 5 percent), so the Moon waits for a tenth.
pub(super) fn dark_shares(profile: &str) -> (f64, f64) {
    if profile == "moon" { (0.10, 0.15) } else { (0.25, 0.30) }
}

pub(super) fn picture_is_dark(settled: bool, reference: f64, mean: f64, was_dark: bool) -> bool {
    picture_is_dark_at(settled, reference, mean, was_dark, dark_shares("sun_ha"))
}

pub(super) fn picture_is_dark_at(settled: bool, reference: f64, mean: f64, was_dark: bool, shares: (f64, f64)) -> bool {
    // Under a quarter of the usual light the tracker is handed over to dead reckoning on the drift learned before; it takes a bit more (30 percent) to
    // come back. Cloud, a shadow, a tree and an eclipse all take light away, and below this the target is either gone or too thin to fit: in the end-to-end
    // simulation a tracker kept on a bright crescent was 36 px off at 8 percent lit and 66 px at 15 percent, and the guider followed it. (Letting a bright
    // crescent be tracked down to a tenth of the light, as the first review of the tracking page proposed, was tried and made it worse.) The crescent
    // that returns after totality is as thin as the one that left, hence the hysteresis.
    // Just after an exposure change the level says nothing about the light, so the last judgement stands: a picture that was dark (the Sun covered)
    // is still dark when the exposure is lowered again at the end of a corona exposure (before, it was called lit for five seconds, the tracker fitted
    // the faint corona and the Sun model took the fit: 17 to 35 px off the Sun, seen only on a loaded CI runner).
    if !settled { return was_dark; }
    let thr = if was_dark { shares.1 } else { shares.0 };
    reference > 0.01 && mean < thr * reference
}

/// The smallest believable step of the one model of where the target is, in pixels: nothing for the Sun and the Moon (their gates
/// scale with a radius of hundreds of pixels), a floor for a planet a few tens of pixels across that the seeing moves by several.
pub(super) fn model_gate_floor(profile: &str) -> f64 {
    if profile == "planet" { 8.0 } else { 0.0 }
}

pub(super) fn detect_target(profile: &str, frame: &Frame, hint: Option<f64>, prev: Option<&SunLocation>) -> Option<SunLocation> {
    match profile {
        "other" => None,
        "planet" => locate_planet(frame, prev.map(|p| (p.pos, p.radius))),
        "moon" => skyctl_tracking::tracker::locate_moon(frame, hint),
        _ => locate_sun(frame, hint),
    }
}
