//! The camera under the Deep sky profile (first real night, 2026-12-22: left at the Sun's gain, offset and 8-bit output with nothing said).

use super::super::*;

fn start(dir: &std::path::Path) -> (Handle, std::thread::JoinHandle<()>) {
    std::fs::create_dir_all(dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()))
}

async fn until<F: Fn(&Status) -> bool>(h: &Handle, what: &str, f: F) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < 15.0 * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("{what}");
}

fn value(s: &Status, id: &str) -> Option<f64> {
    s.camera.as_ref()?.controls.iter().find(|c| c.id == id).map(|c| c.value)
}

fn unchecked(s: &Status) -> bool {
    s.camera.as_ref().is_some_and(|c| c.gain_unchecked)
}

async fn set(h: &Handle, id: &str, value: f64) {
    h.call(Command::SetControl { id: id.into(), value }).await.unwrap();
}

async fn profile(h: &Handle, id: &str) {
    h.call(Command::SetProfile { id: id.into() }).await.unwrap();
}

async fn open(h: &Handle) {
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    until(h, "the camera", |s| s.camera.is_some()).await;
}

#[tokio::test]
async fn deep_sky_switches_16_bit_on_points_at_a_gain_set_elsewhere_and_puts_8_bit_back_when_left() {
    let _turn = crate::engine::real_time_turn().await;
    let dir = std::env::temp_dir().join(format!("skyctl-deep-sky-camera-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (h, jh) = start(&dir);
    open(&h).await;
    profile(&h, "sun_ha").await;
    set(&h, "gain", 299.0).await;
    set(&h, "offset", 12.0).await;
    set(&h, "high_bit_depth", 0.0).await;
    until(&h, "the solar settings", |s| value(s, "high_bit_depth") == Some(0.0)).await;
    // the camera is opened after the profile is already Deep sky (the order of the real night)
    h.call(Command::CloseCamera).await.unwrap();
    profile(&h, "deep_sky").await;
    open(&h).await;
    until(&h, "16-bit on", |s| value(s, "high_bit_depth") == Some(1.0) && unchecked(s)).await;
    assert_eq!(value(&h.status.borrow(), "gain"), Some(299.0), "gain is pointed at, never changed");
    // setting the gain under Deep sky, even to the same value, is the person's check
    set(&h, "gain", 299.0).await;
    until(&h, "checked", |s| !unchecked(s)).await;
    // leaving Deep sky puts back the 8-bit the Sun was recorded with
    profile(&h, "sun_ha").await;
    until(&h, "8-bit again", |s| value(s, "high_bit_depth") == Some(0.0) && !unchecked(s)).await;
    // 8-bit chosen by hand under Deep sky stays
    profile(&h, "deep_sky").await;
    until(&h, "16-bit on again", |s| value(s, "high_bit_depth") == Some(1.0)).await;
    set(&h, "high_bit_depth", 0.0).await;
    h.call(Command::CloseCamera).await.unwrap();
    open(&h).await;
    until(&h, "the choice kept", |s| value(s, "high_bit_depth") == Some(0.0)).await;
    drop(h);
    jh.join().unwrap();
    let _ = std::fs::remove_dir_all(dir);
}
