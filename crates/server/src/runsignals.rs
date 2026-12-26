//! What the run bar says beyond the run's state (cohesion review, K2): the night is unsafe, the frames are not guided, the run is paused until something.
//! Read from what the box already knows when the status is made (`night::stamp`): no new measurement, no new thread, nothing here moves anything.
//! Every field is optional and absent when it does not apply, so an older page ignores them. Words are codes (`reason`); the page says them in its language.
//!
//! There is no weather or roof source yet (unattended-nights.md), so `unsafe` carries only what the box itself saw go wrong: the engine stopped turning,
//! the mount did not do what it was told, the camera stuck in its driver. The field is where a real safety source will land.

use serde::Serialize;
use std::collections::BTreeMap;

/// The run cannot be trusted to go on: `engine_stalled`, `mount_fault` or `camera_stalled`.
#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct RunUnsafe {
    pub reason: &'static str,
    /// How long it has lasted, when known (seconds).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u32>,
}

/// The frames are being taken with no guiding: the guide stars are lost (`lost`) or the guide camera dropped (`waiting_camera`).
#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct RunUnguided {
    pub reason: &'static str,
    /// When the computer first saw it (Unix seconds of the computer's clock) and how long ago that is.
    pub since_unix: f64,
    pub seconds: u32,
}

/// The run holds still until a time or a condition: `start_time`, `target_up`, `dark` (the run's wait, with `until_unix` when known) or `user`, `flip`,
/// and the like (a paused recording; no time).
#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct RunPausedUntil {
    pub reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until_unix: Option<f64>,
}

/// Frames accepted by the run's journal for one step of the plan (`<target>.<block>.expose`; the rounds `#2`, `#3` are added to it) and one filter.
#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct StepFrames {
    pub node: String,
    pub filter: String,
    pub done: u32,
}

/// The last frames of one step (one target in one filter) show (almost) no stars: a cloud, dew, a lost target, a cap left on. The run goes on; the person decides.
#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct RunNoStars {
    /// Frames in a row that show fewer than a quarter of the stars the target's earlier frames showed (or none).
    pub frames: u32,
    /// What the earlier frames of the target showed (the median of their ten richest), the yardstick: never a fixed number.
    pub earlier_stars: u32,
    /// The English sentence, its key and parameters (`night.no_stars_run`, ADR 0053): the page says it in its language.
    pub message: String,
    pub message_key: String,
    pub message_params: BTreeMap<String, String>,
}

/// Frames in a row with no stars before the run says so (the owner decides what to do: nothing is stopped or moved).
pub const NO_STARS_FRAMES: usize = 5;
/// Earlier frames of the same target the yardstick needs; with fewer the box cannot tell a cloud from a sparse field and says nothing.
const NO_STARS_BASELINE: usize = 3;
/// How many of the richest earlier frames make the yardstick.
const NO_STARS_TOP: usize = 10;

/// `frames` are `(step, stars)` in (a step is a target's block, so a filter change never counts as a loss of stars) the order the journal counted them. The trailing frames of the last target are "low" when they show fewer than a
/// quarter of the yardstick (`stars * 4 < yardstick`: with a yardstick of 3 that is zero stars, so a sparse field never trips on an ordinary count).
/// The alert holds from [`NO_STARS_FRAMES`] low frames in a row and clears itself at the first frame whose stars are back.
pub fn no_stars(frames: &[(String, u32)]) -> Option<RunNoStars> {
    let (target, _) = frames.last()?;
    let same: Vec<u32> = frames.iter().rev().take_while(|f| &f.0 == target).map(|f| f.1).collect::<Vec<_>>().into_iter().rev().collect();
    if same.len() < NO_STARS_FRAMES + NO_STARS_BASELINE { return None }
    let before = &same[..same.len() - NO_STARS_FRAMES];
    let mut rich: Vec<u32> = before.iter().copied().filter(|n| *n > 0).collect();
    if rich.len() < NO_STARS_BASELINE { return None }
    rich.sort_unstable_by(|a, b| b.cmp(a));
    rich.truncate(NO_STARS_TOP);
    let yardstick = rich[rich.len() / 2];
    let low = |n: u32| (n as u64) * 4 < yardstick as u64;
    let streak = same.iter().rev().take_while(|n| low(**n)).count();
    if streak < NO_STARS_FRAMES { return None }
    let message = crate::msg::keyed("night.no_stars_run", &[("frames", streak.to_string()), ("earlier", yardstick.to_string())]);
    let message_params = BTreeMap::from([("frames".to_string(), streak.to_string()), ("earlier".to_string(), yardstick.to_string())]);
    Some(RunNoStars { frames: streak as u32, earlier_stars: yardstick, message, message_key: "night.no_stars_run".into(), message_params })
}

