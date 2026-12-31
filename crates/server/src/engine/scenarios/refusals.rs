//! N4(b) of the refactor's safety net: the REFUSAL MATRIX. The commands that the engine guards (the mount's moves, the camera's open and close and
//! settings, the guider, the tracker, the seven recordings, the focuser) against the states of the engine that can refuse them: for each pair,
//! whether the HTTP route accepts it (2xx) or refuses it, with the status code and the message KEY of the refusal (the key is what the page
//! translates; the English text is not recorded, the key is the contract, ADR 0053). One golden file per state under
//! `crates/server/tests/golden/refusals/`: `RECORD_GOLDENS=1` rewrites them.
//!
//! The commands go through the in-process router (`api::router`), so the answers are the ones a client gets, not the engine's own strings.
//! Each state is its own test (its own engine, its own `real_time_turn`). Inside a state a command that was ACCEPTED has changed it, so the state is built
//! again before the next one (`ensure`), and a command that was refused has not (the state is checked and rebuilt if it no longer holds).
//!
//! What the matrix does not reach, said so: *parked* (no route parks a simulated mount), *draining* (a recording that has been stopped and is still
//! writing is over in less than a frame on the simulators), and a hand-controller-held mount.
//!
//! Rows from the plan's revision 2: "Stop motion (`POST /api/mount/stop`) is refused by no state except no device" (#481): `STOP_REFUSED_TODAY` lists
//! where today's engine refuses it although a mount is connected: a known gap, to be emptied by the fix, and the test fails when the list is wrong in
//! either direction.

use super::api_shapes::{app_for, send};
use super::harness::*;
use super::super::*;
use axum::Router;
use std::path::Path;

