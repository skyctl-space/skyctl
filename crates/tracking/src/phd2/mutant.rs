//! A test-only switch that plants one known bug in a ported algorithm, to prove the golden vectors would notice it (plan section 5: each of
//! the boundary mutants must make at least one vector fail). The product never sets a mutant: every algorithm and the output stage start
//! with `None`, and the only way to set one is `set_mutant`, which only the test that checks the vectors calls.
//!
//! This file is SkyCtl's own and holds no PHD2 code.

/// One planted bug. The names say what is changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mutant {
    /// Hysteresis: `|input| < minMove` becomes `<=`.
    HysteresisMinMoveLe,
    /// Resist Switch: `|input| < minMove` becomes `<=`.
    ResistMinMoveLe,
    /// Resist Switch: the fast-switch threshold `3.0 x minMove` becomes `3.01 x`.
    FastSwitchFactor,
    /// Resist Switch: the large excursion test `|input| > thresh` becomes `>=`.
    FastSwitchGe,
    /// Resist Switch: a history entry counts when `|h| > minMove`; becomes `>=`.
    HistoryMinMoveGe,
    /// Resist Switch: `|decHistory| < 3` ("not compelling enough") becomes `<= 3`.
    CompellingLe,
    /// Resist Switch: `|newest| <= |oldest|` ("not getting worse") becomes `<`.
    NotWorseLt,
    /// Output stage: `floor(x + 0.5)` becomes Rust's `round` (half away from zero).
    RoundInsteadOfFloor,
    /// Output stage: the cap `duration > max` becomes `>=`.
    CapGe,
    /// Output stage: the limit alert after 5 counted moves becomes 4.
    LimitCountFour,
}

impl Mutant {
    /// Every mutant of this stage (plan section 5).
    pub const ALL: [Mutant; 10] = [
        Mutant::HysteresisMinMoveLe,
        Mutant::ResistMinMoveLe,
        Mutant::FastSwitchFactor,
        Mutant::FastSwitchGe,
        Mutant::HistoryMinMoveGe,
        Mutant::CompellingLe,
        Mutant::NotWorseLt,
        Mutant::RoundInsteadOfFloor,
        Mutant::CapGe,
        Mutant::LimitCountFour,
    ];
}
