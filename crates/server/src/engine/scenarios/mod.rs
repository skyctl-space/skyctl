//! The scenario harness and the golden files of the engine (the safety net of the engine refactor).
//!
//! A scenario drives the real engine on the simulators through `spawn_with_sky`, waits on conditions (never on times), and records what the
//! engine DID: the decisions in its event journal, the commands it sent to the mount and to the camera, the shape of its status at named
//! checkpoints and the files it wrote. Each is compared with a golden file under `crates/server/tests/golden/<scenario>/`; a refactor
//! step that is meant to change nothing must leave every golden as it is. See `docs/project/development.md` ("Golden files of the engine").
//!
//! `RECORD_GOLDENS=1 cargo test -p skyctl-server scenarios` rewrites the files; a changed golden needs a stated reason in the pull request.

mod api_shapes;
mod camera_thread;
mod cases;
mod goto_guard;
mod guide_log_routes;
mod hand_search;
mod harness;
mod ledger;
mod motion_intent;
mod night_by_hand;
mod mount_stop;
mod pointing_after_goto;
mod pointing_reset;
mod polar_run;
mod polar_turn;
mod reconnect_visible;
mod refusals;

pub(super) use harness::{camera_hook, wrap_camera};
pub(super) use ledger::{arrive, fate, fate_capture};
