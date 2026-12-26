//! Import and export of observation lists (milestone I8 of the sky plan; ADR 0070 T1 to T3, R1, R5 and R7).
//!
//! | route | tag |
//! |---|---|
//! | `GET /api/sky/lists/{uuid}/export?format=csv\|json` | `read` (no side effect) |
//! | `POST /api/sky/lists/import` (`?dry_run=true`) | `settings` |
//!
//! **One reader, on the server.** The browser never parses a file: it sends the bytes (`text/csv` or `application/json`, 1 MiB) and shows what this reader
//! made of them. `dry_run=true` returns what would be created and saves nothing; the same request without it creates **a new list** (never an overwrite,
//! every id is made by the box) and, only with `create_objects=true`, the new objects of the person's own that its rows need.
//!
//! **CSV**: the first row is the header (required). Columns are found by name, case and punctuation ignored; the others are dropped at the door (not kept,
//! not logged, their number is reported). A column may be there once (two that mean the same thing are refused). The columns:
//! `name`, `id` (a designation: `M 31`, `NGC 224`, or `dso:NGC 224`, `star:32349`, `body:Moon`, `user:<uuid>` of an object that is already there; also
//! `catalogue entry`, `designation`), `ra`, `dec`, `type`, `magnitude`, `note`, `size_arcmin`. Also read: Telescopius' `Catalogue Entry`, `Familiar Name`,
//! `Right Ascension (j2000)` and `Declination (j2000)`.
//! **The unit of the right ascension comes from the header**: `ra_deg` / `RA (degrees)` is degrees, `ra_hours` / `RA (hours)` / `RA (h)` is hours; a bare
//! `ra` / `Right Ascension` holds sexagesimal text (`05:34:32`, `05h 34m 32s`: hours, unless it carries a degree sign) or a decimal number that is
//! **ambiguous**: the dry run says so (`ra_unit.needed`, with the range of the numbers) and the import is refused until the request says `ra_unit=hours`
//! or `ra_unit=degrees`. Never guessed. A declination is degrees (`-5.39`, `-05:23:28`, `-05 23 28`, `-5°23'28"`). Everything is J2000.
//!
//! **A name is not a coordinate**: a row whose `id` or `name` is a designation of the catalogue (or a body) becomes the catalogue's own object and the
//! coordinates in the file are ignored (counted, `coords_ignored`); only a row the catalogue does not know, with a position, and only with
//! `create_objects=true`, becomes an object of the person's own (marked `import`). A row that names an object already there (`user:<uuid>`, or the same
//! name and place within an arcsecond) uses it. Nothing here resolves anything on the request's thread: the reading and the catalogue lookups run in the
//! sky's pool (`429` when its queue is full, `503` while a recording runs), the saving is the store's (one write for the rate limit).
//!
//! **JSON**: `{"format": "skyctl-list", "version": 1, "name", "items": [{"ref", "note"}], "objects": [...]}` as the export writes it; `objects` are the
//! person's own objects the items name by `user:<uuid>`, and only those are read (an object no item names is ignored). A `version` newer than 1 is refused.
//!
//! **Export**: CSV `name,ra_deg,dec_deg,type,magnitude,note,id` (UTF-8, no byte order mark, CRLF; the positions of the catalogue's objects are filled in when
//! the pack is there and no recording runs), or the JSON above. A text cell that begins (after any spaces) with `=`, `+`, `-`, `@`, a tab or a carriage
//! return is written with an apostrophe in front (and the import takes one off again); numbers are written as numbers. No export has the site, a time or a position of the mount.
//! The file name is made from the list's id, never from its name.

use crate::api::{error_body, AppState};
use crate::skystore::{self as store, ImportItem, ImportTarget, ObjectIn, StoreError, UserObject};
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use skyctl_core::text::{clean_text, TextLimit};
use skyctl_sky::catalogue::{Catalogue, BODIES};
use std::collections::HashMap;

/// Rows (items) of a file: the cap of a list.
pub const MAX_ROWS: usize = store::MAX_ITEMS;
const MAX_COLUMNS: usize = 64;
/// A cell longer than this is an error of its row (a name is 120 characters, a note 500).
const MAX_CELL_BYTES: usize = 8192;
/// Notes of each kind in the answer (the counts are always complete).
const MAX_LISTED: usize = 100;
const MAX_PREVIEW: usize = 200;

// ------------------------------------------------------------------ what can be wrong with the whole file

#[derive(Debug, PartialEq)]
pub enum FileErr {
    NotUtf8,
    Nul,
    /// The row where a quote was left open.
    BadCsv(usize),
    TooManyRows,
    TooManyColumns,
    NoHeader,
    DuplicateHeader(String),
    NoNameColumn,
    BadJson,
    BadFormat,
    BadVersion(String),
}

impl FileErr {
    fn response(&self) -> Response {
        let (status, key, params): (StatusCode, &str, Vec<(&str, String)>) = match self {
            FileErr::NotUtf8 => (StatusCode::BAD_REQUEST, "error.sky.import_not_utf8", vec![]),
            FileErr::Nul => (StatusCode::BAD_REQUEST, "error.sky.import_nul", vec![]),
            FileErr::BadCsv(r) => (StatusCode::BAD_REQUEST, "error.sky.import_bad_csv", vec![("row", r.to_string())]),
            FileErr::TooManyRows => (StatusCode::PAYLOAD_TOO_LARGE, "error.sky.import_too_many_rows", vec![("max", MAX_ROWS.to_string())]),
            FileErr::TooManyColumns => (StatusCode::BAD_REQUEST, "error.sky.import_too_many_columns", vec![("max", MAX_COLUMNS.to_string())]),
            FileErr::NoHeader => (StatusCode::BAD_REQUEST, "error.sky.import_no_header", vec![]),
            FileErr::DuplicateHeader(c) => (StatusCode::BAD_REQUEST, "error.sky.import_duplicate_header", vec![("column", c.clone())]),
            FileErr::NoNameColumn => (StatusCode::BAD_REQUEST, "error.sky.import_no_name_column", vec![]),
            FileErr::BadJson => (StatusCode::BAD_REQUEST, "error.sky.bad_json", vec![]),
            FileErr::BadFormat => (StatusCode::BAD_REQUEST, "error.sky.import_bad_format", vec![]),
            FileErr::BadVersion(v) => (StatusCode::BAD_REQUEST, "error.sky.import_bad_version", vec![("version", v.clone())]),
        };
        (status, Json(error_body(&crate::msg::keyed(key, &params)))).into_response()
    }
}

// ------------------------------------------------------------------ the CSV reader

struct Record {
    /// The row number as a spreadsheet counts them (the header is row 1).
    row: usize,
    cells: Vec<String>,
    /// A cell was cut because it was too long.
    over: bool,
}

/// Reads RFC 4180 text: comma separated, `"` quotes with `""` inside, rows end with CRLF, LF or CR (also mixed), a quoted cell may hold any of them. A
/// quote in the middle of an unquoted cell is just a character. Blank lines are skipped (and counted in the row numbers).
fn read_csv(text: &str) -> Result<Vec<Record>, FileErr> {
    let mut out: Vec<Record> = Vec::new();
    let mut cells: Vec<String> = Vec::new();
    let mut field = String::new();
    let (mut in_q, mut quoted, mut over) = (false, false, false);
    let mut row = 1usize;
    let mut it = text.chars().peekable();
    // a closure cannot borrow all of this, so the three endings are written out as small macros
    macro_rules! end_field {
        () => {{
            cells.push(std::mem::take(&mut field));
            quoted = false;
            if cells.len() > MAX_COLUMNS {
                return Err(FileErr::TooManyColumns);
            }
        }};
    }
    macro_rules! end_record {
        () => {{
            end_field!();
            let blank = cells.len() == 1 && cells[0].trim().is_empty();
            if !blank {
                if out.len() > MAX_ROWS {
                    return Err(FileErr::TooManyRows);
                }
                out.push(Record { row, cells: std::mem::take(&mut cells), over });
            } else {
                cells.clear();
            }
            over = false;
            row += 1;
        }};
    }
    while let Some(c) = it.next() {
        if in_q {
            if c == '"' {
                if it.peek() == Some(&'"') {
                    it.next();
                    push_capped(&mut field, '"', &mut over);
                } else {
                    in_q = false;
                }
            } else {
                push_capped(&mut field, c, &mut over);
            }
            continue;
        }
        match c {
            '"' if field.is_empty() && !quoted => {
                in_q = true;
                quoted = true;
            }
            ',' => end_field!(),
            '\r' => {
                if it.peek() == Some(&'\n') {
                    it.next();
                }
                end_record!();
            }
            '\n' => end_record!(),
            _ => push_capped(&mut field, c, &mut over),
        }
    }
    if in_q {
        return Err(FileErr::BadCsv(row));
    }
    if !field.is_empty() || !cells.is_empty() || quoted {
        end_record!();
    }
    Ok(out)
}

