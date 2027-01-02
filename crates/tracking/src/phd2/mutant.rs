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
    /// Low-pass: `|input| < minMove` becomes `<=`.
    LowPassMinMoveLe,
    /// Low-pass: the window starts with nine zeros instead of ten.
    LowPassWindowNine,
    /// Low-pass 2: `|input| < minMove` becomes `<=`.
    LowPass2MinMoveLe,
    /// Low-pass 2: the outlier test `|input| > 4 x minMove` becomes `>=`.
    LowPass2OutlierGe,
    /// Low-pass 2: the fit needs 5 entries instead of 4 (`numpts < 4` becomes `< 5`).
    LowPass2FiveValues,
    /// Low-pass 2: the history is cleared at the third reject in a row instead of the fourth (`> 3` becomes `>= 3`).
    LowPass2RejectsGe,
    /// ZFilter: the Butterworth / Bessel switch `corner < 6` becomes `<= 6`.
    ZFilterCornerLe,
    /// ZFilter: a result under the minimum move, which is not issued, is added to the sum of the corrections all the same.
    ZFilterSumsUnderMinMove,
    /// ZFilter: the refused exposure factor `< 1` becomes `<= 1`.
    ZFilterExpFactorLe,
    /// Output stage: `floor(x + 0.5)` becomes Rust's `round` (half away from zero).
    RoundInsteadOfFloor,
    /// Output stage: the cap `duration > max` becomes `>=`.
    CapGe,
    /// Output stage: the limit alert after 5 counted moves becomes 4.
    LimitCountFour,
}

impl Mutant {
    /// Every mutant of this stage (plan section 5).
    pub const ALL: [Mutant; 19] = [
        Mutant::HysteresisMinMoveLe,
        Mutant::ResistMinMoveLe,
        Mutant::FastSwitchFactor,
        Mutant::FastSwitchGe,
        Mutant::HistoryMinMoveGe,
        Mutant::CompellingLe,
        Mutant::NotWorseLt,
        Mutant::LowPassMinMoveLe,
        Mutant::LowPassWindowNine,
        Mutant::LowPass2MinMoveLe,
        Mutant::LowPass2OutlierGe,
        Mutant::LowPass2FiveValues,
        Mutant::LowPass2RejectsGe,
        Mutant::ZFilterCornerLe,
        Mutant::ZFilterSumsUnderMinMove,
        Mutant::ZFilterExpFactorLe,
        Mutant::RoundInsteadOfFloor,
        Mutant::CapGe,
        Mutant::LimitCountFour,
    ];
}
