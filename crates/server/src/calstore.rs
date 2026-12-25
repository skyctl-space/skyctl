//! The guiding calibration, kept across a restart and a reconnect (#99).
//!
//! It says which way each mount axis moves the picture and how fast, so it holds for as long as the camera sits the same way on the same
//! telescope and the same mount: the camera, the effective focal length, the pixel size, the binning and the mount's model. It is saved
//! whenever a calibration finishes and loaded when a camera and a mount are connected and none is in use. It cannot know that the camera
//! was turned in its holder, so the notice that says it was restored also says to calibrate again after that.

use skyctl_tracking::guiding::Calibration;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;

const KEY: &str = "guiding_calibration";
/// A calibration older than this is not offered again (the set-up has been taken apart and put together many times by then).
const MAX_AGE_S: i64 = 30 * 24 * 3600;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Context {
    pub camera: String,
    /// Effective focal length in mm, to the millimetre; None when the optics are not set.
    pub focal_mm: Option<f64>,
    pub pixel_um: Option<f64>,
    pub binning: u32,
    /// The mount's model without the port it is on (the port changes when the adapter is plugged in again).
    pub mount: String,
}

impl Context {
    pub fn new(camera: &str, focal_mm: Option<f64>, pixel_um: Option<f64>, binning: u32, mount_info: &str) -> Context {
        Context {
            camera: camera.to_string(),
            focal_mm: focal_mm.map(|f| f.round()),
            pixel_um: pixel_um.map(|p| (p * 100.0).round() / 100.0),
            binning: binning.max(1),
            mount: mount_model(mount_info),
        }
    }
}

/// "iOptron HAE69C on /dev/serial/by-id/usb-..." gives "iOptron HAE69C".
pub fn mount_model(info: &str) -> String {
    info.split(" on ").next().unwrap_or(info).trim().to_string()
}

/// Which side of the meridian the mount's hour angle was on when the calibration was made (issue #304). A meridian flip turns the picture by
/// 180 degrees, so a calibration holds only for the side it was made on; the flip turns the stored one over and saves it with the new side.
/// The side is taken from the hour angle because no driver reports the pier side in a form we can rely on (the AM3's `:GU#` flags change at a
/// flip but which character is not documented). A mount that stays on its first side past the meridian is called `West` here; that is why a
/// difference of sides only turns a calibration over when a flip is on record since it was saved (`plan_restore`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side { East, West }

impl Side {
    /// The side for saving: the sign of the hour angle (hours, negative before the meridian).
    pub fn from_hour_angle(ha_h: f64) -> Side { if ha_h > 0.0 { Side::West } else { Side::East } }
    /// The side for restoring: none within `NEAR_MERIDIAN_H` of the meridian, where the sign says too little.
    pub fn from_hour_angle_checked(ha_h: f64) -> Option<Side> { (ha_h.abs() >= NEAR_MERIDIAN_H).then(|| Side::from_hour_angle(ha_h)) }
    pub fn word(self) -> &'static str { match self { Side::East => "east", Side::West => "west" } }
}

/// Whether the side of the pier can be read from the mount's hour angle now: not while it is at home or parked, where it points at nothing.
pub fn side_can_be_judged(at_home: Option<bool>, parked: bool) -> bool { at_home != Some(true) && !parked }

/// What to take as the side of the pier when a saved calibration is to be restored, or to wait.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Judged { Wait, Side(Option<Side>) }

/// The side the mount is on (or is being sent to), for the restore of a saved calibration. After a Go to or a flip the side the mount was SENT to
/// (`sync_ha_ref`, the target's hour angle at that moment) is the truth: a mount that is still slewing, above all one that left its home position
/// (where its RA is the sidereal time and its Dec is 90), reports positions on the way whose hour angle can be of either sign. With no such reference a
/// slewing mount is waited for, and a mount at rest is judged by its hour angle, as before. Measured 2026-12-13: a calibration made on the west side was
/// restored on the east side 0.4 s after a Go to left the home position, and guiding then pushed the Sun the wrong way until it diverged.
pub fn judge_side(sync_ha_ref: Option<f64>, mount_ha_h: Option<f64>, slewing: bool) -> Judged {
    // a Go to or a flip sent within 3 minutes of the meridian (the automatic flip goes one minute after it) names no side: look at the mount itself then
    if let Some(s) = sync_ha_ref.and_then(Side::from_hour_angle_checked) { return Judged::Side(Some(s)); }
    if slewing { return Judged::Wait; }
    Judged::Side(mount_ha_h.and_then(Side::from_hour_angle_checked))
}

