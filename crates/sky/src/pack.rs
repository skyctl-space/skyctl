//! Reading the sky data pack (skyview's pack format 1, `docs/pack-format.md` of the skyview repository): the manifest, the deep-sky objects
//! (`SVOB`), the names of stars (`SVNM`) and the stars of a small layer (`SVST`), with every size and sha256 checked first.
//!
//! The reader is written from the format's document alone. It is built to be fed a damaged or hostile file: every count is compared with the bytes that
//! remain before anything is allocated, nothing is indexed without a check, an unknown version is refused, text is cleaned by `skyctl_core::text`
//! and cut, and a bad file is an `Err` and never a panic. The coordinates are 32-bit fixed point, so a corrupt value is still a valid place.
//!
//! No I/O beyond [`Pack::load_dir`], which reads files from a folder the caller names. Nothing here touches the network.

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Component, Path};

/// The largest manifest a reader accepts (1 MiB, the format's rule).
pub const MAX_MANIFEST_BYTES: usize = 1 << 20;
/// More objects than this is a bad file (the base pack has about 13,400).
pub const MAX_OBJECTS: u32 = 200_000;
/// More names than this is a bad file (the base pack has 449).
pub const MAX_NAMES: u32 = 200_000;
/// More stars in a layer that this reader loads whole than this is a bad file (the base layers are 8,809 and 121,173; the deeper ones are read by the page, not here).
pub const MAX_STARS: u32 = 200_000;

#[derive(Debug, Clone, PartialEq)]
pub enum PackError {
    /// The folder has no `manifest.json`, or a file the manifest names is not there.
    Missing(String),
    /// A file whose size or sha256 is not the manifest's.
    Mismatch(String),
    /// A manifest or a binary file that does not follow the format.
    Bad(String),
    Io(String),
}

impl std::fmt::Display for PackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PackError::Missing(s) => write!(f, "missing: {s}"),
            PackError::Mismatch(s) => write!(f, "does not match the manifest: {s}"),
            PackError::Bad(s) => write!(f, "not a valid pack file: {s}"),
            PackError::Io(s) => write!(f, "cannot read: {s}"),
        }
    }
}

impl std::error::Error for PackError {}

#[derive(Debug, Clone, Deserialize)]
pub struct ManifestSource {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub spdx: String,
    #[serde(default)]
    pub attribution: String,
    #[serde(default)]
    pub non_commercial: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ManifestFile {
    pub path: String,
    #[serde(default)]
    pub role: String,
    pub sha256: String,
    pub bytes: u64,
    #[serde(default)]
    pub spdx: String,
    #[serde(default)]
    pub layer: Option<i64>,
    #[serde(default)]
    pub count: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Manifest {
    pub format: String,
    pub format_version: u32,
    pub pack_version: String,
    #[serde(default)]
    pub generated: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub notice: String,
    #[serde(default)]
    pub sources: Vec<ManifestSource>,
    pub files: Vec<ManifestFile>,
}

/// A path the format allows: relative, no empty segment, no `..`, no backslash or colon.
fn safe_path(p: &str) -> bool {
    !p.is_empty()
        && !p.contains('\\')
        && !p.contains(':')
        && Path::new(p).components().all(|c| matches!(c, Component::Normal(_)))
        && !p.split('/').any(|s| s.is_empty())
}

impl Manifest {
    /// Parses and validates a manifest as the format's section 3 says: its `format`, a version it knows, safe paths, no duplicate path, at most 1 MiB.
    pub fn parse(bytes: &[u8]) -> Result<Manifest, PackError> {
        if bytes.len() > MAX_MANIFEST_BYTES {
            return Err(PackError::Bad("the manifest is over 1 MiB".into()));
        }
        let m: Manifest = serde_json::from_slice(bytes).map_err(|e| PackError::Bad(format!("manifest: {e}")))?;
        if m.format != "skyview-pack" {
            return Err(PackError::Bad(format!("manifest format {:?}", m.format.chars().take(40).collect::<String>())));
        }
        if m.format_version != 1 {
            return Err(PackError::Bad(format!("manifest format_version {} is not one this reader knows", m.format_version)));
        }
        let mut seen = std::collections::HashSet::new();
        for f in &m.files {
            if !safe_path(&f.path) {
                return Err(PackError::Bad("the manifest names an unsafe path".into()));
            }
            if !seen.insert(f.path.as_str()) {
                return Err(PackError::Bad("the manifest names a path twice".into()));
            }
            if f.sha256.len() != 64 || !f.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(PackError::Bad("a sha256 in the manifest is not 64 hex digits".into()));
            }
        }
        Ok(m)
    }
}

/// The sha256 of `bytes` as lower-case hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let d = Sha256::digest(bytes);
    d.iter().map(|b| format!("{b:02x}")).collect()
}

