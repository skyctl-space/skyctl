//! The star guider's calibration, kept across a restart (ADR 0083, slice G6; the same rules as the solar guider's `calstore`, ADR 0037).
//!
//! One entry per SOURCE (`guide_camera`, `main_camera`): a calibration of one source never stands in for the other (the pixels differ). It holds for
//! the same guide camera, guide optics, binning and mount (`calstore::Context`), for a month, and for the side of the pier it was made on: on the
//! other side it is turned over when a flip that turned the mount over is on record since it was saved (RA reversed; Dec reversed unless the mount's
//! Dec guide command follows the pier, `flip::flipped_calibration`), and refused otherwise. A file with no side is refused.

use crate::calstore::{plan_restore, Context, Restore, Side};
use serde_json::{json, Value};
use skyctl_core::Vec2;
use skyctl_tracking::starcal::CalMeta;
use skyctl_tracking::starguide::StarCalibration;
use std::path::Path;

const KEY: &str = "star_calibration";
const MAX_AGE_S: i64 = 30 * 24 * 3600;

/// `backlash_ms` is the Dec backlash the calibration measured (milliseconds of Dec pulse; absent in a file written before it was kept).
pub struct Saved { pub cal: StarCalibration, pub at: i64, pub side: Option<Side>, pub backlash_ms: Option<f64>, pub meta: Option<CalMeta> }

fn to_json(c: &StarCalibration) -> Value {
    json!({ "ra_dir": [c.ra_dir.x, c.ra_dir.y], "dec_dir": [c.dec_dir.x, c.dec_dir.y], "ra_rate": c.ra_rate, "dec_rate": c.dec_rate, "dec_deg": c.dec_deg })
}

fn from_json(v: &Value) -> Option<StarCalibration> {
    let pair = |k: &str| { let a = v.get(k)?.as_array()?; Some(Vec2::new(a.first()?.as_f64()?, a.get(1)?.as_f64()?)) };
    let (ra_dir, dec_dir) = (pair("ra_dir")?, pair("dec_dir")?);
    let (ra_rate, dec_rate, dec_deg) = (v.get("ra_rate")?.as_f64()?, v.get("dec_rate")?.as_f64()?, v.get("dec_deg")?.as_f64()?);
    // a number that is not a direction or a rate is not a calibration
    if !(ra_dir.len() > 0.5 && dec_dir.len() > 0.5 && ra_rate > 0.0 && dec_rate > 0.0 && ra_rate.is_finite() && dec_rate.is_finite()) { return None; }
    Some(StarCalibration { ra_dir, dec_dir, ra_rate, dec_rate, dec_deg })
}

/// `meta` is what the advice on the calibration needs (the steps, the scale, the advice it raised); absent in a file written before it.
pub fn save(file: &Path, source: &str, ctx: &Context, cal: &StarCalibration, now_unix: i64, side: Option<Side>, backlash_ms: Option<f64>, meta: Option<&CalMeta>) -> Result<(), String> {
    let mut all = crate::config::read(file).remove(KEY).and_then(|v| v.as_object().cloned()).unwrap_or_default();
    all.insert(source.to_string(), json!({ "context": ctx, "calibration": to_json(cal), "at": now_unix, "side": side, "backlash_ms": backlash_ms, "meta": meta.map(|m| m.to_json()) }));
    crate::config::set(file, KEY, Value::Object(all))
}

pub fn load(file: &Path, source: &str, ctx: &Context, now_unix: i64) -> Option<Saved> {
    let all = crate::config::read(file).remove(KEY)?;
    let v = all.get(source)?;
    let saved: Context = serde_json::from_value(v.get("context")?.clone()).ok()?;
    let cal = from_json(v.get("calibration")?)?;
    let at = v.get("at").and_then(Value::as_i64)?;
    let side = v.get("side").and_then(|s| serde_json::from_value(s.clone()).ok());
    let backlash_ms = v.get("backlash_ms").and_then(Value::as_f64).filter(|b| b.is_finite() && *b >= 0.0);
    let meta = v.get("meta").and_then(CalMeta::from_json);
    (saved == *ctx && (0..=MAX_AGE_S).contains(&(now_unix - at))).then_some(Saved { cal, at, side, backlash_ms, meta })
}

/// The calibration turned over for the other side of the pier.
pub fn turned_over(c: &StarCalibration, dec_follows_pier: bool) -> StarCalibration {
    let t = c.turned_over();
    if dec_follows_pier { StarCalibration { dec_dir: c.dec_dir, ..t } } else { t }
}

pub struct Restored { pub cal: Option<StarCalibration>, pub at: i64, pub plan: Restore, pub backlash_ms: Option<f64>, pub meta: Option<CalMeta> }

