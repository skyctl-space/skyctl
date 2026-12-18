//! A small synthetic pack for tests (the server's route tests use it too): a handful of real, well-known objects and stars at their published J2000 places,
//! written in skyview's pack format 1 with a manifest that carries the right sizes and sha256. It is a TEST SUPPORT module: nothing ships it, nothing in the
//! box reads it. Nothing binary is committed; the bytes are made here.

use crate::pack::{sha256_hex, CONSTELLATIONS};
use std::path::Path;

/// (names with the primary first, RA degrees, Dec degrees, V magnitude, type code, constellation)
pub const OBJECTS: &[(&[&str], f64, f64, f64, u8, &str)] = &[
    // the pack's primary designation first, as OpenNGC and skyview write it ("NGC 224" is the Andromeda Galaxy's id; "M 31" finds it)
    (&["NGC 224", "M 31", "Andromeda Galaxy"], 10.6847, 41.2687, 3.4, 1, "And"),
    (&["NGC 221", "M 32"], 10.6743, 40.8652, 8.1, 1, "And"),
    (&["NGC 1976", "M 42", "Orion Nebula"], 83.8221, -5.3911, 4.0, 7, "Ori"),
    (&["Mel 22", "M 45", "Pleiades"], 56.75, 24.1167, 1.6, 4, "Tau"),
    (&["NGC 5272", "M 3"], 205.5484, 28.3773, 6.2, 3, "CVn"),
    (&["NGC 7099", "M 30"], 325.0922, -23.1799, 7.2, 3, "Cap"),
    (&["NGC 7000", "C 20", "North America Nebula"], 314.6833, 44.3167, 4.0, 7, "Cyg"),
    (&["NGC 6523", "M 8", "Lagoon Nebula"], 270.9208, -24.3867, 6.0, 7, "Sgr"),
    (&["IC 1396", "Elephant's Trunk Nebula"], 324.7, 57.5, 3.5, 5, "Cep"),
    // the Double Cluster is Caldwell 14: OpenNGC has it as its own object and gives the two NGC clusters no number, the pack adds "C 14" to them
    (&["C 14", "Double Cluster", "h & chi Persei"], 35.175, 57.1375, 3.7, 12, "Per"),
    (&["NGC 869", "C 14"], 34.7417, 57.1333, 4.3, 4, "Per"),
    (&["NGC 884", "C 14"], 35.5667, 57.1333, 4.4, 4, "Per"),
];

/// (names with the primary first, RA degrees, Dec degrees, size in arc-minutes (the circle's diameter), type code, opacity class): the second object file of
/// the real pack (`objects-nebulae.svo`): Lynds' dark nebulae and the RCW emission regions have a size and no magnitude.
pub const NEBULAE: &[(&[&str], f64, f64, f64, u8, u8)] = &[
    (&["LDN 1622", "B 33x"], 88.62, 2.1, 23.6, 9, 6),
    (&["LDN 1", "B 1"], 247.1, -16.0, 12.0, 9, 3),
    (&["RCW 38", "Gum 22", "Gum 23", "NGC 9999"], 134.8, -47.5, 40.0, 7, 0),
    (&["RCW 53", "NGC 3372"], 161.0, -59.7, 120.0, 7, 0),
];

/// (Hipparcos number, proper name, Bayer name, RA degrees, Dec degrees, V magnitude)
pub const STARS: &[(u32, &str, &str, f64, f64, f64)] = &[
    (91262, "Vega", "alf Lyr", 279.2347, 38.7837, 0.03),
    (32349, "Sirius", "alf CMa", 101.2872, -16.7161, -1.46),
    (11767, "Polaris", "alf UMi", 37.9546, 89.2641, 1.98),
];

fn ra_q(deg: f64) -> u32 {
    ((deg / 360.0 * 4_294_967_296.0).round() as u64 % 4_294_967_296) as u32
}
fn dec_q(deg: f64) -> u32 {
    ((deg + 90.0) / 180.0 * 4_294_967_295.0).round() as u32
}

/// The second object file: no magnitude, a circle for a size, an opacity class where there is one.
pub fn nebulae_file() -> Vec<u8> {
    let mut strings = Vec::new();
    let mut recs = Vec::new();
    for (names, ra, dec, size, ty, opacity) in NEBULAE {
        let text = names.join("\t");
        let off = strings.len() as u32;
        strings.extend_from_slice(text.as_bytes());
        recs.extend_from_slice(&ra_q(*ra).to_le_bytes());
        recs.extend_from_slice(&dec_q(*dec).to_le_bytes());
        recs.extend_from_slice(&i16::MIN.to_le_bytes());
        let tenths = ((size * 10.0).round() as u16).to_le_bytes();
        recs.extend_from_slice(&tenths);
        recs.extend_from_slice(&tenths);
        recs.extend_from_slice(&0xFFFFu16.to_le_bytes());
        recs.push(*ty);
        recs.push(255);
        recs.extend_from_slice(&off.to_le_bytes());
        recs.extend_from_slice(&(text.len() as u16).to_le_bytes());
        recs.extend_from_slice(&(*opacity as u16).to_le_bytes());
        recs.extend_from_slice(&[0, 0]);
    }
    let mut out = b"SVOB".to_vec();
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(NEBULAE.len() as u32).to_le_bytes());
    out.extend_from_slice(&(strings.len() as u32).to_le_bytes());
    out.extend_from_slice(&recs);
    out.extend_from_slice(&strings);
    out
}

