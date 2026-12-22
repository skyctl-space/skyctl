//! The state machine of a polar alignment run ([the engine plan](../../../docs/project/deep-sky/polar-alignment-engine-plan.md), section 2.2), as DATA: a state,
//! an event and a function `next` that says the new state and what the engine must do. No mount, no camera, no clock, no I/O: the engine operation (PA-3)
//! feeds it events (a solve came back, a turn ended, the person pressed Stop motion) and does what the actions say. Every state the plan names is here, and
//! so is the rule that matters most for safety: after a stop the run never goes on by itself, only a `Continue`, `Return` or `Finish` does.
//!
//! Nothing here is wired yet (the pull request that builds the operation uses it), hence the `dead_code` allowance.
#![allow(dead_code)]

use serde::Serialize;

/// Who turns the right-ascension axis between the pictures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode { Box, Hand }

/// The solved pictures of a measurement, and the tries of each.
pub const POINTS: u8 = 3;
pub const TRIES: u8 = 3;

/// Where a run is. `n` counts the pictures: 1 to 3.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Phase {
    Idle,
    /// The preconditions and the whole arc are being judged; nothing moves.
    Checking,
    /// Picture `n`, try `try_n` (1 to 3): an exposure and then a solve.
    Solving { n: u8, try_n: u8 },
    /// The axis turns from picture `n` to the next, by the box.
    Turning { n: u8 },
    /// Manual mode: nothing moves, the person turns the axis and presses Solve.
    WaitingForHand { n: u8 },
    /// The three pictures are in: the axis is being fitted.
    Measuring,
    /// The live loop: expose, solve, adjust, publish.
    Adjusting,
    /// The axis turns back to the first picture.
    Returning,
    /// The last live value is kept; previous and new are shown.
    Done,
    /// Stop motion, a Finish during a turn or the person's cancel: never continues by itself. `n` pictures have been taken.
    Stopped { n: u8 },
    /// A reason (a message key) and the picture to try again.
    Failed { reason: &'static str, n: u8 },
}

