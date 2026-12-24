//! What a key of another box's page is shown (ADR 0093, addendum "Manage"). Two things:
//!
//! * [`status_view`]: the status such a key gets on its socket. An ALLOWLIST of the blocks the planning and running screens read, so that a block
//!   added to the status later is not shown until somebody adds it here;
//! * [`scrub`]: what is taken out of every JSON answer to such a key: the site, file system paths, serial numbers.
//!
//! What this does NOT hide: the altitudes and rise times of objects over a night depend on the site, so whoever may plan here can work the site out
//! from them. The site is not handed over; it is not a secret from a key with Manage.

use serde_json::{Map, Value};

/// The blocks of the status a Manage key is sent. Never `site`, `access`, `pairing`, `wifi`, `secure_address`, `session_log`, `notices` (their
/// texts can name files and addresses), `downloads`, `memory`, or anything about the box's drives.
const STATUS_BLOCKS: [&str; 28] = [
    "version", "deepsky", "profile", "box", "plan_run", "filter_plan", "recentre", "star_focus", "run_recovery", "run_carried_on", "hand_run",
    "capture", "camera", "guide_camera", "guide", "guiding", "mount", "focuser", "filter_wheel", "rotator", "flat_cover", "optics", "rig", "flip",
    "auto_flip", "engine_stalled_s", "server_time_unix_ms", "server_tz",
];

/// Keys that say where the box is, or name a place on its disk or a piece of hardware: removed at any depth.
const PRIVATE_KEYS: [&str; 11] = [
    "site_time", "latitude", "longitude", "latitude_deg", "longitude_deg", "longitude_east_deg", "lat_deg", "lon_deg", "lst_hours", "serial", "serial_number",
];

/// Where a path on a box starts. A string that holds one is cut there.
const PATH_ROOTS: [&str; 9] = ["/media/", "/mnt/", "/home/", "/var/", "/opt/", "/run/media/", "/Users/", "/Volumes/", "/tmp/"];

/// Takes the site, paths and serial numbers out of a value.
pub fn scrub(v: &mut Value) {
    match v {
        Value::Object(m) => {
            // a page tells "no site" (`null`) from "a site": that stays, the place does not
            if let Some(site) = m.get_mut("site").filter(|s| !s.is_null()) {
                *site = Value::Object(Map::new());
            }
            m.retain(|k, _| !PRIVATE_KEYS.contains(&k.as_str()));
            m.values_mut().for_each(scrub);
        }
        Value::Array(a) => a.iter_mut().for_each(scrub),
        Value::String(s) => {
            if let Some(at) = PATH_ROOTS.iter().filter_map(|r| s.find(r)).min() {
                s.truncate(at);
                s.push('…');
            }
        }
        _ => {}
    }
}

fn drop_in(m: &mut Map<String, Value>, block: &str, keys: &[&str]) {
    if let Some(b) = m.get_mut(block).and_then(Value::as_object_mut) {
        keys.iter().for_each(|k| {
            b.remove(*k);
        });
    }
}

/// The status as a Manage key sees it, from the status as the box's own page sees it.
pub fn status_view(full: &Value) -> Value {
    let mut m: Map<String, Value> = full.as_object().map(|o| o.iter().filter(|(k, _)| STATUS_BLOCKS.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
    // a camera's id is often its serial number; files and folders are the box's own business
    drop_in(&mut m, "camera", &["id"]);
    drop_in(&mut m, "guide_camera", &["id"]);
    drop_in(&mut m, "focuser", &["id", "serial_number"]);
    drop_in(&mut m, "filter_wheel", &["id"]);
    drop_in(&mut m, "rotator", &["id"]);
    drop_in(&mut m, "flat_cover", &["id"]);
    drop_in(&mut m, "capture", &["file", "last_file", "plan"]);
    // altitude, azimuth and hour angle of where the mount points, beside its coordinates and the time, would give the site exactly
    if let Some(p) = m.get_mut("mount").and_then(Value::as_object_mut) {
        drop_in(p, "pointing", &["altitude_deg", "azimuth_deg", "hour_angle_h"]);
        drop_in(p, "park_info", &["position"]);
    }
    // the page tells the two streams apart
    m.insert("remote_view".into(), Value::Bool(true));
    let mut out = Value::Object(m);
    scrub(&mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_site_paths_and_serials_are_taken_out_at_any_depth() {
        let mut v = json!({ "a": [{ "site": { "lat_deg": 1.0 }, "lst_hours": 3.0, "name": "M 31" }], "error": "cannot write /media/pi/disk/x.fits", "ok": "3/4" });
        scrub(&mut v);
        assert_eq!(v, json!({ "a": [{ "site": {}, "name": "M 31" }], "error": "cannot write …", "ok": "3/4" }));
        let mut none = json!({ "site": null, "reason_key": "error.sky.no_site" });
        scrub(&mut none);
        assert_eq!(none["site"], Value::Null);
    }

    #[test]
    fn the_status_of_a_key_is_an_allowlist() {
        let full = json!({
            "version": "1", "site": { "latitude": 51.5, "longitude": -0.1 }, "sky_sun": { "altitude_deg": 1.0 }, "access": { "mode": "password" },
            "wifi": { "ssid": "home" }, "notices": [{ "text": "x" }], "session_log": { "dir": "/home/pi" }, "something_new": 1,
            "camera": { "id": "SN123", "name": "ASI2600" }, "capture": { "state": "idle", "last_file": "/media/x/a.fits" },
            "mount": { "info": "AM5", "site_time": { "ok": true }, "pointing": { "ra_hours": 1.0, "altitude_deg": 40.0, "azimuth_deg": 10.0, "hour_angle_h": 1.0 }, "park_info": { "kind": "box", "position": { "alt": 1 } } },
        });
        let v = status_view(&full);
        assert_eq!(v, json!({ "version": "1", "remote_view": true, "camera": { "name": "ASI2600" }, "capture": { "state": "idle" }, "mount": { "info": "AM5", "pointing": { "ra_hours": 1.0 }, "park_info": { "kind": "box" } } }));
    }
}
