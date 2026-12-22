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
    /// When the box first saw it (Unix seconds of the box's clock) and how long ago that is.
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
    pub engine_stalled_s: Option<f64>,
    pub mount_fault: bool,
    pub camera_stalled_s: Option<u32>,
    pub now_unix: f64,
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
        ("waiting", Some(w @ ("start_time" | "target_up" | "dark"))) => Some(RunPausedUntil { reason: w.to_string(), until_unix: i.waiting_until_unix }),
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
        Inputs { run_state: "imaging", waiting_for: None, waiting_until_unix: None, recording_paused: false, paused_reason: None, guide_state: Some("guiding"), guide_unguided: false, engine_stalled_s: None, mount_fault: false, camera_stalled_s: None, now_unix: 1000.0 }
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
