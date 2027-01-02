//! Solar image tracking, mount calibration and guiding.
//!
//! Tracker algorithms (anchor block matching) and the guiding maths are ported
//! from Vidoxide (MIT). Everything here is pure logic with injected time, so it
//! is unit-testable without hardware (ADR 0008).

pub mod aggressiveness;
pub mod bodies;
pub mod collim;
pub mod collimlearn;
pub mod eclipse;
pub mod ephemeris;
pub mod flip;
pub mod focus;
pub mod guiding;
pub mod lunar;
pub mod guidefixture;
pub mod phd2;
pub mod guideanalysis;
pub mod guidefindings;
pub mod guideperiodic;
pub mod guidelog;
pub mod simguide;
pub mod solar;
pub mod starcal;
pub mod stardither;
pub mod guideassist;
pub mod starguide;
pub mod starwatch;
pub mod tracker;

pub use guiding::{AltAzCal, ALTAZ_ZENITH_DEG, ALTAZ_ZENITH_RESUME_DEG, plan_move, move_limit_px, CalAction, CalCause, CalEvent, CalFailure, CalNoRetry, CalRetryReason, CalField, CalReport, Calibration, Calibrator, DeadReckoning, DriftModel, GuideBoost, GuideCommand, GuideParams, Guider};
pub use tracker::{fit_limb_auto, limb_fits, whole_disc_radius, locate_planet, locate_sun, LimbFit, Position, SunLocation, TrackError, Tracker};
