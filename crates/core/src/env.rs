// rustflare-legacy:file (this file is the compatibility for the old names: it must say them)
//! The old `RUSTFLARE_*` environment variables, accepted for two minor releases (0.25 and 0.26, removed in 0.27; ADR 0059).
//!
//! One call at the very start of `main`, before any thread exists, copies every `RUSTFLARE_X` that has no `SKYCTL_X` to `SKYCTL_X`. The rest
//! of the program (clap's `env =`, the vendor-library loaders, the engine's switches) then reads only the new names and the loader order stays as
//! it was. A name set under both spellings keeps the new one. The names that were adopted are kept for the log line and for the status bar.

use std::sync::OnceLock;

const OLD: &str = "RUSTFLARE_";
const NEW: &str = "SKYCTL_";
/// The first release without the aliases.
pub const REMOVED_IN: &str = "0.27";

static USED: OnceLock<Vec<String>> = OnceLock::new();

/// What to do with a set of variables: for each old name, the new name, its value, and whether the new name is already set (then the old one
/// is only reported). Pure, so it is tested without touching the process environment.
pub fn plan(vars: &[(String, String)]) -> Vec<(String, String, String, bool)> {
    let has = |n: &str| vars.iter().any(|(k, _)| k == n);
    let mut out: Vec<_> = vars
        .iter()
        .filter_map(|(k, v)| {
            let rest = k.strip_prefix(OLD)?;
            if rest.is_empty() { return None; }
            let new = format!("{NEW}{rest}");
            let new_set = has(&new);
            Some((k.clone(), new, v.clone(), new_set))
        })
        .collect();
    out.sort();
    out
}

/// The line the log gets for one old name.
pub fn deprecation_line(old: &str, new: &str, new_set: bool) -> String {
    if new_set {
        format!("{old} is deprecated and is ignored because {new} is set (the old names are supported until {REMOVED_IN})")
    } else {
        format!("{old} is deprecated, use {new} (supported until {REMOVED_IN})")
    }
}

/// Adopts the old names. Call once, first thing in `main`, before threads start. Returns the log lines (one per old name, in name order).
pub fn adopt_legacy_names() -> Vec<String> {
    let vars: Vec<(String, String)> = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .collect();
    let plan = plan(&vars);
    let mut lines = Vec::new();
    let mut used = Vec::new();
    for (old, new, value, new_set) in plan {
        if !new_set {
            std::env::set_var(&new, &value);
        }
        lines.push(deprecation_line(&old, &new, new_set));
        used.push(old);
    }
    let _ = USED.set(used);
    lines
}

/// The old names that were set in this process (empty when only the new names are used), for the status bar.
pub fn legacy_names_used() -> Vec<String> {
    USED.get().cloned().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(pairs: &[(&str, &str)]) -> Vec<(String, String)> { pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect() }

    #[test]
    fn an_old_name_without_a_new_one_is_adopted() {
        let p = plan(&v(&[("RUSTFLARE_BIND", "0.0.0.0:8099"), ("PATH", "/bin")]));
        assert_eq!(p, vec![("RUSTFLARE_BIND".into(), "SKYCTL_BIND".into(), "0.0.0.0:8099".into(), false)]);
        assert_eq!(deprecation_line("RUSTFLARE_BIND", "SKYCTL_BIND", false), "RUSTFLARE_BIND is deprecated, use SKYCTL_BIND (supported until 0.27)");
    }

    #[test]
    fn the_new_name_wins_when_both_are_set() {
        let p = plan(&v(&[("RUSTFLARE_PASSWORD", "old"), ("SKYCTL_PASSWORD", "new")]));
        assert_eq!(p.len(), 1);
        assert!(p[0].3, "the new name is already set, so the old value is not copied");
        assert!(deprecation_line(&p[0].0, &p[0].1, p[0].3).contains("ignored because SKYCTL_PASSWORD is set"));
    }

    #[test]
    fn nothing_to_do_without_old_names() {
        assert!(plan(&v(&[("SKYCTL_BIND", "x"), ("RUSTFLAREX", "y"), ("RUSTFLARE_", "z")])).is_empty());
    }

    #[test]
    fn adopting_sets_the_new_name_in_the_process() {
        // a name no other test uses
        std::env::set_var("RUSTFLARE_TEST_ONLY_ALIAS_A", "a");
        std::env::set_var("RUSTFLARE_TEST_ONLY_ALIAS_B", "old");
        std::env::set_var("SKYCTL_TEST_ONLY_ALIAS_B", "new");
        let lines = adopt_legacy_names();
        assert!(lines.iter().any(|l| l.starts_with("RUSTFLARE_TEST_ONLY_ALIAS_A is deprecated, use SKYCTL_TEST_ONLY_ALIAS_A")));
        assert_eq!(std::env::var("SKYCTL_TEST_ONLY_ALIAS_A").as_deref(), Ok("a"));
        assert_eq!(std::env::var("SKYCTL_TEST_ONLY_ALIAS_B").as_deref(), Ok("new"));
        std::env::remove_var("RUSTFLARE_TEST_ONLY_ALIAS_A");
        std::env::remove_var("RUSTFLARE_TEST_ONLY_ALIAS_B");
        std::env::remove_var("SKYCTL_TEST_ONLY_ALIAS_A");
        std::env::remove_var("SKYCTL_TEST_ONLY_ALIAS_B");
    }
}
