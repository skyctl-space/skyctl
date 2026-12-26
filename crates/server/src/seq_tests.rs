//! The sequencer's capabilities of 2026-12-23 on the simulators, each through `POST /api/run` (or the night runner where a plan cannot ask for it).
//! Guiding, the Moon, unpark, binning and offset, the cover, pause until a time, retries, the rotate step, autofocus on filter change with learned
//! offsets, and the hold on frames without stars.

use crate::engine::{Command, Handle};
use crate::plandoc::Form;
use crate::planrun::tests::{call, entries_of, kinds_of, make_plan, plan_form, plan_run, rig, until_state, Rig};
use axum::http::StatusCode;
use serde_json::{json, Map, Value};
use std::time::{Duration, Instant};

/// The simulated focuser's position is one process-wide value (it blurs every simulated star field): the tests that move one take their turn.
pub(crate) static FOCUS_TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn until(h: &Handle, secs: u64, what: &str, f: impl Fn(&crate::status::Status) -> bool) {
    let t0 = Instant::now();
    while !f(&h.status_now()) {
        assert!(t0.elapsed().as_secs_f64() < secs as f64 * crate::engine::test_slack() / 2.0, "{what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Starts the plan and returns the run id.
async fn start(r: &Rig, form: Form, extra: Value) -> String {
    let plan = make_plan(r, form);
    let mut body = json!({ "plan_id": plan.id });
    for (k, v) in extra.as_object().cloned().unwrap_or_default() {
        body[k] = v;
    }
    let (s, v) = call(&r.app, "POST", "/api/run", body).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v["run_id"].as_str().unwrap().to_string()
}

async fn finish(r: &Rig, secs: u64) -> Value {
    let t0 = Instant::now();
    let v = loop {
        let v = plan_run(r).await;
        // a run that waits for a person has also come to rest
        if matches!(v["state"].as_str(), Some("done" | "ended" | "failed" | "stopped")) || v["waiting_for"] == "resume" {
            break v;
        }
        assert!(t0.elapsed().as_secs() < secs, "still going: {v}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    while v["state"] != "waiting" && r.st.opts.night.plan_status().is_some_and(|p| p.phase == "running") {
        assert!(t0.elapsed().as_secs() < 60);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    v
}

fn count(r: &Rig, run_id: &str, kind: &str) -> usize {
    kinds_of(r, run_id).iter().filter(|k| *k == kind).count()
}

fn one_target() -> Form {
    let mut f = plan_form(None);
    f.targets.truncate(1);
    f
}

async fn guide_camera(r: &Rig, focal_mm: f64) {
    r.h.call(Command::GuideCameraConnect { driver: "simulator-guide".into(), id: "simg0".into() }).await.unwrap();
    r.h.call(Command::GuideCameraSettings { exposure_s: Some(0.1), gain: None, binning: None, focal_mm: Some(focal_mm), pixel_um: Some(3.75) }).await.unwrap();
    until(&r.h, 40, "guide frames", |s| s.guide_camera.as_ref().is_some_and(|g| g.frames >= 3)).await;
}

fn sim_calibration() -> skyctl_tracking::starguide::StarCalibration {
    let a = 20f64.to_radians();
    let rate = skyctl_core::sim::PX_PER_SIDEREAL * crate::simguidecam::GUIDE_PX_PER_MAIN_PX * 0.5;
    skyctl_tracking::starguide::StarCalibration { ra_dir: skyctl_core::Vec2::new(a.cos(), a.sin()), dec_dir: skyctl_core::Vec2::new(-a.sin(), a.cos()), ra_rate: rate, dec_rate: rate, dec_deg: 0.0 }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_run_starts_guiding_after_each_go_to_and_stops_it_when_it_is_over() {
    let _turn = crate::engine::real_time_turn().await;
    let r = rig("seq-guide").await;
    guide_camera(&r, 240.0).await;
    r.h.call(Command::TestStarCalibration(sim_calibration())).await.unwrap();
    // without the rule nothing guides: an existing plan is as it was
    let id = start(&r, one_target(), json!({})).await;
    assert_eq!(finish(&r, 200).await["state"], "done");
    assert_eq!(count(&r, &id, "guiding_started"), 0);
    let mut f = plan_form(None);
    f.rules.guiding = true;
    let id = start(&r, f, json!({})).await;
    let v = finish(&r, 240).await;
    assert_eq!(v["state"], "done", "{v}");
    assert_eq!(count(&r, &id, "guiding_started"), 2, "once after each target's Go to: {:?}", kinds_of(&r, &id));
    assert!(count(&r, &id, "guiding_stopped") >= 1, "{:?}", kinds_of(&r, &id));
    until(&r.h, 20, "the guider stops with the run", |s| s.guide.as_ref().is_none_or(|g| g.state == "idle")).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "slow: runs on main and nightly (ci.yml, Slow simulations, sequencer)"]
async fn a_run_calibrates_the_guider_when_there_is_no_calibration() {
    let _turn = crate::engine::real_time_turn().await;
    let r = rig("seq-guide-cal").await;
    guide_camera(&r, 480.0).await;
    let mut f = one_target();
    f.rules.guiding = true;
    let id = start(&r, f, json!({})).await;
    let v = finish(&r, 600).await;
    assert_eq!(v["state"], "done", "{v}");
    assert_eq!((count(&r, &id, "guiding_calibrated"), count(&r, &id, "guiding_started")), (1, 1), "{:?}", entries_of(&r, &id));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_target_the_moon_stays_too_close_to_is_skipped_while_the_run_goes_on() {
    let _turn = crate::engine::real_time_turn().await;
    let r = rig("seq-moon").await;
    let mut f = plan_form(None);
    f.targets[0].constraints.moon_min_sep_deg = Some(180.0);
    let id = start(&r, f, json!({})).await;
    let v = finish(&r, 200).await;
    assert_eq!(v["state"], "done", "{v}");
    let skipped: Vec<_> = entries_of(&r, &id).into_iter().filter(|e| e.0 == "target_skipped").collect();
    assert_eq!(skipped.len(), 1, "{skipped:?}");
    assert_eq!(skipped[0].1.get("why"), Some(&json!("moon")));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_parked_mount_is_unparked_only_when_the_person_said_so() {
    let _turn = crate::engine::real_time_turn().await;
    let r = rig("seq-unpark").await;
    r.h.call(Command::MountSetParkPosition).await.unwrap();
    r.h.call(Command::MountPark).await.unwrap();
    until(&r.h, 200, "parked", |s| s.mount.as_ref().is_some_and(|m| m.park == Some(skyctl_core::ParkState::Parked))).await;
    let plan = make_plan(&r, one_target());
    let (s, v) = call(&r.app, "POST", "/api/run", json!({ "plan_id": plan.id })).await;
    assert_eq!((s, v["key"].as_str()), (StatusCode::CONFLICT, Some("error.run.mount_parked")), "{v}");
    let (s, v) = call(&r.app, "POST", "/api/run", json!({ "plan_id": plan.id, "unpark": true })).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let id = v["run_id"].as_str().unwrap().to_string();
    let v = finish(&r, 240).await;
    assert_eq!(v["state"], "done", "{v}");
    assert_eq!(count(&r, &id, "unparked"), 1);
    assert_ne!(r.h.status_now().mount.and_then(|m| m.park), Some(skyctl_core::ParkState::Parked));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_blocks_binning_and_offset_are_applied_and_a_plan_without_them_changes_nothing() {
    let _turn = crate::engine::real_time_turn().await;
    let r = rig("seq-bin").await;
    let binning = || r.h.status_now().camera.map(|c| c.binning);
    let offset = || r.h.status_now().camera.and_then(|c| c.controls.iter().find(|x| x.id == "offset").map(|x| x.value));
    r.h.call(Command::SetBinning { bin: 2 }).await.unwrap();
    start(&r, one_target(), json!({})).await;
    assert_eq!(finish(&r, 200).await["state"], "done");
    assert_eq!(binning(), Some(2), "every block at 1x1 leaves the camera's own binning");
    r.h.call(Command::SetBinning { bin: 1 }).await.unwrap();
    let mut f = one_target();
    f.targets[0].blocks[0].bin = 2;
    f.targets[0].blocks[0].offset = Some(31.0);
    start(&r, f, json!({})).await;
    assert_eq!(finish(&r, 200).await["state"], "done");
    assert_eq!((binning(), offset()), (Some(2), Some(31.0)));
    // a binning the camera does not have is refused at Start
    let mut f = one_target();
    f.targets[0].blocks[0].bin = 7;
    let plan = make_plan(&r, f);
    let (s, v) = call(&r.app, "POST", "/api/run", json!({ "plan_id": plan.id })).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_cover_is_opened_at_the_start_and_closed_at_the_end_with_its_light_off() {
    let _turn = crate::engine::real_time_turn().await;
    let r = rig("seq-cover").await;
    r.h.call(Command::OpenFlatCover { driver: "simulator".into(), id: "0".into() }).await.unwrap();
    let mut f = one_target();
    f.rules.cover_open = true;
    f.rules.cover_close = true;
    start(&r, f, json!({})).await;
    let v = finish(&r, 240).await;
    assert_eq!(v["state"], "done", "{v}");
    let (_, s) = call(&r.app, "GET", "/api/status", json!({})).await;
    let nodes: Vec<String> = s["filter_plan"]["actions"].as_array().unwrap().iter().map(|a| format!("{}:{}:{}", a["when"].as_str().unwrap(), a["node"].as_str().unwrap(), a["phase"].as_str().unwrap())).collect();
    assert_eq!(nodes, ["start:panel_light_off:done", "start:cover_open:done", "end:panel_light_off:done", "end:cover_close:done"], "{s}");
    until(&r.h, 40, "closed", |s| s.flat_cover.as_ref().is_some_and(|c| c.cap == skyctl_core::CapState::Closed)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_pause_until_a_time_ends_by_itself() {
    let _turn = crate::engine::real_time_turn().await;
    let r = rig("seq-pause").await;
    let mut f = one_target();
    f.targets[0].blocks[0].count = 8;
    f.targets[0].blocks[0].exposure_s = 1.0;
    let id = start(&r, f, json!({})).await;
    until_state(&r, &["imaging"], 120).await;
    let now = crate::night::unix_now();
    let (s, v) = call(&r.app, "POST", &format!("/api/run/{id}/pause"), json!({ "until_unix": now - 5.0 })).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    let (s, v) = call(&r.app, "POST", &format!("/api/run/{id}/pause"), json!({ "until_unix": now + 8.0 })).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let held = until_state(&r, &["paused"], 120).await;
    assert!(held["paused_until"]["until_unix"].as_f64().is_some_and(|u| (u - now - 8.0).abs() < 0.001), "{held}");
    let v = finish(&r, 240).await;
    assert_eq!(v["state"], "done", "{v}");
    assert!(entries_of(&r, &id).iter().any(|e| e.0 == "unpaused" && e.1.get("by") == Some(&json!("time"))));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_failing_target_is_tried_again_before_its_policy_applies() {
    let _turn = crate::engine::real_time_turn().await;
    let r = rig("seq-retry").await;
    let mut f = plan_form(None);
    // a filter the wheel does not have: the first target fails at its frames every time
    f.targets[0].blocks[0].filter = Some("OIII".into());
    f.targets[0].on_error = Some(crate::plandoc::OnError { then: Some("skip_target".into()), attempts: Some(3), retry_delay_s: Some(1.0), ..Default::default() });
    let plan = r.st.opts.plans.create(None, "Retry", None, f, Map::new()).unwrap();
    let (s, v) = call(&r.app, "POST", "/api/run", json!({ "plan_id": plan.id })).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let id = v["run_id"].as_str().unwrap().to_string();
    let v = finish(&r, 300).await;
    assert_eq!(v["state"], "done", "{v} {:?}", kinds_of(&r, &id));
    assert_eq!((count(&r, &id, "retry_scheduled"), count(&r, &id, "target_failed"), count(&r, &id, "target_skipped")), (2, 1, 1), "{:?}", entries_of(&r, &id));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_rotator_is_turned_to_the_plans_sky_angle_before_the_frames() {
    let _turn = crate::engine::real_time_turn().await;
    let r = rig("seq-rotate").await;
    r.h.call(Command::OpenRotator { driver: "simulator".into(), id: "0".into() }).await.unwrap();
    until(&r.h, 30, "rotator", |s| s.rotator.is_some()).await;
    let mut f = one_target();
    f.targets[0].framing.angle_deg = Some(63.0);
    start(&r, f, json!({})).await;
    let v = finish(&r, 300).await;
    assert_eq!(v["state"], "done", "{v}");
    let sky = r.h.status_now().rotator.map(|x| x.sky_pa_deg).unwrap();
    assert!((sky - 63.0).abs() < 1.0, "sky angle {sky}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "slow: runs on main and nightly (ci.yml, Slow simulations, sequencer)"]
async fn a_filter_change_focuses_learns_the_offsets_and_then_uses_them() {
    let _turn = crate::engine::real_time_turn().await;
    let _focus = FOCUS_TURN.lock().await;
    let r = rig("seq-offsets").await;
    r.h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    until(&r.h, 30, "the mono camera", |s| s.camera.as_ref().is_some_and(|c| c.id == "sim0" && c.width > 0)).await;
    r.h.call(Command::OpenFocuser { driver: "simulator".into(), id: "sim_eaf".into() }).await.unwrap();
    r.h.call(Command::SetControl { id: "sim_scene".into(), value: 4.0 }).await.unwrap();
    r.h.call(Command::SetManualExposure { enabled: true }).await.unwrap();
    r.h.call(Command::SetControl { id: skyctl_core::camera::CTRL_EXPOSURE_US.into(), value: 2e5 }).await.unwrap();
    let mut f = one_target();
    f.rules.af_on_filter_change = true;
    let (s, _) = call(&r.app, "PUT", "/api/focus-offsets", json!({ "enabled": true })).await;
    assert_eq!(s, StatusCode::OK);
    let t = &mut f.targets[0];
    t.autofocus.at_start = true;
    t.rounds = 2;
    t.blocks[0].count = 1;
    t.blocks[0].exposure_s = 0.2;
    let mut ha = t.blocks[0].clone();
    ha.id = String::new();
    ha.filter = Some("Ha".into());
    t.blocks.push(ha);
    f.normalize().unwrap();
    let id = start(&r, f, json!({})).await;
    let v = finish(&r, 600).await;
    assert_eq!(v["state"], "done", "{v} {:?}", entries_of(&r, &id));
    eprintln!("focus: {:?}", r.st.opts.night.focus.lock().unwrap().as_ref().map(|f| (f.phase, f.message.clone(), f.points.clone())));
    // the start of the target and the first change to Ha are swept; the changes after it move by the offset
    assert_eq!(count(&r, &id, "focus_offset"), 2, "{:?}", entries_of(&r, &id));
    let (_, o) = call(&r.app, "GET", "/api/focus-offsets", json!({})).await;
    assert_eq!(o["offsets"].as_object().map(|m| m.len()), Some(2), "{o}");
    let (s, o) = call(&r.app, "POST", "/api/focus-offsets/forget", json!({ "filter": "Ha" })).await;
    assert_eq!((s, o["offsets"].as_object().map(|m| m.len())), (StatusCode::OK, Some(1)), "{o}");
    let (_, o) = call(&r.app, "POST", "/api/focus-offsets/forget", json!({})).await;
    assert_eq!(o["offsets"].as_object().map(|m| m.len()), Some(0), "{o}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "slow: runs on main and nightly (ci.yml, Slow simulations, sequencer)"]
async fn frames_without_stars_hold_the_run_which_goes_on_when_they_return_and_nothing_moves() {
    let _turn = crate::engine::real_time_turn().await;
    let _focus = FOCUS_TURN.lock().await;
    let r = rig("seq-cloud").await;
    r.h.call(Command::SetManualExposure { enabled: true }).await.unwrap();
    r.h.call(Command::SetControl { id: "sim_scene".into(), value: 4.0 }).await.unwrap();
    let mut f = one_target();
    f.rules.cloud_hold = true;
    f.rules.cloud_check_s = Some(10.0);
    f.targets[0].blocks[0].count = 30;
    f.targets[0].blocks[0].exposure_s = 1.5;
    let id = start(&r, f, json!({})).await;
    until_state(&r, &["imaging"], 120).await;
    until(&r.h, 200, "six frames", |s| s.capture.done >= 6).await;
    // the cloud
    r.h.call(Command::SetControl { id: "sim_scene".into(), value: 0.0 }).await.unwrap();
    let held = until_state(&r, &["holding"], 300).await;
    let pointing = r.h.status_now().mount.and_then(|m| m.pointing).map(|p| (p.ra_hours, p.dec_deg)).unwrap();
    let (_, s) = call(&r.app, "GET", "/api/status", json!({})).await;
    assert_eq!(s["plan_run"]["state"], "holding", "{held}");
    let mut status = r.h.status_now();
    crate::night::stamp(&mut status, &r.st.opts.night);
    assert!(crate::notify::conditions(&status).iter().any(|c| c.text_key == "alert.run_no_stars"), "the phone is told");
    tokio::time::sleep(Duration::from_secs(12)).await;
    assert_eq!(plan_run(&r).await["state"], "holding", "still cloudy: still held");
    let after = r.h.status_now().mount.and_then(|m| m.pointing).map(|p| (p.ra_hours, p.dec_deg)).unwrap();
    assert!((after.1 - pointing.1).abs() < 0.01, "nothing moved");
    r.h.call(Command::SetControl { id: "sim_scene".into(), value: 4.0 }).await.unwrap();
    let v = finish(&r, 600).await;
    assert_eq!(v["state"], "done", "{v} {:?}", entries_of(&r, &id));
    assert_eq!((count(&r, &id, "cloud_hold"), count(&r, &id, "cloud_cleared")), (1, 1), "{:?}", entries_of(&r, &id));
}

// ---- start times, with the run's clock put ahead instead of sleeping

fn put_clock_ahead(r: &Rig, seconds: f64) {
    *r.st.opts.night.clock_ahead_s.lock().unwrap() = seconds;
}

fn site_of(r: &Rig) -> skyctl_sky::horizon::Site {
    crate::runtriggers::site_of(&r.h.status_now()).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plan_started_early_waits_for_its_start_time_with_tracking_off() {
    let _turn = crate::engine::real_time_turn().await;
    let r = rig("seq-plan-start").await;
    let (at, night) = crate::planrun::tests::start_at(7200.0);
    let mut f = one_target();
    f.start.at_local = Some(at);
    let id = start(&r, f, json!({ "night": night })).await;
    let w = until_state(&r, &["waiting"], 120).await;
    assert_eq!(w["waiting_for"], "plan_start", "{w}");
    assert_eq!(w["paused_until"]["reason"], "plan_start", "{w}");
    until(&r.h, 20, "tracking off during the long wait", |s| s.mount.as_ref().is_some_and(|m| !m.tracking)).await;
    assert_eq!(count(&r, &id, "tracking_off_waiting"), 1);
    assert_eq!(count(&r, &id, "node_started"), 0, "nothing started yet");
    put_clock_ahead(&r, 7300.0);
    let v = finish(&r, 240).await;
    assert_eq!(v["state"], "done", "{v} {:?}", entries_of(&r, &id));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_target_that_waits_to_be_high_enough_starts_when_it_is_and_one_that_never_gets_there_is_skipped() {
    let _turn = crate::engine::real_time_turn().await;
    let r = rig("seq-when-up").await;
    let site = site_of(&r);
    let now = crate::night::unix_now();
    // a place in the sky four hours of hour angle before the meridian: rising for hours
    let ra_h = (skyctl_tracking::solar::local_sidereal_hours(now, r.h.status_now().site.unwrap().longitude) + 4.0).rem_euclid(24.0);
    let alt = skyctl_sky::target::Target::fixed(ra_h, 30.0).sampler(site, now).altitude(now);
    let mut f = plan_form(None);
    for t in f.targets.iter_mut() {
        t.object.ra_deg = ra_h * 15.0;
        t.object.dec_deg = 30.0;
        t.start.rule = "when_up".into();
    }
    f.targets[0].start.above_deg = Some(alt.max(0.0) + 8.0);
    f.targets[1].start.above_deg = Some(89.0);
    let id = start(&r, f, json!({})).await;
    let w = until_state(&r, &["waiting"], 120).await;
    assert_eq!(w["waiting_for"], "target_up", "{w}");
    let eta = w["waiting_until_unix"].as_f64().expect("a time is said");
    assert!(eta > now + 600.0, "{w}");
    assert_eq!(count(&r, &id, "node_started"), 0);
    put_clock_ahead(&r, eta - now + 60.0);
    let v = finish(&r, 240).await;
    assert_eq!(v["state"], "done", "{v} {:?}", entries_of(&r, &id));
    assert!(entries_of(&r, &id).iter().any(|e| e.0 == "target_skipped" && e.1.get("why") == Some(&json!("never_up"))), "{:?}", entries_of(&r, &id));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_run_cut_while_waiting_for_its_start_waits_for_it_again_after_the_restart() {
    let _turn = crate::engine::real_time_turn().await;
    let r = rig("seq-wait-cut").await;
    let (at, night) = crate::planrun::tests::start_at(7200.0);
    let mut f = one_target();
    f.start.at_local = Some(at);
    let id = start(&r, f, json!({ "night": night })).await;
    until_state(&r, &["waiting"], 120).await;
    assert_eq!(crate::bgtasks::interrupt_all(&r.st.opts.night), 1);
    let t0 = Instant::now();
    while crate::bgtasks::live(&r.st.opts.night) > 0 {
        assert!(t0.elapsed().as_secs() < 10, "the task did not end");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // a restarted box begins with nothing in memory
    *r.st.opts.night.exec.lock().unwrap() = None;
    *r.st.opts.night.plan.lock().unwrap() = None;
    let store = crate::runstore::RunStore::in_state_dir(&r.dir.join("state"));
    let boot = crate::runrec::Boot { now_unix: crate::night::unix_now(), ntp_synced: false, boot_id: "next".into() };
    let rec = crate::runrec::recover(&store, &r.dir.join("data"), &boot);
    let pending = rec.expect("the run is found").pending.expect("to be checked");
    let engine_rig = crate::runcheck::EngineRig { engine: r.h.clone(), night: r.st.opts.night.clone(), app: Some(r.st.clone()) };
    crate::runcheck::prologue(&engine_rig, &store, &pending, &crate::runcheck::Config { device_wait_s: 20.0, poll_s: 1.0, watch: false }).await.unwrap();
    // it either waits again by itself or waits for Resume (nothing moves by itself); a Resume brings it back to the same wait
    if plan_run(&r).await["waiting_for"] != "plan_start" {
        let (s, v) = call(&r.app, "POST", &format!("/api/run/{id}/resume"), json!({ "confirm": true })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }
    let t0 = Instant::now();
    while plan_run(&r).await["waiting_for"] != "plan_start" {
        assert!(t0.elapsed().as_secs() < 120, "{}", plan_run(&r).await);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    put_clock_ahead(&r, 7300.0);
    assert_eq!(finish(&r, 240).await["state"], "done");
}

// ---- the end options

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn panel_flats_are_taken_at_the_end_for_the_filters_the_night_used() {
    let _turn = crate::engine::real_time_turn().await;
    let r = rig("seq-panel-flats").await;
    r.h.call(Command::OpenFlatCover { driver: "simulator".into(), id: "0".into() }).await.unwrap();
    // the simulator's flat field
    r.h.call(Command::SetControl { id: "sim_scene".into(), value: 1.0 }).await.unwrap();
    let mut f = one_target();
    f.end.panel_flats = true;
    f.end.flats_frames = Some(3);
    let id = start(&r, f, json!({})).await;
    let v = finish(&r, 600).await;
    assert_eq!(v["state"], "done", "{v}");
    assert_eq!(count(&r, &id, "flats_done"), 1, "{:?}", entries_of(&r, &id));
    until(&r.h, 40, "closed, light off", |s| s.flat_cover.as_ref().is_some_and(|c| c.cap == skyctl_core::CapState::Closed && !c.light_on)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "slow: runs on main and nightly (ci.yml, Slow simulations, sequencer)"]
async fn sky_flats_go_to_the_zenith_in_twilight_then_the_box_parks_and_switches_off() {
    let _turn = crate::engine::real_time_turn().await;
    let r = rig("seq-sky-flats").await;
    r.h.call(Command::MountSetParkPosition).await.unwrap();
    r.h.call(Command::SetControl { id: "sim_scene".into(), value: 1.0 }).await.unwrap();
    let site = site_of(&r);
    let now = crate::night::unix_now();
    let twilight = (0..1440).map(|k| now + f64::from(k) * 60.0).find(|t| (-7.0..=-5.0).contains(&skyctl_sky::twilight::sun_altitude(site, *t))).expect("a twilight within a day");
    let mut f = one_target();
    f.end.sky_flats = true;
    f.end.flats_frames = Some(3);
    f.end.then = "park".into();
    f.end.power_off = true;
    put_clock_ahead(&r, twilight - now);
    let id = start(&r, f, json!({})).await;
    let v = finish(&r, 900).await;
    assert_eq!(v["state"], "done", "{v} {:?}", entries_of(&r, &id));
    let journal = entries_of(&r, &id);
    assert_eq!(count(&r, &id, "flats_done"), 1, "{journal:?}");
    assert!(journal.iter().any(|e| e.0 == "power_off" && e.1.get("ok") == Some(&json!(true))), "{journal:?}");
    until(&r.h, 30, "the countdown", |s| s.power_off.is_some()).await;
    r.h.call(Command::SetPowerOff { enabled: false }).await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn sky_flats_are_skipped_with_their_reason_when_the_twilight_is_too_far() {
    let _turn = crate::engine::real_time_turn().await;
    let r = rig("seq-sky-late").await;
    let mut f = one_target();
    f.end.sky_flats = true;
    f.end.sky_flats_wait_min = Some(1.0);
    let id = start(&r, f, json!({})).await;
    let v = finish(&r, 400).await;
    assert_eq!(v["state"], "done", "{v}");
    assert!(entries_of(&r, &id).iter().any(|e| e.0 == "flats_skipped" && e.1.get("what") == Some(&json!("sky"))), "{:?}", entries_of(&r, &id));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pause_of_a_recording_finishes_the_frame_first() {
    let _turn = crate::engine::real_time_turn().await;
    let r = rig("seq-pause-frame").await;
    r.h.call(Command::SetManualExposure { enabled: true }).await.unwrap();
    r.h.call(Command::SetControl { id: skyctl_core::camera::CTRL_EXPOSURE_US.into(), value: 4e6 }).await.unwrap();
    r.h.call(Command::CaptureBursts { name: None, frames: Some(10), seconds: None, interval_s: None, bursts: None, format: Some("fits".into()), on_full: None, home_when_done: false, until_stopped: false, filter: None }).await.unwrap();
    until(&r.h, 30, "recording", |s| s.capture.state == "sequence").await;
    let asked = Instant::now();
    let (s, v) = call(&r.app, "POST", "/api/capture/pause", json!({})).await;
    assert_eq!((s, v["pausing"].as_bool()), (StatusCode::OK, Some(true)), "{v}");
    assert!(!r.h.status_now().capture.paused, "not before the frame is done");
    until(&r.h, 60, "paused after the frame", |s| s.capture.paused).await;
    assert!(asked.elapsed().as_secs_f64() > 2.0 && r.h.status_now().capture.done >= 1, "the frame was kept: {} after {:?}", r.h.status_now().capture.done, asked.elapsed());
    r.h.call(Command::CaptureStop).await.ok();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_new_plan_made_by_todays_page_has_none_of_the_night_rules_on() {
    let r = rig("seq-new-plan").await;
    let (s, v) = call(&r.app, "POST", "/api/plans", json!({ "name": "Tonight" })).await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    assert!(v["form"].get("rules").is_none(), "{v}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_maximum_altitude_and_the_custom_horizon_hold_targets_back_and_end_them() {
    let _turn = crate::engine::real_time_turn().await;
    let r = rig("seq-horizon").await;
    // the limits judge the plan's own coordinates: put them where the answer does not depend on the hour (at 56 north, declination 80 stays 46 to
    // 66 degrees up)
    let high_up = || {
        let mut f = plan_form(None);
        for t in f.targets.iter_mut() {
            t.object.dec_deg = 80.0;
        }
        f
    };
    // a maximum altitude the target never gets under: it is given up, the next one goes on
    let mut f = high_up();
    f.targets[0].constraints.max_alt_deg = Some(30.0);
    let id = start(&r, f, json!({})).await;
    assert_eq!(finish(&r, 200).await["state"], "done");
    let why = |id: &str| entries_of(&r, id).into_iter().filter(|e| e.0 == "target_skipped").map(|e| e.1.get("why").cloned()).collect::<Vec<_>>();
    assert_eq!(why(&id), vec![Some(json!("high"))]);
    // a horizon set while the run images ends the target; the next one does not clear it
    let mut f = high_up();
    f.targets[0].blocks[0].count = 200;
    f.targets[0].blocks[0].exposure_s = 1.0;
    let id = start(&r, f, json!({})).await;
    until_state(&r, &["imaging"], 120).await;
    let wall = json!({ "points": [{ "az_deg": 0, "alt_deg": 89 }] });
    let (s, v) = call(&r.app, "PUT", "/api/horizon", wall.clone()).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let v = finish(&r, 300).await;
    assert_eq!(v["state"], "done", "{v} {:?}", entries_of(&r, &id));
    assert_eq!(why(&id), vec![Some(json!("horizon"))], "{:?}", entries_of(&r, &id));
    assert!(count(&r, &id, "frame_accepted") < 200);
    let (_, v) = call(&r.app, "GET", "/api/horizon", json!({})).await;
    assert_eq!(v["points"], json!([{ "az_deg": 0.0, "alt_deg": 89.0 }]));
    assert_eq!(crate::limits::read(r.st.storage.config_file()).points().len(), 1, "kept for the next start");
    let (s, v) = call(&r.app, "PUT", "/api/horizon", json!({ "points": [{ "az_deg": 0, "alt_deg": 95 }] })).await;
    assert_eq!((s, v["key"].as_str()), (StatusCode::BAD_REQUEST, Some("error.horizon.invalid")), "{v}");
    let (s, v) = call(&r.app, "PUT", "/api/horizon", json!({ "points": [] })).await;
    assert_eq!((s, v["points"].as_array().map(Vec::len)), (StatusCode::OK, Some(0)), "{v}");
}

#[tokio::test(flavor = "multi_thread")]
async fn autofocus_after_this_frame_runs_one_sweep_and_the_run_goes_on() {
    let _turn = crate::engine::real_time_turn().await;
    let _focus = FOCUS_TURN.lock().await;
    let r = rig("seq-af-once").await;
    r.h.call(Command::OpenFocuser { driver: "simulator".into(), id: "sim_eaf".into() }).await.unwrap();
    r.h.call(Command::SetManualExposure { enabled: true }).await.unwrap();
    r.h.call(Command::SetControl { id: "sim_scene".into(), value: 4.0 }).await.unwrap();
    let mut f = one_target();
    f.targets[0].blocks[0].count = 12;
    f.targets[0].blocks[0].exposure_s = 1.0;
    let id = start(&r, f, json!({})).await;
    until_state(&r, &["imaging"], 120).await;
    until(&r.h, 200, "a frame", |s| s.capture.done >= 1).await;
    let (s, v) = call(&r.app, "POST", &format!("/api/run/{id}/autofocus"), json!({})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let v = finish(&r, 400).await;
    assert_eq!(v["state"], "done", "{:?}", entries_of(&r, &id));
    assert_eq!(count(&r, &id, "autofocus_requested"), 1);
    assert_eq!(r.st.opts.night.plan_status().map(|p| p.frames_done), Some(12), "every frame is taken: {:?}", entries_of(&r, &id));
    let sweeps = entries_of(&r, &id).iter().filter(|e| format!("{e:?}").contains("focuser")).count();
    assert!(sweeps > 0, "{:?}", entries_of(&r, &id));
    let (s, _) = call(&r.app, "POST", &format!("/api/run/{id}/autofocus"), json!({})).await;
    assert_eq!(s, StatusCode::CONFLICT);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stars_that_grow_during_a_run_are_said_and_clear_when_they_are_small_again() {
    let _turn = crate::engine::real_time_turn().await;
    let _focus = FOCUS_TURN.lock().await;
    let r = rig("seq-hfr").await;
    r.h.call(Command::SetManualExposure { enabled: true }).await.unwrap();
    r.h.call(Command::SetControl { id: "sim_scene".into(), value: 4.0 }).await.unwrap();
    let mut f = one_target();
    f.rules.hfr_alert = true;
    f.rules.hfr_rise_frames = Some(3);
    f.targets[0].blocks[0].count = 60;
    f.targets[0].blocks[0].exposure_s = 1.5;
    let id = start(&r, f, json!({})).await;
    until_state(&r, &["imaging"], 120).await;
    until(&r.h, 200, "six frames", |s| s.capture.done >= 6).await;
    let status = || {
        let mut s = r.h.status_now();
        crate::night::stamp(&mut s, &r.st.opts.night);
        s
    };
    let rise = |s: &crate::status::Status| s.plan_run.as_ref().and_then(|p| p.hfr_rise.clone());
    assert!(rise(&status()).is_none());
    r.h.call(Command::SetControl { id: "sim_defocus".into(), value: 4.0 }).await.unwrap();
    let t0 = Instant::now();
    let a = loop {
        if let Some(a) = rise(&status()) {
            break a;
        }
        assert!(t0.elapsed().as_secs() < 200, "never said: {:?}", entries_of(&r, &id));
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    assert!(a.hfr_px > a.best_px * 1.4, "{a:?}");
    assert!(crate::notify::conditions(&status()).iter().any(|c| c.text_key == "alert.run_hfr"), "the phone is told");
    r.h.call(Command::SetControl { id: "sim_defocus".into(), value: 0.0 }).await.unwrap();
    let t0 = Instant::now();
    while rise(&status()).is_some() {
        assert!(t0.elapsed().as_secs() < 200, "never cleared: {:?}", entries_of(&r, &id));
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert_eq!((count(&r, &id, "hfr_rise"), count(&r, &id, "hfr_normal")), (1, 1), "{:?}", entries_of(&r, &id));
    let (s, v) = call(&r.app, "POST", "/api/night/plan/stop", json!({})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    finish(&r, 200).await;
}

// ---- a run another box's page had a hand in never switches the box off (ADR 0093, addendum "the box stays on")

const PEER_PAGE: &str = "http://garden-pi.local:8080";

async fn raw(app: &axum::Router, method: &str, path: &str, headers: &[(&str, &str)], body: Value) -> (StatusCode, axum::http::HeaderMap, Value) {
    use tower::ServiceExt;
    let mut rq = axum::http::Request::builder().method(method).uri(path).header("host", "localhost").header("content-type", "application/json");
    for (k, v) in headers {
        rq = rq.header(*k, *v);
    }
    let res = app.clone().oneshot(rq.body(axum::body::Body::from(body.to_string())).unwrap()).await.unwrap();
    let (s, h) = (res.status(), res.headers().clone());
    let b = axum::body::to_bytes(res.into_body(), 1 << 20).await.unwrap();
    (s, h, serde_json::from_slice(&b).unwrap_or(Value::Null))
}

/// Gives the rig a password and a Manage key for the other box's page. From here every call needs one or the other.
async fn manage_key_of(r: &Rig) -> String {
    r.st.access.set_fleet(true);
    let me = [("origin", "http://localhost")];
    let (s, h, v) = raw(&r.app, "PUT", "/api/auth/password", &me, json!({ "new": "correct horse battery", "remember": true })).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let cookie = h["set-cookie"].to_str().unwrap().split(';').next().unwrap().to_string();
    let (s, _, v) = raw(&r.app, "POST", "/api/auth/pairing", &[("origin", "http://localhost"), ("cookie", &cookie)], json!({ "label": "other", "page_rights": "manage" })).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, _, v) = raw(&r.app, "POST", "/api/auth/pair", &[("origin", PEER_PAGE)], json!({ "code": v["code"], "label": "home", "token": true })).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    format!("Bearer {}", v["token"].as_str().unwrap())
}

fn power_off_plan() -> Form {
    let mut f = one_target();
    f.end.then = "park".into();
    f.end.power_off = true;
    f
}

fn assert_stayed_on(r: &Rig, id: &str) {
    let journal = entries_of(r, id);
    assert!(journal.iter().any(|e| e.0 == "power_off_skipped" && e.1.get("why") == Some(&json!("remote_page"))), "{journal:?}");
    assert!(!journal.iter().any(|e| e.0 == "power_off"), "{journal:?}");
    assert!(r.h.status_now().power_off.is_none(), "nothing counts down");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_run_started_by_another_boxs_page_never_switches_the_box_off() {
    let _turn = crate::engine::real_time_turn().await;
    let r = rig("seq-remote-start-off").await;
    r.h.call(Command::MountSetParkPosition).await.unwrap();
    let plan = make_plan(&r, power_off_plan());
    let key = manage_key_of(&r).await;
    let auth = [("authorization", key.as_str()), ("origin", PEER_PAGE)];
    let (s, _, v) = raw(&r.app, "POST", "/api/run", &auth, json!({ "plan_id": plan.id })).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let id = v["run_id"].as_str().unwrap().to_string();
    let t0 = Instant::now();
    while r.st.opts.night.plan_status().is_some_and(|p| p.phase == "running") {
        assert!(t0.elapsed().as_secs() < 400, "still going");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_stayed_on(&r, &id);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ending_the_boxs_own_run_from_another_page_leaves_the_box_on() {
    let _turn = crate::engine::real_time_turn().await;
    let r = rig("seq-remote-end-off").await;
    r.h.call(Command::MountSetParkPosition).await.unwrap();
    let mut f = power_off_plan();
    let (at, night) = crate::planrun::tests::start_at(7200.0);
    f.start.at_local = Some(at);
    let id = start(&r, f, json!({ "night": night })).await;
    until_state(&r, &["waiting"], 120).await;
    let key = manage_key_of(&r).await;
    let (s, _, v) = raw(&r.app, "POST", "/api/run/active/end", &[("authorization", &key), ("origin", PEER_PAGE)], json!({ "confirm": true })).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let t0 = Instant::now();
    while r.st.opts.night.plan_status().is_some_and(|p| p.phase == "running") {
        assert!(t0.elapsed().as_secs() < 400, "still going");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_stayed_on(&r, &id);
}