/// The stars grew over the step's own best frames, several frames in a row: the focus may have drifted. The run goes on; the person decides.
#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct RunHfrRise {
    /// Judged frames in a row over the threshold.
    pub frames: u32,
    /// The half-flux radius of the newest of them and of the step's best frames, pixels.
    pub hfr_px: f64,
    pub best_px: f64,
    /// How far over the best it is, percent.
    pub rise_pct: u32,
    pub message: String,
    pub message_key: String,
    pub message_params: BTreeMap<String, String>,
}

/// The defaults of the star-size alert: conservative, to be tuned on a real night.
pub const HFR_RISE_PCT: f64 = 40.0;
pub const HFR_RISE_FRAMES: u32 = 5;
/// Judged frames of the step before it has a "best" to compare with, and how many of the smallest make it.
const HFR_BASELINE_MIN: usize = 3;
const HFR_BEST_OF: usize = 5;
/// A frame with fewer stars than this says nothing about their size.
const HFR_MIN_STARS: u32 = 5;
/// Frames in a row back under the threshold that clear a raised alert (one good frame must not make it flap).
const HFR_CLEAR_FRAMES: u32 = 2;

/// `frames` are `(step, stars, half-flux radius)` in the order taken. Judged over the trailing frames of the last target (a step is
/// `target.block.expose`); each frame against the best of its own step. A frame with no stars, few stars or under half the stars the step shows (cloud)
/// is not judged: it breaks a streak that is building and leaves a raised alert as it is.
pub fn hfr_rise(frames: &[(String, u32, Option<f64>)], rise_pct: f64, need: u32) -> Option<RunHfrRise> {
    let target = |s: &str| s.split('.').next().unwrap_or("").to_string();
    let last = target(&frames.last()?.0);
    let from = frames.iter().rposition(|f| target(&f.0) != last).map_or(0, |i| i + 1);
    // per step: (the sizes of the judged frames, smallest first; the star counts)
    let mut steps: BTreeMap<&str, (Vec<f64>, Vec<u32>)> = BTreeMap::new();
    let (mut high, mut low, mut raised) = (0u32, 0u32, None::<(f64, f64, u32)>);
    for (step, stars, hfr) in &frames[from..] {
        let (sizes, counts) = steps.entry(step.as_str()).or_default();
        let mut rich = counts.clone();
        rich.sort_unstable_by(|a, b| b.cmp(a));
        rich.truncate(NO_STARS_TOP);
        let usual = rich.get(rich.len() / 2).copied().unwrap_or(0);
        let Some(h) = hfr.filter(|h| h.is_finite() && *h > 0.0 && *stars >= HFR_MIN_STARS && u64::from(*stars) * 2 >= u64::from(usual)) else {
            high = 0;
            continue;
        };
        if sizes.len() >= HFR_BASELINE_MIN {
            let k = sizes.len().min(HFR_BEST_OF);
            let best = (sizes[(k - 1) / 2] + sizes[k / 2]) / 2.0;
            if h > best * (1.0 + rise_pct / 100.0) {
                (high, low) = (high + 1, 0);
                if high >= need || raised.is_some() {
                    raised = Some((h, best, raised.map_or(high, |r| r.2 + 1)));
                }
            } else {
                (high, low) = (0, low + 1);
                if low >= HFR_CLEAR_FRAMES {
                    raised = None;
                }
            }
        }
        sizes.insert(sizes.partition_point(|x| *x < h), h);
        counts.push(*stars);
    }
    let (hfr_px, best_px, n) = raised?;
    let over = ((hfr_px / best_px - 1.0) * 100.0).round().max(0.0) as u32;
    let (hfr_text, best_text) = (format!("{hfr_px:.1}"), format!("{best_px:.1}"));
    let params = [("frames", n.to_string()), ("hfr", hfr_text), ("best", best_text), ("pct", over.to_string())];
    let message = crate::msg::keyed("night.hfr_rise_run", &[("frames", params[0].1.clone()), ("hfr", params[1].1.clone()), ("best", params[2].1.clone()), ("pct", params[3].1.clone())]);
    let message_params = params.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
    Some(RunHfrRise { frames: n, hfr_px, best_px, rise_pct: over, message, message_key: "night.hfr_rise_run".into(), message_params })
}

