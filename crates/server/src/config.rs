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
    skyctl_access::store::write_durable(file, &tmp, &serde_json::to_vec_pretty(&Value::Object(m)).unwrap_or_default())
        .map_err(|e| format!("cannot save settings to {}: {e}", file.display()))
}

/// Changes the whole file in one locked read-modify-write (two writers of different keys never lose each other's change).
pub fn update(file: &Path, change: impl FnOnce(&mut Map<String, Value>)) -> Result<(), String> {
    let _guard = WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut m = read(file);
    change(&mut m);
    let tmp = file.with_extension("json.tmp");
    skyctl_access::store::write_durable(file, &tmp, &serde_json::to_vec_pretty(&Value::Object(m)).unwrap_or_default())
        .map_err(|e| format!("cannot save settings to {}: {e}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_settings_write_is_durable_and_leaves_no_temp_file() {
        let d = std::env::temp_dir().join(format!("skyctl-config-durable-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("config.json");
        set(&f, "a", json!(1)).unwrap();
        update(&f, |m| { m.insert("b".into(), json!(2)); }).unwrap();
        let m = read(&f);
        assert_eq!(m["a"], json!(1));
        assert_eq!(m["b"], json!(2));
        assert!(!f.with_extension("json.tmp").exists());
        std::fs::remove_dir_all(&d).ok();
    }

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
