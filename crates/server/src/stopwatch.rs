//! Confirming the stops WE send (ADR 0030, docs/reference/ioptron-hae69c-stop-behaviour.md).
//!
//! Observed: an iOptron HAE69C answers `:qR#`/`:qD#` in about 310 ms and `:ST1#`/`:ST0#` in 320 to 620 ms, and a pulse cut short with a stop
//! moved the picture about four times too far, so the mount does not always obey a stop. The owner also reports (with ASIAIR, not with this
//! app) slews that do not stop. HYPOTHESIS, not proven: the firmware drops a command that arrives while it is busy with another one.
//!
//! So, after a stop of ours, the engine reads the mount's slewing flag and, if the mount still slews, sends `:Q#` again, at most
//! `MAX_RETRIES` times, `MIN_GAP` apart. Two rules that nobody should remove to "simplify":
//!
//! * The WINDOW: this only runs for `WINDOW` after a stop we sent. The mount may be driven by a hand controller, ASIAIR or the iOptron app
//!   as well; a stop sent to a motion we did not start would fight the person who started it.
//! * NOT OURS: a mount that slews with nothing of ours active (no Go to, flip, pulse, calibration, slew pad) gets nothing sent, only a
//!   `mount_moving_not_ours` event at most once a minute (no notice, nothing on the screen).
//!
//! This is a pure state machine so that it can be tested without a mount or a clock.

use std::time::{Duration, Instant};

/// How long after our own stop the mount is watched.
pub const WINDOW: Duration = Duration::from_secs(5);
/// The mount needs 300 to 600 ms for a command: a second stop sooner than this could be dropped like the first.
pub const MIN_GAP: Duration = Duration::from_millis(700);
/// Stops sent again after the first.
pub const MAX_RETRIES: u32 = 3;
/// `mount_moving_not_ours` is logged at most this often.
const NOT_OURS_EVERY: Duration = Duration::from_secs(60);

#[derive(Debug, PartialEq)]
pub enum Verdict {
    Nothing,
    /// The mount reports stopped; `latency_ms` counts from the moment our stop was sent.
    Confirmed { latency_ms: u64, retries: u32 },
    /// Send `:Q#` again (`attempt` is 1 to `MAX_RETRIES`).
    Retry { attempt: u32, since_ms: u64 },
    /// The stop never took: tell the person to stop it by hand.
    Unconfirmed { retries: u32, since_ms: u64 },
    /// The mount moves and nothing of ours is active: log it, send nothing.
    NotOurs,
}

struct Armed {
    sent: Instant,
    last_send: Instant,
    retries: u32,
}

#[derive(Default)]
pub struct StopWatch {
    armed: Option<Armed>,
    last_not_ours: Option<Instant>,
}

impl StopWatch {
    /// A stop of ours was sent at `sent` (the time before its commands) and finished at `done`.
    pub fn arm(&mut self, sent: Instant, done: Instant) {
        self.armed = Some(Armed { sent, last_send: done, retries: 0 });
    }

    /// We start moving the mount again (or a Go to): there is nothing to confirm any more.
    pub fn disarm(&mut self) {
        self.armed = None;
    }

    pub fn is_armed(&self) -> bool {
        self.armed.is_some()
    }

