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
const PRIVATE_KEYS: [&str; 15] = [
    "site_time", "latitude", "longitude", "latitude_deg", "longitude_deg", "longitude_east_deg", "lat_deg", "lon_deg", "lst_hours", "serial", "serial_number",
    // an hour angle under any name: with the coordinates and the time it is the longitude
    "hour_angle_h", "minutes_to_meridian", "sun_min", "mount_min",
];

/// Where a path on a box starts. A string that holds one is cut there.
const PATH_ROOTS: [&str; 9] = ["/media/", "/mnt/", "/home/", "/var/", "/opt/", "/run/media/", "/Users/", "/Volumes/", "/tmp/"];

/// Where a Windows path starts in a string, if one does: a drive (`C:\\Users\\name\\...`, `D:/data/...`, any letter, either slash) or a network share (`\\\\server\\share\\...`,
/// and `//server/share/...` when it starts a word, so that `http://host` is left alone). The account name sits in `C:\\Users\\<name>`, so the cut is at the root.
fn windows_path_start(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let at_word = |i: usize| i == 0 || !b[i - 1].is_ascii_alphanumeric();
    (0..b.len()).find(|&i| {
        let drive = b[i].is_ascii_alphabetic() && at_word(i) && b.get(i + 1) == Some(&b':') && matches!(b.get(i + 2), Some(b'\\') | Some(b'/'));
        let unc = (b[i] == b'\\' && b.get(i + 1) == Some(&b'\\')) || (b[i] == b'/' && b.get(i + 1) == Some(&b'/') && (i == 0 || b[i - 1].is_ascii_whitespace() || matches!(b[i - 1], b'"' | b'\'' | b'(' | b'=')));
        drive || unc
    })
}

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
            if let Some(at) = PATH_ROOTS.iter().filter_map(|r| s.find(r)).chain(windows_path_start(s)).min() {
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
    // its words count the minutes to the meridian too
    if let Some(msg) = m.get_mut("auto_flip").and_then(|a| a.get_mut("message")) {
        *msg = Value::String(String::new());
    }
    if let Some(tz) = m.get_mut("server_tz").and_then(Value::as_object_mut) {
        let name = zone_of_offset(tz.get("utc_offset_s").and_then(Value::as_i64).unwrap_or(0));
        tz.insert("name".into(), Value::String(name));
    }
    // the page tells the two streams apart
    m.insert("remote_view".into(), Value::Bool(true));
    let mut out = Value::Object(m);
    scrub(&mut out);
    out
}

/// A zone name that says the offset from UTC and nothing about where: what a browser can format a time with.
fn zone_of_offset(s: i64) -> String {
    let (h, m) = (s.abs() / 3600, s.abs() % 3600 / 60);
    match (s, m) {
        (0, _) => "UTC".into(),
        // the `Etc` names have their sign the other way round
        (_, 0) => format!("Etc/GMT{}{h}", if s > 0 { '-' } else { '+' }),
        _ => format!("{}{h:02}:{m:02}", if s > 0 { '+' } else { '-' }),
    }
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
    fn windows_paths_are_cut_too_so_no_account_name_leaves_the_box() {
        for (said, left) in [
            (r"cannot write C:\Users\alice\Pictures\a.fits", "cannot write …"),
            (r"cannot write d:\data\a.ser", "cannot write …"),
            ("cannot write C:/Users/alice/a.fits", "cannot write …"),
            (r"C:\Users\alice", "…"),
            (r"cannot reach \\nas01\captures\alice\a.fits", "cannot reach …"),
            ("cannot reach //nas01/captures/alice/a.fits", "cannot reach …"),
            (r"opened (\\nas01\x) failed", "opened (…"),
        ] {
            let mut v = json!({ "error": said });
            scrub(&mut v);
            assert_eq!(v["error"], left, "{said}");
            assert!(!left.contains("alice"));
        }
        // text that only looks like it stays
        for ok in ["http://host/a", "https://skyctl.app/x", "at 12:30/4", "M 31: C/D", "id:/x", "a//b", "ratio 3:/"] {
            let mut v = json!({ "t": ok });
            scrub(&mut v);
            assert_eq!(v["t"], ok);
        }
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

    /// M3: with `ra_hours` and the box's clock, the minutes to the meridian give the hour angle, and that gives the longitude to a fraction of a
    /// degree. Everything that is such a number goes, and the zone's name (it names the region).
    #[test]
    fn a_key_cannot_work_out_the_longitude_from_the_status() {
        let (lon, unix) = (-84.08_f64, 1_800_000_000.0_f64);
        let lst = skyctl_tracking::solar::local_sidereal_hours(unix, lon);
        let ra = (lst + 1.5).rem_euclid(24.0);
        let full = json!({
            "server_time_unix_ms": unix * 1000.0, "server_tz": { "name": "America/Costa_Rica", "utc_offset_s": -21600 },
            "mount": { "pointing": { "ra_hours": ra, "dec_deg": 10.0, "minutes_to_meridian": 89.75, "age_s": 0.1 } },
            "auto_flip": { "stage": "waiting", "message": "flip in 89 min", "sun_min": 89.75, "mount_min": 89.75 },
        });
        let v = status_view(&full);
        let text = v.to_string();
        for gone in ["minutes_to_meridian", "sun_min", "mount_min", "89", "America", "Costa"] {
            assert!(!text.contains(gone), "{gone}: {text}");
        }
        assert_eq!(v["server_tz"], json!({ "name": "Etc/GMT+6", "utc_offset_s": -21600 }), "the clock times still read right");
        assert_eq!(zone_of_offset(19800), "+05:30");
        assert_eq!(zone_of_offset(3600), "Etc/GMT-1");
        assert_eq!(zone_of_offset(-16200), "-04:30");
        assert_eq!(zone_of_offset(0), "UTC");
    }
}