/// A deep-sky object as the pack carries it.
#[derive(Debug, Clone, PartialEq)]
pub struct PackObject {
    pub ra_deg: f64,
    pub dec_deg: f64,
    /// Johnson V, `None` when the pack says unknown.
    pub mag: Option<f64>,
    pub major_arcmin: Option<f64>,
    pub minor_arcmin: Option<f64>,
    pub pa_deg: Option<u16>,
    /// The format's type code, 0 to 13 (an unknown code is 0).
    pub type_code: u8,
    /// The IAU abbreviation of the constellation ("And"), `None` when unknown.
    pub constellation: Option<&'static str>,
    /// The opacity class of a dark nebula of Lynds' catalogue, 1 (lightest) to 6 (darkest); `None` for anything else or when unknown.
    pub opacity: Option<u8>,
    /// The identifiers and names, the primary first; each cleaned and at most 64 characters.
    pub names: Vec<String>,
}

/// A star of a layer.
#[derive(Debug, Clone, PartialEq)]
pub struct PackStar {
    pub ra_deg: f64,
    pub dec_deg: f64,
    pub mag: Option<f64>,
    /// Hipparcos number (the manifest's `star_id_scheme` is HIP).
    pub id: u32,
}

/// What the server reads of a pack.
#[derive(Debug, Clone)]
pub struct Pack {
    pub manifest: Manifest,
    pub objects: Vec<PackObject>,
    /// Star number to its names, the proper name first (kind 0), then Bayer and Flamsteed.
    pub star_names: HashMap<u32, Vec<(u8, String)>>,
    /// The stars that have a name (at most one per name entry), from every star layer of the manifest.
    pub named_stars: Vec<PackStar>,
}

impl Pack {
    /// Reads `<dir>/manifest.json` and the files the server uses: `role: objects` (required), `role: names` and the `role: stars` layers (optional: a
    /// pack without them still has its objects). Each file's size and sha256 are checked against the manifest BEFORE it is parsed.
    pub fn load_dir(dir: &Path) -> Result<Pack, PackError> {
        let mb = std::fs::read(dir.join("manifest.json")).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => PackError::Missing("manifest.json".into()),
            _ => PackError::Io(format!("manifest.json: {e}")),
        })?;
        let manifest = Manifest::parse(&mb)?;
        let read = |f: &ManifestFile| -> Result<Vec<u8>, PackError> {
            if f.bytes > 64 * 1024 * 1024 {
                return Err(PackError::Bad(format!("{} is over 64 MiB", f.path)));
            }
            let b = std::fs::read(dir.join(&f.path)).map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => PackError::Missing(f.path.clone()),
                _ => PackError::Io(format!("{}: {e}", f.path)),
            })?;
            if b.len() as u64 != f.bytes || !sha256_hex(&b).eq_ignore_ascii_case(&f.sha256) {
                return Err(PackError::Mismatch(f.path.clone()));
            }
            Ok(b)
        };
        let of = |role: &str| manifest.files.iter().filter(|f| f.role == role).collect::<Vec<_>>();
        let obj_files = of("objects");
        let Some(of0) = obj_files.first() else {
            return Err(PackError::Missing("the manifest lists no objects file".into()));
        };
        // every file with the role `objects` (the base pack has two: OpenNGC's, and the dark nebulae and emission regions), in the manifest's order
        let mut objects = parse_objects(&read(of0)?)?;
        for f in &obj_files[1..] {
            objects.extend(parse_objects(&read(f)?)?);
        }
        if objects.len() > MAX_OBJECTS as usize {
            return Err(PackError::Bad(format!("the object files hold {} objects", objects.len())));
        }
        let mut star_names = HashMap::new();
        if let Some(nf) = of("names").first() {
            star_names = parse_names(&read(nf)?)?;
        }
        // the stars of every layer the manifest lists, of which only those that have a name are kept (search by name needs no others; the page reads
        // the layers itself for the map): a handful of thousand records at most stay in memory
        let mut named_stars = Vec::new();
        for sf in of("stars") {
            let all = parse_stars(&read(sf)?)?;
            named_stars.extend(all.into_iter().filter(|s| star_names.contains_key(&s.id)));
        }
        Ok(Pack { manifest, objects, star_names, named_stars })
    }
}