fn push_capped(field: &mut String, c: char, over: &mut bool) {
    if field.len() + c.len_utf8() > MAX_CELL_BYTES {
        *over = true;
    } else {
        field.push(c);
    }
}

// ------------------------------------------------------------------ the header

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RaUnit {
    Hours,
    Degrees,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Col {
    Name,
    Id,
    /// `Some(unit)` when the header says it, none for a bare `ra`.
    Ra(Option<RaUnit>),
    Dec,
    Kind,
    Mag,
    Size,
    Note,
}

impl Col {
    /// The column a header names, or none (the column is dropped).
    fn of(header: &str) -> Option<Col> {
        let h = clean_text(header.trim_start_matches('\u{feff}'), TextLimit::LABEL);
        let k: String = h.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect();
        Some(match k.as_str() {
            "name" | "familiarname" | "object" | "objectname" | "target" | "targetname" => Col::Name,
            "id" | "catalogueentry" | "catalogentry" | "designation" | "catalogue" | "catalog" => Col::Id,
            "ra" | "rightascension" | "raj2000" | "rightascensionj2000" => Col::Ra(None),
            "radeg" | "radegrees" | "radegj2000" | "rightascensiondeg" | "rightascensiondegrees" => Col::Ra(Some(RaUnit::Degrees)),
            "rahours" | "rah" | "rahour" | "rahrs" | "rahoursj2000" | "rightascensionhours" => Col::Ra(Some(RaUnit::Hours)),
            "dec" | "decdeg" | "decdegrees" | "decj2000" | "declination" | "declinationj2000" | "declinationdeg" | "declinationdegrees" => Col::Dec,
            "type" | "kind" | "objecttype" => Col::Kind,
            "magnitude" | "mag" | "vmag" | "visualmagnitude" => Col::Mag,
            "sizearcmin" => Col::Size,
            "note" | "notes" | "comment" | "comments" | "description" => Col::Note,
            _ => return None,
        })
    }

    /// Two columns that cannot both be there.
    fn slot(self) -> u8 {
        match self {
            Col::Name => 0,
            Col::Id => 1,
            Col::Ra(_) => 2,
            Col::Dec => 3,
            Col::Kind => 4,
            Col::Mag => 5,
            Col::Size => 6,
            Col::Note => 7,
        }
    }
}

// ------------------------------------------------------------------ angles

#[derive(Clone, Copy, Debug, PartialEq)]
enum Form {
    Decimal,
    /// Written in parts; the hints are what the text said about its unit.
    Parts { hours: bool, degrees: bool },
}

/// A decimal number (`5.5`, `-12.25`, `+3`) or an angle in parts (`05:34:32.1`, `05 34 32`, `05h 34m 32s`, `-5°23'28"`, `24º 06' 50"`). The number is as written,
/// in the unit of the column. Not finite, a part of 60 or more and anything else is `None`.
fn parse_angle(s: &str) -> Option<(f64, Form)> {
    let t = s.trim();
    if t.is_empty() || t.len() > 48 {
        return None;
    }
    if let Ok(v) = t.parse::<f64>() {
        return v.is_finite().then_some((v, Form::Decimal));
    }
    let (neg, body) = match t.chars().next()? {
        '-' | '\u{2212}' => (true, &t[t.chars().next()?.len_utf8()..]),
        '+' => (false, &t[1..]),
        _ => (false, t),
    };
    let (mut hours, mut degrees) = (false, false);
    let mut norm = String::with_capacity(body.len());
    for c in body.chars() {
        match c {
            '0'..='9' | '.' => norm.push(c),
            ':' | ' ' | '\t' | '\u{a0}' | 'm' | 'M' | 's' | 'S' | '\'' | '"' | '\u{2032}' | '\u{2033}' | '\u{2019}' | '\u{201d}' | '\u{2018}' => norm.push(' '),
            'h' | 'H' => {
                hours = true;
                norm.push(' ');
            }
            'd' | 'D' | '\u{b0}' | '\u{ba}' | '\u{2da}' => {
                degrees = true;
                norm.push(' ');
            }
            _ => return None,
        }
    }
    let parts: Vec<&str> = norm.split_whitespace().collect();
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    let mut v = [0.0f64; 3];
    for (i, p) in parts.iter().enumerate() {
        if p.matches('.').count() > 1 || !p.chars().any(|c| c.is_ascii_digit()) || (i + 1 < parts.len() && p.contains('.')) {
            return None;
        }
        let n: f64 = p.parse().ok()?;
        if !n.is_finite() || (i > 0 && n >= 60.0) {
            return None;
        }
        v[i] = n;
    }
    let total = v[0] + v[1] / 60.0 + v[2] / 3600.0;
    Some((if neg { -total } else { total }, Form::Parts { hours, degrees }))
}

/// What the row's coordinate cells came to.
#[derive(Debug, PartialEq)]
enum Coords {
    /// No coordinate cell has anything in it.
    Absent,
    /// Degrees, checked.
    Ok(f64, f64),
    /// A decimal in a column whose unit nobody said: the number, and the declination.
    Ambiguous(f64, f64),
    Bad(&'static str),
}

fn coords_of(ra: &str, dec: &str, unit_of_column: Option<RaUnit>, asked: Option<RaUnit>) -> Coords {
    let (ra, dec) = (ra.trim(), dec.trim());
    if ra.is_empty() && dec.is_empty() {
        return Coords::Absent;
    }
    let Some((d, _)) = parse_angle(dec) else { return Coords::Bad("error.sky.import_row_bad_dec") };
    if !(-90.0..=90.0).contains(&d) {
        return Coords::Bad("error.sky.import_row_bad_dec");
    }
    let Some((r, form)) = parse_angle(ra) else { return Coords::Bad("error.sky.import_row_bad_ra") };
    let unit = match (unit_of_column, form) {
        (Some(u), _) => Some(u),
        (None, Form::Parts { degrees: true, .. }) => Some(RaUnit::Degrees),
        (None, Form::Parts { .. }) => Some(RaUnit::Hours),
        (None, Form::Decimal) => asked,
    };
    match unit {
        None => {
            if r.is_finite() && (0.0..360.0).contains(&r) {
                Coords::Ambiguous(r, d)
            } else {
                Coords::Bad("error.sky.import_row_bad_ra")
            }
        }
        Some(u) => {
            let deg = if u == RaUnit::Hours { r * 15.0 } else { r };
            if (0.0..360.0).contains(&deg) && (u == RaUnit::Degrees || (0.0..24.0).contains(&r)) {
                Coords::Ok(deg, d)
            } else {
                Coords::Bad("error.sky.import_row_bad_ra")
            }
        }
    }
}

// ------------------------------------------------------------------ the plan

#[derive(Debug)]
pub struct Note {
    pub row: usize,
    pub key: &'static str,
}

#[derive(Debug)]
pub struct Dup {
    pub row: usize,
    pub reference: String,
    pub of_row: usize,
    /// `catalogue`, `user` or `new_object` (the same new object twice in the file).
    pub kind: &'static str,
}

#[derive(Debug)]
pub struct PlanItem {
    pub row: usize,
    pub target: ImportTarget,
    pub note: String,
    pub label: String,
    pub coords: Option<(f64, f64)>,
}

#[derive(Debug, Default)]
pub struct Plan {
    pub name: Option<String>,
    pub items: Vec<PlanItem>,
    pub objects: Vec<ObjectIn>,
    pub rows: usize,
    pub errors: Vec<Note>,
    pub skipped: Vec<Note>,
    pub duplicates: Vec<Dup>,
    pub catalogue: usize,
    pub existing: usize,
    pub ignored_columns: usize,
    pub coords_ignored: usize,
    /// Refs accepted by their shape because the box has no pack to check them (JSON).
    pub unchecked: usize,
    pub ambiguous: Vec<f64>,
    pub ra_unit_used: Option<RaUnit>,
}

pub struct Opts {
    pub create_objects: bool,
    pub ra_unit: Option<RaUnit>,
}

struct Builder<'a> {
    cat: Option<&'a Catalogue>,
    users: &'a [UserObject],
    by_name: HashMap<String, Vec<usize>>,
    /// ref to (the row that had it first, its kind)
    seen: HashMap<String, (usize, &'static str)>,
    new_keys: HashMap<(String, i64, i64), usize>,
    opts: &'a Opts,
    plan: Plan,
}

fn arcsec_cell(v: f64) -> i64 {
    (v * 3600.0).round() as i64
}

impl<'a> Builder<'a> {
    fn new(cat: Option<&'a Catalogue>, users: &'a [UserObject], opts: &'a Opts) -> Builder<'a> {
        let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, u) in users.iter().enumerate() {
            by_name.entry(u.name.to_lowercase()).or_default().push(i);
        }
        Builder { cat, users, by_name, seen: HashMap::new(), new_keys: HashMap::new(), opts, plan: Plan::default() }
    }

    fn error(&mut self, row: usize, key: &'static str) {
        self.plan.errors.push(Note { row, key });
    }

    fn skip(&mut self, row: usize, key: &'static str) {
        self.plan.skipped.push(Note { row, key });
    }

    /// A reference that is checked and settled; the same one twice is a duplicate, not a second item.
    fn add_ref(&mut self, row: usize, reference: String, label: String, note: String, kind: &'static str) {
        if let Some(&(of_row, k)) = self.seen.get(&reference) {
            self.plan.duplicates.push(Dup { row, reference, of_row, kind: k });
            return;
        }
        self.seen.insert(reference.clone(), (row, kind));
        if kind == "catalogue" {
            self.plan.catalogue += 1;
        } else {
            self.plan.existing += 1;
        }
        self.plan.items.push(PlanItem { row, target: ImportTarget::Ref(reference), note, label, coords: None });
    }

    /// A row the catalogue does not know, with a position: a new object of the person's own, when the request allows it.
    fn add_new(&mut self, row: usize, oin: ObjectIn, note: String) {
        if let Err(e) = store::make_object(&oin, "user:00000000-0000-4000-8000-000000000000".into(), store::now_utc()) {
            self.error(row, match e {
                StoreError::Bad(k, _) => k,
                _ => "error.sky.import_row_bad_item",
            });
            return;
        }
        if !self.opts.create_objects {
            self.skip(row, "error.sky.import_row_needs_create");
            return;
        }
        let name = clean_text(oin.name.as_deref().unwrap_or(""), TextLimit::NAME);
        let (ra, dec) = (oin.ra_deg.unwrap_or(0.0), oin.dec_deg.unwrap_or(0.0));
        // the same name at the same place (within an arcsecond) is the object that is already there
        if let Some(c) = self.by_name.get(&name.to_lowercase()) {
            for &i in c {
                let u = &self.users[i];
                let dra = ((u.ra_deg - ra + 540.0) % 360.0 - 180.0).abs() * dec.to_radians().cos();
                if dra <= 1.0 / 3600.0 && (u.dec_deg - dec).abs() <= 1.0 / 3600.0 {
                    self.add_ref(row, u.id.clone(), u.name.clone(), note, "user");
                    return;
                }
            }
        }
        let k = (name.to_lowercase(), arcsec_cell(ra), arcsec_cell(dec));
        if let Some(&idx) = self.new_keys.get(&k) {
            let of_row = self.plan.items.iter().find(|i| i.target == ImportTarget::New(idx)).map_or(0, |i| i.row);
            self.plan.duplicates.push(Dup { row, reference: name, of_row, kind: "new_object" });
            return;
        }
        let idx = self.plan.objects.len();
        self.new_keys.insert(k, idx);
        self.plan.objects.push(oin);
        self.plan.items.push(PlanItem { row, target: ImportTarget::New(idx), note, label: name, coords: Some((ra, dec)) });
    }

    /// A designation, a `dso:`, `star:` or `body:` id, or a `user:` id that is there: the object it names, if any. `Err` is the key of why a `user:` id is not
    /// usable; `Ok(None)` is "the catalogue does not know it".
    fn resolve(&self, cell: &str) -> Result<Option<(String, String, &'static str)>, &'static str> {
        let c = cell.trim();
        if c.is_empty() {
            return Ok(None);
        }
        let lower = c.to_lowercase();
        if let Some(rest) = lower.strip_prefix("user:") {
            let id = store::parse_uuid(rest).map(|u| format!("user:{u}")).ok_or("error.sky.import_row_unknown_user")?;
            return match self.users.iter().find(|u| u.id == id) {
                Some(u) => Ok(Some((u.id.clone(), u.name.clone(), "user"))),
                None => Err("error.sky.import_row_unknown_user"),
            };
        }
        let body = |n: &str| BODIES.iter().find(|b| b.eq_ignore_ascii_case(n.trim())).map(|b| (format!("body:{b}"), (*b).to_string(), "catalogue"));
        if let Some(n) = lower.strip_prefix("body:") {
            return Ok(body(n));
        }
        if lower.starts_with("star:") {
            return Ok(self.cat.and_then(|cat| cat.get(&lower)).map(|o| (o.id.clone(), o.name.clone(), "catalogue")));
        }
        let designation = if lower.starts_with("dso:") { &c[4..] } else { c };
        if let Some(b) = body(designation) {
            return Ok(Some(b));
        }
        Ok(self.cat.and_then(|cat| cat.get(&format!("dso:{}", designation.trim()))).map(|o| (o.id.clone(), o.name.clone(), "catalogue")))
    }
}

/// The first characters a spreadsheet runs as a formula, looked for after any spaces at the front of a cell.
const FORMULA_START: [char; 6] = ['=', '+', '-', '@', '\t', '\r'];

/// Whether a spreadsheet would run this text: its first character after optional spaces starts a formula.
fn runs_as_formula(s: &str) -> bool {
    s.trim_start_matches(' ').starts_with(FORMULA_START)
}

/// Whether the export puts an apostrophe in front of this text: what a spreadsheet would run, also behind apostrophes that are already there (the
/// import takes exactly one apostrophe off such a cell, so a text that began with apostrophes comes back as it was).
fn needs_guard(s: &str) -> bool {
    runs_as_formula(s.trim_start_matches('\''))
}

/// A text cell: the one apostrophe the export put in front is taken off, then the text is cleaned.
fn text_cell(s: &str, limit: TextLimit) -> String {
    let s = match s.strip_prefix('\'') {
        Some(rest) if needs_guard(rest) => rest,
        _ => s,
    };
    clean_text(s, limit)
}

fn number_cell(s: &str, lo: f64, hi: f64, positive: bool) -> Result<Option<f64>, ()> {
    let t = s.trim();
    if t.is_empty() {
        return Ok(None);
    }
    match t.parse::<f64>() {
        Ok(v) if v.is_finite() && v >= lo && v <= hi && (!positive || v > 0.0) => Ok(Some(v)),
        _ => Err(()),
    }
}

/// The words people write for a kind, in the words of the catalogue (`Open Cluster` is `open_cluster`); anything else is `other`.
fn kind_of(s: &str) -> String {
    let k: String = clean_text(s, TextLimit::LABEL).to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join("_");
    if store::KINDS.contains(&k.as_str()) { k } else { "other".into() }
}

pub fn plan_csv(bytes: &[u8], cat: Option<&Catalogue>, users: &[UserObject], opts: &Opts) -> Result<Plan, FileErr> {
    if bytes.contains(&0) {
        return Err(FileErr::Nul);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| FileErr::NotUtf8)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let records = read_csv(text)?;
    let mut recs = records.into_iter();
    let head = recs.next().ok_or(FileErr::NoHeader)?;
    if head.over {
        return Err(FileErr::NoHeader);
    }
    let mut cols: Vec<Option<Col>> = Vec::new();
    let mut taken: HashMap<u8, String> = HashMap::new();
    let mut ignored = 0usize;
    for h in &head.cells {
        let c = Col::of(h);
        match c {
            Some(c) => {
                if taken.insert(c.slot(), clean_text(h, TextLimit::LABEL)).is_some() {
                    return Err(FileErr::DuplicateHeader(clean_text(h, TextLimit::LABEL)));
                }
            }
            None => ignored += 1,
        }
        cols.push(c);
    }
    if cols.iter().all(|c| c.is_none()) {
        return Err(FileErr::NoHeader);
    }
    if !taken.contains_key(&Col::Name.slot()) && !taken.contains_key(&Col::Id.slot()) {
        return Err(FileErr::NoNameColumn);
    }
    let unit_of_column = cols.iter().find_map(|c| if let Some(Col::Ra(u)) = c { Some(*u) } else { None }).flatten();
    let mut b = Builder::new(cat, users, opts);
    b.plan.ignored_columns = ignored;
    let cell = |r: &Record, want: fn(&Col) -> bool| -> String {
        cols.iter().zip(r.cells.iter()).find(|(c, _)| c.as_ref().is_some_and(want)).map(|(_, v)| v.clone()).unwrap_or_default()
    };
    for r in recs {
        b.plan.rows += 1;
        if r.over {
            b.error(r.row, "error.sky.import_row_cell_too_long");
            continue;
        }
        let name = text_cell(&cell(&r, |c| matches!(c, Col::Name)), TextLimit::NAME);
        let id = text_cell(&cell(&r, |c| matches!(c, Col::Id)), TextLimit::LABEL);
        let (ra, dec) = (cell(&r, |c| matches!(c, Col::Ra(_))), cell(&r, |c| matches!(c, Col::Dec)));
        let kind = cell(&r, |c| matches!(c, Col::Kind));
        let (mag, size) = (cell(&r, |c| matches!(c, Col::Mag)), cell(&r, |c| matches!(c, Col::Size)));
        let note = text_cell(&cell(&r, |c| matches!(c, Col::Note)), TextLimit::NOTE);
        if [&name, &id, &ra, &dec, &kind, &mag, &size, &note].iter().all(|s| s.trim().is_empty()) {
            b.plan.rows -= 1;
            continue;
        }
        // 1. the catalogue (or an object that is already there) first: its own coordinates, never the file's
        let mut found = None;
        let mut failed = None;
        for c in [&id, &name] {
            match b.resolve(c) {
                Ok(Some(x)) => {
                    found = Some(x);
                    break;
                }
                Ok(None) => {}
                Err(k) => {
                    failed = Some(k);
                    break;
                }
            }
        }
        if let Some(k) = failed {
            b.error(r.row, k);
            continue;
        }
        if let Some((reference, label, kind)) = found {
            if !ra.trim().is_empty() || !dec.trim().is_empty() {
                b.plan.coords_ignored += 1;
            }
            b.add_ref(r.row, reference, label, note, kind);
            continue;
        }
        // 2. a row that needs a position of its own
        let label = if name.is_empty() { id.clone() } else { name };
        if label.is_empty() {
            b.error(r.row, "error.sky.import_row_no_name");
            continue;
        }
        let (ra_deg, dec_deg) = match coords_of(&ra, &dec, unit_of_column, opts.ra_unit) {
            Coords::Absent => {
                b.error(r.row, "error.sky.import_row_unresolved");
                continue;
            }
            Coords::Bad(k) => {
                b.error(r.row, k);
                continue;
            }
            Coords::Ambiguous(v, _) => {
                b.plan.ambiguous.push(v);
                b.skip(r.row, "error.sky.import_row_needs_ra_unit");
                continue;
            }
            Coords::Ok(a, d) => (a, d),
        };
        let (Ok(mag), Ok(size)) = (number_cell(&mag, -30.0, 40.0, false), number_cell(&size, 0.0, 10800.0, true)) else {
            b.error(r.row, "error.sky.import_row_bad_number");
            continue;
        };
        let oin = ObjectIn { name: Some(label), ra_deg: Some(ra_deg), dec_deg: Some(dec_deg), kind: Some(kind_of(&kind)), mag, size_arcmin: size, note: Some(note.clone()), origin: Some("import".into()), ..Default::default() };
        b.add_new(r.row, oin, note);
    }
    b.plan.ra_unit_used = opts.ra_unit;
    Ok(b.plan)
}

pub fn plan_json(bytes: &[u8], cat: Option<&Catalogue>, users: &[UserObject], opts: &Opts) -> Result<Plan, FileErr> {
    let v: Value = serde_json::from_slice(bytes).map_err(|_| FileErr::BadJson)?;
    let Some(root) = v.as_object() else { return Err(FileErr::BadJson) };
    if root.get("format").is_some_and(|f| f.as_str() != Some("skyctl-list")) {
        return Err(FileErr::BadFormat);
    }
    match root.get("version") {
        Some(Value::Number(n)) if n.as_u64() == Some(1) => {}
        Some(other) => return Err(FileErr::BadVersion(clean_text(&other.to_string(), TextLimit::LABEL))),
        None => return Err(FileErr::BadVersion(String::new())),
    }
    let items = match root.get("items") {
        Some(Value::Array(a)) => a.as_slice(),
        None => &[],
        _ => return Err(FileErr::BadJson),
    };
    if items.len() > MAX_ROWS {
        return Err(FileErr::TooManyRows);
    }
    let file_objects: HashMap<String, &Value> = match root.get("objects") {
        Some(Value::Array(a)) => a.iter().filter_map(|o| Some((store::user_uuid(o.get("id")?.as_str()?).map(|u| format!("user:{u}"))?, o))).collect(),
        None => HashMap::new(),
        _ => return Err(FileErr::BadJson),
    };
    let mut b = Builder::new(cat, users, opts);
    b.plan.name = root.get("name").and_then(|n| n.as_str()).map(|n| clean_text(n, TextLimit::NAME)).filter(|n| !n.is_empty());
    for (i, it) in items.iter().enumerate() {
        let row = i + 1;
        b.plan.rows += 1;
        let Some(reference) = it.get("ref").and_then(|r| r.as_str()) else {
            b.error(row, "error.sky.import_row_bad_item");
            continue;
        };
        let note = clean_text(it.get("note").and_then(|n| n.as_str()).unwrap_or(""), TextLimit::NOTE);
        let lower = reference.trim().to_lowercase();
        if lower.starts_with("user:") {
            let Some(id) = store::user_uuid(&lower).map(|u| format!("user:{u}")) else {
                b.error(row, "error.sky.import_row_unknown_user");
                continue;
            };
            if let Some(u) = users.iter().find(|u| u.id == id) {
                b.add_ref(row, u.id.clone(), u.name.clone(), note, "user");
            } else if let Some(o) = file_objects.get(&id) {
                // the object of the file becomes a new one under a new id
                let g = |k: &str| o.get(k);
                let oin = ObjectIn {
                    name: g("name").and_then(|x| x.as_str()).map(str::to_string),
                    ra_deg: g("ra_deg").and_then(|x| x.as_f64()),
                    dec_deg: g("dec_deg").and_then(|x| x.as_f64()),
                    kind: g("kind").and_then(|x| x.as_str()).map(kind_of),
                    mag: g("mag").and_then(|x| x.as_f64()),
                    size_arcmin: g("size_arcmin").and_then(|x| x.as_f64()),
                    note: g("note").and_then(|x| x.as_str()).map(str::to_string),
                    origin: Some("import".into()),
                    ..Default::default()
                };
                b.add_new(row, oin, note);
            } else {
                b.error(row, "error.sky.import_row_unknown_user");
            }
            continue;
        }
        match b.resolve(reference) {
            Ok(Some((r, label, kind))) => b.add_ref(row, r, label, note, kind),
            Ok(None) => {
                if cat.is_none() {
                    // no pack to check against: the shape is all there is to check, and the store does that
                    match store::make_ref(reference) {
                        Ok(r) => {
                            b.plan.unchecked += 1;
                            let label = r.split_once(':').map_or(r.clone(), |x| x.1.to_string());
                            b.add_ref(row, r, label, note, "catalogue");
                        }
                        Err(_) => b.error(row, "error.sky.import_row_bad_item"),
                    }
                } else {
                    b.error(row, "error.sky.import_row_not_in_catalogue");
                }
            }
            Err(k) => b.error(row, k),
        }
    }
    Ok(b.plan)
}

// ------------------------------------------------------------------ the answer to a plan

fn note_json(n: &Note) -> Value {
    json!({ "row": n.row, "key": n.key, "params": {}, "text": crate::msg::keyed(n.key, &[]) })
}

fn listed<T>(v: &[T], f: impl Fn(&T) -> Value) -> Value {
    json!(v.iter().take(MAX_LISTED).map(f).collect::<Vec<_>>())
}

pub fn report(p: &Plan, format: &str, name: &str, dry_run: bool, pack: &str) -> Value {
    let range = p.ambiguous.iter().cloned().fold(None, |a: Option<(f64, f64)>, v| Some(a.map_or((v, v), |(lo, hi)| (lo.min(v), hi.max(v)))));
    json!({
        "dry_run": dry_run,
        "format": format,
        "pack": pack,
        "rows": p.rows,
        "list": { "name": name, "items": p.items.len() },
        "counts": {
            "items": p.items.len(), "catalogue": p.catalogue, "existing_objects": p.existing, "new_objects": p.objects.len(),
            "skipped": p.skipped.len(), "errors": p.errors.len(), "duplicates": p.duplicates.len(),
            "ignored_columns": p.ignored_columns, "coords_ignored": p.coords_ignored, "unchecked": p.unchecked,
        },
        "errors": listed(&p.errors, note_json),
        "skipped": listed(&p.skipped, note_json),
        "duplicates": listed(&p.duplicates, |d| json!({ "row": d.row, "ref": d.reference, "of_row": d.of_row, "kind": d.kind })),
        "more": p.errors.len() > MAX_LISTED || p.skipped.len() > MAX_LISTED || p.duplicates.len() > MAX_LISTED,
        "ra_unit": {
            "needed": !p.ambiguous.is_empty(),
            "used": p.ra_unit_used.map(|u| if u == RaUnit::Hours { "hours" } else { "degrees" }),
            "range": range.map(|(lo, hi)| json!([lo, hi])),
        },
        "preview": p.items.iter().take(MAX_PREVIEW).map(|i| json!({
            "row": i.row,
            "ref": match &i.target { ImportTarget::Ref(r) => json!(r), ImportTarget::New(_) => Value::Null },
            "name": i.label,
            "new_object": matches!(i.target, ImportTarget::New(_)),
            "ra_deg": i.coords.map(|c| c.0), "dec_deg": i.coords.map(|c| c.1),
        })).collect::<Vec<_>>(),
    })
}

// ------------------------------------------------------------------ export

/// A text cell for a spreadsheet: an apostrophe in front of what it would run, quotes where the format needs them.
fn csv_text(s: &str) -> String {
    let guarded = if needs_guard(s) { format!("'{s}") } else { s.to_string() };
    if guarded.contains([',', '"', '\r', '\n']) { format!("\"{}\"", guarded.replace('"', "\"\"")) } else { guarded }
}

pub struct ExportRow {
    pub name: String,
    pub ra_deg: Option<f64>,
    pub dec_deg: Option<f64>,
    pub kind: String,
    pub mag: Option<f64>,
    pub note: String,
    pub id: String,
}

pub fn rows_of(list: &store::List, users: &[UserObject], cat: Option<&Catalogue>) -> Vec<ExportRow> {
    list.items
        .iter()
        .map(|it| {
            let r = &it.reference;
            if let Some(u) = users.iter().find(|u| &u.id == r) {
                return ExportRow { name: u.name.clone(), ra_deg: Some(u.ra_deg), dec_deg: Some(u.dec_deg), kind: u.kind.clone(), mag: u.mag, note: it.note.clone(), id: r.clone() };
            }
            let o = cat.and_then(|c| c.get(r));
            ExportRow {
                name: o.map_or_else(|| r.split_once(':').map_or(r.clone(), |x| x.1.to_string()), |o| o.name.clone()),
                ra_deg: o.and_then(|o| o.ra_hours).map(|h| h * 15.0),
                dec_deg: o.and_then(|o| o.dec_deg),
                kind: o.map_or(String::new(), |o| o.kind.to_string()),
                mag: o.and_then(|o| o.mag),
                note: it.note.clone(),
                id: r.clone(),
            }
        })
        .collect()
}

pub fn export_csv(rows: &[ExportRow]) -> String {
    let mut s = String::from("name,ra_deg,dec_deg,type,magnitude,note,id\r\n");
    for r in rows {
        let num = |v: Option<f64>, d: usize| v.filter(|v| v.is_finite()).map_or(String::new(), |v| format!("{v:.d$}"));
        s.push_str(&format!("{},{},{},{},{},{},{}\r\n", csv_text(&r.name), num(r.ra_deg, 6), num(r.dec_deg, 5), csv_text(&r.kind), num(r.mag, 2), csv_text(&r.note), csv_text(&r.id)));
    }
    s
}

/// The list as the import reads it back. Only what the items name of the person's own objects is in it; no site, no time of observation.
pub fn export_json(list: &store::List, users: &[UserObject]) -> Value {
    let objects: Vec<Value> = list
        .items
        .iter()
        .filter_map(|i| users.iter().find(|u| u.id == i.reference))
        .map(|u| json!({ "id": u.id, "name": u.name, "ra_deg": u.ra_deg, "dec_deg": u.dec_deg, "epoch": u.epoch, "kind": u.kind, "size_arcmin": u.size_arcmin, "mag": u.mag, "note": u.note }))
        .collect();
    json!({
        "format": "skyctl-list",
        "version": 1,
        "name": list.name,
        "items": list.items.iter().map(|i| json!({ "ref": i.reference, "note": i.note })).collect::<Vec<_>>(),
        "objects": objects,
    })
}

// ------------------------------------------------------------------ the routes

fn keyed(status: StatusCode, key: &str, params: &[(&str, String)]) -> Response {
    (status, Json(error_body(&crate::msg::keyed(key, params)))).into_response()
}

fn flag(q: &HashMap<String, String>, name: &str) -> Result<bool, Response> {
    match q.get(name).map(|s| s.as_str()) {
        None | Some("false") | Some("0") => Ok(false),
        Some("true") | Some("1") => Ok(true),
        Some(_) => Err(keyed(StatusCode::BAD_REQUEST, "error.sky.import_bad_param", &[("name", name.to_string())])),
    }
}

fn no_store(mut r: Response) -> Response {
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

/// `POST /api/sky/lists/import?dry_run=&create_objects=&ra_unit=&name=`
pub async fn import(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>, h: HeaderMap, body: Bytes) -> Response {
    let ct = h.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    let is_csv = match ct.as_str() {
        "text/csv" => true,
        "application/json" => false,
        _ => return keyed(StatusCode::UNSUPPORTED_MEDIA_TYPE, "error.sky.import_content_type", &[]),
    };
    if body.len() > store::MAX_BODY_BYTES {
        return keyed(StatusCode::PAYLOAD_TOO_LARGE, "error.sky.body_too_big", &[]);
    }
    let (dry_run, create_objects) = match (flag(&q, "dry_run"), flag(&q, "create_objects")) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(r), _) | (_, Err(r)) => return r,
    };
    let ra_unit = match q.get("ra_unit").map(|s| s.as_str()) {
        None | Some("") => None,
        Some("hours") | Some("h") => Some(RaUnit::Hours),
        Some("degrees") | Some("deg") => Some(RaUnit::Degrees),
        Some(_) => return keyed(StatusCode::BAD_REQUEST, "error.sky.import_bad_param", &[("name", "ra_unit".into())]),
    };
    let asked_name = q.get("name").map(|n| clean_text(n, TextLimit::NAME)).filter(|n| !n.is_empty());
    // the sky maths and the catalogue are the pool's, and not while a recording runs
    if crate::skyapi::recording(&st) {
        let mut r = keyed(StatusCode::SERVICE_UNAVAILABLE, "error.sky.waits_for_recording", &[]);
        r.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from_static("10"));
        return r;
    }
    let overrides = if is_csv { 0 } else { serde_json::from_slice::<Value>(&body).map_or(0, |v| store::count_overrides(&v)) };
    let sky = st.opts.sky.clone();
    let opts = Opts { create_objects, ra_unit };
    let bytes = body.to_vec();
    let job = {
        let sky = sky.clone();
        move || {
            let cat = sky.catalogue().ok();
            let users = sky.store.objects().1;
            let plan = if is_csv { plan_csv(&bytes, cat.as_deref(), &users, &opts) } else { plan_json(&bytes, cat.as_deref(), &users, &opts) };
            (plan, cat.is_some())
        }
    };
    let rx = match sky.pool.submit(job) {
        Ok(rx) => rx,
        Err(_) => {
            let mut r = keyed(StatusCode::TOO_MANY_REQUESTS, "error.sky.busy", &[]);
            r.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from_static("2"));
            return r;
        }
    };
    let Ok((plan, pack_ready)) = rx.await else { return keyed(StatusCode::INTERNAL_SERVER_ERROR, "error.sky.failed", &[]) };
    let plan = match plan {
        Ok(p) => p,
        Err(e) => return e.response(),
    };
    let name = asked_name.or_else(|| plan.name.clone()).unwrap_or_else(|| format!("Imported {}", &store::now_utc()[..10]));
    let format = if is_csv { "csv" } else { "json" };
    let pack = if pack_ready { "ready" } else { "missing" };
    if dry_run {
        return no_store(Json(report(&plan, format, &name, true, pack)).into_response());
    }
    if !plan.ambiguous.is_empty() {
        return keyed(StatusCode::BAD_REQUEST, "error.sky.import_ra_unit", &[]);
    }
    if plan.items.is_empty() {
        let mut r = keyed(StatusCode::BAD_REQUEST, "error.sky.import_nothing", &[]);
        if let Ok(b) = serde_json::to_vec(&{
            let mut b = error_body(&crate::msg::keyed("error.sky.import_nothing", &[]));
            b["report"] = report(&plan, format, &name, false, pack);
            b
        }) {
            *r.body_mut() = axum::body::Body::from(b);
        }
        return r;
    }
    let rep = report(&plan, format, &name, false, pack);
    let items: Vec<ImportItem> = plan.items.iter().map(|i| ImportItem { target: i.target.clone(), note: i.note.clone() }).collect();
    let objects = plan.objects.clone();
    let s = sky.store.clone();
    let r = tokio::task::spawn_blocking(move || s.import_list(&name, &objects, &items)).await;
    match r {
        Ok(Ok((l, made))) => {
            let mut rev = HeaderValue::from_str(&format!("\"{}\"", l.rev)).ok();
            let mut resp = (StatusCode::CREATED, Json(json!({ "list": l, "objects": made, "report": rep, "dropped": overrides }))).into_response();
            if let Some(v) = rev.take() {
                resp.headers_mut().insert(header::ETAG, v);
            }
            no_store(resp)
        }
        Ok(Err(e)) => store_failed(e),
        Err(_) => keyed(StatusCode::INTERNAL_SERVER_ERROR, "error.sky.store_failed", &[]),
    }
}

