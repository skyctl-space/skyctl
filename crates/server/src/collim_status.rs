//! What the collimation aid says in the status (`status.collimation`, while it runs; `status.collimation_saved`, when an optical setup has a learning).
//! The words are the page's: the server sends the state, numbers and codes, never a sentence (ADR 0053).

use serde::Serialize;
use skyctl_tracking::collim::{Circle, Size};
use skyctl_tracking::collimlearn::Confidence;

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct CollimationStatus {
    /// `measure` (the first number, before a choice), `teach`, `live`, `measure_only`, `done`.
    pub flow: &'static str,
    /// What the panel leads with: `finding`, `defocus`, `measuring`, `teaching`, `live`, `off_axis`, `done`, `measure_only`.
    pub phase: &'static str,
    /// The optical setup's type of telescope (`newtonian`, `sct`, `refractor`, `maksutov`, `other`) and the optical setup's name.
    pub telescope: String,
    pub setup: Option<String>,
    /// What the star test adjusts: `primary`, `secondary` or `none` (measure only).
    pub adjusts: &'static str,
    pub has_screws: bool,
    /// Windows measured so far and how many frames the last one averaged.
    pub windows: u32,
    pub frames: u32,
    /// Something the person should fix: `no_star`, `no_shadow`, `clipped`, `soft`, `defocus_more`, `defocus_less`, `ring_size` (a Newtonian's ring is not the size the readings started at).
    pub warn: Option<&'static str>,
    pub ring: Option<RingStatus>,
    /// The disc's diameter in pixels even when the shadow could not be fitted (what "defocus more" is judged by).
    pub disc_px: Option<f64>,
    pub star: Option<StarStatus>,
    pub offset: Option<OffsetStatus>,
    pub noise_pct: f64,
    pub goal_pct: f64,
    pub collimated: bool,
    pub teach: Option<TeachStatus>,
    pub learning: LearningStatus,
    pub next: Option<NextTurn>,
    pub last_turn: Option<LastTurn>,
    pub history: Vec<HistoryPoint>,
    pub turns: u32,
    pub before: Option<SavedRing>,
    pub after: Option<SavedRing>,
    /// Counts up with every new averaged ring: `GET /api/collimation/ring.png?seq=` is the picture of it.
    pub ring_seq: u64,
    /// The size of the window the ring picture covers (pixels, square).
    pub window_px: u32,
    pub started_unix: f64,
    /// A one-off thing that happened (`flipped`, `teach_again`, `rotated`), until the next one.
    pub notice: Option<NoticeStatus>,
    /// A Newtonian is taught and corrected on one side of focus and judged on the average of both (owner, 2026-12-28).
    pub two_side: bool,
    /// The ring size (pixels across) the readings were started at: a Newtonian's readings are only taken at the same size.
    pub ref_disc_px: Option<f64>,
    pub side_check: Option<SideCheckStatus>,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct SideCheckStatus {
    /// `other_side` (defocus to the other side, then take the reading) or `back` (the average was not near zero: go back to the first side).
    pub stage: &'static str,
    /// The two readings and their average, per cent of the radius in picture directions.
    pub first: [f64; 2],
    pub second: Option<[f64; 2]>,
    pub avg_pct: Option<f64>,
    pub goal_pct: f64,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct RingStatus {
    /// The two fitted circles, in the window's own pixels (the window is `window_px` square, the star in its middle).
    pub disc: Circle,
    pub shadow: Circle,
    pub disc_px: f64,
    pub shadow_px: f64,
    pub size: Size,
    pub band: [f64; 2],
    pub softness: f64,
    pub clipped: bool,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct StarStatus {
    /// Where the star is in the camera's frame.
    pub x: f64,
    pub y: f64,
    pub off_px: f64,
    pub limit_px: f64,
    pub on_axis: bool,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct OffsetStatus {
    pub pct: f64,
    pub dx_pct: f64,
    pub dy_pct: f64,
    /// The number is not trusted now (off the axis, a soft edge): the page greys it.
    pub greyed: bool,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct TeachStatus {
    /// 1 to 4 (mark, A, B, C), and 4.
    pub step: u32,
    pub of: u32,
    /// `mark`, `turn` or `learned`.
    pub kind: &'static str,
    pub screw: Option<String>,
    /// The turn asked for, in quarter turns (1 a quarter turn, 2 a half turn).
    pub quarters: f64,
    /// The shadow has moved and is settling: no button is needed.
    pub watching: bool,
    pub moved_pct: f64,
    /// The last turn moved it less than three times the noise: a half turn is asked.
    pub small: bool,
    /// The offset before the turn and the shadow's trail since (per cent of the radius).
    pub before: Option<[f64; 2]>,
    pub trail: Vec<[f64; 2]>,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct Letter {
    pub id: String,
    pub vector: Option<[f64; 2]>,
    pub mag_pct: f64,
    /// Words for the direction a clockwise quarter turn pushes the shadow: `right`, `left`, `up`, `down`, and a second one when it is a diagonal.
    pub dir: Vec<&'static str>,
    pub learned: bool,
    pub predicted: bool,
    pub turns: u32,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct LearningStatus {
    pub letters: Vec<Letter>,
    pub confidence: Confidence,
    /// The learning came from an earlier session and has not been checked by a turn yet.
    pub reused: bool,
    pub learned_unix: Option<f64>,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct NextTurn {
    pub screw: String,
    /// In quarter turns, positive clockwise.
    pub quarters: f64,
    pub clockwise: bool,
    pub tighten: bool,
    pub from_pct: f64,
    pub expect_pct: f64,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct LastTurn {
    pub screw: String,
    pub quarters: f64,
    pub before_pct: f64,
    pub after_pct: f64,
    /// What the turn was expected to leave.
    pub expected_pct: f64,
    /// `as_learned`, `missed` or `first_use` (C of a Newtonian was a prediction until now).
    pub verdict: &'static str,
    pub worse: bool,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct HistoryPoint {
    pub pct: f64,
    pub worse: bool,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct SavedRing {
    pub name: String,
    pub pct: f64,
    pub at_unix: f64,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct NoticeStatus {
    pub key: &'static str,
    pub screw: Option<String>,
    /// Counts up so the page can tell a new notice from the last one.
    pub n: u32,
}

/// What an optical setup remembers of collimation, for the row of the Focus tab when nothing runs.
#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct CollimationSaved {
    pub setup: Option<String>,
    pub telescope: String,
    pub learned_unix: Option<f64>,
    pub last_pct: Option<f64>,
}