fn le16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}
fn le32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// Right ascension in degrees of a fixed-point value, `[0, 360)`.
pub fn ra_deg_of(q: u32) -> f64 {
    q as f64 * 360.0 / 4_294_967_296.0
}
/// Declination in degrees of a fixed-point value, `[-90, 90]`.
pub fn dec_deg_of(q: u32) -> f64 {
    q as f64 / 4_294_967_295.0 * 180.0 - 90.0
}

fn header(b: &[u8], magic: &[u8; 4]) -> Result<(), PackError> {
    if b.get(..4) != Some(&magic[..]) {
        return Err(PackError::Bad(format!("not a {} file", String::from_utf8_lossy(magic))));
    }
    match le16(b, 4) {
        Some(1) => Ok(()),
        Some(v) => Err(PackError::Bad(format!("{} version {v} is not one this reader knows", String::from_utf8_lossy(magic)))),
        None => Err(PackError::Bad("a file shorter than its header".into())),
    }
}

/// The 88 IAU constellations in the order of the format (alphabetical by the full name).
pub const CONSTELLATIONS: [&str; 88] = [
    "And", "Ant", "Aps", "Aqr", "Aql", "Ara", "Ari", "Aur", "Boo", "Cae", "Cam", "Cnc", "CVn", "CMa", "CMi", "Cap", "Car", "Cas", "Cen", "Cep", "Cet", "Cha",
    "Cir", "Col", "Com", "CrA", "CrB", "Crv", "Crt", "Cru", "Cyg", "Del", "Dor", "Dra", "Equ", "Eri", "For", "Gem", "Gru", "Her", "Hor", "Hya", "Hyi", "Ind",
    "Lac", "Leo", "LMi", "Lep", "Lib", "Lup", "Lyn", "Lyr", "Men", "Mic", "Mon", "Mus", "Nor", "Oct", "Oph", "Ori", "Pav", "Peg", "Per", "Phe", "Pic", "Psc",
    "PsA", "Pup", "Pyx", "Ret", "Sge", "Sgr", "Sco", "Scl", "Sct", "Ser", "Sex", "Tau", "Tel", "Tri", "TrA", "Tuc", "UMa", "UMi", "Vel", "Vir", "Vol", "Vul",
];

/// Parses an `SVOB` file.
pub fn parse_objects(b: &[u8]) -> Result<Vec<PackObject>, PackError> {
    header(b, b"SVOB")?;
    let short = || PackError::Bad("SVOB is shorter than it says".into());
    let count = le32(b, 8).ok_or_else(short)?;
    let strings_len = le32(b, 12).ok_or_else(short)? as usize;
    if count > MAX_OBJECTS {
        return Err(PackError::Bad(format!("SVOB says {count} objects")));
    }
    let recs_at = 16usize;
    let recs_len = (count as usize).checked_mul(28).ok_or_else(short)?;
    let strings_at = recs_at.checked_add(recs_len).ok_or_else(short)?;
    if strings_at.checked_add(strings_len).map_or(true, |end| end > b.len()) {
        return Err(short());
    }
    let strings = &b[strings_at..strings_at + strings_len];
    let mut out = Vec::with_capacity(count as usize);
    for i in 0..count as usize {
        let r = &b[recs_at + i * 28..recs_at + (i + 1) * 28];
        let (ra_q, dec_q) = (le32(r, 0).ok_or_else(short)?, le32(r, 4).ok_or_else(short)?);
        let mag = i16::from_le_bytes([r[8], r[9]]);
        let major = le16(r, 10).ok_or_else(short)?;
        let minor = le16(r, 12).ok_or_else(short)?;
        let pa = le16(r, 14).ok_or_else(short)?;
        let (ty, con) = (r[16], r[17]);
        let off = le32(r, 18).ok_or_else(short)? as usize;
        let len = le16(r, 22).ok_or_else(short)? as usize;
        // the first spare field of the record (format section 7): the opacity class of a dark nebula, 0 unknown
        let opacity = le16(r, 24).ok_or_else(short)?;
        let Some(text) = off.checked_add(len).and_then(|end| strings.get(off..end)) else { continue };
        let text = String::from_utf8_lossy(text);
        let names: Vec<String> = text
            .split('\t')
            .map(|n| skyctl_core::text::clean_text(n, skyctl_core::text::TextLimit::LABEL))
            .filter(|n| !n.is_empty())
            .take(24)
            .collect();
        // a record with no name cannot be found or shown: skipped, not invented (the format's safety rules)
        if names.is_empty() {
            continue;
        }
        out.push(PackObject {
            ra_deg: ra_deg_of(ra_q),
            dec_deg: dec_deg_of(dec_q),
            mag: (mag != i16::MIN).then(|| mag as f64 / 1000.0),
            major_arcmin: (major != 0).then(|| major as f64 / 10.0),
            minor_arcmin: (minor != 0).then(|| minor as f64 / 10.0),
            pa_deg: (pa != 0xFFFF).then_some(pa),
            type_code: if ty <= 13 { ty } else { 0 },
            constellation: CONSTELLATIONS.get(con as usize).copied(),
            opacity: (1..=6).contains(&opacity).then_some(opacity as u8),
            names,
        });
    }
    Ok(out)
}