/// The side of the pier for the pointing offset: where the last Go to or flip SENT the mount when that names a side, else the mount's own hour angle
/// now (away from the meridian). A flip one minute after the meridian names no side at the moment it is sent, and the old rule then never looked
/// at the mount, so no offset could be learned after it (found 2026-12-13, before the first real automatic flip with the offset).
pub fn pointing_side_of(sync_ha_ref: Option<f64>, mount_ha_h: Option<f64>) -> Option<Side> {
    sync_ha_ref.and_then(Side::from_hour_angle_checked).or_else(|| mount_ha_h.and_then(Side::from_hour_angle_checked))
}

/// Within this many hours (3 minutes) of the meridian the side is not read from the hour angle.
pub const NEAR_MERIDIAN_H: f64 = 0.05;

/// What a saved calibration is to be used as.
#[derive(Clone, Debug, PartialEq)]
pub enum Restore { AsSaved, TurnedOver, Refuse(String) }

/// `saved`: the side it was made on (None for a file written before the side was kept); `now`: the mount's side now (None when it cannot be
/// told); `flipped_since`: a flip that turned the mount over is on record after the calibration was saved. A calibration of the other side is
/// never used as it is: it is turned over when a flip explains the difference, refused otherwise.
pub fn plan_restore(saved: Option<Side>, now: Option<Side>, flipped_since: bool) -> Restore {
    match (saved, now) {
        (None, _) => Restore::Refuse("it was saved without the side of the pier it was made on, so it may be for the other side".into()),
        (_, None) => Restore::Refuse("the side of the pier the mount is on cannot be told now (the mount's position is not known, or it is at the meridian)".into()),
        (Some(a), Some(b)) if a == b => Restore::AsSaved,
        (Some(a), Some(b)) if flipped_since => { let _ = (a, b); Restore::TurnedOver }
        (Some(a), Some(b)) => Restore::Refuse(format!("it was made with the mount on the {} side and the mount is on the {} side now, with no meridian flip on record to explain it", a.word(), b.word())),
    }
}

/// `plan_restore` with the mount's frame: a calibration made in alt-az mode (`Calibration::altaz`) holds only on a mount in alt-az mode, whatever
/// side of the meridian (there is no pier side and nothing turns the picture over), and one made otherwise never on it. Both equatorial: the
/// pier-side rule as before.
pub fn plan_restore_framed(saved_altaz: bool, now_altaz: bool, saved: Option<Side>, now: Option<Side>, flipped_since: bool) -> Restore {
    match (saved_altaz, now_altaz) {
        (true, true) => Restore::AsSaved,
        (true, false) => Restore::Refuse("it was made with the mount in alt-az mode and the mount is not in alt-az mode now".into()),
        (false, true) => Restore::Refuse("it was not made with the mount in alt-az mode (or by an older version), and the mount is in alt-az mode now".into()),
        (false, false) => plan_restore(saved, now, flipped_since),
    }
}

/// What was known about the set-up when the calibration was made or last checked (`calcheck`). All unknown in a file from an older version.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stamp {
    /// The boot of the computer (empty where there is none is not kept).
    #[serde(default)]
    pub boot: Option<String>,
    /// The rotator's own angle, when one was open.
    #[serde(default)]
    pub rotator_deg: Option<f64>,
    /// When the calibration was made or last found to agree with the picture (a meridian flip's turn-over keeps it).
    #[serde(default)]
    pub checked: Option<i64>,
}

