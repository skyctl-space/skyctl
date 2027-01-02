//! The pointing offset after a Go to on the Sun (#1277): learned by itself, said on screen, and the question that is not answered stays.
//! No golden files: the assertions are the test.

use super::harness::*;
use super::super::*;

/// A site where the Sun is two hours before its meridian (the mount takes its east side), at the scenario's fixed sky.
async fn site_two_hours_before_the_meridian(s: &Scn) {
    let now = || skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
    let (sra, _) = skyctl_tracking::solar::sun_equatorial(now());
    let lst0 = skyctl_tracking::solar::local_sidereal_hours(now(), 0.0);
    let lon = ((sra - 2.0 - lst0) * 15.0 + 180.0).rem_euclid(360.0) - 180.0;
    s.ok(Command::SetSite { latitude: 20.0, longitude: lon }).await;
}

async fn up_to_the_go_to(name: &'static str) -> Scn {
    let s = Scn::start_at_the_fixed_sky(name).await;
    site_two_hours_before_the_meridian(&s).await;
    s.sun_session_up_to_tracking().await;
    s
}

fn learned(s: &Scn, since: u64) -> Option<Value> {
    s.h.journal.since(since, 2000).events.into_iter().find(|e| e["event"] == "pointing_offset_learned")
}

fn said(st: &crate::status::Status) -> bool { st.notices.iter().any(|n| n.key.as_deref() == Some("notice.pointing_offset_learned")) }

/// The Go to lands the Sun off the middle but in the frame (6 percent of the sensor's short side, more than the 5 percent the centred path takes):
/// the app learns the offset by itself once the Sun has stood still and tracked for 10 s, says so, and the question is closed. Nobody taps.
#[tokio::test]
async fn a_go_to_that_lands_a_little_off_teaches_the_mount_by_itself() {
    let s = up_to_the_go_to("pointing-after-goto-off").await;
    s.ok(Command::Calibrate).await;
    s.until(120.0, "the calibration finishes", |st| st.guiding.state == "off" && st.guiding.calibration.is_some()).await;
    let scale = s.h.status.borrow().optics.scale_arcsec_per_px.expect("the optics give a scale");
    let px = 0.06 * 960.0;
    skyctl_mount::simulator::set_sim_goto_error_oriented(&s.sky, 0.0, px * scale / 3600.0, 3600.0 / scale);
    let since = s.h.journal.head();
    s.ok(Command::MountGoto { target: "sun".into(), allow_unsynced_clock: true, allow_below_horizon: false }).await;
    s.until(15.0, "the Go to starts", |st| st.goto.is_some()).await;
    s.until(180.0, "the Go to is over", |st| st.goto.is_none() && st.mount.as_ref().is_some_and(|m| m.slewing != Some(true))).await;
    let off_px = { let st = s.h.status.borrow(); st.sun.zip(st.camera.as_ref()).map(|(p, c)| (p.pos.x - c.width as f64 / 2.0).hypot(p.pos.y - c.height as f64 / 2.0)) };
    s.until(180.0, "the offset is learned and said, with no tap", |st| said(st) && st.mount.as_ref().is_some_and(|m| m.pointing_offset.is_some())).await;
    assert!(learned(&s, since).is_some(), "the journal says it");
    assert!(off_px.is_some_and(|d| d > 0.05 * 960.0 && d < 0.08 * 960.0), "the Sun stood between 5 and 8 percent off the middle (the centred path takes only 5): {off_px:?}");
    assert!(s.h.status.borrow().mount.as_ref().unwrap().pointing_prompt.is_none(), "the question is closed");
    let n = s.h.status.borrow().notices.iter().find(|n| n.key.as_deref() == Some("notice.pointing_offset_learned")).cloned().unwrap();
    assert_eq!(n.level, "ok");
    s.discard();
}

/// The Go to lands the Sun far out (past what the app takes by itself): nothing is learned, the question appears 15 s after the mount stops and
/// STAYS (it has no time limit); centring the Sun answers it, by itself, and says so.
#[tokio::test]
async fn the_question_stays_until_it_is_answered() {
    let s = up_to_the_go_to("pointing-after-goto-far").await;
    let scale = s.h.status.borrow().optics.scale_arcsec_per_px.expect("the optics give a scale");
    skyctl_mount::simulator::set_sim_goto_error(&s.sky, 0.0, 0.2, 3600.0 / scale);
    let since = s.h.journal.head();
    s.ok(Command::MountGoto { target: "sun".into(), allow_unsynced_clock: true, allow_below_horizon: false }).await;
    s.until(15.0, "the Go to starts", |st| st.goto.is_some()).await;
    s.until(180.0, "the Go to is over", |st| st.goto.is_none() && st.mount.as_ref().is_some_and(|m| m.slewing != Some(true))).await;
    s.until(60.0, "the question is on the screen", |st| st.mount.as_ref().is_some_and(|m| m.pointing_prompt.as_deref() == Some("sun"))).await;
    assert!(learned(&s, since).is_none(), "an object that far out teaches nothing by itself");
    // the Sun is put in the middle, as the pad does: the offset is learned and the question goes
    s.sky.recentre();
    s.until(120.0, "the offset is learned and said", |st| said(st) && st.mount.as_ref().is_some_and(|m| m.pointing_prompt.is_none())).await;
    assert!(learned(&s, since).is_some());
    s.discard();
}