    /// Looks at one reading of the mount's slewing flag. `ours_active`: a Go to, flip, pulse, calibration or slew pad move of ours is going on.
    pub fn observe(&mut self, now: Instant, slewing: Option<bool>, ours_active: bool) -> Verdict {
        if let Some(a) = &mut self.armed {
            let since = now.duration_since(a.sent);
            let since_ms = since.as_millis() as u64;
            match slewing {
                Some(false) => {
                    let v = Verdict::Confirmed { latency_ms: since_ms, retries: a.retries };
                    self.armed = None;
                    return v;
                }
                None => {
                    // the driver cannot say: nothing to confirm, nothing to resend
                    if since >= WINDOW {
                        self.armed = None;
                    }
                    return Verdict::Nothing;
                }
                Some(true) => {
                    let waited = now.duration_since(a.last_send) >= MIN_GAP;
                    if since >= WINDOW || (a.retries >= MAX_RETRIES && waited) {
                        let v = Verdict::Unconfirmed { retries: a.retries, since_ms };
                        self.armed = None;
                        return v;
                    }
                    if a.retries < MAX_RETRIES && waited {
                        a.retries += 1;
                        a.last_send = now;
                        return Verdict::Retry { attempt: a.retries, since_ms };
                    }
                    return Verdict::Nothing;
                }
            }
        }
        if slewing == Some(true) && !ours_active && self.last_not_ours.is_none_or(|t| now.duration_since(t) >= NOT_OURS_EVERY) {
            self.last_not_ours = Some(now);
            return Verdict::NotOurs;
        }
        Verdict::Nothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(t0: Instant, n: u64) -> Instant { t0 + Duration::from_millis(n) }

    #[test]
    fn a_stop_that_took_is_confirmed_with_its_latency_and_sends_nothing() {
        let t0 = Instant::now();
        let mut w = StopWatch::default();
        w.arm(t0, ms(t0, 100));
        assert_eq!(w.observe(ms(t0, 800), Some(false), false), Verdict::Confirmed { latency_ms: 800, retries: 0 });
        assert!(!w.is_armed());
    }

    #[test]
    fn a_stop_that_was_dropped_is_sent_again_no_sooner_than_the_gap_and_then_confirmed() {
        let t0 = Instant::now();
        let mut w = StopWatch::default();
        w.arm(t0, ms(t0, 100));
        assert_eq!(w.observe(ms(t0, 500), Some(true), false), Verdict::Nothing, "too soon after the stop");
        assert_eq!(w.observe(ms(t0, 900), Some(true), false), Verdict::Retry { attempt: 1, since_ms: 900 });
        assert_eq!(w.observe(ms(t0, 1200), Some(true), false), Verdict::Nothing, "the gap counts from the last stop sent");
        assert_eq!(w.observe(ms(t0, 1700), Some(false), false), Verdict::Confirmed { latency_ms: 1700, retries: 1 });
    }

    #[test]
    fn a_stop_that_never_takes_is_tried_three_more_times_then_reported_once() {
        let t0 = Instant::now();
        let mut w = StopWatch::default();
        w.arm(t0, t0);
        let mut sent = 0;
        let mut verdict = Verdict::Nothing;
        for step in 1..=60 {
            match w.observe(ms(t0, step * 100), Some(true), false) {
                Verdict::Retry { .. } => sent += 1,
                Verdict::Nothing => {}
                v => { verdict = v; break; }
            }
        }
        assert_eq!(sent, 3);
        assert!(matches!(verdict, Verdict::Unconfirmed { retries: 3, .. }), "{verdict:?}");
        assert_eq!(w.observe(ms(t0, 9000), Some(true), true), Verdict::Nothing, "nothing more after giving up");
    }

    #[test]
    fn the_window_ends_the_watch_even_when_the_mount_is_polled_late() {
        let t0 = Instant::now();
        let mut w = StopWatch::default();
        w.arm(t0, t0);
        assert!(matches!(w.observe(ms(t0, 6000), Some(true), false), Verdict::Unconfirmed { retries: 0, .. }));
    }

    #[test]
    fn a_mount_that_moves_with_nothing_of_ours_active_gets_nothing_and_is_logged_once_a_minute() {
        let t0 = Instant::now();
        let mut w = StopWatch::default();
        assert_eq!(w.observe(t0, Some(true), false), Verdict::NotOurs);
        assert_eq!(w.observe(ms(t0, 2000), Some(true), false), Verdict::Nothing);
        assert_eq!(w.observe(ms(t0, 59_000), Some(true), false), Verdict::Nothing);
        assert_eq!(w.observe(ms(t0, 61_000), Some(true), false), Verdict::NotOurs);
        assert_eq!(w.observe(ms(t0, 200_000), Some(true), true), Verdict::Nothing, "our own motion is not reported");
        assert_eq!(w.observe(ms(t0, 200_000), Some(false), false), Verdict::Nothing);
        assert_eq!(w.observe(ms(t0, 200_000), None, false), Verdict::Nothing);
    }

    #[test]
    fn moving_again_ourselves_cancels_the_watch() {
        let t0 = Instant::now();
        let mut w = StopWatch::default();
        w.arm(t0, t0);
        w.disarm();
        assert_eq!(w.observe(ms(t0, 1000), Some(true), true), Verdict::Nothing);
    }
}

/// A mock mount that can be given to the engine under a driver name, for the tests of this file (the engine takes it in `connect_mount`).
#[cfg(test)]
pub mod test_support {
    use skyctl_core::{Axis, Mount, MountState, RadPerSec, Result, SlewSpeed, TrackingRate};
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    /// What the mock mount does and what it was told.
    #[derive(Default)]
    pub struct Script {
        pub slewing: bool,
        /// Stops (of any kind) the mount answers but does not obey; `u32::MAX` never obeys.
        pub ignore: u32,
        pub stops: u32,
        pub stop_agains: u32,
        /// The rate the mount says it holds (`None`: it cannot say).
        pub rate: Option<TrackingRate>,
        /// The speed each axis was last given (0 after a zero-speed command that was accepted), and the calls of non-zero speed.
        pub axis_speed: [f64; 2],
        pub slews: u32,
        /// The mock refuses every zero-speed slew command with an error.
        pub fail_zero: bool,
        /// The mount refuses every move (a non-zero slew) with an error.
        pub fail_slew: bool,
        /// The mock can search home (off by default: the status says `can_search_home`, and goldens pin it).
        pub can_search_home: bool,
        /// The mock refuses every full stop (`stop`) with an error, and does not obey it.
        pub fail_stop: bool,
        /// The mock can sync (off by default, the status says `can_sync` and goldens pin it), and every call that reaches it is logged with its time.
        pub can_sync: bool,
        pub calls: Vec<(&'static str, Instant)>,
    }