/// What the status holds, read by [`signals`].
pub struct Inputs<'a> {
    pub run_state: &'a str,
    pub waiting_for: Option<&'a str>,
    pub waiting_until_unix: Option<f64>,
    pub recording_paused: bool,
    pub paused_reason: Option<&'a str>,
    /// The star guider's state, and whether its frames are unguided now.
    pub guide_state: Option<&'a str>,
    pub guide_unguided: bool,
    /// The run wanted guiding and the guider could not start or stopped by itself.
    pub guide_down: bool,
    pub engine_stalled_s: Option<f64>,
    pub mount_fault: bool,
    pub camera_stalled_s: Option<u32>,
    pub now_unix: f64,
    /// When a pause with a time ends.
    pub pause_until_unix: Option<f64>,
}

pub struct Signals {
    pub unsafe_: Option<RunUnsafe>,
    pub unguided: Option<RunUnguided>,
    pub paused_until: Option<RunPausedUntil>,
}

/// An engine that has not turned for this long is a fault the person must see (the status's own `engine_stalled_s` appears at 5 s).
const ENGINE_STALLED_S: f64 = 5.0;

/// The pure part. `unguided_since` is the box's memory of when the frames became unguided (kept by the caller, cleared when they are guided again).
pub fn signals(i: &Inputs, unguided_since: &mut Option<f64>) -> Signals {
    let over = matches!(i.run_state, "done" | "ended" | "stopped" | "failed");
    if over {
        *unguided_since = None;
        return Signals { unsafe_: None, unguided: None, paused_until: None };
    }
    let unsafe_ = if let Some(s) = i.engine_stalled_s.filter(|s| *s >= ENGINE_STALLED_S) {
        Some(RunUnsafe { reason: "engine_stalled", seconds: Some(s as u32) })
    } else if i.mount_fault {
        Some(RunUnsafe { reason: "mount_fault", seconds: None })
    } else {
        i.camera_stalled_s.map(|s| RunUnsafe { reason: "camera_stalled", seconds: Some(s) })
    };
    // unguided counts only where guiding was wanted: the guider is in a state of its own that says the stars or the camera are gone
    let lost = match i.guide_state {
        // a calibration or a star pick is guiding starting, not stars lost
        Some("calibrating" | "selecting") => None,
        _ if i.guide_down && i.run_state == "imaging" && i.guide_state.map_or(true, |g| g == "idle") => Some("off"),
        Some("lost") => Some("lost"),
        Some("waiting_camera") => Some("waiting_camera"),
        _ if i.guide_unguided && i.guide_state.is_some_and(|g| g != "idle") => Some("lost"),
        _ => None,
    };
    let unguided = match lost {
        Some(reason) => {
            let since = *unguided_since.get_or_insert(i.now_unix);
            Some(RunUnguided { reason, since_unix: since, seconds: (i.now_unix - since).max(0.0) as u32 })
        }
        None => {
            *unguided_since = None;
            None
        }
    };
    let paused_until = match (i.run_state, i.waiting_for) {
        ("waiting", Some(w @ ("start_time" | "target_up" | "dark" | "moon" | "retry" | "plan_start"))) => Some(RunPausedUntil { reason: w.to_string(), until_unix: i.waiting_until_unix }),
        ("paused", _) => Some(RunPausedUntil { reason: "user".into(), until_unix: i.pause_until_unix }),
        _ if i.recording_paused => Some(RunPausedUntil { reason: i.paused_reason.unwrap_or("user").to_string(), until_unix: None }),
        _ => None,
    };
    Signals { unsafe_, unguided, paused_until }
}