/// Replaces the stamp of the saved calibration (a new calibration, or one the picture agreed with).
pub fn stamp(file: &Path, stamp: &Stamp) -> Result<(), String> {
    let Some(mut v) = crate::config::read(file).remove(KEY) else { return Ok(()) };
    if let Some(o) = v.as_object_mut() { o.insert("stamp".into(), json!(stamp)); }
    crate::config::set(file, KEY, v)
}

/// Removes the saved calibration (the picture showed that it no longer fits).
pub fn forget(file: &Path) -> Result<(), String> {
    crate::config::update(file, |m| { m.remove(KEY); })
}

pub struct Saved { pub cal: Calibration, pub at: i64, pub side: Option<Side>, pub stamp: Stamp }

pub fn save(file: &Path, ctx: &Context, cal: &Calibration, now_unix: i64, side: Option<Side>) -> Result<(), String> {
    let side = side.filter(|_| cal.altaz.is_none()); // an alt-az mount has no side of the pier
    let stamp = crate::config::read(file).remove(KEY).and_then(|v| v.get("stamp").cloned());
    crate::config::set(file, KEY, json!({ "context": ctx, "calibration": cal, "at": now_unix, "side": side, "stamp": stamp }))
}

/// The saved calibration when it was made for this camera, optics and mount and is not too old.
pub fn load(file: &Path, ctx: &Context, now_unix: i64) -> Option<Saved> {
    let v = crate::config::read(file).remove(KEY)?;
    let saved: Context = serde_json::from_value(v.get("context")?.clone()).ok()?;
    let cal: Calibration = serde_json::from_value(v.get("calibration")?.clone()).ok()?;
    let at = v.get("at").and_then(Value::as_i64)?;
    let side = v.get("side").and_then(|s| serde_json::from_value(s.clone()).ok());
    let stamp = v.get("stamp").and_then(|s| serde_json::from_value(s.clone()).ok()).unwrap_or_default();
    (saved == *ctx && (0..=MAX_AGE_S).contains(&(now_unix - at))).then_some(Saved { cal, at, side, stamp })
}

/// The result of looking for a calibration to bring back: the calibration to use (None when it is refused), when it was saved, and why or how.
pub struct Restored { pub cal: Option<Calibration>, pub at: i64, pub plan: Restore, pub stamp: Stamp }

/// Looks the saved calibration up and decides what to do with it (`plan_restore`). A turned-over calibration is saved again at once with the
/// side it now holds for, so the next start finds it as it is. `flip_turned_unix`: when the last meridian flip that turned the mount over finished.
pub fn restore(file: &Path, ctx: &Context, now_unix: i64, altaz_now: bool, side_now: Option<Side>, flip_turned_unix: Option<i64>, dec_follows_pier: bool) -> Option<Restored> {
    let s = load(file, ctx, now_unix)?;
    let flipped_since = flip_turned_unix.is_some_and(|t| t >= s.at);
    let plan = plan_restore_framed(s.cal.altaz.is_some(), altaz_now, s.side, side_now, flipped_since);
    let cal = match &plan {
        Restore::AsSaved => Some(s.cal),
        Restore::TurnedOver => skyctl_tracking::flip::flipped_calibration(&s.cal, dec_follows_pier).inspect(|c| { let _ = save(file, ctx, c, s.at, side_now); }),
        Restore::Refuse(_) => None,
    };
    Some(Restored { cal, at: s.at, plan, stamp: s.stamp })
}

/// A saved dark or flat master whose file (and its float `_master.fits`) is not under the capture folder: the drive or folder it was on is
/// not there. At a new session that is normal and is not a warning; a file that is there and cannot be read is (`engine::try_load_master`).
pub fn master_absent(root: &Path, rel: &str) -> bool {
    let Ok(p) = crate::files::resolve(root, rel) else { return false };
    !p.exists() && !skyctl_stack::master::master_path(&skyctl_stack::master::stem_of(&p)).exists()
}

#[cfg(test)]
mod tests {
    use super::*;
    use skyctl_core::{Mat2, Vec2};

