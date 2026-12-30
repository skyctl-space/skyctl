//! The root helper of the Updates page (ADR 0098, decision 4), on the model of the Wi-Fi helper (ADR 0081): the app writes ONE request file in a folder
//! that belongs to its account, starts `skyctl-update@<verb>.service`, and reads the answer file. The helper checks everything itself (the verb is the
//! instance name, the request is a closed schema, a package comes from a fixed list and a version from the repository's own list) and runs `apt-get`
//! with arguments it builds. It never runs a shell and never takes a command line, a path or a URL from the request.
//!
//! This slice has the verb `refresh`: `apt-get update` for the SkyCtl source alone, so apt checks the signature of the repository as for any update.
//!
//! Exit codes: 0 done; 2 refused (the answer file says why); 3 the system failed; 64 not a verb; 77 not run as root.

#![cfg(unix)]


pub mod error;
pub mod model;
pub mod refresh;
pub mod request;
pub mod sys;

use error::Result;
use serde_json::Value;

/// Runs one verb with its (validated) request.
pub fn run_verb(ctx: &sys::Ctx, verb: &str, req: Option<&model::Request>) -> Result<Value> {
    match verb {
        "refresh" => refresh::refresh(ctx, req),
        _ => Err(error::HelperError::new("not_a_verb", "not a verb of the update helper")),
    }
}
