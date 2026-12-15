//! The roles and the table from a route's safety tag to the lowest role that may call it (ADR 0065).
//!
//! Two roles today: `device` (a paired device or a script's token) and `admin` (signed in with the password). The enum is ordered by
//! privilege, so an `Observer` (below `Device`, for the fleet and open-observer work) is a new value and a change of [`min_role`], not a
//! rewrite. While the box has no password every caller is an admin.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// A paired device or a token: everything except the security routes.
    Device,
    /// Signed in with the password: everything.
    Admin,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Device => "device",
            Role::Admin => "admin",
        }
    }

    pub fn parse(s: &str) -> Option<Role> {
        match s {
            "device" => Some(Role::Device),
            "admin" => Some(Role::Admin),
            _ => None,
        }
    }

    /// The letter in a token (`sk_d_...`).
    pub fn letter(self) -> char {
        match self {
            Role::Device => 'd',
            Role::Admin => 'a',
        }
    }

    /// May this role call a route that needs at least `min`?
    pub fn allows(self, min: Role) -> bool {
        self >= min
    }
}

/// Every safety tag a route may carry (the file `crates/server/data/api-routes.json`).
pub const TAGS: [&str; 8] = ["read", "debug", "session", "settings", "moves", "destructive", "test", "security"];

/// The lowest role that may call a route with this tag; `None` for a tag that is not in the table (the build fails on such a route).
/// `test` routes also exist only with `SKYCTL_TEST_ROUTES=1`, whatever the role (the router answers 404 otherwise).
pub fn min_role(tag: &str) -> Option<Role> {
    match tag {
        "read" | "debug" | "session" | "settings" | "moves" | "destructive" | "test" => Some(Role::Device),
        "security" => Some(Role::Admin),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tag_resolves_and_only_security_needs_an_admin() {
        for t in TAGS {
            let m = min_role(t).unwrap_or_else(|| panic!("{t} has no role"));
            assert_eq!(m == Role::Admin, t == "security", "{t}");
        }
        assert_eq!(min_role("control"), None);
        assert_eq!(min_role(""), None);
    }

    #[test]
    fn an_admin_may_do_what_a_device_may_and_not_the_other_way_round() {
        assert!(Role::Admin.allows(Role::Device));
        assert!(Role::Admin.allows(Role::Admin));
        assert!(Role::Device.allows(Role::Device));
        assert!(!Role::Device.allows(Role::Admin));
        assert_eq!(Role::parse("device"), Some(Role::Device));
        assert_eq!(Role::parse("controller"), None);
        assert_eq!(Role::parse("observer"), None);
    }
}
