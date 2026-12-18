//! The flip jump: how far a mount's pointing moves between the two sides of the pier, kept per mount model and site (ADR 0047 point 2, ADR 0079).
//!
//! The mount's own coordinates are not the sky's, and across a meridian flip they shift again (the optical axis is not square to the Dec axis, the
//! polar alignment is not perfect). With the object framed the same way before and after, the part of the shift that belongs to the flip is
//! `mount position after - mount position before` minus what the sky moved in between: the SECOND side's offset minus the FIRST side's, which ADR 0047
//! calls the jump (west minus east). The first real automatic flip (2026-12-18) measured about RA -0.6 and Dec +1.3 degrees; the one of 2026-12-12
//! measured -0.47 and +1.62. The jump is a property of the telescope on the mount, so it is kept apart from the offsets of the sides (which a sync, a
//! plate-solve sync or a new set-up forgets) and used, when it is known, to aim the next flip: the recorded position plus the jump. Never invented:
//! with none known the flip aims where the mount was and searches, as before.
//!
//! Units: degrees; the RA part is already multiplied by cos(dec) (an angle on the sky), like `pointing::Offset`.

use crate::calstore::Side;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// No believable jump is larger than this (degrees): a bigger one means something else was centred.
pub const MAX_JUMP_DEG: f64 = 3.0;
/// A new observation within this distance (degrees) of the kept jump is averaged into it; a bigger change replaces it (another telescope, a
/// remounted tube).
pub const SMOOTH_WITHIN_DEG: f64 = 1.0;
/// The part of a new observation that moves the kept value when it is averaged in.
const SMOOTH: f64 = 0.5;
/// The settings file's key.
const KEY: &str = "flip_jumps";

/// The jump of one mount at one site: west minus east.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Jump {
    pub dra_deg: f64,
    pub ddec_deg: f64,
    /// When it was last learned (Unix seconds) and from how many flips.
    pub at: i64,
    pub n: u32,
}

impl Jump {
    /// Takes one observation (`obs`: west minus east, degrees) into `prev`. None when it is not finite or beyond `MAX_JUMP_DEG`.
    pub fn learn(prev: Option<Jump>, obs: (f64, f64), now: i64) -> Option<Jump> {
        if !(obs.0.is_finite() && obs.1.is_finite()) || obs.0.abs() > MAX_JUMP_DEG || obs.1.abs() > MAX_JUMP_DEG { return None; }
        Some(match prev {
            Some(p) if (obs.0 - p.dra_deg).hypot(obs.1 - p.ddec_deg) <= SMOOTH_WITHIN_DEG => Jump {
                dra_deg: p.dra_deg + (obs.0 - p.dra_deg) * SMOOTH,
                ddec_deg: p.ddec_deg + (obs.1 - p.ddec_deg) * SMOOTH,
                at: now,
                n: p.n.saturating_add(1),
            },
            _ => Jump { dra_deg: obs.0, ddec_deg: obs.1, at: now, n: 1 },
        })
    }

    /// What a flip FROM `side` adds to the mount's position: the jump from the east side to the west, its negative the other way.
    pub fn from(&self, side: Side) -> (f64, f64) {
        match side { Side::East => (self.dra_deg, self.ddec_deg), Side::West => (-self.dra_deg, -self.ddec_deg) }
    }

    /// The jump a flip FROM `side` measured (`shift`: the mount's offset after minus before), as west minus east.
    pub fn observed(side: Side, shift: (f64, f64)) -> (f64, f64) {
        match side { Side::East => shift, Side::West => (-shift.0, -shift.1) }
    }
}

/// The side the mount is on BEFORE a flip started `ha_h` hours (mount's own hour angle, positive past the meridian) after its meridian: the mount
/// is sent over to the other one. A flip is only ever started past the meridian, so this is the east side then; the reverse is kept for a flip
/// from the other side. (`calstore::Side::from_hour_angle` names none within three minutes of the meridian, where a flip starts.)
pub fn side_before(mount_ha_h: f64) -> Side { if mount_ha_h > 0.0 { Side::East } else { Side::West } }

/// The key a jump is kept under: the mount's model and the site, rounded to 0.1 degree (a few kilometres: the same field is the same site).
pub fn key(model: &str, latitude_deg: f64, longitude_deg: f64) -> String {
    format!("{model}@{:.1},{:.1}", latitude_deg, longitude_deg)
}