    fn cal() -> Calibration {
        let (p, s) = (Vec2::new(-0.78, 0.63), Vec2::new(0.65, 0.76));
        Calibration { primary_dir: p, secondary_dir: s, img_to_axes: Mat2::from_cols(p, s).invert().unwrap(), rate: [54.0, 56.7], altaz: None }
    }
    fn file(name: &str) -> std::path::PathBuf {
        let f = std::env::temp_dir().join(format!("skyctl-calstore-{name}-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&f);
        f
    }

    #[test]
    fn an_altaz_calibration_is_restored_after_the_transit_as_it_was_and_never_on_an_equatorial_mount() {
        use skyctl_tracking::AltAzCal;
        let f = file("altaz");
        let ctx = Context::new("cam", Some(1000.0), Some(2.9), 1, "Simulated mount");
        let altaz = Calibration { altaz: Some(AltAzCal { altitude_deg: Some(40.0) }), ..cal() };
        save(&f, &ctx, &altaz, 1_000, Some(Side::East)).unwrap();
        assert_eq!(load(&f, &ctx, 1_100).unwrap().side, None, "no side of the pier is kept for an alt-az mount");
        // after the transit (any side, or none): as saved, never turned over, also with a flip on record
        for side in [Some(Side::West), Some(Side::East), None] {
            let r = restore(&f, &ctx, 1_100, true, side, Some(1_050), false).unwrap();
            assert_eq!((r.plan, r.cal), (Restore::AsSaved, Some(altaz)));
        }
        let r = restore(&f, &ctx, 1_100, false, Some(Side::East), None, false).unwrap();
        assert!(matches!(r.plan, Restore::Refuse(_)) && r.cal.is_none());
        // and an equatorial one is not used on a mount in alt-az mode; it is written as before alt-az calibrations existed
        assert!(!serde_json::to_string(&cal()).unwrap().contains("altaz"));
        save(&f, &ctx, &cal(), 1_000, Some(Side::East)).unwrap();
        let r = restore(&f, &ctx, 1_100, true, None, None, false).unwrap();
        assert!(matches!(r.plan, Restore::Refuse(_)) && r.cal.is_none());
        let _ = std::fs::remove_file(&f);
    }

    #[test]
    fn a_flip_one_minute_after_the_meridian_is_judged_by_the_mount_once_it_is_past_three_minutes() {
        // the automatic flip is sent at +1 minute: the Go to names no side, the mount does not yet either, then it does (west)
        assert_eq!(pointing_side_of(Some(0.017), Some(0.02)), None);
        assert_eq!(pointing_side_of(Some(0.017), Some(0.06)), Some(Side::West));
        // a clear Go to wins over the mount's own position (a mount left unflipped past the meridian is still on its first side)
        assert_eq!(pointing_side_of(Some(-3.0), Some(0.3)), Some(Side::East));
        assert_eq!(pointing_side_of(None, Some(-2.0)), Some(Side::East));
        assert_eq!(pointing_side_of(None, None), None);
        // the restore of a calibration does the same
        assert_eq!(judge_side(Some(0.017), Some(0.5), false), Judged::Side(Some(Side::West)));
        assert_eq!(judge_side(Some(0.017), Some(0.5), true), Judged::Wait);
    }

    #[test]
    fn a_mount_leaving_home_is_judged_by_where_it_was_sent_and_never_by_the_way() {
        // 2026-12-13: the Sun was 3.3 hours east; the mount, just sent from home, reported a position whose hour angle read west
        assert_eq!(judge_side(Some(-3.3), Some(5.0), true), Judged::Side(Some(Side::East)));
        assert_eq!(judge_side(Some(-3.3), Some(5.0), false), Judged::Side(Some(Side::East)));
        // no Go to on record: a slewing mount is waited for, a mount at rest is judged by its hour angle, near the meridian not at all
        assert_eq!(judge_side(None, Some(5.0), true), Judged::Wait);
        assert_eq!(judge_side(None, Some(5.0), false), Judged::Side(Some(Side::West)));
        assert_eq!(judge_side(None, Some(-2.0), false), Judged::Side(Some(Side::East)));
        assert_eq!(judge_side(None, Some(0.01), false), Judged::Side(None));
        assert_eq!(judge_side(None, None, false), Judged::Side(None));
        // what that decides: the west calibration is refused for the east side, and used for the west one
        assert!(matches!(plan_restore(Some(Side::West), Some(Side::East), false), Restore::Refuse(_)));
        assert_eq!(plan_restore(Some(Side::West), Some(Side::West), false), Restore::AsSaved);
    }

    #[test]
    fn the_side_is_not_judged_while_the_mount_is_at_home_or_parked() {
        assert!(!side_can_be_judged(Some(true), false));
        assert!(!side_can_be_judged(None, true));
        assert!(side_can_be_judged(Some(false), false));
        assert!(side_can_be_judged(None, false)); // a mount that cannot say is judged as before
    }

    #[test]
    fn the_calibration_comes_back_for_the_same_camera_optics_and_mount() {
        let f = file("same");
        let ctx = Context::new("ZWO ASI533MC Pro", Some(2800.4), Some(3.76), 1, "iOptron HAE69C on /dev/serial/by-id/usb-A-port0");
        save(&f, &ctx, &cal(), 1_000_000, Some(Side::East)).unwrap();
        // the adapter came back as another port, the focal length is entered a little differently
        let again = Context::new("ZWO ASI533MC Pro", Some(2799.8), Some(3.76), 1, "iOptron HAE69C on /dev/serial/by-id/usb-B-port0");
        let s = load(&f, &again, 1_000_100).expect("the same set-up");
        assert_eq!((s.cal, s.at, s.side), (cal(), 1_000_000, Some(Side::East)));
    }

    #[test]
    fn another_camera_telescope_binning_or_mount_gets_none() {
        let f = file("other");
        let ctx = Context::new("ZWO ASI533MC Pro", Some(2800.0), Some(3.76), 1, "iOptron HAE69C on /dev/ttyUSB0");
        save(&f, &ctx, &cal(), 1_000_000, None).unwrap();
        for other in [
            Context::new("Player One Apollo-M MINI", Some(2800.0), Some(3.76), 1, "iOptron HAE69C on /dev/ttyUSB0"),
            Context::new("ZWO ASI533MC Pro", Some(1400.0), Some(3.76), 1, "iOptron HAE69C on /dev/ttyUSB0"),
            Context::new("ZWO ASI533MC Pro", Some(2800.0), Some(3.76), 2, "iOptron HAE69C on /dev/ttyUSB0"),
            Context::new("ZWO ASI533MC Pro", Some(2800.0), Some(3.76), 1, "ZWO AM3 on /dev/ttyUSB0"),
            Context::new("ZWO ASI533MC Pro", None, None, 1, "iOptron HAE69C on /dev/ttyUSB0"),
        ] {
            assert!(load(&f, &other, 1_000_100).is_none(), "{other:?}");
        }
    }

    #[test]
    fn an_old_calibration_is_not_offered_and_nothing_saved_gives_none() {
        let f = file("old");
        let ctx = Context::new("cam", Some(1000.0), Some(3.0), 1, "mount");
        assert!(load(&f, &ctx, 0).is_none());
        save(&f, &ctx, &cal(), 1_000, None).unwrap();
        assert!(load(&f, &ctx, 1_000 + 31 * 24 * 3600).is_none());
        assert!(load(&f, &ctx, 1_000 + 3600).is_some());
        assert!(load(&f, &ctx, 500).is_none(), "a clock that went backwards is not trusted");
    }

    #[test]
    fn a_file_from_before_the_side_was_kept_loads_without_one_and_is_refused() {
        let f = file("noside");
        let ctx = Context::new("cam", Some(1000.0), Some(3.0), 1, "mount");
        crate::config::set(&f, KEY, json!({ "context": ctx, "calibration": cal(), "at": 1_000 })).unwrap();
        let s = load(&f, &ctx, 1_100).unwrap();
        assert_eq!(s.side, None);
        assert!(matches!(plan_restore(s.side, Some(Side::West), true), Restore::Refuse(_)));
    }

    #[test]
    fn the_side_comes_from_the_hour_angle_and_not_near_the_meridian() {
        assert_eq!(Side::from_hour_angle(-1.0), Side::East);
        assert_eq!(Side::from_hour_angle(0.2), Side::West);
        assert_eq!(Side::from_hour_angle_checked(0.01), None);
        assert_eq!(Side::from_hour_angle_checked(-0.04), None);
        assert_eq!(Side::from_hour_angle_checked(0.2), Some(Side::West));
    }

    #[test]
    fn a_calibration_of_the_other_side_is_turned_over_with_a_flip_on_record_and_refused_without() {
        use Side::*;
        assert_eq!(plan_restore(Some(East), Some(East), false), Restore::AsSaved);
        assert_eq!(plan_restore(Some(West), Some(West), true), Restore::AsSaved);
        assert_eq!(plan_restore(Some(East), Some(West), true), Restore::TurnedOver);
        assert!(matches!(plan_restore(Some(East), Some(West), false), Restore::Refuse(_)));
        assert!(matches!(plan_restore(Some(East), None, true), Restore::Refuse(_)));
        assert!(matches!(plan_restore(None, Some(East), true), Restore::Refuse(_)));
    }

    /// 2026-12-15 (ZWO AM3, restart on the same side with no sync reference): what comes back as saved is the saved calibration, whatever the mount
    /// says about its declination guide command (`dec_follows_pier` only matters for a turn-over), so a restart cannot change a pulse's sign.
    #[test]
    fn a_calibration_restored_as_saved_is_the_one_saved_whatever_the_dec_rule() {
        let f = file("asis");
        let ctx = Context::new("cam", Some(1000.0), Some(3.0), 1, "ZWO AM3 on /dev/ttyUSB0");
        save(&f, &ctx, &cal(), 1_000, Some(Side::East)).unwrap();
        for dec_pier in [false, true] {
            let r = restore(&f, &ctx, 1_100, false, Some(Side::East), None, dec_pier).unwrap();
            assert_eq!((r.plan, r.cal), (Restore::AsSaved, Some(cal())));
        }
        // a flip on record from before the save changes nothing either
        let r = restore(&f, &ctx, 1_100, false, Some(Side::East), Some(500), true).unwrap();
        assert_eq!(r.cal, Some(cal()));
    }

    #[test]
    fn a_restart_on_the_other_side_of_the_pier_gets_the_calibration_turned_over_or_none() {
        use Side::*;
        let f = file("flip");
        let ctx = Context::new("cam", Some(1000.0), Some(3.0), 1, "mount");
        save(&f, &ctx, &cal(), 1_000, Some(East)).unwrap();
        let turned = skyctl_tracking::flip::flipped_calibration(&cal(), false).unwrap();
        // the flip finished after the save, the Pi restarted past the meridian
        let r = restore(&f, &ctx, 1_500, false, Some(West), Some(1_200), false).unwrap();
        assert_eq!(r.plan, Restore::TurnedOver);
        assert_eq!(r.cal, Some(turned));
        assert_ne!(r.cal, Some(cal()), "the pre-flip orientation came back");
        // saved again for the new side: the next start takes it as it is
        let r = restore(&f, &ctx, 1_600, false, Some(West), Some(1_200), false).unwrap();
        assert_eq!((r.plan, r.cal), (Restore::AsSaved, Some(turned)));
        // no flip on record: the calibration of the other side is refused
        save(&f, &ctx, &cal(), 1_000, Some(East)).unwrap();
        let r = restore(&f, &ctx, 1_500, false, Some(West), None, false).unwrap();
        assert!(matches!(r.plan, Restore::Refuse(_)) && r.cal.is_none());
        let r = restore(&f, &ctx, 1_500, false, Some(West), Some(900), false).unwrap();
        assert!(r.cal.is_none(), "a flip from before the calibration was saved explains nothing");
        // the side cannot be told: refused too, whatever the flips
        assert!(restore(&f, &ctx, 1_500, false, None, Some(1_200), false).unwrap().cal.is_none());
    }
}