    pub struct Stubborn(pub Arc<Mutex<Script>>);

    impl Stubborn {
        fn obey(&mut self) {
            let mut s = self.0.lock().unwrap();
            if s.ignore > 0 {
                if s.ignore != u32::MAX { s.ignore -= 1; }
            } else {
                s.slewing = false;
            }
        }
    }

    impl Stubborn {
        fn log(&self, what: &'static str) { self.0.lock().unwrap().calls.push((what, Instant::now())); }
    }

    impl Mount for Stubborn {
        fn info(&self) -> String { "Mock HAE69C".into() }
        fn can_sync(&self) -> bool { self.0.lock().unwrap().can_sync }
        fn sync_equatorial(&mut self, _ra_hours: f64, _dec_deg: f64) -> Result<()> { self.log("sync_equatorial"); Ok(()) }
        fn equatorial(&mut self) -> Result<Option<(f64, f64)>> { self.log("equatorial"); Ok(None) }
        fn set_site_time(&mut self, _st: &skyctl_core::SiteTime) -> Result<()> { self.log("set_site_time"); Ok(()) }
        fn pulse_watch(&mut self, _now: Instant) -> Vec<skyctl_core::MountNote> { self.log("pulse_watch"); Vec::new() }
        fn state(&mut self) -> Result<MountState> {
            self.log("state");
            Ok(MountState { tracking: Some(true), slewing: Some(self.0.lock().unwrap().slewing), ..Default::default() })
        }
        fn set_tracking(&mut self, _enabled: bool) -> Result<()> { Ok(()) }
        fn set_tracking_rate(&mut self, _rate: TrackingRate) -> Result<()> { Ok(()) }
        fn tracking_rate(&mut self) -> Result<Option<TrackingRate>> { Ok(self.0.lock().unwrap().rate) }
        fn guide(&mut self, _a1: RadPerSec, _a2: RadPerSec) -> Result<()> { Ok(()) }
        fn pulse_guide(&mut self, _a1_ms: i32, _a2_ms: i32, _rate: RadPerSec) -> Result<()> { Err(skyctl_core::Error::Unsupported("pulse_guide".into())) }
        fn slew(&mut self, axis: Axis, speed: SlewSpeed) -> Result<()> {
            let no = if axis == Axis::Primary { 0 } else { 1 };
            if speed.is_zero() {
                if self.0.lock().unwrap().fail_zero {
                    self.0.lock().unwrap().stops += 1;
                    return Err(skyctl_core::Error::Mount("the mount did not answer".into()));
                }
                self.0.lock().unwrap().axis_speed[no] = 0.0;
                self.0.lock().unwrap().stops += 1;
                self.obey();
            } else {
                if self.0.lock().unwrap().fail_slew { return Err(skyctl_core::Error::Mount("the mount refused".into())); }
                let mut s = self.0.lock().unwrap();
                s.slewing = true;
                s.slews += 1;
                s.axis_speed[no] = 1.0;
            }
            Ok(())
        }
        fn slewing_speed_supported(&self, _speed: RadPerSec) -> bool { true }
        fn can_search_home(&self) -> bool { self.0.lock().unwrap().can_search_home }
        fn search_home(&mut self) -> Result<()> { Ok(()) }
        fn stop(&mut self) -> Result<()> {
            self.0.lock().unwrap().stops += 1;
            if self.0.lock().unwrap().fail_stop { return Err(skyctl_core::Error::Mount("the mount did not answer".into())); }
            self.obey();
            Ok(())
        }
        fn stop_again(&mut self) -> Result<String> {
            self.0.lock().unwrap().stop_agains += 1;
            self.obey();
            Ok("1".into())
        }
    }