/// `(name, method, path, body)`: the guarded commands, each with a body that is valid on its own (a refusal is then the engine's, not the extractor's).
const COMMANDS: &[(&str, &str, &str, &str)] = &[
    ("MountGoto", "POST", "/api/mount/goto", r#"{"target":"__TARGET__","confirm":true,"allow_unsynced_clock":true,"allow_below_horizon":true}"#),
    ("StartFlip", "POST", "/api/mount/flip", r#"{"confirm":true}"#),
    ("MountSync", "POST", "/api/mount/sync", r#"{"target":"sun","allow_unsynced_clock":true}"#),
    ("OpenCamera", "POST", "/api/camera/open", r#"{"driver":"simulator","id":"sim0"}"#),
    ("CloseCamera", "POST", "/api/camera/close", ""),
    ("SetRoi", "PUT", "/api/camera/roi", r#"{"fraction":1.0}"#),
    ("SetBinning", "PUT", "/api/camera/binning", r#"{"bin":1}"#),
    ("SetReadMode", "PUT", "/api/camera/read-mode", r#"{"index":0}"#),
    ("Calibrate", "POST", "/api/guiding/calibrate", ""),
    ("StartGuiding", "POST", "/api/guiding/start", "{}"),
    ("StartTracking", "POST", "/api/tracking/start", r#"{"mode":"limb"}"#),
    ("CaptureSingle", "POST", "/api/capture/single", "{}"),
    ("CaptureSequence", "POST", "/api/capture/sequence", r#"{"frames":2}"#),
    ("CaptureBursts", "POST", "/api/capture/bursts", r#"{"frames":2,"interval_s":1.0,"bursts":1}"#),
    ("CaptureLanes", "POST", "/api/capture/lanes", r#"{"lanes":[{"name":"a","exposure_us":1000.0,"frames":2},{"name":"b","exposure_us":2000.0,"frames":2}]}"#),
    ("CaptureFlats", "POST", "/api/capture/flats", r#"{"frames":2}"#),
    ("CaptureProminence", "POST", "/api/capture/prominence", "{}"),
    ("CaptureDarks", "POST", "/api/capture/darks", r#"{"frames":2}"#),
    ("CaptureFlatDarks", "POST", "/api/capture/flat-darks", r#"{"frames":2}"#),
    ("AutofocusStart", "POST", "/api/focuser/autofocus", r#"{"span":40,"points":5,"bursts":1}"#),
    ("FocuserMove", "POST", "/api/focuser/move", r#"{"by":5}"#),
    ("FocuserSettings", "PUT", "/api/focuser/settings", "{}"),
    // the three that open a window of the WALL CLOCK in which the engine refuses a Sync, a Go to and the like (`manual_slew_until`: 3 s after a manual move,
    // 60 s after Home, 120 s after Search home): last, so that the window cannot leak into the answer of another row
    ("MountHome", "POST", "/api/mount/home", r#"{"confirm":true}"#),
    ("MountSearchHome", "POST", "/api/mount/search-home", r#"{"confirm":true}"#),
    ("MountSlew", "POST", "/api/mount/slew", r#"{"axis":"primary","speed":8.0}"#),
    // the row of revision 2 (#481): never refused by a state, only by "no device"
    ("MountStop", "POST", "/api/mount/stop", ""),
];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Act { Nothing, Recording, Flats, Darks, Tracking, Calibrating, Guiding, GoTo, Pad, Autofocus, Flipping }

#[derive(Clone, Copy)]
struct St { name: &'static str, camera: bool, mount: bool, focuser: bool, act: Act }

const STATES: &[St] = &[
    St { name: "nothing", camera: false, mount: false, focuser: false, act: Act::Nothing },
    St { name: "no-camera", camera: false, mount: true, focuser: true, act: Act::Nothing },
    St { name: "no-mount", camera: true, mount: false, focuser: true, act: Act::Nothing },
    St { name: "idle", camera: true, mount: true, focuser: true, act: Act::Nothing },
    St { name: "recording", camera: true, mount: true, focuser: true, act: Act::Recording },
    St { name: "flats-running", camera: true, mount: true, focuser: true, act: Act::Flats },
    St { name: "darks-running", camera: true, mount: true, focuser: true, act: Act::Darks },
    St { name: "tracking", camera: true, mount: true, focuser: true, act: Act::Tracking },
    St { name: "calibrating", camera: true, mount: true, focuser: true, act: Act::Calibrating },
    St { name: "guiding", camera: true, mount: true, focuser: true, act: Act::Guiding },
    St { name: "goto-running", camera: true, mount: true, focuser: true, act: Act::GoTo },
    St { name: "pad-moving", camera: true, mount: true, focuser: true, act: Act::Pad },
    St { name: "autofocus-running", camera: true, mount: true, focuser: true, act: Act::Autofocus },
    St { name: "flipping", camera: true, mount: true, focuser: true, act: Act::Flipping },
];

/// The states in which today's engine refuses `POST /api/mount/stop` although a mount is connected (the gap of #481). Empty when there is none.
const STOP_REFUSED_TODAY: &[&str] = &[];

fn busy(st: &Status) -> bool {
    st.capture.state != "idle" || st.capture.stopping.is_some() || st.guiding.state != "off" || st.goto.is_some() || st.flip.is_some()
        || st.mount.as_ref().is_some_and(|m| m.slewing == Some(true)) || st.focuser.as_ref().is_some_and(|f| f.autofocus.as_ref().is_some_and(|a| a.state == "running"))
}

fn tracking(st: &Status) -> bool { st.tracking.as_ref().is_some_and(|t| !t.lost) }

/// Whether a pad move is held: the last thing sent to the mount's axes was a move, not a release or a stop (the status does not say).
fn pad_held(s: &Scn) -> bool {
    s.mount.entries().iter().rev().find(|e| e.starts_with("slew ") || *e == "stop").is_some_and(|e| e.starts_with("slew ") && !e.ends_with(" stop"))
}

/// Whether the engine is (still) in the state `want`.
fn holds(s: &Scn, want: &St) -> bool {
    let st = &*s.h.status.borrow();
    if st.camera.is_some() != want.camera || st.mount.is_some() != want.mount || st.focuser.is_some() != want.focuser { return false }
    match want.act {
        Act::Nothing => !busy(st) && st.tracking.is_none(),
        Act::Recording => st.capture.state == "sequence" && st.guiding.state == "off" && st.goto.is_none() && st.flip.is_none() && st.tracking.is_none(),
        Act::Flats | Act::Darks => st.capture.state == "flats" && st.tracking.is_none(),
        Act::Tracking => tracking(st) && !busy(st),
        Act::Calibrating => tracking(st) && st.guiding.state == "calibrating",
        Act::Guiding => tracking(st) && st.guiding.state == "guiding",
        Act::GoTo => st.goto.is_some() && st.capture.state == "idle" && st.tracking.is_none(),
        Act::Pad => pad_held(s) && st.goto.is_none() && st.capture.state == "idle" && st.tracking.is_none(),
        Act::Autofocus => st.focuser.as_ref().is_some_and(|f| f.autofocus.as_ref().is_some_and(|a| a.state == "running")) && st.capture.state == "idle" && st.tracking.is_none(),
        Act::Flipping => st.flip.is_some() && st.capture.state == "idle" && st.guiding.state == "off" && st.tracking.is_none(),
    }
}

/// A site where it is about eleven in the morning by the Sun, whatever the time of day (a fixed longitude puts the Sun past the meridian in the
/// afternoon, and a mount that has tracked across it refuses a Sync: the answers would depend on the hour the test runs).
async fn site_with_the_sun_up(s: &Scn) {
    let utc_h = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() % 86400.0 / 3600.0;
    let lon = (((11.0 - utc_h) * 15.0 + 180.0).rem_euclid(360.0)) - 180.0;
    s.ok(Command::SetSite { latitude: 20.0, longitude: lon }).await;
}

/// The site where the Sun crossed the meridian ten minutes ago, whatever the time of day (a flip is judged by the hour angle).
async fn site_past_the_meridian(s: &Scn) {
    let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
    let (sra, _) = skyctl_tracking::solar::sun_equatorial(now());
    let lst0 = skyctl_tracking::solar::local_sidereal_hours(now(), 0.0);
    let lon = ((sra + 10.0 / 60.0 - lst0) * 15.0 + 180.0).rem_euclid(360.0) - 180.0;
    s.ok(Command::SetSite { latitude: 20.0, longitude: lon }).await;
}

/// Waits for a condition that is not in the status (the deadline is scaled by `test_slack()`).
async fn wait_for(secs: f64, what: &str, f: impl Fn() -> bool) {
    let t0 = Instant::now();
    while !f() {
        assert!(t0.elapsed().as_secs_f64() < secs * test_slack(), "not within {secs} s: {what}");
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
}

/// Stops whatever runs and waits until nothing does (the tracker too, unless `keep_tracking`).
async fn clean(s: &Scn, keep_tracking: bool) {
    let _ = s.h.call(Command::CaptureStop).await;
    let _ = s.h.call(Command::StopGuiding).await;
    let _ = s.h.call(Command::AutofocusStop).await;
    let _ = s.h.call(Command::MountStop).await;
    if !keep_tracking { let _ = s.h.call(Command::StopTracking).await; }
    s.until(90.0, "everything is stopped", |st| !busy(st) && (keep_tracking || st.tracking.is_none())).await;
}

/// Brings the engine to `want` from wherever it is.
async fn ensure(s: &Scn, want: &St, profile: &str, round: usize) {
    let sun = matches!(want.act, Act::Tracking | Act::Calibrating | Act::Guiding);
    clean(s, sun).await;
    let (cam, mount, focuser) = { let st = s.h.status.borrow(); (st.camera.is_some(), st.mount.is_some(), st.focuser.is_some()) };
    if want.camera && !cam {
        s.ok(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await;
        s.first_picture().await;
    } else if !want.camera && cam {
        s.ok(Command::CloseCamera).await;
        s.until(10.0, "the camera is closed", |st| st.camera.is_none()).await;
    }
    if want.mount && !mount {
        s.connect_sim_mount().await;
        s.until(15.0, "the mount is read", |st| st.mount.is_some()).await;
    } else if !want.mount && mount {
        s.ok(Command::DisconnectMount).await;
        s.until(10.0, "the mount is gone", |st| st.mount.is_none()).await;
    }
    if want.focuser && !focuser {
        let id = s.ok(Command::ListFocusers).await.as_array().into_iter().flatten().find(|d| d["driver"] == "simulator").and_then(|d| d["id"].as_str()).unwrap_or("sim0").to_string();
        s.ok(Command::OpenFocuser { driver: "simulator".into(), id }).await;
        s.until(15.0, "the focuser is open", |st| st.focuser.is_some()).await;
    } else if !want.focuser && focuser {
        s.ok(Command::CloseFocuser).await;
        s.until(10.0, "the focuser is closed", |st| st.focuser.is_none()).await;
    }
    s.ok(Command::SetProfile { id: profile.into() }).await;
    // the planet's detector does not take the simulator's Sun for its target (it did only while the model still held it from before the switch, which
    // was a matter of timing): the simulator shows a planet, in the middle of the picture (changing the scene back and forth puts it there)
    if want.camera && profile == "planet" {
        for scene in [0.0, 3.0] { s.ok(Command::SetControl { id: "sim_scene".into(), value: scene }).await; }
    }
    site_with_the_sun_up(s).await;
    match want.act {
        Act::Nothing => {}
        Act::Recording => {
            s.ok(Command::CaptureBursts { name: Some("matrix".into()), frames: Some(1_000_000), seconds: None, interval_s: None, bursts: Some(1), format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, until_stopped: false, filter: None }).await;
            s.until(30.0, "the recording runs", |st| st.capture.state == "sequence" && st.capture.done > 0).await;
        }
        Act::Flats => {
            s.ok(Command::SetControl { id: "sim_scene".into(), value: 1.0 }).await;
            s.ok(Command::CaptureFlats { name: Some("matrix".into()), frames: 1_000_000, level: Some(0.5) }).await;
            s.until(30.0, "the flats run", |st| st.capture.state == "flats").await;
        }
        Act::Darks => {
            s.ok(Command::CaptureDarks { name: Some("matrix".into()), frames: Some(500) }).await;
            s.until(30.0, "the darks run", |st| st.capture.state == "flats").await;
        }
        Act::Autofocus => {
            s.ok(Command::AutofocusStart { span: Some(5000), points: Some(21), bursts: Some(12), mode: None }).await;
            s.until(15.0, "the sweep runs", |st| st.focuser.as_ref().is_some_and(|f| f.autofocus.as_ref().is_some_and(|a| a.state == "running"))).await;
        }
        Act::Pad => {
            s.ok(Command::MountSlew { axis: skyctl_core::Axis::Primary, speed: 8.0, lease_ms: None, renew: false }).await;
            wait_for(15.0, "the pad move is held", || pad_held(s)).await;
        }
        Act::GoTo => {
            let target = ["jupiter", "moon", "mars", "saturn"][round % 4];
            s.ok(Command::MountGoto { target: target.into(), allow_unsynced_clock: true, allow_below_horizon: true }).await;
            s.until(15.0, "the Go to runs", |st| st.goto.is_some()).await;
        }
        Act::Flipping => {
            // a flip without a tracker (a flip with nothing to find looks round the aim in the dark for minutes: the state holds)
            site_past_the_meridian(s).await;
            s.ok(Command::StartFlip { record_only: false, restore: false }).await;
            s.until(15.0, "the flip runs", |st| st.flip.is_some()).await;
        }
        Act::Tracking | Act::Calibrating | Act::Guiding => {
            s.ok(Command::SetProfile { id: "sun_ha".into() }).await;
            s.ok(Command::SetOptics { focal_length_mm: Some(242.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await;
            s.ok(Command::MountTracking { enabled: Some(true), rate: None }).await;
            s.until(20.0, "the Sun is found", |st| st.sun.is_some()).await;
            if s.h.status.borrow().tracking.is_none() { s.ok(Command::StartTracking { mode: "limb".into(), x: None, y: None, radius: None }).await; }
            s.until(20.0, "the tracker runs", |st| tracking(st)).await;
            s.until(15.0, "the mount's own position is read", |st| st.mount.as_ref().and_then(|m| m.pointing.as_ref()).is_some()).await;
            if want.act != Act::Tracking {
                if s.h.status.borrow().guiding.calibration.is_none() {
                    s.ok(Command::Calibrate).await;
                    if want.act == Act::Calibrating { s.until(15.0, "the calibration runs", |st| st.guiding.state == "calibrating").await; return }
                    s.until(180.0, "the calibration finishes", |st| st.guiding.state == "off" && st.guiding.calibration.is_some()).await;
                } else if want.act == Act::Calibrating {
                    s.ok(Command::Calibrate).await;
                    s.until(15.0, "the calibration runs", |st| st.guiding.state == "calibrating").await;
                    return;
                }
                if want.act == Act::Guiding {
                    // the tracker can lose the Sun for a moment on a busy machine ("target is lost"): wait for it and ask again
                    for attempt in 0..6 {
                        s.until(20.0, "the tracker holds the Sun", |st| tracking(st)).await;
                        match s.cmd(Command::StartGuiding { center: false }).await {
                            Ok(_) => break,
                            Err(e) => assert!(attempt < 5 && e.contains("lost"), "guiding was refused: {e}"),
                        }
                    }
                    s.until(30.0, "guiding", |st| st.guiding.state == "guiding").await;
                }
            }
        }
    }
}

/// The label of a Sync while the Sun is tracked (see `matrix`).
const SYNC_MEASURED: &str = "ok, or 400 (the Sun is # px from the middle of the sensor, the mount has tracked across the meridian, or the mount is moving: it depends on where the Sun is, the hour of the day and the guider's pulses)";

/// The key of a message that has no parameters, by its text, from the catalogue the server sends its notices from.
fn catalogue_key(text: &str) -> Option<String> {
    let cat: serde_json::Map<String, Value> = serde_json::from_str(include_str!("../../../data/messages.en.json")).ok()?;
    cat.iter().find(|(k, v)| k.starts_with("error.") && v.as_str() == Some(text)).map(|(k, _)| k.clone())
}

/// `ok`, or the status code with the message key of the refusal (the English text is not the contract; a refusal that has no key says so and
/// keeps its text with the numbers masked).
fn outcome(code: u16, v: &Value) -> String {
    if (200..300).contains(&code) { return "ok".into() }
    match v.get("key").and_then(Value::as_str) {
        Some(k) => format!("{code} {k}"),
        None => match v.get("error").and_then(Value::as_str) {
            // `msg::lookup` is a table of the texts that `keyed` made lately in THIS PROCESS (shared by every engine of the test binary): a plain
            // "no camera open" is keyed or not by what another test raised before. The key is read from the catalogue by the text instead.
            Some(e) if catalogue_key(e).is_some() => format!("{code} {}", catalogue_key(e).unwrap()),
            Some(e) => {
                // a run of digits is one `#` (a number of pixels has two digits or three, by where the Sun is)
                let mut m = String::new();
                for c in e.chars() { if c.is_ascii_digit() { if !m.ends_with('#') { m.push('#') } } else { m.push(c) } }
                format!("{code} (no key) \"{}\"", m.chars().take(70).collect::<String>())
            }
            None => format!("{code} (no body)"),
        },
    }
}

/// Runs every command in `want`, with the profile `profile`; the lines are `command: outcome`.
/// `settle`: a command refused for want of a picture is sent again once two more have arrived (for the profile comparison, which is not about timing).
async fn matrix(name: &'static str, want: &St, profile: &str, settle: bool) -> Vec<String> {
    // Always with the camera on the engine thread, whatever the environment says: the goldens hold the answers of ONE ordering, a command served after
    // the frame in hand (the Sun has drifted 15 px a second by the Sync row: how far depends on how long the rows before took, so the row answers `ok`,
    // "the Sun is N px from the middle" or "tracked across the meridian" by timing), and a command right after the first picture finds `last_frame`
    // saved. With the camera thread a command is served at once, which is the point of it. (docs/project/camera-thread-field-test.md.)
    let s = Scn::start_in_mode(name, false).await;
    let app: Router = app_for(&s);
    let mut round = 0;
    ensure(&s, want, profile, round).await;
    let mut lines = Vec::new();
    for (cmd, method, path, body) in COMMANDS {
        if !holds(&s, want) { round += 1; ensure(&s, want, profile, round).await }
        // These rows are about the disc in the picture. Under the profiles that find the simulator's disc it is waited for, so that each profile is
        // asked under the same sky: a restart of the camera or a slow machine leaves a moment with no target, which is no answer about the profile.
        if settle && want.camera && ["sun_white", "sun_ha", "moon", "planet"].contains(&profile) && ["StartFlip", "MountSync", "CaptureProminence"].contains(cmd) {
            s.until(30.0, "the disc is in view", |st| st.sun.is_some()).await;
        }
        let target = ["jupiter", "moon", "mars", "saturn"][round % 4];
        let body: Option<Value> = if body.is_empty() { None } else { Some(serde_json::from_str(&body.replace("__TARGET__", target)).unwrap()) };
        let (mut code, _ct, mut v) = send(&app, method, path, body.as_ref(), false).await;
        // a row before may have restarted the camera: on a busy machine no picture has arrived yet (seen in CI on 2026-12-24 under `planet`)
        for _ in 0..3 {
            let timing = ["400 error.no_frame_received_yet", "400 error.no_sun_found_in_the_frame"].contains(&outcome(code, &v).as_str());
            if !(settle && timing && want.camera) { break }
            let seen = s.h.status.borrow().camera.as_ref().map_or(0, |c| c.frames);
            s.until(15.0, "two more pictures", |st| st.camera.as_ref().is_some_and(|c| c.frames >= seen + 2)).await;
            (code, _, v) = send(&app, method, path, body.as_ref(), false).await;
        }
        let o = outcome(code, &v);
        // With the tracker on, a Sync is judged by where the Sun is in the picture and, while the guider pulses, by whether the mount is moving: `ok`, or
        // refused for the Sun being off the optical axis, or for the mount moving (measurements, not rules: one label for the three).
        let sun_tracked = matches!(want.act, Act::Tracking | Act::Calibrating | Act::Guiding);
        let o = if *cmd == "MountSync" && sun_tracked && (o == "ok" || o.contains("from the middle of the sensor") || o.contains("tracked across the meridian") || o.ends_with("error.the_mount_is_moving_sync_when")) { SYNC_MEASURED.to_string() } else { o };
        lines.push(format!("{cmd}: {o}"));
        if (200..300).contains(&code) { round += 1; ensure(&s, want, profile, round).await }
    }
    s.discard();
    lines
}

async fn state_test(name: &'static str) {
    let want = STATES.iter().find(|s| s.name == name).unwrap();
    let lines = matrix(name, want, "sun_ha", false).await;
    // the row of #481
    let stop = lines.iter().find(|l| l.starts_with("MountStop")).unwrap();
    let refused = stop != "MountStop: ok";
    let expected_refused = !want.mount || STOP_REFUSED_TODAY.contains(&name);
    assert_eq!(refused, expected_refused, "state {name}: `POST /api/mount/stop` answered `{stop}`; it must be refused by no state except no device (#481), and STOP_REFUSED_TODAY lists today's known gaps");
    let text = format!("# state: {name}; the answer of each guarded command (status class, then the message key of a refusal)\n{}\n", lines.join("\n"));
    if let Some(m) = check_golden("refusals", &format!("{name}.txt"), &text) { panic!("{m}") }
}

macro_rules! state_tests { ($($f:ident => $n:literal),* $(,)?) => { $( #[tokio::test] async fn $f() { state_test($n).await } )* } }
state_tests! {
    refusals_nothing => "nothing", refusals_no_camera => "no-camera", refusals_no_mount => "no-mount", refusals_idle => "idle", refusals_recording => "recording",
    refusals_flats_running => "flats-running", refusals_darks_running => "darks-running", refusals_tracking => "tracking", refusals_calibrating => "calibrating",
    refusals_guiding => "guiding", refusals_goto_running => "goto-running", refusals_pad_moving => "pad-moving", refusals_autofocus_running => "autofocus-running",
    refusals_flipping => "flipping",
}

/// The commands that today answer differently under a profile than under `sun_white`, `(profile, command)`: a known gap against ADR 0021 (the API
/// refuses nothing because of the profile), to be emptied by a fix. The test fails when the list is wrong in either direction. (`other` assumes nothing
/// about what is in the picture, so it has no target.)
const PROFILE_DEPENDENT_TODAY: &[(&str, &str)] = &[];

/// A Sync is judged by where the target is in the picture, where the body of the profile stands in the sky at this hour (the Moon past the meridian,
/// seen in CI on 2026-12-24 at 04:50 and 05:27 UTC) and whether the mount is still moving from the row before (seen at 13:00 UTC): `ok` or any of those
/// refusals is one answer for this comparison, which is about the profile and not about the clock or how far the target has drifted.
fn by_the_hour(line: &str) -> &str {
    let measured = line == "MountSync: ok"
        || (line.starts_with("MountSync: 400") && (line.contains("from the middle of the sensor") || line.contains("tracked across the meridian") || line.ends_with("error.the_mount_is_moving_sync_when")));
    if measured { "MountSync: judged by where the sky is" } else { line }
}

/// I18: the API refuses nothing because of the profile. The same commands in the same state give the same answers under each of the six profiles (a refusal is about the state; the profile may only change its text, #549).
#[tokio::test]
async fn refusals_do_not_depend_on_the_profile() {
    let want = STATES.iter().find(|s| s.name == "idle").unwrap();
    let base = matrix("profile-sun_white", want, "sun_white", true).await;
    let mut differ: Vec<(String, String)> = Vec::new();
    for p in ["sun_ha", "moon", "planet", "deep_sky", "other"] {
        let name: &'static str = match p { "sun_ha" => "profile-sun_ha", "moon" => "profile-moon", "planet" => "profile-planet", "deep_sky" => "profile-deep_sky", _ => "profile-other" };
        let got = matrix(name, want, p, true).await;
        assert_eq!(got.len(), base.len());
        for (a, b) in base.iter().zip(&got) {
            if by_the_hour(a) != by_the_hour(b) { differ.push((p.to_string(), a.split(':').next().unwrap().to_string())); eprintln!("under {p}: `{a}` is `{b}`") }
        }
    }
    let known: Vec<(String, String)> = PROFILE_DEPENDENT_TODAY.iter().map(|(p, c)| (p.to_string(), c.to_string())).collect();
    assert_eq!(differ, known, "the commands whose answer depends on the profile (profile, command) must be exactly PROFILE_DEPENDENT_TODAY (ADR 0021: the API refuses nothing because of the profile)");
}

/// The files of the matrix are the states, no more and no fewer (a state that was removed leaves no file behind).
#[test]
fn refusals_golden_files_are_the_states() {
    if recording() { return }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("golden").join("refusals");
    let mut have: Vec<String> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    have.sort();
    let mut want: Vec<String> = STATES.iter().map(|s| format!("{}.txt", s.name)).collect();
    want.sort();
    assert_eq!(have, want);
}
