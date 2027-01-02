//! What the status says about the tracking rate after a restart of the service (issues #368 and #585): what the mount said, what the app set, the
//! app's own record, or nothing at all, and never a rate that was neither.
use super::super::*;
use skyctl_core::{Axis, RadPerSec, SlewSpeed};
use std::sync::Mutex;

#[derive(Default)]
struct Script {
    /// What the mount answers to "at what rate do you track" (`None`: it cannot say).
    reports: Option<TrackingRate>,
    /// The mount was already tracking when the app found it.
    tracking: bool,
    /// What the app sent: rate commands, tracking switches, and what a driver that keeps the rate itself was told.
    rate_sets: Vec<TrackingRate>,
    tracking_sets: Vec<bool>,
    adopted: Option<TrackingRate>,
}

struct RateMount(Arc<Mutex<Script>>);

impl Mount for RateMount {
    fn info(&self) -> String { "Mock Rate Mount on /dev/null".into() }
    fn state(&mut self) -> skyctl_core::Result<MountState> {
        Ok(MountState { tracking: Some(self.0.lock().unwrap().tracking), slewing: Some(false), ..Default::default() })
    }
    fn tracking_rate(&mut self) -> skyctl_core::Result<Option<TrackingRate>> { Ok(self.0.lock().unwrap().reports) }
    fn adopt_tracking_rate(&mut self, rate: TrackingRate) { self.0.lock().unwrap().adopted = Some(rate); }
    fn set_tracking(&mut self, enabled: bool) -> skyctl_core::Result<()> {
        let mut s = self.0.lock().unwrap();
        s.tracking_sets.push(enabled);
        s.tracking = enabled;
        Ok(())
    }
    fn set_tracking_rate(&mut self, rate: TrackingRate) -> skyctl_core::Result<()> { self.0.lock().unwrap().rate_sets.push(rate); Ok(()) }
    fn guide(&mut self, _a1: RadPerSec, _a2: RadPerSec) -> skyctl_core::Result<()> { Ok(()) }
    fn pulse_guide(&mut self, _a1_ms: i32, _a2_ms: i32, _rate: RadPerSec) -> skyctl_core::Result<()> { Err(skyctl_core::Error::Unsupported("pulse_guide".into())) }
    fn slew(&mut self, _axis: Axis, _speed: SlewSpeed) -> skyctl_core::Result<()> { Ok(()) }
    fn slewing_speed_supported(&self, _speed: RadPerSec) -> bool { true }
    fn stop(&mut self) -> skyctl_core::Result<()> { Ok(()) }
}

async fn until<F: Fn(&Status) -> bool>(h: &Handle, secs: f64, what: &str, f: F) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{what}: not within {secs} s");
}

