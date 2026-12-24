//! The end of a plan run that a person asked for more than parking (owner, 2026-12-23), all off unless the plan says so: flats with the cover's
//! light panel, sky flats at the zenith in twilight, and switching the box off once the mount is parked. The flats are the engine's own flat run
//! (`CaptureFlats`: it finds the exposure by itself and keeps the master, ADR 0033), once per filter the night used. The only move is the server's
//! own Go to the zenith, judged like every Go to (the Sun guard, the limits). A Stop ends it at any point.

use crate::api::AppState;
use crate::engine::goto_point::{GotoReq, GotoWhat};
use crate::engine::Command;
use crate::night::{say, Night, POLL};
use crate::plandoc::Form;
use serde_json::json;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// The sky is bright enough for a flat and still dark enough for stars to vanish into the noise: the Sun's altitude in degrees.
pub const SKY_FLAT_SUN: std::ops::RangeInclusive<f64> = -9.0..=-3.0;
pub const DEFAULT_SKY_WAIT_MIN: f64 = 90.0;
pub const DEFAULT_FLAT_FRAMES: u32 = 20;
const FLAT_LIMIT: Duration = Duration::from_secs(20 * 60);

fn stopped(night: &Night) -> bool {
    night.stop.load(Ordering::Relaxed)
}

fn tell(night: &Night, key: &str, params: &[(&str, String)]) {
    let m = say(key, params);
    crate::runcontrol::show(night, "finishing", m);
}

fn skip(night: &Night, what: &str, why: &str) {
    crate::nightrun::note(night, "flats_skipped", json!({"what": what, "why": why}));
    tell(night, "run.flats_skipped", &[]);
}

async fn until(night: &Night, limit: Duration, mut f: impl FnMut() -> bool) -> bool {
    let t0 = Instant::now();
    while !f() {
        if stopped(night) || t0.elapsed() > limit {
            return false;
        }
        tokio::time::sleep(POLL).await;
    }
    true
}

/// The filters the night's frames were taken through, in the order first used.
fn filters_used(night: &Night) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for by_filter in night.log.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|l| l.state.frames.clone()).unwrap_or_default().into_values() {
        for f in by_filter.into_keys() {
            if !v.contains(&f) {
                v.push(f);
            }
        }
    }
    v
}

async fn flats_of(st: &AppState, night: &Night, form: &Form, filters: &[String], kind: &str) {
    let frames = form.end.flats_frames.unwrap_or(DEFAULT_FLAT_FRAMES);
    for f in filters {
        if stopped(night) {
            return;
        }
        tell(night, "run.taking_flats", &[("filter", f.clone())]);
        if !f.is_empty() && st.engine.status_now().filter_wheel.is_some() && crate::nightnodes::select_filter(&st.engine, night, f).await.is_err() {
            crate::nightrun::note(night, "flats_failed", json!({"filter": f, "why": "filter"}));
            continue;
        }
        // the flat is taken at the gain, offset and binning the frames of this filter were
        if let Some(b) = form.targets.iter().flat_map(|t| &t.blocks).find(|b| b.enabled && b.filter.as_deref().unwrap_or("") == f) {
            for (id, v) in [("gain", b.gain), ("offset", b.offset)] {
                if let Some(value) = v {
                    let _ = st.engine.call(Command::SetControl { id: id.into(), value }).await;
                }
            }
        }
        let before = st.engine.status_now().flats.name.clone();
        let name = if f.is_empty() { kind.to_string() } else { format!("{f}_{kind}") };
        if let Err(e) = st.engine.call(Command::CaptureFlats { name: Some(name), frames, level: None }).await {
            crate::nightrun::note(night, "flats_failed", json!({"filter": f, "why": e}));
            continue;
        }
        tokio::time::sleep(POLL * 4).await;
        if !until(night, FLAT_LIMIT, || st.engine.status_now().capture.state == "idle").await {
            let _ = st.engine.call(Command::CaptureStop).await;
            crate::nightrun::note(night, "flats_failed", json!({"filter": f, "why": if stopped(night) { "stopped" } else { "timeout" }}));
            continue;
        }
        let made = st.engine.status_now().flats.name != before;
        let why = st.engine.status_now().error.clone();
        crate::nightrun::note(night, if made { "flats_done" } else { "flats_failed" }, json!({"filter": f, "what": kind, "why": why}));
    }
}

