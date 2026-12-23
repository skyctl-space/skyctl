//! The object catalogue the box searches: the pack's deep-sky objects and named stars, the Sun, the Moon and the planets as bodies, and (later, I7)
//! a person's own objects.
//!
//! **Ids** (ADR 0070, the contract between the lists, the page and the Go to): `dso:<primary name>` ("dso:M 31"), `star:<Hipparcos number>`,
//! `body:<Name>` ("body:Moon") and `user:<uuid>` (reserved for the person's own objects; never made here). The server resolves an id to coordinates
//! itself, so a client's coordinates are never trusted.
//!
//! **Ranking** (rule R7): an exact designation of the catalogue ranks before ANY object of a person, even one that copies the designation; after the
//! match tier, a person's object comes after the catalogue's, then the brighter first. The page uses this ranking and adds none of its own.
//!
//! Pure: no I/O, no clock (a body's place is asked for at a time the caller names, in `visibility`, not here).

use crate::pack::{Pack, PackObject};
use std::collections::HashMap;

/// Where an object comes from.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Catalogue,
    User,
}

/// What an object is, by the words the API uses.
pub fn kind_name(type_code: u8) -> &'static str {
    match type_code {
        1 => "galaxy",
        2 => "galaxy_group",
        3 => "globular_cluster",
        4 => "open_cluster",
        5 => "cluster_nebula",
        6 => "planetary_nebula",
        7 => "emission_nebula",
        8 => "reflection_nebula",
        9 => "dark_nebula",
        10 => "nebula",
        11 => "supernova_remnant",
        12 => "star_group",
        13 => "nova",
        _ => "other",
    }
}

/// An object of the sky at its J2000 place, or a body (no coordinates here: they depend on the time and the place).
#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    pub id: String,
    /// The name to show: the proper name when there is one for a star, else the primary designation.
    pub name: String,
    /// Every name and designation, the primary first.
    pub names: Vec<String>,
    pub kind: &'static str,
    /// J2000 right ascension in HOURS and declination in degrees; `None` for a body.
    pub ra_hours: Option<f64>,
    pub dec_deg: Option<f64>,
    pub mag: Option<f64>,
    pub major_arcmin: Option<f64>,
    pub minor_arcmin: Option<f64>,
    pub pa_deg: Option<u16>,
    pub constellation: Option<&'static str>,
    /// A dark nebula's opacity class, 1 (lightest) to 6 (darkest), from Lynds' catalogue; `None` for any other object.
    pub opacity: Option<u8>,
    pub source: Source,
}

impl Object {
    /// The kind group for a filter: `dso`, `star`, `body` or `user`.
    pub fn group(&self) -> &'static str {
        match self.id.split(':').next() {
            Some("dso") => "dso",
            Some("star") => "star",
            Some("body") => "body",
            _ => "user",
        }
    }
}

/// The bodies that can be searched; the id is `body:<name>`.
pub const BODIES: [&str; 9] = ["Sun", "Moon", "Mercury", "Venus", "Mars", "Jupiter", "Saturn", "Uranus", "Neptune"];

/// The comparison form of a name: lower case, letters and digits only, "messier" read as "m", the leading zeros of a catalogue number dropped
/// ("NGC 0224", "ngc224" and "NGC  224" are one key; "Messier 31", "M31" and "m 31" are one key; "Caldwell 14", "C14" and "c 14" are one key).
pub fn key(s: &str) -> String {
    let mut k: String = s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect();
    if let Some(rest) = k.strip_prefix("messier") {
        k = format!("m{rest}");
    } else if let Some(rest) = k.strip_prefix("caldwell").filter(|r| r.starts_with(|c: char| c.is_ascii_digit())) {
        k = format!("c{rest}");
    }
    // letters, then zeros, then digits: drop the zeros
    let letters = k.chars().take_while(|c| c.is_alphabetic()).count();
    if letters > 0 {
        let (head, tail) = k.split_at(k.char_indices().nth(letters).map_or(k.len(), |(i, _)| i));
        let trimmed = tail.trim_start_matches('0');
        if tail.chars().next().is_some_and(|c| c == '0') && trimmed.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            return format!("{head}{trimmed}");
        }
    }
    k
}

/// The words of a name, lower case, split at anything that is not a letter or digit.
fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(|w| w.to_lowercase()).collect()
}

/// Edit distance between `a` and `b`, but only up to `max`: `max + 1` when it is more (the cost is `max` rows, never the whole table).
fn distance_within(a: &[char], b: &[char], max: usize) -> usize {
    if a.len().abs_diff(b.len()) > max {
        return max + 1;
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut cur = vec![i; b.len() + 1];
        let mut row_min = cur[0];
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
            row_min = row_min.min(cur[j]);
        }
        if row_min > max {
            return max + 1;
        }
        prev = cur;
    }
    prev[b.len()]
}

