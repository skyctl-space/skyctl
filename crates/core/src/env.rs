// rustflare-legacy:file (the old `RUSTFLARE_*` names are gone since 0.27; this stub only keeps a call in engine.rs compiling)
//! The old `RUSTFLARE_*` environment variables are no longer read (removed in 0.27, ADR 0059).
//!
//! Only `legacy_names_used()` is left, and it always answers "none": `crates/server/src/engine.rs` still calls it (the engine is in its move window,
//! ADR 0068, and no feature pull request touches it). Delete this file, `pub mod env;` in `lib.rs`, the three lines in `load_plan_at_start`
//! and the message `notice.old_environment_names_are_still_used` when the window closes.

/// The old names that were set in this process: always empty now.
pub fn legacy_names_used() -> Vec<String> {
    Vec::new()
}
