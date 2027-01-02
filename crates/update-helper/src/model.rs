//! The verbs and the request (a closed schema: an unknown key refuses the whole request).

use serde::Deserialize;

/// The verbs the app may start (the polkit rule names exactly these units).
pub const APP_VERBS: &[&str] = &["refresh", "install", "pin", "unpin"];
/// Verbs systemd starts by itself: at boot, finish or undo an install that a power cut stopped.
pub const SYSTEM_VERBS: &[&str] = &["boot-check"];
pub const MAX_REQUEST_BYTES: u64 = 8 * 1024;

pub fn is_verb(v: &str) -> bool {
    APP_VERBS.contains(&v) || SYSTEM_VERBS.contains(&v)
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub v: u32,
    pub verb: String,
    /// the request's id, for the app to match an answer with its request: letters, digits and dashes, 40 at most
    #[serde(default)]
    pub id: Option<String>,
    /// `install`: `update` or `go_back`
    #[serde(default)]
    pub mode: Option<String>,
    /// `install`: the packages and versions to install (the app's `skyctl`, and the packages that go with it when going back to a set)
    #[serde(default)]
    pub targets: Vec<Target>,
    /// `install`, going back: `copy` (the settings copy taken when that version was left) or `keep` (today's settings)
    #[serde(default)]
    pub restore: Option<String>,
    /// `install`: the versions the person marked good, whose installers are kept
    #[serde(default)]
    pub good: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub package: String,
    pub version: String,
}

impl Request {
    /// What every verb needs: the version of the schema, the verb it was written for (the same as the unit's instance), a sane id.
    pub fn validate(&self, verb: &str) -> Result<(), crate::error::HelperError> {
        if self.v != 1 {
            return Err(crate::error::HelperError::invalid("v", "unknown request version"));
        }
        if self.verb != verb {
            return Err(crate::error::HelperError::invalid("verb", "the request was written for another verb"));
        }
        if self.targets.len() > 8 || self.good.len() > 64 {
            return Err(crate::error::HelperError::invalid("targets", "too many entries"));
        }
        if let Some(id) = &self.id {
            if id.is_empty() || id.len() > 40 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                return Err(crate::error::HelperError::invalid("id", "not an id"));
            }
        }
        Ok(())
    }
}