/// One object with what the search compares, made once.
#[derive(Clone, Debug)]
struct Entry {
    obj: Object,
    keys: Vec<String>,
    words: Vec<String>,
    /// The lower-case, single-spaced names joined, for the substring tier.
    flat: String,
}

fn entry(obj: Object) -> Entry {
    let keys = obj.names.iter().map(|n| key(n)).collect();
    let mut w = Vec::new();
    for n in &obj.names {
        w.extend(words(n));
    }
    let flat = obj.names.iter().map(|n| words(n).join(" ")).collect::<Vec<_>>().join("\t");
    Entry { obj, keys, words: w, flat }
}

/// The match tiers, best first.
const TIER_EXACT: u8 = 0;
const TIER_PREFIX: u8 = 1;
const TIER_WORD: u8 = 2;
const TIER_SUBSTRING: u8 = 3;
const TIER_FUZZY: u8 = 4;

/// The longest query the search reads (characters).
pub const MAX_QUERY_CHARS: usize = 64;
/// Fuzzy matching only for queries of 3 to 32 characters, at most 2 edits.
pub const FUZZY_MIN: usize = 3;
pub const FUZZY_MAX: usize = 32;
/// The most edits: one for a query of up to 4 characters, two above. A typing slip is almost never the first letter, so a word must start with the
/// query's first character to count.
pub const FUZZY_DISTANCE: usize = 2;

#[derive(Clone, Debug)]
pub struct Catalogue {
    entries: Vec<Entry>,
    by_id: HashMap<String, usize>,
    /// A key of a name to the entries that have it (the exact tier and the "yours copies a catalogue name" mark).
    by_key: HashMap<String, Vec<usize>>,
    pub pack_version: String,
}

/// A hit with the tier it matched at.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub object: Object,
    pub tier: u8,
    /// A person's object whose name or designation is one of the catalogue's: shown "(yours)" (rule R6).
    pub copies_catalogue: bool,
}

impl Catalogue {
    /// The catalogue of a pack: its objects, its named stars (with every name the pack gives them) and the bodies.
    pub fn from_pack(pack: &Pack) -> Catalogue {
        let mut objs: Vec<Object> = Vec::with_capacity(pack.objects.len() + pack.named_stars.len() + BODIES.len());
        for o in &pack.objects {
            objs.push(dso(o));
        }
        let mut seen_stars = std::collections::HashSet::new();
        for s in &pack.named_stars {
            let Some(names) = pack.star_names.get(&s.id) else { continue };
            if !seen_stars.insert(s.id) {
                continue;
            }
            let list: Vec<String> = names.iter().map(|(_, n)| n.clone()).collect();
            let Some(first) = list.first().cloned() else { continue };
            objs.push(Object {
                id: format!("star:{}", s.id),
                name: first,
                names: list,
                kind: "star",
                ra_hours: Some(s.ra_deg / 15.0),
                dec_deg: Some(s.dec_deg),
                mag: s.mag,
                major_arcmin: None,
                minor_arcmin: None,
                pa_deg: None,
                constellation: None,
                opacity: None,
                source: Source::Catalogue,
            });
        }
        for b in BODIES {
            objs.push(Object {
                id: format!("body:{b}"),
                name: b.to_string(),
                names: vec![b.to_string()],
                kind: if b == "Sun" { "sun" } else if b == "Moon" { "moon" } else { "planet" },
                ra_hours: None,
                dec_deg: None,
                mag: None,
                major_arcmin: None,
                minor_arcmin: None,
                pa_deg: None,
                constellation: None,
                opacity: None,
                source: Source::Catalogue,
            });
        }
        Catalogue::from_objects(objs, pack.manifest.pack_version.clone())
    }