/// A new engine on a storage of its own (with `record` in its settings when given), connected to a mock mount that answers as `script` says.
async fn connected(name: &str, script: Script, record: Option<(TrackingRate, i64)>) -> (Handle, Arc<Mutex<Script>>, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("skyctl-rate-known-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cfg = dir.join("cfg.json");
    if let Some((rate, at)) = record {
        let _ = crate::config::set(&cfg, "mount_rates", json!({ "Mock Rate Mount": { "rate": rate, "at": at } }));
    }
    let storage = Arc::new(Storage::load(cfg, dir.join("data")));
    let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
    let script = Arc::new(Mutex::new(script));
    let driver = format!("rate-mock-{name}");
    crate::stopwatch::test_support::put(&driver, Box::new(RateMount(script.clone())));
    h.call(Command::ConnectMount { driver, device: None }).await.unwrap();
    until(&h, 10.0, "the mount", |s| s.mount.is_some()).await;
    (h, script, dir)
}

fn source(h: &Handle) -> String { h.status.borrow().mount.as_ref().unwrap().rate_source.to_string() }

/// ZWO and iOptron: the rate the mount answered is shown as read from it, and nothing is sent by connecting.
#[tokio::test]
async fn a_rate_the_mount_reports_is_shown_as_read_and_nothing_is_sent() {
    let (h, script, dir) = connected("read", Script { reports: Some(TrackingRate::Lunar), tracking: true, ..Default::default() }, None).await;
    assert_eq!(source(&h), "read");
    assert_eq!(h.status.borrow().mount.as_ref().unwrap().rate, TrackingRate::Lunar);
    let s = script.lock().unwrap();
    assert!(s.rate_sets.is_empty() && s.tracking_sets.is_empty(), "connecting writes nothing");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A mount that cannot report and was found tracking, with no record: the app does not know. It says so, does not guess a rate when tracking is
/// switched on again or when guiding starts, and a rate-only request sets the rate and only the rate (no tracking command: #585's earlier decision).
#[tokio::test]
async fn a_tracking_mount_that_cannot_say_its_rate_and_has_no_record_is_unknown() {
    let (h, script, dir) = connected("unknown", Script { tracking: true, ..Default::default() }, None).await;
    assert_eq!(source(&h), "unknown", "found tracking at a rate nobody knows");
    assert!(h.status.borrow().mount.as_ref().unwrap().rate_record_unix.is_none());
    // switching tracking on without saying a rate would send a guess
    let on = h.call(Command::MountTracking { enabled: Some(true), rate: None }).await;
    assert!(on.unwrap_err().contains("not known"), "refused with its reason");
    assert!(script.lock().unwrap().rate_sets.is_empty(), "nothing was sent");
    // the owner chooses: the rate is set, the source says so, and the mount that tracked is not told to start or stop tracking
    h.call(Command::MountTracking { enabled: None, rate: Some(TrackingRate::Lunar) }).await.unwrap();
    until(&h, 10.0, "the rate is set", |s| s.mount.as_ref().is_some_and(|m| m.rate_source == "set" && m.rate == TrackingRate::Lunar)).await;
    let s = script.lock().unwrap();
    assert_eq!(s.rate_sets, vec![TrackingRate::Lunar]);
    assert!(s.tracking_sets.is_empty(), "a rate-only request does not send a tracking command");
    drop(s);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A mount that cannot report but whose rate the app recorded: the record is shown as the app's own, the mount is not written to, and a driver that
/// holds the rate itself is told (not the mount) so that its retiming keeps the rate.
#[tokio::test]
async fn the_apps_record_is_shown_as_the_record_and_never_written_to_the_mount() {
    let at = chrono::Utc::now().timestamp() - 3600;
    let (h, script, dir) = connected("record", Script { tracking: true, ..Default::default() }, Some((TrackingRate::Lunar, at))).await;
    assert_eq!(source(&h), "record");
    let m = h.status.borrow().mount.clone().unwrap();
    assert_eq!((m.rate, m.rate_record_unix), (TrackingRate::Lunar, Some(at)));
    let s = script.lock().unwrap();
    assert_eq!(s.adopted, Some(TrackingRate::Lunar), "the driver is told");
    assert!(s.rate_sets.is_empty() && s.tracking_sets.is_empty(), "the mount is not written to");
    drop(s);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A mount found NOT tracking has nothing running at an unknown rate: the rate shown is the one the app will send when tracking is switched on.
#[tokio::test]
async fn a_mount_that_is_not_tracking_shows_the_rate_the_app_will_send() {
    let (h, script, dir) = connected("idle", Script::default(), None).await;
    assert_eq!(source(&h), "set");
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    let s = script.lock().unwrap();
    assert_eq!(s.tracking_sets, vec![true]);
    assert_eq!(s.rate_sets.len(), 1, "the rate is sent with the switch, as it always was");
    drop(s);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The Aim tab's advice on the rate ("Use Solar rate") for a mount that is not tracking (at home, say): the rate is stored and sent, no tracking command
/// is, and the next tracking switch uses it.
#[tokio::test]
async fn a_rate_only_request_on_an_idle_mount_sets_the_rate_and_starts_nothing() {
    let (h, script, dir) = connected("rate-only-idle", Script::default(), None).await;
    h.call(Command::MountTracking { enabled: None, rate: Some(TrackingRate::Solar) }).await.unwrap();
    until(&h, 10.0, "the rate", |s| s.mount.as_ref().is_some_and(|m| m.rate == TrackingRate::Solar && !m.tracking)).await;
    assert!(script.lock().unwrap().tracking_sets.is_empty() || script.lock().unwrap().tracking_sets == vec![false], "no tracking start");
    assert!(!script.lock().unwrap().tracking_sets.contains(&true));
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    assert_eq!(script.lock().unwrap().rate_sets.last(), Some(&TrackingRate::Solar), "the next tracking start uses the chosen rate");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Deep sky: the Star rate is shown and goes with the person's tracking switch; connecting sends nothing, a rate chosen afterwards stands, a mount
/// found tracking is left as it is, and the Sun profiles are not touched.
#[tokio::test]
async fn a_deep_sky_box_holds_the_star_rate_until_a_rate_is_chosen() {
    let (h, script, dir) = connected("deepsky", Script { reports: Some(TrackingRate::Solar), ..Default::default() }, None).await;
    let shown = |h: &Handle| h.status.borrow().mount.as_ref().unwrap().rate;
    assert_eq!(shown(&h), TrackingRate::Solar, "a Sun profile shows what the mount holds");
    h.call(Command::SetProfile { id: "deep_sky".into() }).await.unwrap();
    until(&h, 10.0, "the Star rate", |s| s.mount.as_ref().is_some_and(|m| m.rate == TrackingRate::Sidereal)).await;
    assert!(script.lock().unwrap().rate_sets.is_empty() && script.lock().unwrap().tracking_sets.is_empty(), "nothing is sent for the default");
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    assert_eq!(script.lock().unwrap().rate_sets, vec![TrackingRate::Sidereal]);
    // the person's choice stands, also after the switch goes off and on
    h.call(Command::MountTracking { enabled: None, rate: Some(TrackingRate::Lunar) }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(false), rate: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    assert_eq!(script.lock().unwrap().rate_sets.last(), Some(&TrackingRate::Lunar));
    until(&h, 10.0, "lunar", |s| s.mount.as_ref().is_some_and(|m| m.rate == TrackingRate::Lunar)).await;
    assert_eq!(shown(&h), TrackingRate::Lunar);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_deep_sky_box_leaves_a_mount_found_tracking_as_it_is() {
    let (h, script, dir) = connected("deepsky-tracking", Script { reports: Some(TrackingRate::Solar), tracking: true, ..Default::default() }, None).await;
    h.call(Command::SetProfile { id: "deep_sky".into() }).await.unwrap();
    until(&h, 10.0, "the profile", |s| s.profile == "deep_sky").await;
    assert_eq!(h.status.borrow().mount.as_ref().unwrap().rate, TrackingRate::Solar);
    let s = script.lock().unwrap();
    assert!(s.rate_sets.is_empty() && s.tracking_sets.is_empty());
    drop(s);
    let _ = std::fs::remove_dir_all(&dir);
}
