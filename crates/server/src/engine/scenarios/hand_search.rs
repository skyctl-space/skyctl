//! The search for a target by hand (issue #1333) on the simulators: it moves the mount only through Go tos, one look at a time, STOP ends it, nothing
//! else may take the mount or the camera while it runs, and it cannot start during a recording. No golden files.
use super::harness::*;
use super::super::*;

fn gotos(s: &Scn) -> usize { s.mount.entries().iter().filter(|e| *e == "goto").count() }
fn key_of(e: &str) -> String { crate::msg::lookup(e).map(|(k, _)| k).unwrap_or_else(|| format!("(no key) {e}")) }

async fn ready(name: &'static str) -> Scn {
    let s = Scn::start(name).await;
    s.ok(Command::SetSite { latitude: 20.0, longitude: -100.0 }).await;
    s.ok(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await;
    s.ok(Command::SetProfile { id: "other".into() }).await;
    s.ok(Command::SetOptics { focal_length_mm: Some(2250.0), focal_multiplier: 1.0, pixel_size_um: Some(3.76), binning: 1 }).await;
    s.first_picture().await;
    s.connect_sim_mount().await;
    s.until(30.0, "the mount's position is known", |st| st.mount.as_ref().is_some_and(|m| m.pointing.is_some())).await;
    s
}

fn start(max_looks: usize) -> Command { Command::HandSearchStart { max_looks: Some(max_looks), radius_deg: None, allow_unsynced_clock: true } }

#[tokio::test]
async fn it_refuses_what_cannot_be_judged_and_says_why() {
    let s = Scn::start("hand-search-refuses").await;
    let e = s.cmd(start(9)).await.expect_err("no camera");
    assert_eq!(key_of(&e), "error.no_camera_open", "{e}");
    s.ok(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await;
    s.first_picture().await;
    let e = s.cmd(start(9)).await.expect_err("no mount");
    assert_eq!(key_of(&e), "error.no_mount_connected", "{e}");
    s.connect_sim_mount().await;
    s.ok(Command::SetSite { latitude: 20.0, longitude: -100.0 }).await;
    s.ok(Command::SetOptics { focal_length_mm: None, focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await;
    s.until(30.0, "the mount's position is known", |st| st.mount.as_ref().is_some_and(|m| m.pointing.is_some())).await;
    let e = s.cmd(start(9)).await.expect_err("no scale");
    assert_eq!(key_of(&e), "handsearch.no_scale", "{e}");
    s.ok(Command::SetOptics { focal_length_mm: Some(2250.0), focal_multiplier: 1.0, pixel_size_um: Some(3.76), binning: 1 }).await;
    let e = s.cmd(Command::HandSearchStart { max_looks: Some(0), radius_deg: None, allow_unsynced_clock: true }).await.expect_err("no looks");
    assert_eq!(key_of(&e), "handsearch.bad_looks", "{e}");
    let e = s.cmd(Command::HandSearchStart { max_looks: None, radius_deg: Some(30.0), allow_unsynced_clock: true }).await.expect_err("too far");
    assert_eq!(key_of(&e), "handsearch.bad_radius", "{e}");
    assert_eq!(gotos(&s), 0, "a refused search sends the mount nothing");
    s.discard();
}

#[tokio::test]
async fn a_search_moves_only_by_go_tos_blocks_everything_else_and_stop_ends_it() {
    let s = ready("hand-search-stop").await;
    // the mount is put at the zenith first (a search never points below the horizon: the Go to rules judge every step)
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
    let lst = skyctl_tracking::solar::local_sidereal_hours(now, -100.0);
    let what = super::super::goto_point::GotoWhat::Point { ra_hours: lst, dec_deg: 20.0, name: Some("Zenith".into()), user: false };
    s.ok(Command::MountGotoSky(Box::new(super::super::goto_point::GotoReq { what, check_only: false, allow_unsynced_clock: true, allow_below_horizon: true, allow_near_sun: false, ticket: None, cards: vec![] }))).await;
    s.until(60.0, "the Go to is done and the mount is still", |st| st.goto.is_none() && st.mount.as_ref().is_some_and(|m| m.slewing != Some(true) && m.tracking)).await;
    let before = gotos(&s);
    s.ok(start(25)).await;
    // whatever the simulated picture shows, the search is running or has just ended: while it runs the mount and the camera belong to it
    let st = s.h.status.borrow().clone();
    if st.hand_search.as_ref().is_some_and(|h| h.state == "searching") {
        let e = s.cmd(Command::Expose).await.expect_err("a picture while searching");
        assert_eq!(key_of(&e), "handsearch.busy", "{e}");
        let e = s.cmd(Command::MountSlew { axis: skyctl_core::Axis::Primary, speed: 8.0, lease_ms: None, renew: false }).await;
        assert!(e.is_err(), "the pad is refused while searching: {e:?}");
        let e = s.cmd(start(9)).await.expect_err("twice");
        assert_eq!(key_of(&e), "handsearch.already", "{e}");
    }
    // the first look is where the mount is; the next one is a Go to
    s.until(60.0, "a Go to is sent, or the search ended", |st| st.goto.is_some() || st.hand_search.as_ref().is_some_and(|h| h.state != "searching")).await;
    let st = s.h.status.borrow().clone();
    if st.hand_search.as_ref().is_some_and(|h| h.state == "searching") { assert!(gotos(&s) > before, "a look after the first is a Go to"); }
    s.ok(Command::HandSearchStop).await;
    let n = gotos(&s);
    s.until(20.0, "the search is over", |st| st.hand_search.as_ref().is_some_and(|h| h.state != "searching")).await;
    assert_eq!(gotos(&s), n, "nothing moves after the stop");
    // the Go to rules apply to each step: the guard of the Sun is the server's, not the search's
    assert!(s.h.status.borrow().hand_search.is_some());
    s.discard();
}

#[tokio::test]
async fn a_recording_is_never_started_over_a_search_and_a_search_is_never_started_over_a_recording() {
    let s = ready("hand-search-recording").await;
    s.ok(Command::CaptureBursts { name: None, frames: Some(400), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: None, home_when_done: false, until_stopped: false, filter: None }).await;
    s.until(30.0, "recording", |st| st.capture.state != "idle").await;
    let e = s.cmd(start(9)).await.expect_err("during a recording");
    assert_eq!(key_of(&e), "error.a_capture_is_running", "{e}");
    assert_eq!(gotos(&s), 0);
    s.ok(Command::CaptureStop).await;
    s.discard();
}
