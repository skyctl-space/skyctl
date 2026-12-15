//! Tiny JSON settings file shared by features (storage location, optics). Each feature owns one key;
//! writes merge into the existing file and are atomic (write temp + rename).

use serde_json::{Map, Value};
use std::path::Path;

pub fn read(file: &Path) -> Map<String, Value> {
    std::fs::read(file)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

/// Serialises read-modify-write cycles: the engine and the API both write this file.
static WRITE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn set(file: &Path, key: &str, value: Value) -> Result<(), String> {
    let _guard = WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut m = read(file);
    m.insert(key.to_string(), value);
    let tmp = file.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(&Value::Object(m)).unwrap_or_default())
        .and_then(|_| std::fs::rename(&tmp, file))
        .map_err(|e| format!("cannot save settings to {}: {e}", file.display()))
}

/// Changes the whole file in one locked read-modify-write (two writers of different keys never lose each other's change).
pub fn update(file: &Path, change: impl FnOnce(&mut Map<String, Value>)) -> Result<(), String> {
    let _guard = WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut m = read(file);
    change(&mut m);
    let tmp = file.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(&Value::Object(m)).unwrap_or_default())
        .and_then(|_| std::fs::rename(&tmp, file))
        .map_err(|e| format!("cannot save settings to {}: {e}", file.display()))
}

/// The first start under the new name (ADR 0059): when `skyctl.json` does not exist yet and the settings file of the old name sits next to it, the old
/// one is COPIED (never renamed, so a rollback to the old package finds its file as it was). Returns the file it copied from.
// rustflare-legacy:begin
pub fn adopt_legacy_settings(file: &Path) -> Option<std::path::PathBuf> {
    if file.file_name()? != "skyctl.json" || file.exists() {
        return None;
    }
    let old = file.with_file_name("rustflare.json");
    if !old.is_file() {
        return None;
    }
    match std::fs::copy(&old, file) {
        Ok(_) => Some(old),
        Err(e) => {
            log::warn!("cannot copy the settings of the old name {} to {}: {e}", old.display(), file.display());
            None
        }
    }
}

#[cfg(test)]
mod legacy_tests {
    use super::*;

    #[test]
    fn the_old_settings_file_is_copied_once_and_kept() {
        let d = std::env::temp_dir().join(format!("skyctl-legacy-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let (old, new) = (d.join("rustflare.json"), d.join("skyctl.json"));
        assert_eq!(adopt_legacy_settings(&new), None, "no old file, nothing to copy");
        std::fs::write(&old, br#"{"data_dir":"/media/x/rustflare","guiding_calibration":{"a":1}}"#).unwrap();
        assert_eq!(adopt_legacy_settings(&new), Some(old.clone()));
        assert_eq!(read(&new)["guiding_calibration"], serde_json::json!({"a": 1}));
        assert!(old.exists(), "the old file is never renamed: a rollback finds it as it was");
        // a second start finds skyctl.json and leaves it alone, even when the old file changed
        std::fs::write(&old, b"{}").unwrap();
        assert_eq!(adopt_legacy_settings(&new), None);
        assert!(read(&new).contains_key("data_dir"));
        // another file name (a custom SKYCTL_CONFIG) is never touched
        assert_eq!(adopt_legacy_settings(&d.join("other.json")), None);
        let _ = std::fs::remove_dir_all(&d);
    }
}
// rustflare-legacy:end

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keys_do_not_clobber_each_other() {
        let f = std::env::temp_dir().join(format!("skyctl-config-test-{}.json", std::process::id()));
        std::fs::remove_file(&f).ok();
        set(&f, "data_dir", json!("/x")).unwrap();
        set(&f, "optics", json!({"focal_length_mm": 700})).unwrap();
        let m = read(&f);
        assert_eq!(m["data_dir"], json!("/x"));
        assert_eq!(m["optics"]["focal_length_mm"], json!(700));
        std::fs::remove_file(&f).ok();
    }
}
