//! A mount that does not come back is visible (2026-12-25: a Bluetooth AM3 stayed away for minutes after a restart and only `debug`
//! lines, which the service does not keep, said why): the first failed automatic attempt is an event and a warning, the later ones are
//! counted (`reconnect_log.rs` holds the rate limit), and the reconnection says how many failed before it.

use super::harness::*;
use super::super::*;

#[tokio::test]
async fn failed_automatic_reconnects_are_an_event_and_the_reconnection_counts_them() {
    let s = Scn::start("reconnect-visible").await;
    s.connect_sim_mount().await;
    s.until(10.0, "the mount", |st| st.mount.is_some()).await;
    let since = s.h.journal.head();
    s.switches.link_dead.store(true, std::sync::atomic::Ordering::SeqCst);
    s.until(30.0, "the mount is gone", |st| st.mount.is_none()).await;
    // nothing is offered again yet: the automatic attempts fail, and the first failure is told
    let seq = s.until_event(30.0, "mount_reconnect_failed", since).await;
    let failed = s.h.journal.since(seq - 1, 10).events.into_iter().find(|e| e["event"] == "mount_reconnect_failed").unwrap();
    assert_eq!(failed["detail"]["failures"], 1);
    assert_eq!(failed["detail"]["new_failures"], 1);
    assert!(failed["detail"]["reasons"][0]["error"].as_str().is_some_and(|e| !e.is_empty()), "the reason is kept: {failed}");
    s.switches.link_dead.store(false, std::sync::atomic::Ordering::SeqCst);
    s.offer_sim_mount_again();
    let seq = s.until_event(60.0, "mount_reconnected", seq).await;
    let back = s.h.journal.since(seq - 1, 10).events.into_iter().find(|e| e["event"] == "mount_reconnected").unwrap();
    assert!(back["detail"]["failed_attempts"].as_u64().is_some_and(|n| n >= 1), "the reconnection counts the failures before it: {back}");
    let failures = s.h.journal.since(since, 2000).events.iter().filter(|e| e["event"] == "mount_reconnect_failed").count();
    assert_eq!(failures, 1, "within five minutes one line, however many attempts failed");
    s.discard();
}