/// The frames of the journal per step and filter, the rounds of a step added together (`x.blk.expose#2` counts for `x.blk.expose`). Sorted.
pub fn step_frames(frames: &BTreeMap<String, BTreeMap<String, u32>>) -> Vec<StepFrames> {
    let mut sum: BTreeMap<(String, String), u32> = BTreeMap::new();
    for (node, by_filter) in frames {
        let base = node.split('#').next().unwrap_or(node).to_string();
        for (filter, n) in by_filter {
            *sum.entry((base.clone(), filter.clone())).or_insert(0) += n;
        }
    }
    sum.into_iter().map(|((node, filter), done)| StepFrames { node, filter, done }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quiet() -> Inputs<'static> {
        Inputs { run_state: "imaging", waiting_for: None, waiting_until_unix: None, recording_paused: false, paused_reason: None, guide_state: Some("guiding"), guide_unguided: false, guide_down: false, engine_stalled_s: None, mount_fault: false, camera_stalled_s: None, now_unix: 1000.0, pause_until_unix: None }
    }

    #[test]
    fn a_quiet_run_says_nothing() {
        let s = signals(&quiet(), &mut None);
        assert_eq!((s.unsafe_, s.unguided, s.paused_until), (None, None, None));
    }

    #[test]
    fn unsafe_names_what_the_box_saw_and_an_ended_run_names_nothing() {
        let mut i = quiet();
        i.engine_stalled_s = Some(2.0);
        assert!(signals(&i, &mut None).unsafe_.is_none(), "a short stall is not a fault yet");
        i.engine_stalled_s = Some(9.4);
        assert_eq!(signals(&i, &mut None).unsafe_, Some(RunUnsafe { reason: "engine_stalled", seconds: Some(9) }));
        i.engine_stalled_s = None;
        i.mount_fault = true;
        assert_eq!(signals(&i, &mut None).unsafe_.map(|u| u.reason), Some("mount_fault"));
        i.mount_fault = false;
        i.camera_stalled_s = Some(130);
        assert_eq!(signals(&i, &mut None).unsafe_, Some(RunUnsafe { reason: "camera_stalled", seconds: Some(130) }));
        i.run_state = "failed";
        assert!(signals(&i, &mut None).unsafe_.is_none());
    }

    #[test]
    fn unguided_counts_from_the_first_time_it_was_seen_and_clears_when_guiding_is_back() {
        let mut since = None;
        let mut i = quiet();
        i.guide_state = Some("lost");
        let a = signals(&i, &mut since).unguided.unwrap();
        assert_eq!((a.reason, a.since_unix, a.seconds), ("lost", 1000.0, 0));
        i.now_unix = 1042.0;
        let b = signals(&i, &mut since).unguided.unwrap();
        assert_eq!((b.since_unix, b.seconds), (1000.0, 42));
        i.guide_state = Some("guiding");
        assert!(signals(&i, &mut since).unguided.is_none());
        assert_eq!(since, None);
        // no guider at all (an unguided plan on purpose) is not "lost"
        i.guide_state = None;
        i.guide_unguided = true;
        assert!(signals(&i, &mut since).unguided.is_none());
        i.guide_state = Some("waiting_camera");
        assert_eq!(signals(&i, &mut since).unguided.map(|u| u.reason), Some("waiting_camera"));
    }

    #[test]
    fn calibrating_is_not_stars_lost_and_a_guider_that_gave_up_is_said() {
        let mut i = quiet();
        (i.guide_state, i.guide_unguided) = (Some("calibrating"), true);
        assert!(signals(&i, &mut None).unguided.is_none());
        (i.guide_state, i.guide_down) = (Some("idle"), true);
        assert_eq!(signals(&i, &mut None).unguided.map(|u| u.reason), Some("off"));
        i.run_state = "slewing";
        assert!(signals(&i, &mut None).unguided.is_none());
    }

    #[test]
    fn a_wait_says_what_it_is_for_and_until_when_and_a_paused_recording_says_why() {
        let mut i = quiet();
        i.run_state = "waiting";
        i.waiting_for = Some("target_up");
        i.waiting_until_unix = Some(5000.0);
        assert_eq!(signals(&i, &mut None).paused_until, Some(RunPausedUntil { reason: "target_up".into(), until_unix: Some(5000.0) }));
        i.waiting_for = Some("resume");
        assert!(signals(&i, &mut None).paused_until.is_none(), "waiting for a person is Needs you, not Paused until");
        i.run_state = "imaging";
        i.waiting_for = None;
        i.recording_paused = true;
        i.paused_reason = Some("flip");
        assert_eq!(signals(&i, &mut None).paused_until, Some(RunPausedUntil { reason: "flip".into(), until_unix: None }));
    }

    fn run(target: &str, counts: &[u32]) -> Vec<(String, u32)> { counts.iter().map(|n| (target.to_string(), *n)).collect() }

    #[test]
    fn five_frames_in_a_row_with_no_stars_after_a_good_start_say_so_and_it_clears_when_they_return() {
        let mut f = run("m42", &[40, 38, 42, 41]);
        assert!(no_stars(&f).is_none());
        f.extend(run("m42", &[0, 0, 1, 0]));
        assert!(no_stars(&f).is_none(), "four are not five");
        f.extend(run("m42", &[2]));
        let a = no_stars(&f).expect("five low frames");
        assert_eq!((a.frames, a.earlier_stars), (5, 40));
        assert_eq!(a.message_key, "night.no_stars_run");
        f.extend(run("m42", &[0]));
        assert_eq!(no_stars(&f).unwrap().frames, 6, "it keeps counting while it lasts");
        f.extend(run("m42", &[39]));
        assert!(no_stars(&f).is_none(), "the first frame with its stars back clears it");
    }

    #[test]
    fn a_sparse_field_is_judged_by_its_own_earlier_frames_not_by_a_fixed_number() {
        // a field of three stars: one star in a frame is no alarm, none five times is
        let mut f = run("t", &[3, 3, 4, 3, 2, 1, 2, 1, 2]);
        assert!(no_stars(&f).is_none());
        f.extend(run("t", &[0, 0, 0, 0, 0]));
        assert!(no_stars(&f).is_some());
        // a rich field: a drop to a third is cloud thinning, not "no stars"
        assert!(no_stars(&run("t", &[90, 90, 90, 30, 30, 30, 30, 30])).is_none());
        assert!(no_stars(&run("t", &[90, 90, 90, 20, 20, 20, 20, 20])).is_some());
    }

    #[test]
    fn a_run_that_never_saw_stars_and_a_new_target_say_nothing() {
        assert!(no_stars(&run("t", &[0; 12])).is_none(), "no yardstick: the box cannot judge");
        let mut f = run("a", &[50, 50, 50, 50]);
        f.extend(run("b", &[0, 0, 0, 0, 0]));
        assert!(no_stars(&f).is_none(), "another target has its own yardstick, and it has none yet");
    }

    fn sizes(step: &str, hfr: &[f64]) -> Vec<(String, u32, Option<f64>)> { hfr.iter().map(|h| (step.to_string(), 40, Some(*h))).collect() }

    #[test]
    fn stars_that_grow_for_several_frames_are_said_and_one_frame_is_not() {
        let mut f = sizes("t.a.expose", &[2.0, 2.1, 2.0, 3.5, 2.0, 3.5, 3.5, 3.5, 3.5]);
        assert!(hfr_rise(&f, 40.0, 5).is_none(), "four in a row are not five");
        f.extend(sizes("t.a.expose", &[3.0]));
        let a = hfr_rise(&f, 40.0, 5).expect("five in a row");
        assert_eq!((a.frames, a.best_px, a.hfr_px, a.rise_pct), (5, 2.0, 3.0, 50));
        f.extend(sizes("t.a.expose", &[2.0]));
        assert!(hfr_rise(&f, 40.0, 5).is_some(), "one good frame does not clear it");
        f.extend(sizes("t.a.expose", &[2.0]));
        assert!(hfr_rise(&f, 40.0, 5).is_none());
        assert!(hfr_rise(&sizes("t.a.expose", &[2.0, 2.0, 2.0, 2.7, 2.7, 2.7, 2.7, 2.7]), 40.0, 5).is_none(), "35 % is under the threshold");
    }

    #[test]
    fn cloud_and_no_stars_say_nothing() {
        let mut f = sizes("t.a.expose", &[2.0, 2.0, 2.0, 2.0]);
        for _ in 0..10 {
            f.push(("t.a.expose".into(), 8, Some(6.0)));
            f.push(("t.a.expose".into(), 0, None));
        }
        assert!(hfr_rise(&f, 40.0, 3).is_none());
        // a field too sparse to measure
        let few: Vec<_> = [2.0, 2.0, 2.0, 4.0, 4.0, 4.0, 4.0, 4.0].iter().map(|h| ("t.a.expose".to_string(), 3, Some(*h))).collect();
        assert!(hfr_rise(&few, 40.0, 3).is_none());
    }

    #[test]
    fn each_step_is_compared_with_its_own_best_and_a_new_target_starts_again() {
        let mut f = sizes("t.l.expose", &[2.0, 2.0, 2.0]);
        f.extend(sizes("t.ha.expose", &[4.0, 4.0, 4.0, 4.1, 4.0, 4.1]));
        assert!(hfr_rise(&f, 40.0, 5).is_none(), "a filter with larger stars is not a rise");
        f.extend(sizes("t.l.expose", &[3.2, 3.2, 3.2]));
        f.extend(sizes("t.ha.expose", &[6.0, 6.0]));
        assert_eq!(hfr_rise(&f, 40.0, 5).map(|a| a.frames), Some(5));
        f.extend(sizes("u.l.expose", &[5.0]));
        assert!(hfr_rise(&f, 40.0, 5).is_none());
    }

    #[test]
    fn frames_are_summed_per_step_and_filter_over_the_rounds() {
        let mut f: BTreeMap<String, BTreeMap<String, u32>> = BTreeMap::new();
        f.insert("t1.b0.expose".into(), [("L".to_string(), 3)].into());
        f.insert("t1.b0.expose#2".into(), [("L".to_string(), 2)].into());
        f.insert("t1.b1.expose".into(), [("Ha".to_string(), 4)].into());
        let v = step_frames(&f);
        assert_eq!(v, vec![StepFrames { node: "t1.b0.expose".into(), filter: "L".into(), done: 5 }, StepFrames { node: "t1.b1.expose".into(), filter: "Ha".into(), done: 4 }]);
    }
}