/// Parses an `SVNM` file: star number to its names (kind 0 proper, 1 Bayer, 2 Flamsteed; others are kept and sorted last).
pub fn parse_names(b: &[u8]) -> Result<HashMap<u32, Vec<(u8, String)>>, PackError> {
    header(b, b"SVNM")?;
    let short = || PackError::Bad("SVNM is shorter than it says".into());
    let count = le32(b, 8).ok_or_else(short)?;
    if count > MAX_NAMES {
        return Err(PackError::Bad(format!("SVNM says {count} names")));
    }
    let mut at = 16usize;
    let mut out: HashMap<u32, Vec<(u8, String)>> = HashMap::new();
    for _ in 0..count {
        let id = le32(b, at).ok_or_else(short)?;
        let kind = *b.get(at + 4).ok_or_else(short)?;
        let len = *b.get(at + 5).ok_or_else(short)? as usize;
        let text = b.get(at + 6..at + 6 + len).ok_or_else(short)?;
        at += 6 + len;
        let name = skyctl_core::text::clean_text(&String::from_utf8_lossy(text), skyctl_core::text::TextLimit::LABEL);
        if !name.is_empty() {
            out.entry(id).or_default().push((kind, name));
        }
    }
    for v in out.values_mut() {
        v.sort_by_key(|(k, _)| *k);
    }
    Ok(out)
}

/// Parses a whole `SVST` file (a layer that is small enough to load whole: the named stars; the deep layers are read tile by tile by the page).
pub fn parse_stars(b: &[u8]) -> Result<Vec<PackStar>, PackError> {
    header(b, b"SVST")?;
    let short = || PackError::Bad("SVST is shorter than it says".into());
    let star_count = le32(b, 16).ok_or_else(short)?;
    let tile_count = le32(b, 20).ok_or_else(short)? as usize;
    if star_count > MAX_STARS {
        return Err(PackError::Bad(format!("SVST says {star_count} stars")));
    }
    let order = *b.get(8).ok_or_else(short)?;
    if order > 9 || tile_count != 12usize << (2 * order as usize) {
        return Err(PackError::Bad("SVST tile count and order disagree".into()));
    }
    let recs_at = 32usize.checked_add(tile_count.checked_mul(12).ok_or_else(short)?).ok_or_else(short)?;
    let end = recs_at.checked_add((star_count as usize).checked_mul(16).ok_or_else(short)?).ok_or_else(short)?;
    if end > b.len() {
        return Err(short());
    }
    let mut out = Vec::with_capacity(star_count as usize);
    for i in 0..star_count as usize {
        let r = &b[recs_at + i * 16..recs_at + (i + 1) * 16];
        let mag = i16::from_le_bytes([r[8], r[9]]);
        out.push(PackStar {
            ra_deg: ra_deg_of(le32(r, 0).ok_or_else(short)?),
            dec_deg: dec_deg_of(le32(r, 4).ok_or_else(short)?),
            mag: (mag != i16::MIN).then(|| mag as f64 / 1000.0),
            id: le32(r, 12).ok_or_else(short)?,
        });
    }
    Ok(out)
}
