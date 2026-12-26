//! The box description (ADR 0095, `docs/reference/box.md`): `/usr/share/nightbase/box.json`, installed by the box's own operating system, Nightbase,
//! which owns its schema and the layer contract. SkyCtl only reads it, and only the ports. A computer without the file declares no power outputs and
//! sees nothing of this feature.

use serde::Deserialize;
use skyctl_core::{clean_text, TextLimit};
use std::path::{Path, PathBuf};

/// Where Nightbase puts it (`SKYCTL_BOX_FILE` names another).
pub const DEFAULT_PATH: &str = "/usr/share/nightbase/box.json";
/// Where Nightbase links each port's PWM channel, by the port's id.
pub const POWER_DIR: &str = "/run/nightbase/power";
/// What each port does at power-on: the real file, in a folder the `power` group may write (a temporary file there, then a rename).
pub const BOOT_CONFIG: &str = "/etc/nightbase/power/power.toml";
/// Where an older Nightbase kept it; a newer one leaves a symlink here to `BOOT_CONFIG`, which is never replaced.
pub const BOOT_CONFIG_OLD: &str = "/etc/nightbase/power.toml";
/// More ports than this are not a box we know: the file is refused (Nightbase's schema says the same).
const MAX_PORTS: usize = 16;

#[derive(Debug, Clone, PartialEq)]
pub struct Port {
    pub id: String,
    pub can_dim: bool,
    /// The port's PWM channel folder.
    pub path: PathBuf,
    /// The software PWM period.
    pub period_ns: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BoxDescription {
    pub id: String,
    pub ports: Vec<Port>,
}

/// Fields SkyCtl does not use (name, partitions, firmware, LEDs, radio, whatever comes later) are ignored.
#[derive(Deserialize)]
struct Raw {
    schema_version: u32,
    id: String,
    #[serde(default)]
    power_outputs: Vec<RawPort>,
}

#[derive(Deserialize)]
struct RawPort {
    id: String,
    kind: String,
    can_dim: bool,
    period_ns: u64,
}

pub fn parse(text: &str) -> Result<BoxDescription, String> {
    let raw: Raw = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if raw.schema_version != 1 {
        return Err(format!("schema_version {} is not one this version reads (1)", raw.schema_version));
    }
    if raw.power_outputs.len() > MAX_PORTS {
        return Err(format!("{} ports, more than the {MAX_PORTS} this version reads", raw.power_outputs.len()));
    }
    let mut ports: Vec<Port> = Vec::new();
    for p in raw.power_outputs {
        // the id becomes a file name
        if p.id.is_empty() || p.id.len() > 16 || !p.id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()) {
            return Err("a port id is not 1 to 16 characters of a-z and 0-9".into());
        }
        if ports.iter().any(|q| q.id == p.id) {
            return Err(format!("two ports are called {}", p.id));
        }
        // a kind this version does not know is not a port it can drive
        if p.kind != "pwm" {
            log::warn!("power port {} is of a kind this version does not drive; it is left out", p.id);
            continue;
        }
        if !(1000..=1_000_000_000).contains(&p.period_ns) {
            return Err(format!("the period of port {} is out of range", p.id));
        }
        ports.push(Port { path: Path::new(POWER_DIR).join(&p.id), id: p.id, can_dim: p.can_dim, period_ns: p.period_ns });
    }
    Ok(BoxDescription { id: clean_text(&raw.id, TextLimit::LABEL), ports })
}

/// The box's description, when it has one that declares ports. A file that cannot be read as one is said in the log and ignored.
pub fn load(path: &Path) -> Option<BoxDescription> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => {
            log::warn!("cannot read the box description {}: {e}", path.display());
            return None;
        }
    };
    match parse(&text) {
        Ok(b) if b.ports.is_empty() => None,
        Ok(b) => Some(b),
        Err(e) => {
            log::warn!("the box description {} is ignored: {e}", path.display());
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fixture is Nightbase's own `boxes/asiair-plus-rk3568/box.json` (`skyctl-space/nightbase`).
    #[test]
    fn nightbases_box_reads() {
        let b = parse(include_str!("../../tests/fixtures/box.json")).unwrap();
        assert_eq!(b.id, "asiair-plus-rk3568");
        assert_eq!(b.ports.len(), 4);
        assert_eq!(b.ports[0], Port { id: "dc1".into(), can_dim: true, path: "/run/nightbase/power/dc1".into(), period_ns: 10_000_000 });
    }

    #[test]
    fn what_is_not_a_box_description_is_refused() {
        let port = |id: &str, period: u64| format!(r#"{{"id":"{id}","kind":"pwm","can_dim":true,"period_ns":{period}}}"#);
        let with = |ports: &str| format!(r#"{{"schema_version":1,"id":"x","power_outputs":[{ports}]}}"#);
        for bad in [
            "{}".to_string(),
            r#"{"schema_version":2,"id":"x"}"#.to_string(),
            with(&port("../dc1", 10_000_000)),
            with(&port("dc1", 1)),
            with(&format!("{},{}", port("dc1", 10_000_000), port("dc1", 10_000_000))),
        ] {
            assert!(parse(&bad).is_err(), "{bad}");
        }
        assert!(load(Path::new("/nonexistent/box.json")).is_none());
    }
}
