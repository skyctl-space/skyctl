//! Who is moving the mount now: `MotionOwner`, computed from the state the engine already keeps (PR 19, plan section 3.4).
//!
//! Five places of the mount code asked "is something of ours moving it?" with five different expressions. They are named here and NOT
//! unified: they differ on purpose (for example only `poll_mount` counts the window after our own stop, only the pointing read counts
//! the stop confirmation and the mount's own "slewing"). Each predicate is the old expression, written once, and a truth-table test
//! over every combination of the facts keeps the old expression as its oracle.
use super::*;

/// One thing that can be moving the mount, or explaining why it is not tracking. The plan's eight, and three more that the five
/// predicates read: `PadHeld` (an axis of the slew pad is held now, `pad.axes`, as against `Pad`, the pad's or a home move's window),
/// `StopConfirming` (the stop watch is armed) and `ReportsSlewing` (the mount itself says it slews).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum MotionOwner {
    Idle,
    /// The window after a pad move, a Go home or a search home (`pad.manual_slew_until`).
    Pad,
    PadHeld,
    Goto,
    Flip,
    Calibration,
    GuidePulse,
    /// The settling time after a guide pulse (`guide.pulse`).
    Settling,
    /// The 10 s after a stop of ours (`mnt.own_stop_until`).
    OwnStopWindow,
    StopConfirming,
    ReportsSlewing,
    /// The guider runs (pulses are coming) and the automatic flip may start a flip by itself: things of ours that will move the mount without being asked.
    Guiding,
    AutoFlip,
    /// A held pad axis has a lease that will send its stop.
    PadLease,
    /// The box turns the right-ascension axis for a polar alignment (`engine/polar.rs`); only while the turn runs, not while its stop is confirmed.
    PolarTurn,
}

/// The facts the owners are computed from (what the engine keeps); a plain value so that a test can run every combination.
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct MotionFacts {
    pub pad_window: bool,
    pub pad_held: bool,
    pub goto: bool,
    pub flip: bool,
    pub calibrating: bool,
    pub pulsing: bool,
    pub settling: bool,
    pub own_stop_window: bool,
    pub stop_armed: bool,
    pub slewing: bool,
    pub guiding: bool,
    pub auto_flip: bool,
    pub pad_lease: bool,
    pub polar_turn: bool,
}

/// Every owner that is active now (a Go to and a pad hold can both be, in a test or a race: the predicates are about the set).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(super) struct MotionOwners(u16);

impl MotionOwners {
    pub(super) fn from_facts(f: MotionFacts) -> Self {
        let mut s = MotionOwners(0);
        for (on, o) in [
            (f.pad_window, MotionOwner::Pad), (f.pad_held, MotionOwner::PadHeld), (f.goto, MotionOwner::Goto), (f.flip, MotionOwner::Flip),
            (f.calibrating, MotionOwner::Calibration), (f.pulsing, MotionOwner::GuidePulse), (f.settling, MotionOwner::Settling),
            (f.own_stop_window, MotionOwner::OwnStopWindow), (f.stop_armed, MotionOwner::StopConfirming), (f.slewing, MotionOwner::ReportsSlewing),
            (f.guiding, MotionOwner::Guiding), (f.auto_flip, MotionOwner::AutoFlip), (f.pad_lease, MotionOwner::PadLease), (f.polar_turn, MotionOwner::PolarTurn),
        ] {
            if on { s.0 |= 1 << o as u16; }
        }
        s
    }
    pub(super) fn has(self, o: MotionOwner) -> bool {
        if o == MotionOwner::Idle { self.0 == 0 } else { self.0 & (1 << o as u16) != 0 }
    }
    fn any(self, of: &[MotionOwner]) -> bool { of.iter().any(|o| self.has(*o)) }

    /// A Go to, a flip, a pulse or a calibration took the mount over: the pad's lease must not send its zero-speed stop into it (`step_pad_lease`).
    pub(super) fn blocks_lease_stop(self) -> bool {
        use MotionOwner::*;
        self.any(&[Goto, Flip, GuidePulse, Calibration, PolarTurn])
    }
    /// A move of ours explains "not tracking" (the AM3 reports it for as long as a move lasts), the window after our own stop included (`poll_mount`).
    pub(super) fn explains_tracking_off(self) -> bool {
        use MotionOwner::*;
        self.any(&[Pad, Goto, Flip, GuidePulse, Settling, Calibration, OwnStopWindow, PolarTurn])
    }
    /// A new move of ours: a stop to confirm is void (`verify_our_stop`). The picture settling after a pulse is not a move: a stop of ours given
    /// inside that window is newer than the pulse and is confirmed like any other (ADR 0030; a pulse that comes after it voids it, as before).
    pub(super) fn voids_stop_confirmation(self) -> bool {
        use MotionOwner::*;
        self.any(&[Goto, Flip, GuidePulse, Calibration, PolarTurn])
    }
    /// Anything of ours moves the mount, so that "moving and not ours" does not apply (`verify_our_stop`).
    pub(super) fn is_ours(self) -> bool {
        use MotionOwner::*;
        self.voids_stop_confirmation() || self.any(&[Settling, Pad, PadHeld])
    }
    /// Something of ours is about to move the mount without being asked (a Go to, a flip, the automatic flip, the guider, a pad window or a held axis's
    /// lease): a parked sync read-back is finished first (`settle_sync_readback`).
    pub(super) fn may_move_by_itself(self) -> bool {
        use MotionOwner::*;
        self.any(&[Goto, Flip, AutoFlip, Guiding, Pad, PadLease, PolarTurn])
    }
    /// The position read while this holds says nothing about where the mount stopped (`read_mount_pointing`).
    pub(super) fn pointing_read_is_moving(self) -> bool {
        use MotionOwner::*;
        self.any(&[ReportsSlewing, Pad, PadHeld, Goto, Flip, GuidePulse, Settling, StopConfirming, PolarTurn])
    }
}