pub fn load(config: &Path, key: &str) -> Option<Jump> {
    serde_json::from_value(crate::config::read(config).get(KEY)?.get(key)?.clone()).ok()
}

pub fn save(config: &Path, key: &str, jump: &Jump) {
    let (k, v) = (key.to_string(), serde_json::to_value(jump).unwrap_or_default());
    let _ = crate::config::update(config, |m| {
        let mut all = m.get(KEY).and_then(|v| v.as_object().cloned()).unwrap_or_default();
        all.insert(k, v);
        m.insert(KEY.to_string(), serde_json::Value::Object(all));
    });
}

pub fn forget(config: &Path, key: &str) {
    let k = key.to_string();
    let _ = crate::config::update(config, |m| {
        if let Some(mut all) = m.get(KEY).and_then(|v| v.as_object().cloned()) {
            all.remove(&k);
            m.insert(KEY.to_string(), serde_json::Value::Object(all));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: i64 = 1_800_000_000;

    #[test]
    fn the_first_flip_sets_the_jump_and_the_next_averages_into_it() {
        let a = Jump::learn(None, (-0.6, 1.32), T0).unwrap();
        assert_eq!((a.dra_deg, a.ddec_deg, a.n), (-0.6, 1.32, 1));
        let b = Jump::learn(Some(a), (-0.4, 1.52), T0 + 86_400).unwrap();
        assert!((b.dra_deg - -0.5).abs() < 1e-9 && (b.ddec_deg - 1.42).abs() < 1e-9 && b.n == 2, "{b:?}");
        assert_eq!(b.at, T0 + 86_400);
    }

    #[test]
    fn a_very_different_value_replaces_it_and_an_absurd_one_is_refused() {
        let a = Jump::learn(None, (-0.6, 1.32), T0).unwrap();
        let b = Jump::learn(Some(a), (1.0, -1.0), T0 + 10).unwrap();
        assert_eq!((b.dra_deg, b.ddec_deg, b.n), (1.0, -1.0, 1), "another telescope, not a smoothed one");
        assert!(Jump::learn(Some(a), (4.0, 0.0), T0).is_none());
        assert!(Jump::learn(Some(a), (f64::NAN, 0.0), T0).is_none());
    }

    #[test]
    fn the_jump_goes_the_other_way_for_a_flip_from_the_west() {
        let j = Jump { dra_deg: -0.6, ddec_deg: 1.3, at: T0, n: 1 };
        assert_eq!(j.from(Side::East), (-0.6, 1.3));
        assert_eq!(j.from(Side::West), (0.6, -1.3));
        // a flip from the west that shifted the mount by (0.6, -1.3) says the same jump, west minus east
        assert_eq!(Jump::observed(Side::West, (0.6, -1.3)), (-0.6, 1.3));
        assert_eq!(Jump::observed(Side::East, (-0.6, 1.3)), (-0.6, 1.3));
    }

    #[test]
    fn a_flip_is_from_the_side_the_hour_angle_says() {
        assert_eq!(side_before(0.02), Side::East, "past the meridian, not yet turned over");
        assert_eq!(side_before(-0.02), Side::West);
    }

    #[test]
    fn it_is_kept_per_mount_and_site_and_survives_a_restart() {
        let dir = std::env::temp_dir().join(format!("skyctl-flipjump-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let cfg = dir.join("settings.json");
        let _ = std::fs::remove_file(&cfg);
        let (k1, k2) = (key("AM3", 9.9, 84.1), key("AM3", 40.0, -3.7));
        assert_eq!(k1, key("AM3", 9.94, 84.14), "the same field is the same site");
        assert!(load(&cfg, &k1).is_none());
        let j = Jump::learn(None, (-0.6, 1.32), T0).unwrap();
        save(&cfg, &k1, &j);
        assert_eq!(load(&cfg, &k1), Some(j), "a new process reads the same file");
        assert!(load(&cfg, &k2).is_none(), "another site has none");
        assert!(load(&cfg, &key("CEM70", 9.9, 84.1)).is_none(), "another mount has none");
        forget(&cfg, &k1);
        assert!(load(&cfg, &k1).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