async fn sky_flats(st: &AppState, night: &Night, form: &Form, filters: &[String], now: &(dyn Fn() -> f64 + Sync)) {
    let status = st.engine.status_now();
    let Some(site) = crate::runtriggers::site_of(&status).filter(|_| status.mount.is_some()) else { return skip(night, "sky", "no_mount_or_site") };
    let limit = now() + form.end.sky_flats_wait_min.unwrap_or(DEFAULT_SKY_WAIT_MIN) * 60.0;
    let sun = |t: f64| skyctl_sky::twilight::sun_altitude(site, t);
    // a sky that is already too bright and brightening will not come back; one that is too dark may, if it is within the wait
    let mut said = false;
    loop {
        if stopped(night) {
            return;
        }
        let t = now();
        let h = sun(t);
        if SKY_FLAT_SUN.contains(&h) {
            break;
        }
        if h > *SKY_FLAT_SUN.end() && sun(t + 600.0) >= h {
            return skip(night, "sky", "sun_too_high");
        }
        if t >= limit {
            return skip(night, "sky", "no_twilight_in_time");
        }
        if !said {
            said = true;
            tell(night, "run.waiting_sky_flats", &[]);
            // nothing is tracked while waiting
            if st.engine.status_now().mount.is_some_and(|m| m.tracking) {
                let _ = st.engine.call(Command::MountTracking { enabled: Some(false), rate: None }).await;
            }
        }
        tokio::time::sleep(POLL).await;
    }
    if st.engine.status_now().flat_cover.is_some() {
        if crate::nightnodes::run_nodes(&st.engine, night, &crate::planrun::cover_nodes(&st.engine.status_now(), true), "end").await.is_err() {
            return skip(night, "sky", "cover");
        }
    }
    // the zenith: the sidereal time and the latitude. The Go to is judged like any other (the Sun guard holds, no override).
    let ra = skyctl_tracking::solar::local_sidereal_hours(crate::night::unix_now(), st.engine.status_now().site.map_or(0.0, |s| s.longitude));
    let dec = st.engine.status_now().site.map_or(0.0, |s| s.latitude);
    let req = GotoReq { what: GotoWhat::Point { ra_hours: ra, dec_deg: dec, name: Some("zenith".into()), user: false }, check_only: false, allow_unsynced_clock: false, allow_below_horizon: false, allow_near_sun: false, ticket: None, cards: vec![] };
    tell(night, "run.going_to_zenith", &[]);
    let mid = crate::nightrun::motion_intent(night, "goto");
    let r = st.engine.call(Command::MountGotoSky(Box::new(req))).await;
    let ok = match r {
        Ok(_) => {
            tokio::time::sleep(Duration::from_secs(2)).await;
            until(night, Duration::from_secs(300), || {
                let s = st.engine.status_now();
                s.goto.is_none() && s.mount.as_ref().is_none_or(|m| m.slewing != Some(true))
            })
            .await
        }
        Err(e) => {
            crate::nightrun::note(night, "flats_skipped", json!({"what": "sky", "why": e}));
            false
        }
    };
    if !ok {
        let _ = st.engine.call(Command::MountStop).await;
    }
    crate::nightrun::motion_done(night, mid, "goto", if ok { "done" } else if stopped(night) { "stopped" } else { "failed" });
    if !ok {
        return;
    }
    // the stars must not leave the same dots on every frame: tracking stays off
    let _ = st.engine.call(Command::MountTracking { enabled: Some(false), rate: None }).await;
    flats_of(st, night, form, filters, "sky_flat").await;
}

async fn panel_flats(st: &AppState, night: &Night, form: &Form, filters: &[String]) {
    let Some(cover) = st.engine.status_now().flat_cover.filter(|c| c.has_light) else { return skip(night, "panel", "no_panel") };
    use crate::nightnodes::NodeAction;
    let brightness = (cover.brightness.unwrap_or(0) == 0).then_some(cover.brightness_max / 2);
    if crate::nightnodes::run_nodes(&st.engine, night, &[NodeAction::CoverClose, NodeAction::PanelLight { on: true, brightness }], "end").await.is_err() {
        return skip(night, "panel", "cover");
    }
    flats_of(st, night, form, filters, "panel_flat").await;
    let _ = crate::nightnodes::run_nodes(&st.engine, night, &[NodeAction::PanelLight { on: false, brightness: None }], "end").await;
}

/// The flats of the plan's End, before the cooler goes off and the mount is parked. `sky`: false after a mount fault (nothing moves).
pub async fn flats(st: &AppState, night: &Night, form: &Form, sky: bool, now: &(dyn Fn() -> f64 + Sync)) {
    if !form.end.sky_flats && !form.end.panel_flats {
        return;
    }
    let filters = filters_used(night);
    if filters.is_empty() {
        return skip(night, "all", "no_frames");
    }
    if form.end.sky_flats {
        if sky {
            sky_flats(st, night, form, &filters, now).await;
        } else {
            skip(night, "sky", "mount_fault");
        }
    }
    if form.end.panel_flats && !stopped(night) {
        panel_flats(st, night, form, &filters).await;
    }
}

/// A key of another box's page had a hand in the run that goes on (ADR 0093): the box stays on at its End, also after a restart (the journal).
pub fn remote_hand(night: &Night) {
    night.remote_hand.store(true, std::sync::atomic::Ordering::Relaxed);
    crate::nightrun::note(night, "remote_hand", json!({"remote": true}));
}

/// Switches the box off once the mount is parked or home (the engine's own countdown, which a person can cancel; never with the cooler on).
pub async fn power_off(st: &AppState, night: &Night, then: &str) {
    let done = || {
        st.engine.status_now().mount.as_ref().is_some_and(|m| match then {
            "park" => m.park == Some(skyctl_core::ParkState::Parked),
            "home" => m.at_home == Some(true),
            _ => false,
        })
    };
    if !matches!(then, "park" | "home") || !until(night, Duration::from_secs(600), done).await {
        crate::nightrun::note(night, "power_off_skipped", json!({"why": "mount_not_parked"}));
        return;
    }
    let r = st.engine.call(Command::PowerOffAfterRun).await;
    crate::nightrun::note(night, "power_off", json!({"ok": r.is_ok(), "why": r.err()}));
}