    static MOUNTS: Mutex<Option<HashMap<String, Box<dyn Mount>>>> = Mutex::new(None);

    pub fn put(name: &str, m: Box<dyn Mount>) {
        MOUNTS.lock().unwrap().get_or_insert_with(HashMap::new).insert(name.into(), m);
    }

    pub fn take(name: &str) -> Option<Box<dyn Mount>> {
        MOUNTS.lock().unwrap().as_mut().and_then(|m| m.remove(name))
    }

    pub fn is_put(name: &str) -> bool {
        MOUNTS.lock().unwrap().as_ref().is_some_and(|m| m.contains_key(name))
    }

    /// Mock mounts that take `Duration` to open (a Bluetooth pairing): `ConnectMount` opens them on its own thread.
    static SLOW: Mutex<Option<HashMap<String, (Box<dyn Mount>, std::time::Duration)>>> = Mutex::new(None);

    pub fn put_slow(name: &str, m: Box<dyn Mount>, delay: std::time::Duration) {
        SLOW.lock().unwrap().get_or_insert_with(HashMap::new).insert(name.into(), (m, delay));
    }

    pub fn slow_waiting(name: &str) -> bool {
        SLOW.lock().unwrap().as_ref().is_some_and(|m| m.contains_key(name))
    }

    pub fn take_slow(name: &str) -> Option<(Box<dyn Mount>, std::time::Duration)> {
        SLOW.lock().unwrap().as_mut().and_then(|m| m.remove(name))
    }
}

/// The stop watch through the real engine: a mock mount that drops a stop, one that never obeys, one that moves by itself.
#[cfg(test)]
mod engine_tests {
    use super::test_support::*;
    use crate::engine::{spawn, Command, Handle};
    use crate::storage::Storage;
    use skyctl_core::Axis;
    use serde_json::Value;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    fn engine(name: &str) -> (Handle, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("skyctl-stopwatch-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(crate::preview::Demand::default()));
        (h, dir)
    }

    fn events(dir: &std::path::Path, name: &str) -> Vec<Value> {
        fn walk(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() { walk(&p, out) } else if p.file_name().is_some_and(|n| n == "events.jsonl") { out.push(p) }
            }
        }
        let mut out = Vec::new();
        let mut files = Vec::new();
        walk(dir, &mut files);
        for f in files {
            for l in std::fs::read_to_string(f).unwrap_or_default().lines() {
                if let Ok(v) = serde_json::from_str::<Value>(l) {
                    if v["event"] == name { out.push(v) }
                }
            }
        }
        out
    }