impl Engine {
    /// The facts of now, from the state the engine keeps.
    pub(super) fn motion_facts(&self, now: Instant) -> MotionFacts {
        MotionFacts {
            pad_window: now < self.pad.manual_slew_until,
            pad_held: self.pad.axes.iter().any(|a| *a),
            goto: self.goto.state.is_some() || self.park.op.is_some(),
            flip: self.flip.state.is_some(),
            calibrating: matches!(self.guide.state, GuideState::Calibrating(_)),
            pulsing: self.guide.pulse.running(),
            settling: self.guide.pulse.settling(now),
            own_stop_window: self.mnt.own_stop_until.is_some_and(|u| now < u),
            stop_armed: self.pad.stop_watch.is_armed(),
            slewing: self.mnt.state.slewing == Some(true),
            guiding: !matches!(self.guide.state, GuideState::Off),
            auto_flip: self.flip.auto.enabled || self.flip.resume_after_flip.is_some(),
            pad_lease: self.pad.lease.iter().any(|l| l.is_some()),
            polar_turn: self.polar.turn.as_ref().is_some_and(|t| t.running()),
        }
    }
    pub(super) fn motion_owners(&self, now: Instant) -> MotionOwners { MotionOwners::from_facts(self.motion_facts(now)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(bits: u32) -> MotionFacts {
        let b = |i: u32| bits & (1 << i) != 0;
        MotionFacts { pad_window: b(0), pad_held: b(1), goto: b(2), flip: b(3), calibrating: b(4), pulsing: b(5), settling: b(6), own_stop_window: b(7), stop_armed: b(8), slewing: b(9), guiding: b(10), auto_flip: b(11), pad_lease: b(12), polar_turn: b(13) }
    }

    /// Every combination of the thirteen facts (8192), each predicate against the expression it replaced, copied here as the oracle.
    #[test]
    fn each_motion_predicate_equals_the_expression_it_replaced_over_every_combination() {
        for bits in 0..16384u32 {
            let f = facts(bits);
            let o = MotionOwners::from_facts(f);
            // mount.rs step_pad_lease
            assert_eq!(o.blocks_lease_stop(), f.goto || f.flip || f.pulsing || f.calibrating || f.polar_turn, "blocks_lease_stop {f:?}");
            // mount.rs poll_mount: `moving`
            assert_eq!(o.explains_tracking_off(), f.pad_window || f.goto || f.flip || f.pulsing || f.settling || f.calibrating || f.own_stop_window || f.polar_turn, "explains_tracking_off {f:?}");
            // mount.rs verify_our_stop: `new_motion` (the settling window is NOT one: a stop given inside it is confirmed; the one deliberate change
            // of the predicate, the owner's decision of 2026-12-17)
            let new_motion = f.goto || f.flip || f.pulsing || f.calibrating || f.polar_turn;
            assert_eq!(o.voids_stop_confirmation(), new_motion, "voids_stop_confirmation {f:?}");
            // mount.rs verify_our_stop: `ours` (the settling window still counts: a mount that moves then is not "not ours")
            assert_eq!(o.is_ours(), new_motion || f.settling || f.pad_window || f.pad_held, "is_ours {f:?}");
            // mount.rs read_mount_pointing: `moving_now` (`pad` there is the held axes or the window)
            let pad = f.pad_held || f.pad_window;
            assert_eq!(o.pointing_read_is_moving(), f.slewing || pad || f.goto || f.flip || f.pulsing || f.settling || f.stop_armed || f.polar_turn, "pointing_read_is_moving {f:?}");
            // engine.rs `mount_may_move_by_itself` (the held-branch expression: a Go to, a flip, the automatic flip, guiding of any kind, the pad window or a lease)
            assert_eq!(o.may_move_by_itself(), f.goto || f.flip || f.auto_flip || f.guiding || f.pad_window || f.pad_lease || f.polar_turn, "may_move_by_itself {f:?}");
            assert_eq!(o.has(MotionOwner::Idle), bits == 0);
        }
    }
}