fn store_failed(e: StoreError) -> Response {
    match e {
        StoreError::Bad(k, p) => keyed(StatusCode::BAD_REQUEST, k, &p.iter().map(|(a, b)| (*a, b.clone())).collect::<Vec<_>>()),
        StoreError::TooBig(k, p) => keyed(StatusCode::PAYLOAD_TOO_LARGE, k, &p.iter().map(|(a, b)| (*a, b.clone())).collect::<Vec<_>>()),
        StoreError::RateLimited => {
            let mut r = keyed(StatusCode::TOO_MANY_REQUESTS, "error.sky.writes_busy", &[]);
            r.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from_static("1"));
            r
        }
        StoreError::ReadOnly => keyed(StatusCode::CONFLICT, "error.sky.read_only", &[]),
        StoreError::Exists => keyed(StatusCode::CONFLICT, "error.sky.exists", &[]),
        StoreError::NotFound => keyed(StatusCode::NOT_FOUND, "error.sky.no_such_item", &[]),
        StoreError::NeedsIfMatch | StoreError::Stale | StoreError::Io(_) => keyed(StatusCode::INTERNAL_SERVER_ERROR, "error.sky.store_failed", &[]),
    }
}

/// `GET /api/sky/lists/{uuid}/export?format=csv|json`
pub async fn export(State(st): State<AppState>, Path(uuid): Path<String>, Query(q): Query<HashMap<String, String>>) -> Response {
    let csv = match q.get("format").map(|s| s.as_str()) {
        None | Some("csv") => true,
        Some("json") => false,
        Some(_) => return keyed(StatusCode::BAD_REQUEST, "error.sky.export_bad_format", &[]),
    };
    let Some(list) = st.opts.sky.store.list(&uuid) else { return keyed(StatusCode::NOT_FOUND, "error.sky.no_such_item", &[]) };
    let recording = crate::skyapi::recording(&st);
    let sky = st.opts.sky.clone();
    let (body, ctype, ext) = if csv {
        let l = list.clone();
        let job = move || {
            // the positions of the catalogue's objects come from the pack, which is the pool's (and not while a recording runs)
            let cat = if recording { None } else { sky.catalogue().ok() };
            export_csv(&rows_of(&l, &sky.store.objects().1, cat.as_deref()))
        };
        let rx = match st.opts.sky.pool.submit(job) {
            Ok(rx) => rx,
            Err(_) => {
                let mut r = keyed(StatusCode::TOO_MANY_REQUESTS, "error.sky.busy", &[]);
                r.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from_static("2"));
                return r;
            }
        };
        let Ok(text) = rx.await else { return keyed(StatusCode::INTERNAL_SERVER_ERROR, "error.sky.failed", &[]) };
        (text, "text/csv; charset=utf-8", "csv")
    } else {
        (serde_json::to_string_pretty(&export_json(&list, &sky.store.objects().1)).unwrap_or_default(), "application/json", "json")
    };
    let mut r = (StatusCode::OK, body).into_response();
    r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(ctype));
    // a file name from the list's id (hex and dashes), never from its name
    if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename=\"skyctl-list-{}.{ext}\"", &list.id[..8])) {
        r.headers_mut().insert(header::CONTENT_DISPOSITION, v);
    }
    no_store(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::router;
    use axum::body::Body;
    use std::sync::Arc;
    use tower::ServiceExt;

    fn opts(create: bool, unit: Option<RaUnit>) -> Opts {
        Opts { create_objects: create, ra_unit: unit }
    }

    fn plan(csv: &str, create: bool, unit: Option<RaUnit>) -> Result<Plan, FileErr> {
        plan_csv(csv.as_bytes(), None, &[], &opts(create, unit))
    }

    /// Property test (a fixed seed, so a failure repeats): whatever text a row holds, no text cell of the export starts a formula, also after
    /// spaces, and the import gives back exactly the text that was stored.
    #[test]
    fn no_exported_text_cell_starts_a_formula() {
        const PIECES: [&str; 20] = ["=", "+", "-", "@", "\t", "\r", "\n", " ", "  ", "'", "\"", ",", "M 31", "HYPERLINK(\"x\")", "1+1", "-5.39", "é", "星", ";", "|"];
        let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..5000 {
            let mut texts: Vec<String> = Vec::new();
            for _ in 0..3 {
                let n = (next() % 6) as usize;
                texts.push((0..n).map(|_| PIECES[(next() % PIECES.len() as u64) as usize]).collect());
            }
            let row = ExportRow { name: texts[0].clone(), ra_deg: Some(10.0), dec_deg: Some(-5.391), kind: texts[2].clone(), mag: None, note: texts[1].clone(), id: "dso:M 31".into() };
            let csv = export_csv(&[row]);
            let rec = read_csv(&csv).unwrap();
            assert_eq!(rec.len(), 2, "{csv:?}");
            let cells = &rec[1].cells;
            assert_eq!(cells.len(), 7, "{csv:?}");
            for (i, cell) in cells.iter().enumerate() {
                if i == 1 || i == 2 {
                    assert!(cell.parse::<f64>().is_ok(), "a number column is a plain number: {cell:?}");
                    continue;
                }
                assert!(!runs_as_formula(cell), "an unguarded cell {cell:?} from {texts:?} in {csv:?}");
            }
            // the round trip: what the import makes of a cell is what was stored (stored text is always cleaned)
            for (cell, text) in [(&cells[0], &texts[0]), (&cells[5], &texts[1])] {
                assert_eq!(text_cell(cell, TextLimit::NOTE), clean_text(text, TextLimit::NOTE), "{text:?} came back as {cell:?}");
                let stored = clean_text(text, TextLimit::NOTE);
                let again = export_csv(&[ExportRow { name: stored.clone(), ra_deg: None, dec_deg: None, kind: String::new(), mag: None, note: String::new(), id: String::new() }]);
                assert_eq!(text_cell(&read_csv(&again).unwrap()[1].cells[0], TextLimit::NOTE), stored, "exact round trip of {stored:?}");
            }
        }
    }

    #[test]
    fn angles_in_every_written_form() {
        let near = |s: &str, want: f64| {
            let (v, _) = parse_angle(s).unwrap_or_else(|| panic!("{s} should parse"));
            assert!((v - want).abs() < 1e-9, "{s}: {v} is not {want}");
        };
        near("5.5", 5.5);
        near("-12.25", -12.25);
        near("05:30:00", 5.5);
        near("05 30 00", 5.5);
        near("05h 30m 00s", 5.5);
        near("-05:23:28", -(5.0 + 23.0 / 60.0 + 28.0 / 3600.0));
        near("-00:30:00", -0.5);
        near("24\u{ba} 06' 50\"", 24.0 + 6.0 / 60.0 + 50.0 / 3600.0);
        near("-5\u{b0}30'", -5.5);
        for bad in ["", "nan", "inf", "-inf", "1e999", "05:61:00", "05:30:75", "abc", "5..5", "1:2:3:4", "0x10", "5.5:30", "\u{202e}5"] {
            assert!(parse_angle(bad).map_or(true, |(v, _)| v.is_finite()), "{bad}");
            if !matches!(bad, "5.5:30") {
                assert!(parse_angle(bad).is_none(), "{bad} must not parse");
            }
        }
    }

    #[test]
    fn the_unit_of_a_right_ascension_comes_from_the_header() {
        let r = |h: &str, v: &str, unit| plan(&format!("name,{h},dec\nX,{v},10\n"), true, unit).unwrap();
        assert!((r("ra_deg", "100", None).objects[0].ra_deg.unwrap() - 100.0).abs() < 1e-9);
        assert!((r("ra_hours", "6", None).objects[0].ra_deg.unwrap() - 90.0).abs() < 1e-9);
        assert!((r("RA (hours)", "6", None).objects[0].ra_deg.unwrap() - 90.0).abs() < 1e-9);
        // a bare number is never guessed
        let p = r("ra", "6", None);
        assert!(p.objects.is_empty() && p.ambiguous == vec![6.0], "{p:?}");
        assert!((r("ra", "6", Some(RaUnit::Hours)).objects[0].ra_deg.unwrap() - 90.0).abs() < 1e-9);
        assert!((r("ra", "6", Some(RaUnit::Degrees)).objects[0].ra_deg.unwrap() - 6.0).abs() < 1e-9);
        // text in parts is hours unless it has a degree sign
        assert!((r("ra", "06:00:00", None).objects[0].ra_deg.unwrap() - 90.0).abs() < 1e-9);
        assert!((r("ra", "90\u{b0}00'00\"", None).objects[0].ra_deg.unwrap() - 90.0).abs() < 1e-9);
        // out of range
        assert_eq!(r("ra_hours", "24", None).errors.len(), 1);
        assert_eq!(r("ra_deg", "360", None).errors.len(), 1);
        assert_eq!(r("ra_deg", "-1", None).errors.len(), 1);
    }

    #[test]
    fn a_csv_with_every_kind_of_line_end_quote_and_bom_reads() {
        let csv = "\u{feff}name,ra_deg,dec,note\r\nA,1,2,\"one, two\"\rB,3,4,\"say \"\"hi\"\"\"\nC,5,6,\"two\nlines\"\r\n\r\n";
        let p = plan(csv, true, None).unwrap();
        assert_eq!(p.objects.len(), 3, "{p:?}");
        assert_eq!(p.objects[0].note.as_deref(), Some("one, two"));
        assert_eq!(p.objects[1].note.as_deref(), Some("say \"hi\""));
        assert_eq!(p.objects[2].note.as_deref(), Some("two lines"));
        // the row numbers are the spreadsheet's (header 1)
        assert_eq!(p.items.iter().map(|i| i.row).collect::<Vec<_>>(), [2, 3, 4]);
        assert_eq!(plan("name,ra_deg,dec\n\"A,1,2\n", true, None).unwrap_err(), FileErr::BadCsv(2));
    }

    #[test]
    fn hostile_files_are_refused_or_cleaned_and_never_panic() {
        // NUL and not UTF-8
        assert_eq!(plan_csv(b"name,ra_deg,dec\nA\0,1,2\n", None, &[], &opts(true, None)).unwrap_err(), FileErr::Nul);
        assert_eq!(plan_csv(b"name,ra_deg,dec\nA\xff,1,2\n", None, &[], &opts(true, None)).unwrap_err(), FileErr::NotUtf8);
        // headers: twice, none, no name
        assert!(matches!(plan("name,Name,ra_deg\nA,B,1\n", true, None), Err(FileErr::DuplicateHeader(_))));
        assert!(matches!(plan("ra,ra_deg,name\n1,2,A\n", true, None), Err(FileErr::DuplicateHeader(_))));
        assert_eq!(plan("foo,bar\n1,2\n", true, None).unwrap_err(), FileErr::NoHeader);
        assert_eq!(plan("ra_deg,dec\n1,2\n", true, None).unwrap_err(), FileErr::NoNameColumn);
        assert_eq!(plan("", true, None).unwrap_err(), FileErr::NoHeader);
        // a huge cell is the error of its row; the others go on
        let huge = "x".repeat(100_000);
        let p = plan(&format!("name,ra_deg,dec\n{huge},1,2\nok,1,2\n"), true, None).unwrap();
        assert_eq!((p.errors.len(), p.objects.len()), (1, 1));
        // bidi controls and control characters are gone from a name; a non-finite or out of range number is an error
        let p = plan("name,ra_deg,dec,magnitude\n\"Bar\u{202e}nard\u{7} 33\",1,2,\nB,nan,2,\nC,1,inf,\nD,1,2,1e999\nE,1,95,\nF,1,2,50\n", true, None).unwrap();
        assert_eq!(p.objects.len(), 1);
        assert_eq!(p.objects[0].name.as_deref(), Some("Barnard 33"));
        assert_eq!(p.errors.len(), 5, "{p:?}");
        // too many columns, too many rows (100,000 of them in under 1 MiB)
        let wide = (0..65).map(|i| format!("c{i}")).collect::<Vec<_>>().join(",");
        assert_eq!(plan(&format!("name,{wide}\nA\n"), true, None).unwrap_err(), FileErr::TooManyColumns);
        let many = format!("name,ra_deg,dec\n{}", "a,1,2\n".repeat(100_000));
        assert!(many.len() < store::MAX_BODY_BYTES);
        assert_eq!(plan(&many, true, None).unwrap_err(), FileErr::TooManyRows);
        // duplicate rows are noticed once
        let p = plan("name,ra_deg,dec\nA,1,2\nA,1,2\nA,9,9\n", true, None).unwrap();
        assert_eq!((p.objects.len(), p.duplicates.len()), (2, 1));
    }

    #[test]
    fn json_that_is_deep_or_new_or_foreign_is_refused() {
        let deep = format!("{}1{}", "[".repeat(5000), "]".repeat(5000));
        assert_eq!(plan_json(deep.as_bytes(), None, &[], &opts(true, None)).unwrap_err(), FileErr::BadJson);
        let j = |s: &str| plan_json(s.as_bytes(), None, &[], &opts(true, None));
        assert!(matches!(j(r#"{"version":2,"items":[]}"#), Err(FileErr::BadVersion(_))));
        assert!(matches!(j(r#"{"items":[]}"#), Err(FileErr::BadVersion(_))));
        assert_eq!(j(r#"{"format":"x","version":1}"#).unwrap_err(), FileErr::BadFormat);
        assert_eq!(j(r#"[1]"#).unwrap_err(), FileErr::BadJson);
        // an override field is not read as anything, an unknown user id is an error, a file object is made new
        let p = j(r#"{"version":1,"allow_near_sun":true,"items":[{"ref":"user:8d5a1b0e-0000-4000-8000-000000000001"},{"ref":"user:8d5a1b0e-0000-4000-8000-000000000002","note":"n"},{"ref":"bad"}],
            "objects":[{"id":"user:8d5a1b0e-0000-4000-8000-000000000002","name":"Mine","ra_deg":10,"dec_deg":5,"kind":"galaxy"}]}"#).unwrap();
        assert_eq!((p.errors.len(), p.objects.len(), p.items.len()), (2, 1, 1), "{p:?}");
    }

    // -------------------------------------------------------------- over HTTP

    struct Rig {
        app: axum::Router,
        dir: std::path::PathBuf,
        store: Arc<store::SkyStore>,
    }

    fn rig(name: &str) -> Rig {
        let dir = std::env::temp_dir().join(format!("skyctl-skyimport-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        skyctl_sky::testpack::write_test_pack(&dir.join("pack")).unwrap();
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let st = store::SkyStore::open(&dir.join("state").join("sky")).unlimited();
        let sky = Arc::new(crate::skyapi::Sky::with_pool(vec![dir.join("pack")], crate::skyapi::SkyPool::new(2, 8)).with_store(st));
        let store = sky.store.clone();
        let opts = crate::api::Options { sky, ..Default::default() };
        let app = router(crate::api::AppState { engine: h, storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts }, dir.clone());
        Rig { app, dir, store }
    }

    async fn call(r: &Rig, method: &str, uri: &str, ct: Option<&str>, body: Vec<u8>) -> (StatusCode, HeaderMap, Vec<u8>) {
        let mut rq = axum::http::Request::builder().method(method).uri(uri);
        if let Some(ct) = ct {
            rq = rq.header("content-type", ct);
        }
        let resp = r.app.clone().oneshot(rq.body(Body::from(body)).unwrap()).await.unwrap();
        let (s, h) = (resp.status(), resp.headers().clone());
        (s, h, axum::body::to_bytes(resp.into_body(), 20_000_000).await.unwrap().to_vec())
    }

    fn j(b: &[u8]) -> Value {
        serde_json::from_slice(b).unwrap_or(Value::Null)
    }

    fn tree(dir: &std::path::Path) -> Vec<(String, Vec<u8>)> {
        let mut v = Vec::new();
        fn walk(p: &std::path::Path, base: &std::path::Path, v: &mut Vec<(String, Vec<u8>)>) {
            for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() { walk(&p, base, v) } else { v.push((p.strip_prefix(base).unwrap().display().to_string(), std::fs::read(&p).unwrap_or_default())) }
            }
        }
        walk(&dir.join("state"), dir, &mut v);
        v.sort();
        v
    }

    const CSV: &str = "Catalogue Entry,Familiar Name,Right Ascension (j2000),Declination (j2000),Type,Magnitude,Note,Rises over 10\u{ba}\nM 31,Andromeda,00h 00m 00s,+80\u{b0} 00' 00\",Galaxy,3.4,\"=cmd|' /c calc'!A1\",07:00\nBarnard 33,Horsehead,05h 40m 59s,-02\u{b0} 27' 30\",Dark Nebula,,,\nMy spot,,12:00:00,+10 00 00,Other,,,\nSaturn,,,,,,,\nNothing,,,,,,,\n";

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_dry_run_saves_nothing_and_a_commit_makes_a_new_list_from_the_catalogue() {
        let r = rig("csv");
        let before = tree(&r.dir);
        let (s, _, b) = call(&r, "POST", "/api/sky/lists/import?dry_run=true&create_objects=true", Some("text/csv; charset=utf-8"), CSV.as_bytes().to_vec()).await;
        let v = j(&b);
        assert_eq!(s, StatusCode::OK, "{v}");
        assert_eq!(v["pack"], "ready");
        // M 31 is the catalogue's own object (the file's position, 80 degrees off, is ignored), Saturn is a body, the others are new or errors
        let refs: Vec<&Value> = v["preview"].as_array().unwrap().iter().map(|p| &p["ref"]).collect();
        assert_eq!(refs[0], "dso:NGC 224", "{v}");
        assert_eq!(v["counts"]["coords_ignored"], 1);
        assert_eq!(v["counts"]["ignored_columns"], 1);
        assert!(refs.iter().any(|x| *x == "body:Saturn"));
        assert_eq!(v["counts"]["new_objects"], json!(v["preview"].as_array().unwrap().iter().filter(|p| p["new_object"] == true).count()));
        assert_eq!(v["errors"][0]["row"], 6, "{v}");
        assert_eq!(tree(&r.dir), before, "a dry run writes nothing");
        // the commit
        let (s, h, b) = call(&r, "POST", "/api/sky/lists/import?create_objects=true&name=Autumn%20set", Some("text/csv"), CSV.as_bytes().to_vec()).await;
        let v = j(&b);
        assert_eq!(s, StatusCode::CREATED, "{v}");
        assert_eq!(h.get("etag").unwrap(), "\"1\"");
        assert_eq!(v["list"]["name"], "Autumn set");
        let id = v["list"]["id"].as_str().unwrap().to_string();
        assert_eq!(r.store.lists().len(), 1);
        assert!(r.store.objects().1.iter().all(|o| o.origin == "import"));
        // without create_objects the unknown row is skipped, not made
        let (_, _, b) = call(&r, "POST", "/api/sky/lists/import?dry_run=1", Some("text/csv"), CSV.as_bytes().to_vec()).await;
        assert_eq!(j(&b)["counts"]["new_objects"], 0);
        assert!(j(&b)["skipped"].as_array().unwrap().len() >= 2);
        // an import is a new list each time and never touches the first
        let (s, _, b) = call(&r, "POST", "/api/sky/lists/import", Some("text/csv"), CSV.as_bytes().to_vec()).await;
        assert_eq!(s, StatusCode::CREATED);
        assert_ne!(j(&b)["list"]["id"], json!(id));
        assert_eq!(r.store.lists().len(), 2);
        assert_eq!(r.store.list(&id).unwrap().rev, 1);
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_door_checks_type_size_and_unit() {
        let r = rig("door");
        let (s, _, b) = call(&r, "POST", "/api/sky/lists/import", Some("text/plain"), b"name\nx".to_vec()).await;
        assert_eq!((s, j(&b)["key"].clone()), (StatusCode::UNSUPPORTED_MEDIA_TYPE, json!("error.sky.import_content_type")));
        let (s, _, _) = call(&r, "POST", "/api/sky/lists/import", None, b"name\nx".to_vec()).await;
        assert_eq!(s, StatusCode::UNSUPPORTED_MEDIA_TYPE);
        let big = vec![b'a'; store::MAX_BODY_BYTES + 1];
        let (s, _, _) = call(&r, "POST", "/api/sky/lists/import", Some("text/csv"), big).await;
        assert_eq!(s, StatusCode::PAYLOAD_TOO_LARGE, "an_import_over_the_cap_is_a_413_before_it_is_read");
        let (s, _, b) = call(&r, "POST", "/api/sky/lists/import?dry_run=maybe", Some("text/csv"), b"name\nx".to_vec()).await;
        assert_eq!((s, j(&b)["key"].clone()), (StatusCode::BAD_REQUEST, json!("error.sky.import_bad_param")));
        let bare = b"name,ra,dec\nA,6,10\nB,20,-5\n".to_vec();
        let (s, _, b) = call(&r, "POST", "/api/sky/lists/import?dry_run=true&create_objects=true", Some("text/csv"), bare.clone()).await;
        let v = j(&b);
        assert_eq!((s, v["ra_unit"]["needed"].clone(), v["ra_unit"]["range"].clone()), (StatusCode::OK, json!(true), json!([6.0, 20.0])), "{v}");
        let (s, _, b) = call(&r, "POST", "/api/sky/lists/import?create_objects=true", Some("text/csv"), bare.clone()).await;
        assert_eq!((s, j(&b)["key"].clone()), (StatusCode::BAD_REQUEST, json!("error.sky.import_ra_unit")));
        assert!(r.store.lists().is_empty());
        let (s, _, _) = call(&r, "POST", "/api/sky/lists/import?create_objects=true&ra_unit=hours", Some("text/csv"), bare).await;
        assert_eq!(s, StatusCode::CREATED);
        let (s, _, b) = call(&r, "POST", "/api/sky/lists/import", Some("text/csv"), b"name,ra_deg,dec\nZzz,1,2\n".to_vec()).await;
        assert_eq!((s, j(&b)["key"].clone()), (StatusCode::BAD_REQUEST, json!("error.sky.import_nothing")));
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn an_export_guards_formulas_names_its_file_by_id_and_reads_back() {
        let r = rig("export");
        let o = |name: &str, ra: f64, dec: f64| store::ObjectIn { name: Some(name.into()), ra_deg: Some(ra), dec_deg: Some(dec), ..Default::default() };
        let (made, _) = r.store.create_objects(&[o("=HYPERLINK(\"http://x\")", 10.0, -5.0), o("Plain, with comma", 20.0, 5.0)], Some(0)).unwrap();
        let l = r
            .store
            .create_list(&store::ListIn {
                name: Some("a\r\nb\"; name.csv".into()),
                items: Some(vec![
                    store::ItemIn { reference: Some("dso:M 31".into()), note: Some("@SUM(A1)".into()) },
                    store::ItemIn { reference: Some("body:Moon".into()), note: None },
                    store::ItemIn { reference: Some(made[0].id.clone()), note: None },
                    store::ItemIn { reference: Some(made[1].id.clone()), note: Some("+1".into()) },
                ]),
                ..Default::default()
            })
            .unwrap();
        let before = tree(&r.dir);
        let (s, h, b) = call(&r, "GET", &format!("/api/sky/lists/{}/export?format=csv", l.id), None, vec![]).await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(h.get("content-type").unwrap(), "text/csv; charset=utf-8");
        assert_eq!(h.get("content-disposition").unwrap().to_str().unwrap(), format!("attachment; filename=\"skyctl-list-{}.csv\"", &l.id[..8]));
        let text = String::from_utf8(b).unwrap();
        assert!(text.starts_with("name,ra_deg,dec_deg,type,magnitude,note,id\r\n"), "no byte order mark: {text}");
        for line in text.lines().skip(1) {
            for cell in line.split(',') {
                assert!(!cell.starts_with(['=', '@', '+']), "an unguarded cell {cell:?} in {line}");
            }
        }
        assert!(text.contains("'=HYPERLINK") && text.contains("'@SUM(A1)") && text.contains("'+1") && text.contains("\"Plain, with comma\""), "{text}");
        assert!(text.contains("NGC 224") || text.contains("M 31"), "{text}");
        assert_eq!(tree(&r.dir), before, "an_export_has_no_side_effect");
        // read back: the same list, as a new one, with the apostrophes taken off again
        let (s, _, b) = call(&r, "POST", "/api/sky/lists/import?create_objects=true&name=Back", Some("text/csv"), text.into_bytes()).await;
        let v = j(&b);
        assert_eq!(s, StatusCode::CREATED, "{v}");
        let names: Vec<String> = r.store.objects().1.iter().map(|o| o.name.clone()).collect();
        assert_eq!(names.iter().filter(|n| n.starts_with("=HYPERLINK")).count(), 1, "the guard is taken off and the object that was there is used: {names:?}");
        assert_eq!(v["report"]["counts"]["existing_objects"], 2, "{v}");
        // JSON: no site, no times, and it reads back
        let (s, h, b) = call(&r, "GET", &format!("/api/sky/lists/{}/export?format=json", l.id), None, vec![]).await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(h.get("content-type").unwrap(), "application/json");
        let doc = j(&b);
        assert_eq!((doc["format"].clone(), doc["version"].clone(), doc["objects"].as_array().unwrap().len()), (json!("skyctl-list"), json!(1), 2));
        assert!(!doc.to_string().contains("_utc"));
        let (s, _, b) = call(&r, "POST", "/api/sky/lists/import?dry_run=true&create_objects=true", Some("application/json"), b).await;
        assert_eq!((s, j(&b)["counts"]["items"].clone()), (StatusCode::OK, json!(4)), "{}", j(&b));
        // wrong format, wrong id
        let (s, _, _) = call(&r, "GET", &format!("/api/sky/lists/{}/export?format=xls", l.id), None, vec![]).await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
        let (s, _, _) = call(&r, "GET", "/api/sky/lists/..%2F..%2Fetc/export", None, vec![]).await;
        assert_eq!(s, StatusCode::NOT_FOUND);
        let _ = std::fs::remove_dir_all(&r.dir);
    }
}