    async fn wait_for<F: Fn() -> bool>(secs: u64, what: &str, f: F) {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(secs) {
            if f() { return; }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("{what}: not within {secs} s");
    }

    async fn connect(h: &Handle, name: &str, script: Script) -> Arc<Mutex<Script>> {
        let s = Arc::new(Mutex::new(script));
        let driver = format!("test-mount-{name}");
        put(&driver, Box::new(Stubborn(s.clone())));
        h.call(Command::ConnectMount { driver, device: None }).await.unwrap();
        s
    }

    /// A mount that takes seconds to open (a Bluetooth pairing held the engine 8 to 12 s three times on 2026-12-23) is opened on a thread of its own:
    /// the engine answers other commands meanwhile, a second Connect is refused, and the Connect's own answer comes once the mount is adopted.
    #[tokio::test]
    async fn a_slow_mount_connection_does_not_hold_the_engine() {
        let (h, dir) = engine("slow-connect");
        let s = Arc::new(Mutex::new(Script::default()));
        put_slow("test-mount-slow", Box::new(Stubborn(s.clone())), Duration::from_secs(4));
        let h2 = h.clone();
        let connecting = tokio::spawn(async move { h2.call(Command::ConnectMount { driver: "test-mount-slow".into(), device: None }).await });
        // the engine has taken the request (a second one is refused while it opens), and it keeps turning meanwhile
        wait_for(10, "the engine takes the Connect", || !slow_waiting("test-mount-slow")).await;
        let err = h.call(Command::ConnectMount { driver: "test-mount-other".into(), device: None }).await.unwrap_err();
        assert!(err.contains("already being opened"), "a second Connect is refused while the first is being opened: {err}");
        for _ in 0..10 {
            h.call(Command::DebugState).await.unwrap();
            assert!(!connecting.is_finished(), "the engine answered while the mount was still being opened");
        }
        assert!(h.status.borrow().mount.is_none(), "no mount is shown before it is open");
        connecting.await.unwrap().unwrap();
        assert!(h.status.borrow().mount.is_some(), "the Connect answers once the mount is adopted");
        assert!(h.status_now().engine_stalled_s.is_none());
        assert!(events(&dir, "engine_stalled").is_empty(), "the engine never stalled");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Disconnect while a mount is still being opened gives the connection up: the Connect is answered with an error and no mount appears.
    #[tokio::test]
    async fn disconnect_gives_up_a_connection_being_opened() {
        let (h, dir) = engine("slow-connect-cancel");
        let s = Arc::new(Mutex::new(Script::default()));
        put_slow("test-mount-slow-cancel", Box::new(Stubborn(s.clone())), Duration::from_secs(2));
        let h2 = h.clone();
        let connecting = tokio::spawn(async move { h2.call(Command::ConnectMount { driver: "test-mount-slow-cancel".into(), device: None }).await });
        wait_for(10, "the engine takes the Connect", || !slow_waiting("test-mount-slow-cancel")).await;
        h.call(Command::DisconnectMount).await.unwrap();
        let err = connecting.await.unwrap().unwrap_err();
        assert!(err.contains("given up"), "{err}");
        // the opening thread ends with nobody waiting: its mount is dropped (closed), never adopted
        wait_for(20, "the given-up mount is dropped", || Arc::strong_count(&s) == 1).await;
        h.call(Command::DebugState).await.unwrap();
        assert!(h.status.borrow().mount.is_none(), "the given-up mount is never adopted");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn a_connected_mount_shows_the_rate_it_holds_not_the_default() {
        let (h, dir) = engine("rate");
        connect(&h, "rate", Script { rate: Some(skyctl_core::TrackingRate::Lunar), ..Default::default() }).await;
        wait_for(10, "the mount shows the lunar rate", || h.status.borrow().mount.as_ref().is_some_and(|m| m.rate == skyctl_core::TrackingRate::Lunar)).await;
        // a mount that cannot say keeps what the engine last knew (it is no longer reset to solar by a reconnect)
        connect(&h, "rate2", Script::default()).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(h.status.borrow().mount.as_ref().unwrap().rate, skyctl_core::TrackingRate::Lunar);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn a_release_the_mount_ignores_is_sent_again_and_logged_with_its_latency() {
        let (h, dir) = engine("retry");
        let m = connect(&h, "retry", Script::default()).await;
        h.call(Command::MountSlew { axis: Axis::Primary, speed: 8.0, lease_ms: None, renew: false }).await.unwrap();
        assert!(m.lock().unwrap().slewing);
        m.lock().unwrap().ignore = 1; // the first stop is answered and not obeyed
        h.call(Command::MountSlew { axis: Axis::Primary, speed: 0.0, lease_ms: None, renew: false }).await.unwrap();
        wait_for(15, "the stop is confirmed", || !events(&dir, "mount_stop_confirmed").is_empty()).await;
        let retries = events(&dir, "mount_stop_retry");
        assert_eq!(retries.len(), 1, "{retries:?}");
        assert_eq!(retries[0]["detail"]["attempt"], 1);
        assert!(retries[0]["detail"]["since_stop_ms"].as_u64().unwrap() >= 700);
        assert_eq!(retries[0]["detail"]["reply"], "1");
        let c = &events(&dir, "mount_stop_confirmed")[0];
        assert_eq!(c["detail"]["retries"], 1);
        assert!(c["detail"]["latency_ms"].as_u64().unwrap() >= 700);
        assert!(events(&dir, "mount_stop_unconfirmed").is_empty());
        assert_eq!(m.lock().unwrap().stop_agains, 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn a_stop_that_never_takes_is_tried_three_more_times_and_raises_a_notice() {
        let (h, dir) = engine("never");
        let m = connect(&h, "never", Script { slewing: true, ignore: u32::MAX, ..Default::default() }).await;
        h.call(Command::MountStop).await.unwrap();
        wait_for(15, "the stop is given up", || !events(&dir, "mount_stop_unconfirmed").is_empty()).await;
        assert_eq!(events(&dir, "mount_stop_retry").len(), 3);
        assert_eq!(m.lock().unwrap().stop_agains, 3);
        assert!(events(&dir, "mount_stop_confirmed").is_empty());
        let notices: Vec<String> = h.status.borrow().notices.iter().map(|n| n.text.clone()).collect();
        assert!(notices.iter().any(|t| t.contains("Stop it by hand")), "{notices:?}");
        // given up: nothing more is sent to this mount (it is not ours to chase)
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert_eq!(m.lock().unwrap().stop_agains, 3);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn a_mount_that_moves_with_no_command_of_ours_is_left_alone_and_logged_once() {
        let (h, dir) = engine("notours");
        let m = connect(&h, "notours", Script { slewing: true, ..Default::default() }).await;
        wait_for(15, "the move is noticed", || !events(&dir, "mount_moving_not_ours").is_empty()).await;
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert_eq!(events(&dir, "mount_moving_not_ours").len(), 1, "at most once a minute");
        {
            let s = m.lock().unwrap();
            assert_eq!((s.stops, s.stop_agains), (0, 0), "nothing is sent to a mount we are not moving");
            assert!(s.slewing);
        }
        assert!(h.status.borrow().notices.is_empty(), "nothing intrusive");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn releasing_one_axis_while_the_other_still_moves_resends_nothing() {
        let (h, dir) = engine("twoaxes");
        let m = connect(&h, "twoaxes", Script::default()).await;
        h.call(Command::MountSlew { axis: Axis::Primary, speed: 8.0, lease_ms: None, renew: false }).await.unwrap();
        h.call(Command::MountSlew { axis: Axis::Secondary, speed: 8.0, lease_ms: None, renew: false }).await.unwrap();
        m.lock().unwrap().ignore = u32::MAX;
        h.call(Command::MountSlew { axis: Axis::Primary, speed: 0.0, lease_ms: None, renew: false }).await.unwrap();
        tokio::time::sleep(Duration::from_secs(4)).await;
        assert_eq!(m.lock().unwrap().stop_agains, 0, "a resent :Q# would stop the axis that is still moving");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn a_stop_the_simulated_mount_obeys_is_confirmed_at_once() {
        let (h, dir) = engine("sim");
        h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
        h.call(Command::MountStop).await.unwrap();
        wait_for(15, "the stop is confirmed", || !events(&dir, "mount_stop_confirmed").is_empty()).await;
        assert_eq!(events(&dir, "mount_stop_confirmed")[0]["detail"]["retries"], 0);
        assert!(events(&dir, "mount_stop_retry").is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