/// What happened.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Start(Mode),
    /// The preconditions and the arc passed / the first one that failed (its key).
    ChecksPassed,
    ChecksRefused(&'static str),
    /// The solve of the picture in hand came back with a position / without.
    Solved,
    SolveFailed,
    /// The turn ended where it should / failed (a key: no motion, wrong way, Dec moved, link lost, limit, time cap, stop not confirmed).
    TurnDone,
    TurnFailed(&'static str),
    /// Manual mode: the person says the axis is turned and the next picture may be taken.
    PersonTurned,
    /// The fit of the three points worked / was refused (its key).
    Measured,
    MeasureRefused(&'static str),
    /// Stop motion (never refused).
    StopMotion,
    /// Finish (never refused).
    Finish,
    /// After a stop: take the next picture where the mount is.
    Continue,
    /// Go back to the first picture along the same arc.
    Return,
    /// Three new pictures, the arc judged again.
    MeasureAgain,
    /// After a failure: try the picture again.
    Retry,
}

/// What the engine must do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    /// Judge the preconditions and the whole arc against the active setup's limits and the Sun. Moves nothing.
    Check,
    /// Take a Still exposure and solve it. `longer`: this is the third try, with double the exposure (up to the camera's limit).
    ExposeAndSolve { n: u8, try_n: u8, longer: bool },
    /// Turn the axis from picture `n` toward the next (`back`: toward picture 1).
    BeginTurn { n: u8, back: bool },
    /// Send our stop and confirm it, then put tracking back.
    StopTurn,
    /// Fit the axis from the points.
    Fit,
    /// Start the live loop.
    StartLive,
    /// End the live loop.
    StopLive,
    /// Tell the person to turn the axis by hand.
    AskHand { n: u8 },
}

impl Phase {
    /// A run is going: a recording, a Go to, a flip, guiding and a disconnect are refused (Stop motion and Finish never are).
    pub fn is_active(&self) -> bool { !matches!(self, Phase::Idle | Phase::Done | Phase::Stopped { .. } | Phase::Failed { .. }) }
    /// The mount is being moved by the run right now.
    pub fn moves_mount(&self) -> bool { matches!(self, Phase::Turning { .. } | Phase::Returning) }
    /// The first picture of a run is taken at the position the mount has; a state in which the live loop exposes.
    pub fn is_live(&self) -> bool { matches!(self, Phase::Adjusting) }
}

/// The next state and the actions. An event that makes no sense in the state changes nothing and does nothing.
pub fn next(phase: Phase, mode: Mode, ev: Event) -> (Phase, Vec<Action>) {
    use Action as A;
    use Event as E;
    use Phase as P;
    let same = |p: Phase| (p, Vec::new());
    match (phase, ev) {
        // Stop motion and Finish are taken in every state that has something to stop
        (P::Turning { n }, E::StopMotion) | (P::Turning { n }, E::Finish) => (P::Stopped { n }, vec![A::StopTurn]),
        (P::Returning, E::StopMotion) | (P::Returning, E::Finish) => (P::Stopped { n: 1 }, vec![A::StopTurn]),
        (P::Solving { n, .. }, E::StopMotion) | (P::WaitingForHand { n }, E::StopMotion) => (P::Stopped { n: n.saturating_sub(0) }, Vec::new()),
        (P::Checking, E::StopMotion) | (P::Checking, E::Finish) => (P::Idle, Vec::new()),
        (P::Adjusting, E::Finish) => (P::Done, vec![A::StopLive]),
        (P::Adjusting, E::StopMotion) => same(P::Adjusting),
        (P::Solving { .. }, E::Finish) | (P::WaitingForHand { .. }, E::Finish) | (P::Measuring, E::Finish) => (P::Idle, Vec::new()),
        (P::Done, E::Finish) | (P::Stopped { .. }, E::Finish) | (P::Failed { .. }, E::Finish) => (P::Idle, Vec::new()),

        (P::Idle, E::Start(_)) | (P::Done, E::Start(_)) | (P::Failed { .. }, E::Start(_)) | (P::Stopped { .. }, E::Start(_)) => (P::Checking, vec![A::Check]),
        (P::Checking, E::ChecksPassed) => (P::Solving { n: 1, try_n: 1 }, vec![A::ExposeAndSolve { n: 1, try_n: 1, longer: false }]),
        (P::Checking, E::ChecksRefused(k)) => (P::Failed { reason: k, n: 0 }, Vec::new()),

        (P::Solving { n, .. }, E::Solved) if n < POINTS => match mode {
            Mode::Box => (P::Turning { n }, vec![A::BeginTurn { n, back: false }]),
            Mode::Hand => (P::WaitingForHand { n }, vec![A::AskHand { n }]),
        },
        (P::Solving { .. }, E::Solved) => (P::Measuring, vec![A::Fit]),
        (P::Solving { n, try_n }, E::SolveFailed) if try_n < TRIES => {
            let t = try_n + 1;
            (P::Solving { n, try_n: t }, vec![A::ExposeAndSolve { n, try_n: t, longer: t == TRIES }])
        }
        (P::Solving { n, .. }, E::SolveFailed) => (P::Failed { reason: "polar.solve.no_solve", n }, Vec::new()),

        (P::Turning { n }, E::TurnDone) => (P::Solving { n: n + 1, try_n: 1 }, vec![A::ExposeAndSolve { n: n + 1, try_n: 1, longer: false }]),
        (P::Turning { n }, E::TurnFailed(k)) => (P::Failed { reason: k, n }, Vec::new()),
        (P::Returning, E::TurnDone) => (P::Done, Vec::new()),
        (P::Returning, E::TurnFailed(k)) => (P::Failed { reason: k, n: 1 }, Vec::new()),
        (P::WaitingForHand { n }, E::PersonTurned) => (P::Solving { n: n + 1, try_n: 1 }, vec![A::ExposeAndSolve { n: n + 1, try_n: 1, longer: false }]),

        (P::Measuring, E::Measured) => (P::Adjusting, vec![A::StartLive]),
        (P::Measuring, E::MeasureRefused(k)) => (P::Failed { reason: k, n: POINTS }, Vec::new()),

        (P::Stopped { n }, E::Continue) if n < POINTS => (P::Solving { n: n + 1, try_n: 1 }, vec![A::ExposeAndSolve { n: n + 1, try_n: 1, longer: false }]),
        (P::Failed { n, .. }, E::Retry) if n >= 1 => (P::Solving { n, try_n: 1 }, vec![A::ExposeAndSolve { n, try_n: 1, longer: false }]),
        (P::Failed { n: 0, .. }, E::Retry) => (P::Checking, vec![A::Check]),

        // after the measurement or a stop: back along the same arc, or three new pictures (the arc judged again)
        (P::Done, E::Return) | (P::Stopped { .. }, E::Return) | (P::Adjusting, E::Return) if mode == Mode::Box => (P::Returning, vec![A::StopLive, A::BeginTurn { n: POINTS, back: true }]),
        (P::Done, E::MeasureAgain) | (P::Adjusting, E::MeasureAgain) => (P::Checking, vec![A::StopLive, A::Check]),

        (p, _) => same(p),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action as A;
    use Event as E;
    use Phase as P;

    /// Runs events from a state, collecting every action.
    fn run(mut p: Phase, mode: Mode, evs: &[Event]) -> (Phase, Vec<Action>) {
        let mut all = Vec::new();
        for e in evs { let (n, a) = next(p, mode, *e); p = n; all.extend(a); }
        (p, all)
    }

    #[test]
    fn the_whole_run_with_the_box_turning() {
        let (p, a) = run(P::Idle, Mode::Box, &[E::Start(Mode::Box), E::ChecksPassed, E::Solved, E::TurnDone, E::Solved, E::TurnDone, E::Solved, E::Measured]);
        assert_eq!(p, P::Adjusting);
        assert_eq!(a, vec![
            A::Check,
            A::ExposeAndSolve { n: 1, try_n: 1, longer: false }, A::BeginTurn { n: 1, back: false },
            A::ExposeAndSolve { n: 2, try_n: 1, longer: false }, A::BeginTurn { n: 2, back: false },
            A::ExposeAndSolve { n: 3, try_n: 1, longer: false }, A::Fit, A::StartLive,
        ]);
        assert!(p.is_live() && p.is_active() && !p.moves_mount());
    }

    #[test]
    fn by_hand_nothing_moves_and_the_person_says_when() {
        let (p, a) = run(P::Idle, Mode::Hand, &[E::Start(Mode::Hand), E::ChecksPassed, E::Solved]);
        assert_eq!(p, P::WaitingForHand { n: 1 });
        assert!(!a.iter().any(|x| matches!(x, A::BeginTurn { .. })) && !p.moves_mount());
        let (p, _) = run(p, Mode::Hand, &[E::PersonTurned, E::Solved, E::PersonTurned, E::Solved]);
        assert_eq!(p, P::Measuring);
        // a Return is the box's turn: by hand it does nothing
        assert_eq!(next(P::Done, Mode::Hand, E::Return).0, P::Done);
    }

    #[test]
    fn a_failed_solve_is_tried_three_times_the_last_with_a_longer_exposure() {
        let (p, a) = run(P::Solving { n: 2, try_n: 1 }, Mode::Box, &[E::SolveFailed, E::SolveFailed]);
        assert_eq!(p, P::Solving { n: 2, try_n: 3 });
        assert_eq!(a, vec![A::ExposeAndSolve { n: 2, try_n: 2, longer: false }, A::ExposeAndSolve { n: 2, try_n: 3, longer: true }]);
        let (p, _) = next(p, Mode::Box, E::SolveFailed);
        assert_eq!(p, P::Failed { reason: "polar.solve.no_solve", n: 2 });
        // Retry takes the same picture again from try 1
        let (p, a) = next(p, Mode::Box, E::Retry);
        assert_eq!((p, a), (P::Solving { n: 2, try_n: 1 }, vec![A::ExposeAndSolve { n: 2, try_n: 1, longer: false }]));
    }

    #[test]
    fn stop_motion_during_a_turn_stops_and_nothing_goes_on_by_itself() {
        let (p, a) = next(P::Turning { n: 2 }, Mode::Box, E::StopMotion);
        assert_eq!((p, a), (P::Stopped { n: 2 }, vec![A::StopTurn]));
        assert!(!p.is_active() && !p.moves_mount());
        // a late solve, a late end of the turn, the person's Measured: all ignored, no action
        for e in [E::Solved, E::SolveFailed, E::TurnDone, E::Measured, E::ChecksPassed, E::PersonTurned] {
            assert_eq!(next(p, Mode::Box, e), (p, Vec::new()), "{e:?}");
        }
        // only Continue (the next picture where the mount is), Return or Finish go on
        assert_eq!(next(p, Mode::Box, E::Continue).0, P::Solving { n: 3, try_n: 1 });
        assert_eq!(next(p, Mode::Box, E::Return).0, P::Returning);
        assert_eq!(next(p, Mode::Box, E::Finish).0, P::Idle);
        // Finish during a turn is a stop too
        assert_eq!(next(P::Turning { n: 1 }, Mode::Box, E::Finish), (P::Stopped { n: 1 }, vec![A::StopTurn]));
    }

    #[test]
    fn every_failure_of_a_turn_keeps_the_picture_and_never_turns_again() {
        for k in ["polar.turn.time_cap", "polar.turn.no_motion", "polar.turn.wrong_way", "polar.turn.dec_moved", "polar.turn.link_lost", "polar.turn.limit", "polar.turn.stop_unconfirmed"] {
            let (p, a) = next(P::Turning { n: 1 }, Mode::Box, E::TurnFailed(k));
            assert_eq!((p, a.is_empty()), (P::Failed { reason: k, n: 1 }, true), "{k}");
            assert!(!p.moves_mount());
        }
    }

    #[test]
    fn a_refused_arc_sends_nothing_and_a_refused_fit_keeps_the_pictures() {
        let (p, a) = run(P::Idle, Mode::Box, &[E::Start(Mode::Box), E::ChecksRefused("polar.turn.meridian")]);
        assert_eq!(p, P::Failed { reason: "polar.turn.meridian", n: 0 });
        assert_eq!(a, vec![A::Check], "the only action is the check: no turn, no exposure");
        assert_eq!(next(p, Mode::Box, E::Retry), (P::Checking, vec![A::Check]));
        assert_eq!(next(P::Measuring, Mode::Box, E::MeasureRefused("polar.error.scatter")).0, P::Failed { reason: "polar.error.scatter", n: 3 });
    }

    #[test]
    fn measure_again_and_return_after_the_live_loop() {
        assert_eq!(next(P::Adjusting, Mode::Box, E::MeasureAgain), (P::Checking, vec![A::StopLive, A::Check]));
        assert_eq!(next(P::Done, Mode::Box, E::MeasureAgain).0, P::Checking);
        let (p, a) = next(P::Adjusting, Mode::Box, E::Return);
        assert_eq!((p, a), (P::Returning, vec![A::StopLive, A::BeginTurn { n: 3, back: true }]));
        assert!(p.moves_mount());
        assert_eq!(next(p, Mode::Box, E::TurnDone).0, P::Done);
        assert_eq!(next(P::Adjusting, Mode::Box, E::Finish), (P::Done, vec![A::StopLive]));
        assert_eq!(next(P::Done, Mode::Box, E::Finish).0, P::Idle);
    }

    #[test]
    fn only_a_turn_moves_the_mount_and_stop_is_never_refused() {
        let all = [P::Idle, P::Checking, P::Solving { n: 1, try_n: 1 }, P::Turning { n: 1 }, P::WaitingForHand { n: 1 }, P::Measuring, P::Adjusting, P::Returning, P::Done, P::Stopped { n: 1 }, P::Failed { reason: "k", n: 1 }];
        for p in all {
            assert_eq!(p.moves_mount(), matches!(p, P::Turning { .. } | P::Returning), "{p:?}");
            // every state takes Stop motion without a panic; a state that moves the mount answers with our stop
            let (_, a) = next(p, Mode::Box, E::StopMotion);
            if p.moves_mount() { assert!(a.contains(&A::StopTurn), "{p:?}"); } else { assert!(!a.iter().any(|x| matches!(x, A::BeginTurn { .. } | A::ExposeAndSolve { .. })), "{p:?}"); }
        }
        // nothing but a Start leaves Idle
        for e in [E::Solved, E::TurnDone, E::Measured, E::Continue, E::Return, E::Retry, E::MeasureAgain, E::StopMotion, E::Finish] {
            assert_eq!(next(P::Idle, Mode::Box, e), (P::Idle, Vec::new()), "{e:?}");
        }
    }
}