/// Looks the saved calibration up and decides what to do with it. A turned-over one is saved again at once with the side it now holds for.
pub fn restore(file: &Path, source: &str, ctx: &Context, now_unix: i64, side_now: Option<Side>, flip_turned_unix: Option<i64>, dec_follows_pier: bool) -> Option<Restored> {
    let s = load(file, source, ctx, now_unix)?;
    let flipped_since = flip_turned_unix.is_some_and(|t| t >= s.at);
    let plan = plan_restore(s.side, side_now, flipped_since);
    let cal = match &plan {
        Restore::AsSaved => Some(s.cal),
        Restore::TurnedOver => { let c = turned_over(&s.cal, dec_follows_pier); let _ = save(file, source, ctx, &c, s.at, side_now, s.backlash_ms, s.meta.as_ref()); Some(c) }
        Restore::Refuse(_) => None,
    };
    Some(Restored { cal, at: s.at, plan, backlash_ms: s.backlash_ms, meta: s.meta })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cal() -> StarCalibration { StarCalibration { ra_dir: Vec2::new(1.0, 0.0), dec_dir: Vec2::new(0.0, 1.0), ra_rate: 3.0, dec_rate: 2.5, dec_deg: 40.0 } }
    fn ctx() -> Context { Context::new("Guide cam", Some(240.0), Some(3.75), 1, "Mount X on /dev/tty") }
    fn file(n: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("skyctl-starcal-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.join("cfg.json")
    }

    #[test]
    fn a_calibration_comes_back_for_its_source_context_and_side_and_for_nothing_else() {
        let f = file("roundtrip");
        save(&f, "guide_camera", &ctx(), &cal(), 1000, Some(Side::East), None, None).unwrap();
        let r = restore(&f, "guide_camera", &ctx(), 2000, Some(Side::East), None, false).unwrap();
        assert_eq!((r.plan, r.cal), (Restore::AsSaved, Some(cal())));
        // the other source never gets it, nor another camera, optics or mount
        assert!(load(&f, "main_camera", &ctx(), 2000).is_none());
        assert!(load(&f, "guide_camera", &Context::new("Guide cam", Some(300.0), Some(3.75), 1, "Mount X"), 2000).is_none());
        assert!(load(&f, "guide_camera", &ctx(), 1000 + MAX_AGE_S + 1).is_none());
        // the two sources live side by side
        save(&f, "main_camera", &ctx(), &StarCalibration { ra_rate: 9.0, ..cal() }, 1000, Some(Side::East), None, None).unwrap();
        assert_eq!(load(&f, "guide_camera", &ctx(), 2000).unwrap().cal.ra_rate, 3.0);
        assert_eq!(load(&f, "main_camera", &ctx(), 2000).unwrap().cal.ra_rate, 9.0);
    }

    #[test]
    fn the_other_side_is_turned_over_with_a_flip_on_record_and_refused_without() {
        let f = file("sides");
        save(&f, "guide_camera", &ctx(), &cal(), 1000, Some(Side::East), None, None).unwrap();
        let none = restore(&f, "guide_camera", &ctx(), 2000, Some(Side::West), None, false).unwrap();
        assert!(none.cal.is_none() && matches!(none.plan, Restore::Refuse(_)));
        let r = restore(&f, "guide_camera", &ctx(), 2000, Some(Side::West), Some(1500), false).unwrap();
        let c = r.cal.unwrap();
        assert_eq!((c.ra_dir, c.dec_dir), (Vec2::new(-1.0, 0.0), Vec2::new(0.0, -1.0)));
        // saved again for the side it now holds for
        assert_eq!(load(&f, "guide_camera", &ctx(), 2000).unwrap().side, Some(Side::West));
        // a mount whose Dec guide follows the pier keeps its Dec direction
        let f2 = file("follows");
        save(&f2, "guide_camera", &ctx(), &cal(), 1000, Some(Side::East), None, None).unwrap();
        let c2 = restore(&f2, "guide_camera", &ctx(), 2000, Some(Side::West), Some(1500), true).unwrap().cal.unwrap();
        assert_eq!((c2.ra_dir, c2.dec_dir), (Vec2::new(-1.0, 0.0), Vec2::new(0.0, 1.0)));
    }

    #[test]
    fn the_advice_on_a_calibration_comes_back_with_it_and_a_turn_over_keeps_it() {
        use skyctl_tracking::starcal::{CalAlert, CalMeta};
        let f = file("meta");
        let meta = CalMeta { ra_steps: 9, dec_steps: 8, scale_arcsec_px: 1.2, alert: Some(CalAlert::Square { deg: 14.2 }) };
        save(&f, "guide_camera", &ctx(), &cal(), 1000, Some(Side::East), None, Some(&meta)).unwrap();
        assert_eq!(restore(&f, "guide_camera", &ctx(), 2000, Some(Side::East), None, false).unwrap().meta, Some(meta));
        let turned = restore(&f, "guide_camera", &ctx(), 2000, Some(Side::West), Some(1500), false).unwrap();
        assert_eq!(turned.meta, Some(meta));
        assert_eq!(load(&f, "guide_camera", &ctx(), 2000).unwrap().meta, Some(meta));
        // a file written before the advice existed has none
        save(&f, "guide_camera", &ctx(), &cal(), 1000, Some(Side::East), None, None).unwrap();
        assert_eq!(load(&f, "guide_camera", &ctx(), 2000).unwrap().meta, None);
    }

    #[test]
    fn a_calibration_with_no_side_or_not_a_calibration_is_refused() {
        let f = file("noside");
        save(&f, "guide_camera", &ctx(), &cal(), 1000, None, None, None).unwrap();
        assert!(matches!(restore(&f, "guide_camera", &ctx(), 2000, Some(Side::East), None, false).unwrap().plan, Restore::Refuse(_)));
        save(&f, "guide_camera", &ctx(), &StarCalibration { ra_rate: f64::NAN, ..cal() }, 1000, Some(Side::East), None, None).unwrap();
        assert!(load(&f, "guide_camera", &ctx(), 2000).is_none());
    }

    #[test]
    fn the_measured_backlash_is_kept_with_the_calibration_and_through_a_flip() {
        let f = file("backlash");
        save(&f, "guide_camera", &ctx(), &cal(), 1000, Some(Side::East), Some(420.0), None).unwrap();
        let r = restore(&f, "guide_camera", &ctx(), 2000, Some(Side::West), Some(1500), false).unwrap();
        assert_eq!(r.backlash_ms, Some(420.0));
        assert_eq!(load(&f, "guide_camera", &ctx(), 2000).unwrap().backlash_ms, Some(420.0));
    }
}
