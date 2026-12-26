//! What each port does when the box gets power, before SkyCtl has started: Nightbase's `/etc/nightbase/power.toml`, which its boot service applies.
//! SkyCtl only reads and edits it.
//!
//! ```toml
//! [boot]
//! dc1 = "off"   # "off", "on", or a duty in percent for a port that can dim
//! dc3 = 30
//! ```
//!
//! As Nightbase reads it: a port the file does not name, or gives a value that is none of these, is off.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use toml_edit::{value, DocumentMut, Item, Table};

/// The percent each port the file names starts at; 0 is off.
pub type States = BTreeMap<String, u8>;

fn document(path: &Path) -> Result<DocumentMut, String> {
    match std::fs::read_to_string(path) {
        Ok(t) => t.parse::<DocumentMut>().map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(DocumentMut::new()),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

fn percent(v: &Item) -> u8 {
    if let Some(n) = v.as_integer() {
        return u8::try_from(n).ok().filter(|n| *n <= 100).unwrap_or(0);
    }
    match v.as_str().map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("on") => 100,
        Some(s) => s.parse::<u8>().ok().filter(|n| *n <= 100).unwrap_or(0),
        None => 0,
    }
}

/// The boot states the file names.
pub fn read(path: &Path) -> Result<States, String> {
    let doc = document(path)?;
    Ok(doc.get("boot").and_then(Item::as_table_like).map(|t| t.iter().map(|(id, v)| (id.to_string(), percent(v))).collect()).unwrap_or_default())
}

/// Sets one port, keeping everything else in the file (comments, other ports).
pub fn write(path: &Path, id: &str, percent: u8) -> Result<(), String> {
    let mut doc = document(path)?;
    let boot = doc.entry("boot").or_insert_with(|| Item::Table(Table::new()));
    let boot = boot.as_table_like_mut().ok_or_else(|| format!("{}: `boot` is not a table", path.display()))?;
    let new = match percent {
        0 => value("off"),
        100 => value("on"),
        n => value(i64::from(n)),
    };
    match boot.get_mut(id).and_then(Item::as_value_mut) {
        // the comment beside the old value stays beside the new one
        Some(old) => {
            let decor = old.decor().clone();
            *old = new.into_value().map_err(|_| "not a value".to_string())?;
            *old.decor_mut() = decor;
        }
        None => {
            boot.insert(id, new);
        }
    }
    save(path, &doc.to_string()).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// Through a temporary file and a rename where the folder can be written; else (the box gives the service the file alone) in place. Synced either way:
/// these boxes lose power without warning.
fn save(path: &Path, text: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("toml.tmp");
    let put = |to: &Path| -> std::io::Result<()> {
        let mut f = std::fs::File::create(to)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()
    };
    match put(&tmp) {
        Ok(()) => {
            std::fs::rename(&tmp, path)?;
            if let Some(dir) = path.parent() {
                std::fs::File::open(dir).and_then(|d| d.sync_all()).ok();
            }
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => put(path),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_is_set_and_the_rest_of_the_file_stays() {
        let f = std::env::temp_dir().join(format!("skyctl-boot-{}.toml", std::process::id()));
        std::fs::write(&f, "# mine\n[boot]\ndc1 = \"off\"\ndc2 = \"on\" # the camera\ndc3 = 30\ndc4 = \"nonsense\"\n").unwrap();
        assert_eq!(read(&f).unwrap(), States::from([("dc1".into(), 0), ("dc2".into(), 100), ("dc3".into(), 30), ("dc4".into(), 0)]));
        write(&f, "dc1", 40).unwrap();
        write(&f, "dc2", 100).unwrap();
        write(&f, "dc3", 0).unwrap();
        let text = std::fs::read_to_string(&f).unwrap();
        assert_eq!(text, "# mine\n[boot]\ndc1 = 40\ndc2 = \"on\" # the camera\ndc3 = \"off\"\ndc4 = \"nonsense\"\n");
        std::fs::remove_file(f).ok();
    }

    #[test]
    fn a_missing_file_is_every_port_off_and_a_broken_one_is_an_error_left_alone() {
        let f = std::env::temp_dir().join(format!("skyctl-boot-broken-{}.toml", std::process::id()));
        std::fs::remove_file(&f).ok();
        assert!(read(&f).unwrap().is_empty());
        std::fs::write(&f, "[boot").unwrap();
        assert!(read(&f).is_err());
        assert!(write(&f, "dc1", 0).is_err());
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "[boot");
        std::fs::remove_file(f).ok();
    }
}
