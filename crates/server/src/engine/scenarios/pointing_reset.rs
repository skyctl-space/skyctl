//! A learned pointing offset belongs to the mount's own model (#612): a reconnection after the link was lost (a power cycle, a re-plug) forgets it,
//! and a first connection keeps it. No golden files: the assertions are the test.

use super::harness::*;
use super::super::*;

fn seed(s: &Scn) {
    let now = chrono::Utc::now().timestamp();
    let o = json!({ "dra_deg": 0.084, "ddec_deg": -0.02, "at": now, "n": 3 });
    let all = json!({ "Simulated mount": { "east": o, "west": o, "jump": null } });
    crate::config::set(s.storage.config_file(), "pointing_offsets", all).unwrap();
}

fn kept(s: &Scn) -> bool {
    crate::config::read(s.storage.config_file()).get("pointing_offsets").and_then(|v| v.get("Simulated mount")).is_some()
}

#[tokio::test]
async fn a_reconnection_after_the_link_was_lost_forgets_the_learned_offset_and_a_first_connection_keeps_it() {
    let s = Scn::start("pointing-reset").await;
    seed(&s);
    s.connect_sim_mount().await;
    s.until(10.0, "the mount", |st| st.mount.is_some()).await;
    assert!(kept(&s), "a first connection keeps what was learned (the app was restarted, the mount was not)");
    // the mount is powered off and on: reads stop answering, the engine lets go of it, the person (or the auto-reconnect) connects again
    let since = s.h.journal.head();
    s.switches.link_dead.store(true, std::sync::atomic::Ordering::SeqCst);
    s.until_event(30.0, "mount_link_lost", since).await;
    s.until(10.0, "the mount is gone", |st| st.mount.is_none()).await;
    assert!(kept(&s), "nothing is forgotten until the mount is back and its model is in question");
    s.switches.link_dead.store(false, std::sync::atomic::Ordering::SeqCst);
    s.connect_sim_mount().await;
    s.until(10.0, "the mount is back", |st| st.mount.is_some()).await;
    assert!(!kept(&s), "forgotten, in the settings file too");
    let ev = s.h.journal.since(since, 2000).events.into_iter().find(|e| e["event"] == "pointing_offset_cleared").expect("the journal says it");
    assert_eq!(ev["detail"]["why"], "mount_reconnected_after_link_loss");
    assert!(s.h.status.borrow().mount.as_ref().unwrap().pointing_offset.is_none());
    // and a later connection that follows no loss does not clear anything again
    seed(&s);
    s.ok(Command::DisconnectMount).await;
    s.connect_sim_mount().await;
    s.until(10.0, "the mount again", |st| st.mount.is_some()).await;
    assert!(kept(&s), "a connection the person asked for, with no loss before it, keeps the offset");
    s.discard();
}