    pub fn from_objects(objs: Vec<Object>, pack_version: String) -> Catalogue {
        let entries: Vec<Entry> = objs.into_iter().map(entry).collect();
        let mut by_id = HashMap::new();
        let mut by_key: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, e) in entries.iter().enumerate() {
            // the first of two objects with one id wins (a pack that repeats a designation does not shadow itself)
            by_id.entry(e.obj.id.clone()).or_insert(i);
            for k in &e.keys {
                by_key.entry(k.clone()).or_default().push(i);
            }
        }
        Catalogue { entries, by_id, by_key, pack_version }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Every object of the catalogue, in the pack's order (the deterministic order the "tonight" list is made from).
    pub fn iter(&self) -> impl Iterator<Item = &Object> {
        self.entries.iter().map(|e| &e.obj)
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The object with this id (`dso:`, `star:` or `body:`); `user:` ids are never here. The id of a deep-sky object is `dso:` and the pack's primary
    /// designation ("dso:NGC 224" for the Andromeda Galaxy, the way skyview names it); any other designation or name that is exactly one object's
    /// ("dso:M 31", "dso:m31") finds it too, and the object's own `id` is the one to keep.
    pub fn get(&self, id: &str) -> Option<&Object> {
        if let Some(&i) = self.by_id.get(id) {
            return Some(&self.entries[i].obj);
        }
        let name = id.strip_prefix("dso:")?;
        let k = key(name);
        let found: Vec<usize> = self.by_key.get(&k)?.iter().copied().filter(|&i| self.entries[i].obj.id.starts_with("dso:")).collect();
        if let [one] = found[..] {
            return Some(&self.entries[one].obj);
        }
        // several carry the name: the one whose PRIMARY designation it is wins when it is only one ("dso:caldwell 14" is the Double Cluster,
        // not NGC 869 that lists it as a cross-reference); otherwise it is ambiguous and nothing is guessed
        let mut own = found.iter().copied().filter(|&i| self.entries[i].keys.first() == Some(&k));
        let first = own.next()?;
        own.next().is_none().then(|| &self.entries[first].obj)
    }

    /// The Caldwell object that `o` is a cross-reference of, when `o` carries a Caldwell number ("C 14") that another catalogue object has as its
    /// primary designation: NGC 869 and NGC 884 are the Double Cluster, which is "C 14" itself. A list that must name each thing once (Tonight)
    /// keeps the Caldwell object and drops these. Only Caldwell numbers do this: the NGC or IC number an emission region carries is no identity.
    pub fn caldwell_twin(&self, o: &Object) -> Option<&Object> {
        let primary = o.names.first()?;
        if primary.starts_with("C ") {
            return None;
        }
        o.names.iter().skip(1).filter(|n| n.starts_with("C ") && n[2..].bytes().all(|b| b.is_ascii_digit()) && n.len() > 2).find_map(|n| {
            let i = *self.by_id.get(&format!("dso:{n}"))?;
            Some(&self.entries[i].obj)
        })
    }

    /// Whether a name or designation is the catalogue's (a person's object that copies it is marked, rule R6).
    pub fn has_name(&self, name: &str) -> bool {
        let k = key(name);
        !k.is_empty() && self.by_key.contains_key(&k)
    }

    /// The best `limit` objects for `query` among the catalogue (and `users`, a person's objects, if any), narrowed by `group` (`dso`, `star`, `body`,
    /// `user`) or by one kind word. An empty query matches nothing. The query is at most [`MAX_QUERY_CHARS`] characters (the caller checks; a longer one
    /// is cut here).
    pub fn search(&self, query: &str, group_or_kind: Option<&str>, limit: usize, users: &[Object]) -> Vec<Hit> {
        let q: String = query.chars().take(MAX_QUERY_CHARS).collect();
        let qk = key(&q);
        let qw = words(&q);
        if qk.is_empty() || limit == 0 {
            return Vec::new();
        }
        let user_entries: Vec<Entry> = users.iter().cloned().map(entry).collect();
        let pass = |o: &Object| group_or_kind.map_or(true, |g| o.group() == g || o.kind == g);
        let mut hits: Vec<(u8, Hit)> = Vec::new();
        let make = |e: &Entry, tier: u8| {
            let copies = e.obj.source == Source::User && e.keys.iter().any(|k| self.by_key.contains_key(k));
            (tier, Hit { object: e.obj.clone(), tier, copies_catalogue: copies })
        };
        let all: Vec<&Entry> = self.entries.iter().chain(user_entries.iter()).filter(|e| pass(&e.obj)).collect();
        for e in &all {
            if let Some(t) = tier_of(e, &qk, &qw) {
                hits.push(make(e, t));
            }
        }
        // fuzzy only when the better tiers did not fill the answer, and only for a query of 3 to 32 characters
        let nq = q.chars().count();
        // a query with a digit is a designation: one wrong digit is another object, not a typing slip, so it is never fuzzy
        if hits.len() < limit && (FUZZY_MIN..=FUZZY_MAX).contains(&nq) && !q.chars().any(|c| c.is_ascii_digit()) {
            let qc: Vec<char> = qk.chars().collect();
            let max_edits = if qc.len() <= 4 { 1 } else { FUZZY_DISTANCE };
            for e in &all {
                if tier_of(e, &qk, &qw).is_some() {
                    continue;
                }
                let close = e.words.iter().chain(e.keys.iter()).any(|w| {
                    let wc: Vec<char> = w.chars().collect();
                    wc.first() == qc.first() && distance_within(&qc, &wc, max_edits) <= max_edits
                });
                if close {
                    hits.push(make(e, TIER_FUZZY));
                }
            }
        }
        // among equal matches the object whose PRIMARY designation is the query comes first: "C 14" is the Double Cluster, then NGC 869 and 884,
        // which only carry it as a cross-reference
        let primary = |o: &Object| o.names.first().is_some_and(|n| key(n) == qk);
        hits.sort_by(|(ta, a), (tb, b)| {
            ta.cmp(tb)
                .then((a.object.source == Source::User).cmp(&(b.object.source == Source::User)))
                .then(primary(&b.object).cmp(&primary(&a.object)))
                .then(a.object.mag.unwrap_or(99.0).partial_cmp(&b.object.mag.unwrap_or(99.0)).unwrap_or(std::cmp::Ordering::Equal))
                .then(a.object.id.cmp(&b.object.id))
        });
        hits.into_iter().take(limit).map(|(_, h)| h).collect()
    }
}

fn tier_of(e: &Entry, qk: &str, qw: &[String]) -> Option<u8> {
    if e.keys.iter().any(|k| k == qk) {
        return Some(TIER_EXACT);
    }
    if e.keys.iter().any(|k| k.starts_with(qk)) {
        return Some(TIER_PREFIX);
    }
    // every word of the query starts a word of the name
    if !qw.is_empty() && qw.iter().all(|w| e.words.iter().any(|x| x.starts_with(w.as_str()))) {
        return Some(TIER_WORD);
    }
    let flat_q = qw.join(" ");
    if !flat_q.is_empty() && e.flat.contains(&flat_q) {
        return Some(TIER_SUBSTRING);
    }
    None
}

/// Whether a name is a catalogue designation ("NGC 224", "M 31", "Sh2-155", "Barnard 33"): letters, then a number, nothing after it but one letter.
fn is_designation(n: &str) -> bool {
    let n = n.trim();
    if !n.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    let Some(i) = n.find(|c: char| c.is_ascii_digit()) else { return false };
    let (head, tail) = n.split_at(i);
    let head = head.trim_end();
    let tail = tail.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    !head.contains(' ') && tail.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-')
}

/// The name an object is SHOWN under ("Andromeda Galaxy (M 31)"): the common name first when the pack has one, then the Messier number or else the
/// primary designation in brackets; with no common name the Messier number comes first, with the primary designation second ("M 81 (NGC 3031)").
/// The id (`dso:<primary>`) and the `names` stay as the pack has them, and the search reads all of them.
pub fn display_name(names: &[String]) -> String {
    let Some(primary) = names.first() else { return String::new() };
    let messier = names.iter().find(|n| n.starts_with("M ") && n[2..].chars().all(|c| c.is_ascii_digit()) && n.len() > 2);
    let common = names.iter().find(|n| !is_designation(n));
    match (common, messier) {
        (Some(c), Some(m)) => format!("{c} ({m})"),
        (Some(c), None) if is_designation(primary) => format!("{c} ({primary})"),
        (Some(c), None) => c.clone(),
        (None, Some(m)) if m != primary => format!("{m} ({primary})"),
        _ => primary.clone(),
    }
}

/// Common names the pack lacks, by Messier number: they are added to the object's names, so it is shown and found under them.
const MISSING_NAMES: [(&str, &str); 1] = [("M 101", "Pinwheel Galaxy")];

fn dso(o: &PackObject) -> Object {
    let mut names = o.names.clone();
    for (messier, common) in MISSING_NAMES {
        if names.iter().any(|n| n == messier) && !names.iter().any(|n| n == common) {
            names.push(common.to_string());
        }
    }
    let primary = o.names.first().cloned().unwrap_or_default();
    Object {
        id: format!("dso:{primary}"),
        name: display_name(&names),
        names,
        kind: kind_name(o.type_code),
        ra_hours: Some(o.ra_deg / 15.0),
        dec_deg: Some(o.dec_deg),
        mag: o.mag,
        major_arcmin: o.major_arcmin,
        minor_arcmin: o.minor_arcmin,
        pa_deg: o.pa_deg,
        constellation: o.constellation,
        opacity: o.opacity,
        source: Source::Catalogue,
    }
}

/// A person's object as the sky sees it (the store of I7 builds these; `id` is `user:<uuid>`).
pub fn user_object(id: String, name: String, ra_hours: f64, dec_deg: f64, kind: &'static str, mag: Option<f64>) -> Object {
    Object {
        id,
        name: name.clone(),
        names: vec![name],
        kind,
        ra_hours: Some(ra_hours),
        dec_deg: Some(dec_deg),
        mag,
        major_arcmin: None,
        minor_arcmin: None,
        pa_deg: None,
        constellation: None,
        opacity: None,
        source: Source::User,
    }
}
