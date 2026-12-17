//! The motion-intent record (intent.rs, PR 28): a move of ours is written down before it starts and cleared when our stop is sent or, for a bounded
//! move, when the mount has finished; a start that finds a continuous record stops what was ours and confirms it, and sends nothing otherwise.
//! The kills are SIMULATED: the record file a running engine wrote is copied into the data folder of a new engine (nothing is killed). No golden
//! files: each test asserts what it is about, and discards its folder.
use super::harness::*;
use super::super::*;

fn has(s: &Scn, kind: &str, since: u64) -> bool { s.h.journal.since(since, 4000).events.iter().any(|e| e["event"] == kind) }

fn record_path(s: &Scn) -> PathBuf { s.dir.join("motion-intent.json") }

/// Waits (on the condition) for the file to be there with a kind, or to be gone (`None`).
async fn until_record(s: &Scn, what: &str, kind: Option<&str>) -> Option<Value> {
    let t0 = Instant::now();
    loop {
        let now = std::fs::read_to_string(record_path(s)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
        let ok = match (kind, &now) { (Some(k), Some(v)) => v["kind"] == k, (None, None) => true, _ => false };
        if ok { return now }
        assert!(t0.elapsed().as_secs_f64() < 20.0 * crate::engine::test_slack(), "{what}: the record is {now:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn intent(s: &Scn) -> Value { s.ok(Command::TestIntent).await }
fn kinds(v: &Value) -> Vec<String> { v["log"].as_array().unwrap().iter().map(|k| k.as_str().unwrap().to_string()).collect() }

async fn press(s: &Scn) { s.ok(Command::MountSlew { axis: skyctl_core::Axis::Primary, speed: 8.0, lease_ms: Some(5000), renew: false }).await; }
async fn release(s: &Scn) { s.ok(Command::MountSlew { axis: skyctl_core::Axis::Primary, speed: 0.0, lease_ms: None, renew: false }).await; }

fn site(s: &Scn) -> Command {
    let _ = s;
    let utc_h = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() % 86400.0 / 3600.0;
    Command::SetSite { latitude: 20.0, longitude: (((11.0 - utc_h) * 15.0 + 180.0).rem_euclid(360.0)) - 180.0 }
}

/// The pad: the record is written before the move (continuous, with the mount), is not rewritten by the second axis, and goes with our stop.
#[tokio::test]
async fn a_pad_move_is_written_down_and_cleared_at_our_stop() {
    let s = Scn::start("intent-pad").await;
    s.connect_sim_mount().await;
    assert!(until_record(&s, "nothing yet", None).await.is_none());
    press(&s).await;
    let r = until_record(&s, "a pad press", Some("pad")).await.unwrap();
    assert_eq!(r["bounded"], false);
    assert!(r["mount"].is_string() && r["since_unix"].is_i64(), "{r}");
    release(&s).await;
    until_record(&s, "the release", None).await;
    // and a STOP clears it as well
    press(&s).await;
    until_record(&s, "a second press", Some("pad")).await;
    s.ok(Command::MountStop).await;
    until_record(&s, "STOP", None).await;
    s.discard();
}

/// The lease: a pad move whose lease runs out is stopped by the engine, and the record goes with that stop.
#[tokio::test]
async fn a_pad_lease_that_runs_out_clears_the_record() {
    let s = Scn::start("intent-lease").await;
    s.connect_sim_mount().await;
    s.ok(Command::MountSlew { axis: skyctl_core::Axis::Primary, speed: 8.0, lease_ms: Some(400), renew: false }).await;
    until_record(&s, "a pad press", Some("pad")).await;
    until_record(&s, "the lease ran out", None).await;
    s.discard();
}

/// Home: a bounded move, written before it is sent and gone when the mount has finished.
#[tokio::test]
async fn home_is_written_down_and_cleared_when_the_mount_has_finished() {
    let s = Scn::start("intent-home").await;
    s.connect_sim_mount().await;
    s.ok(Command::MountHome { switched_on_at_home: false }).await;
    assert!(kinds(&intent(&s).await).contains(&"home".to_string()));
    until_record(&s, "the mount got home", None).await;
    s.discard();
}

/// Search home: the same, on a mount that can (the mock).
#[tokio::test]
async fn search_home_is_written_down_before_it_is_sent() {
    use crate::stopwatch::test_support::*;
    let s = Scn::start("intent-search-home").await;
    s.connect_mount(Box::new(Stubborn(Arc::new(Mutex::new(Script { can_search_home: true, ..Script::default() }))))).await;
    s.ok(Command::MountSearchHome).await;
    let v = intent(&s).await;
    assert!(kinds(&v).contains(&"search_home".to_string()), "{v}");
    until_record(&s, "the record is written", Some("search_home")).await;
    s.ok(Command::MountStop).await;
    until_record(&s, "STOP", None).await;
    s.discard();
}

/// A Go to, and the second look of a Go to to a planet or the Moon (the first Go to lands short: it is sent again).
#[tokio::test]
async fn a_go_to_and_its_second_look_are_written_down() {
    let s = Scn::start("intent-goto").await;
    s.ok(site(&s)).await;
    s.connect_sim_mount().await;
    skyctl_mount::simulator::set_sim_goto_shortfall(&s.sky, 0.05, 0.0);
    s.ok(Command::MountGoto { target: "moon".into(), allow_unsynced_clock: true, allow_below_horizon: true }).await;
    s.until(60.0, "the Go to is done", |st| st.goto.is_none() && st.mount.as_ref().is_some_and(|m| m.slewing != Some(true) && m.tracking)).await;
    let k = kinds(&intent(&s).await);
    assert!(k.contains(&"goto".to_string()) && k.contains(&"goto_second_look".to_string()), "{k:?}");
    until_record(&s, "the mount finished", None).await;
    s.discard();
}

/// The flip, and its search steps.
#[tokio::test]
async fn a_flip_and_the_steps_of_its_search_are_written_down() {
    let s = super::cases::flip_with_the_sun_out_of_frame("intent-flip", (None, None)).await;
    s.until(60.0, "the search starts in the dark", |st| st.flip.as_ref().is_some_and(|f| f.phase == "searching")).await;
    s.until(60.0, "the second look", |st| st.flip.as_ref().is_some_and(|f| f.phase == "searching" && f.detail.starts_with("step 2 of"))).await;
    let k = kinds(&intent(&s).await);
    assert!(k.contains(&"flip".to_string()) && k.contains(&"flip_search".to_string()), "{k:?}");
    s.ok(Command::MountStop).await;
    until_record(&s, "STOP", None).await;
    s.discard();
}

/// A press the mount refuses leaves no record.
#[tokio::test]
async fn a_pad_press_the_mount_refuses_leaves_no_record() {
    use crate::stopwatch::test_support::*;
    let s = Scn::start("intent-refused").await;
    let script = Arc::new(Mutex::new(Script::default()));
    s.connect_mount(Box::new(Stubborn(script.clone()))).await;
    script.lock().unwrap().fail_slew = true;
    let r = s.cmd(Command::MountSlew { axis: skyctl_core::Axis::Primary, speed: 8.0, lease_ms: Some(5000), renew: false }).await;
    assert!(r.is_err(), "{r:?}");
    until_record(&s, "the refused press", None).await;
    s.discard();
}

/// A simulated kill during a pad move: the record the first engine wrote is put in the data folder of the second, which stops what was ours at
/// the first mount it takes over, and confirms it.
#[tokio::test]
async fn a_start_after_a_kill_during_a_pad_move_stops_the_move_and_confirms() {
    let a = Scn::start("intent-kill-a").await;
    a.connect_sim_mount().await;
    press(&a).await;
    let rec = until_record(&a, "a pad press", Some("pad")).await.unwrap();
    let text = rec.to_string();
    a.discard();
    let b = Scn::start_with("intent-kill-b", |d| std::fs::write(d.join("motion-intent.json"), &text).unwrap()).await;
    let since = b.h.journal.head();
    b.connect_sim_mount().await;
    assert!(has(&b, "motion_intent_recovered", since), "the record was found and acted on");
    assert!(b.mount.entries().iter().any(|e| e == "stop"), "our stop was sent: {:?}", b.mount.entries());
    b.until_event(15.0, "mount_stop_confirmed", since).await;
    until_record(&b, "the record is dealt with", None).await;
    b.discard();
}

/// A simulated kill during a bounded move (a Go to): the record is reported and nothing is sent: what a restart does to a bounded move is the ADR
/// 0052 addendum's to decide.
#[tokio::test]
async fn a_start_after_a_kill_during_a_bounded_move_sends_nothing() {
    let rec = json!({ "kind": "goto", "bounded": true, "mount": null, "since_unix": 1 }).to_string();
    let s = Scn::start_with("intent-kill-bounded", |d| std::fs::write(d.join("motion-intent.json"), &rec).unwrap()).await;
    let since = s.h.journal.head();
    s.connect_sim_mount().await;
    assert!(has(&s, "motion_intent_bounded_found", since));
    s.until(15.0, "the person is told that the rate was not set", |st| st.notices.iter().any(|n| n.key.as_deref() == Some("notice.goto_interrupted_rate_not_set"))).await;
    assert!(!s.mount.entries().iter().any(|e| e == "stop"), "{:?}", s.mount.entries());
    until_record(&s, "dealt with", None).await;
    s.discard();
}

/// A record of ANOTHER mount is not ours to stop; and no record at all sends nothing (ADR 0030: not ours).
#[tokio::test]
async fn a_start_sends_nothing_for_another_mount_or_without_a_record() {
    let rec = json!({ "kind": "pad", "bounded": false, "mount": "some other mount", "since_unix": 1 }).to_string();
    let s = Scn::start_with("intent-other", |d| std::fs::write(d.join("motion-intent.json"), &rec).unwrap()).await;
    let since = s.h.journal.head();
    s.connect_sim_mount().await;
    assert!(has(&s, "motion_intent_other_mount", since));
    assert!(!s.mount.entries().iter().any(|e| e == "stop"), "{:?}", s.mount.entries());
    s.discard();
    let n = Scn::start("intent-none").await;
    n.connect_sim_mount().await;
    assert!(!n.mount.entries().iter().any(|e| e == "stop"), "{:?}", n.mount.entries());
    n.discard();
}

/// A write that cannot land (here: the record's path is a folder) does not hold the pad: the press goes through at once and the engine says
/// that it does not know (an event, once).
#[tokio::test]
async fn a_record_that_cannot_be_written_is_said_and_does_not_delay_the_press() {
    let s = Scn::start_with("intent-unwritable", |d| std::fs::create_dir_all(d.join("motion-intent.json")).unwrap()).await;
    s.connect_sim_mount().await;
    let since = s.h.journal.head();
    press(&s).await;
    s.until_event(15.0, "motion_intent_write_failed", since).await;
    assert_eq!(intent(&s).await["unknown"], true);
    s.ok(Command::MountStop).await;
    s.discard();
}