pub fn objects_file() -> Vec<u8> {
    let mut strings = Vec::new();
    let mut recs = Vec::new();
    for (names, ra, dec, mag, ty, con) in OBJECTS {
        let text = names.join("\t");
        let off = strings.len() as u32;
        strings.extend_from_slice(text.as_bytes());
        recs.extend_from_slice(&ra_q(*ra).to_le_bytes());
        recs.extend_from_slice(&dec_q(*dec).to_le_bytes());
        recs.extend_from_slice(&((mag * 1000.0).round() as i16).to_le_bytes());
        recs.extend_from_slice(&1000u16.to_le_bytes());
        recs.extend_from_slice(&500u16.to_le_bytes());
        recs.extend_from_slice(&0xFFFFu16.to_le_bytes());
        recs.push(*ty);
        recs.push(CONSTELLATIONS.iter().position(|c| c == con).unwrap() as u8);
        recs.extend_from_slice(&off.to_le_bytes());
        recs.extend_from_slice(&(text.len() as u16).to_le_bytes());
        recs.extend_from_slice(&[0, 0, 0, 0]);
    }
    let mut out = b"SVOB".to_vec();
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(OBJECTS.len() as u32).to_le_bytes());
    out.extend_from_slice(&(strings.len() as u32).to_le_bytes());
    out.extend_from_slice(&recs);
    out.extend_from_slice(&strings);
    out
}

pub fn names_file() -> Vec<u8> {
    let mut body = Vec::new();
    let mut n = 0u32;
    for (id, proper, bayer, ..) in STARS {
        for (kind, text) in [(0u8, proper), (1u8, bayer)] {
            body.extend_from_slice(&id.to_le_bytes());
            body.push(kind);
            body.push(text.len() as u8);
            body.extend_from_slice(text.as_bytes());
            n += 1;
        }
    }
    let mut out = b"SVNM".to_vec();
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&n.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&body);
    out
}

/// An `SVST` layer of order 1 (48 tiles) with every star in tile 0 (the tile directory is not what the server reads).
pub fn stars_file() -> Vec<u8> {
    let mut out = b"SVST".to_vec();
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&[1, 10, 0, 0]);
    out.extend_from_slice(&(-2000i16).to_le_bytes());
    out.extend_from_slice(&15000i16.to_le_bytes());
    out.extend_from_slice(&(STARS.len() as u32 + 1).to_le_bytes());
    out.extend_from_slice(&48u32.to_le_bytes());
    out.extend_from_slice(&[0u8; 8]);
    for i in 0..48u32 {
        out.extend_from_slice(&(if i == 0 { 0 } else { STARS.len() as u32 + 1 }).to_le_bytes());
        out.extend_from_slice(&[0u8; 8]);
    }
    for (id, _, _, ra, dec, mag) in STARS {
        out.extend_from_slice(&ra_q(*ra).to_le_bytes());
        out.extend_from_slice(&dec_q(*dec).to_le_bytes());
        out.extend_from_slice(&((mag * 1000.0).round() as i16).to_le_bytes());
        out.extend_from_slice(&0i16.to_le_bytes());
        out.extend_from_slice(&id.to_le_bytes());
    }
    // a star with no name: the server keeps only the named ones
    out.extend_from_slice(&ra_q(10.0).to_le_bytes());
    out.extend_from_slice(&dec_q(10.0).to_le_bytes());
    out.extend_from_slice(&(8000i16).to_le_bytes());
    out.extend_from_slice(&0i16.to_le_bytes());
    out.extend_from_slice(&424242u32.to_le_bytes());
    out
}

/// Writes `manifest.json`, `objects.svo`, `objects-nebulae.svo`, `names.svn` and `stars-L0.svs` into `dir` (created if missing).
pub fn write_test_pack(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let files: [(&str, &str, Vec<u8>, i64); 4] = [
        ("objects.svo", "objects", objects_file(), -1),
        ("objects-nebulae.svo", "objects", nebulae_file(), -1),
        ("names.svn", "names", names_file(), -1),
        ("stars-L0.svs", "stars", stars_file(), 0),
    ];
    let mut entries = Vec::new();
    for (path, role, bytes, layer) in &files {
        std::fs::write(dir.join(path), bytes)?;
        entries.push(serde_json::json!({
            "path": path, "role": role, "sha256": sha256_hex(bytes), "bytes": bytes.len(), "spdx": "CC0-1.0",
            "layer": if *layer >= 0 { serde_json::json!(layer) } else { serde_json::Value::Null }
        }));
    }
    let manifest = serde_json::json!({
        "format": "skyview-pack", "format_version": 1, "pack_version": "test.1", "generated": "2026-12-16",
        "name": "skyctl-sky test pack", "notice": "synthetic test pack", "sources": [], "files": entries
    });
    std::fs::write(dir.join("manifest.json"), serde_json::to_vec_pretty(&manifest).unwrap())
}
