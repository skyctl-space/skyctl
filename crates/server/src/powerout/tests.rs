//! The owner thread against a fake sysfs: a folder per PWM channel, a boot file and a settings file.

use super::*;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

struct Bench {
    dir: PathBuf,
    recording: Arc<AtomicBool>,
    power: Power,
}

impl Bench {
    fn new() -> Bench {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("skyctl-powerout-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let ports: Vec<boxfile::Port> = (1..=4)
            .map(|n| {
                let path = dir.join(format!("dc{n}"));
                std::fs::create_dir_all(&path).unwrap();
                for f in ["period", "duty_cycle", "enable"] {
                    std::fs::write(path.join(f), "0\n").unwrap();
                }
                boxfile::Port { id: format!("dc{n}"), can_dim: n != 4, path, period_ns: 10_000_000 }
            })
            .collect();
        let recording = Arc::new(AtomicBool::new(false));
        let power = Self::start(&dir, ports, &recording);
        Bench { dir, recording, power }
    }

    fn start(dir: &Path, ports: Vec<boxfile::Port>, recording: &Arc<AtomicBool>) -> Power {
        let r = recording.clone();
        let outputs = SysfsPwm::new(ports.iter().map(|p| (p.path.clone(), p.period_ns)).collect());
        Power::start(ports, Box::new(outputs), dir.join("power.toml"), dir.join("skyctl.json"), move || {
            let mut s = Status::default();
            if r.load(Ordering::Relaxed) {
                s.capture.state = "sequence";
            }
            s
        })
    }

    fn file(&self, port: &str, name: &str) -> String {
        std::fs::read_to_string(self.dir.join(port).join(name)).unwrap().trim().to_string()
    }

    async fn on(&self, id: &str, on: bool, duty: Option<u8>) -> Result<PowerOutputsStatus, Refusal> {
        self.power.switch(id.into(), Switch { on: Some(on), duty, ..Default::default() }).await
    }

    async fn role(&self, id: &str, role: Role) -> Result<PowerOutputsStatus, Refusal> {
        self.power.configure(id.into(), Settings { role: Some(role), ..Default::default() }).await
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

#[tokio::test]
async fn a_mount_port_stays_on_while_recording_and_a_heater_does_not() {
    let b = Bench::new();
    b.role("dc1", Role::Mount).await.unwrap();
    b.role("dc3", Role::DewHeater).await.unwrap();
    b.on("dc1", true, None).await.unwrap();
    b.on("dc3", true, Some(40)).await.unwrap();
    assert_eq!(b.file("dc3", "duty_cycle"), "4000000");
    b.recording.store(true, Ordering::Relaxed);
    let e = b.on("dc1", false, None).await.unwrap_err();
    assert_eq!((e.status, e.key), (409, "error.power.locked_recording"));
    assert_eq!(b.file("dc1", "enable"), "1");
    // neither can the lock be taken off by saying the port is something else
    assert_eq!(b.role("dc1", Role::None).await.unwrap_err().status, 409);
    // switching on is always allowed, and a heater may always change
    b.on("dc1", true, None).await.unwrap();
    let v = b.on("dc3", false, None).await.unwrap();
    assert_eq!(v.ports[0].locked, Some(Lock::Recording));
    assert_eq!(v.ports[2].locked, None);
    assert_eq!(v.ports[2].level, 40, "the heater comes back at what it was");
    b.recording.store(false, Ordering::Relaxed);
    b.on("dc1", false, None).await.unwrap();
    assert_eq!(b.file("dc1", "enable"), "0");
}

#[tokio::test]
async fn only_a_heater_on_a_port_that_dims_is_turned_down() {
    let b = Bench::new();
    assert_eq!(b.on("dc1", true, Some(40)).await.unwrap_err().key, "error.power.duty_not_heater");
    b.role("dc4", Role::DewHeater).await.unwrap();
    assert_eq!(b.on("dc4", true, Some(40)).await.unwrap_err().key, "error.power.duty_not_heater");
    assert_eq!(b.on("dc1", true, Some(0)).await.unwrap_err().key, "error.power.duty_range");
    assert_eq!(b.on("dc9", true, None).await.unwrap_err().status, 404);
    // a heater turned down that becomes the camera's port gets all of the power
    b.role("dc2", Role::DewHeater).await.unwrap();
    b.on("dc2", true, Some(30)).await.unwrap();
    b.role("dc2", Role::Camera).await.unwrap();
    assert_eq!(b.file("dc2", "duty_cycle"), "10000000");
}

#[tokio::test]
async fn the_boot_state_goes_to_the_boxes_file_and_names_are_kept() {
    let b = Bench::new();
    let v = b.power.view(&Status::default()).unwrap();
    assert!(v.ports.iter().all(|p| !p.on && !p.boot_on), "all off at power-on by default");
    b.role("dc3", Role::DewHeater).await.unwrap();
    assert!(!b.dir.join("power.toml").exists(), "naming a use writes nothing to the box");
    let v = b.power.configure("dc3".into(), Settings { name: Some("  Dew heater\u{202E}, main ".into()), boot_on: Some(true), boot_duty: Some(35), ..Default::default() }).await.unwrap();
    assert_eq!(v.ports[2].name.as_deref(), Some("Dew heater, main"));
    assert_eq!(boot::read(&b.dir.join("power.toml")).unwrap()["dc3"], 35);
    // off keeps the heater's power for the next time
    let v = b.power.configure("dc3".into(), Settings { boot_on: Some(false), ..Default::default() }).await.unwrap();
    assert_eq!((v.ports[2].boot_on, v.ports[2].boot_duty), (false, 35));
    // the boot state does not switch anything now
    assert_eq!(b.file("dc3", "enable"), "0");
}

#[tokio::test]
async fn starting_again_leaves_the_ports_as_they_are() {
    let b = Bench::new();
    b.on("dc1", true, None).await.unwrap();
    let ports: Vec<boxfile::Port> = (1..=4).map(|n| boxfile::Port { id: format!("dc{n}"), can_dim: true, path: b.dir.join(format!("dc{n}")), period_ns: 10_000_000 }).collect();
    let again = Bench::start(&b.dir, ports, &b.recording);
    drop(b.power.clone());
    let v = again.view(&Status::default()).unwrap();
    assert!(v.ports[0].on && !v.ports[1].on);
    assert_eq!(b.file("dc1", "enable"), "1");
}

#[test]
fn every_way_the_telescope_works_locks_and_an_idle_one_does_not() {
    let idle = Status::default();
    assert_eq!(lock_of(&idle), None);
    let mut s = Status::default();
    s.guiding.state = "guiding";
    assert_eq!(lock_of(&s), Some(Lock::Guiding));
    let mut s = Status::default();
    s.polar = Some(serde_json::json!({ "state": "turning" }));
    assert_eq!(lock_of(&s), Some(Lock::Slewing));
    let mut s = Status::default();
    s.capture.paused = true;
    assert_eq!(lock_of(&s), Some(Lock::Recording));
    assert!(Power::default().view(&idle).is_none());
}

#[tokio::test]
async fn a_port_the_user_may_not_write_is_refused_with_its_own_message_and_stays_off() {
    use std::os::unix::fs::PermissionsExt;
    let b = Bench::new();
    let period = b.dir.join("dc1").join("period");
    std::fs::set_permissions(&period, std::fs::Permissions::from_mode(0o444)).unwrap();
    if std::fs::OpenOptions::new().write(true).open(&period).is_ok() {
        return; // root ignores the mode
    }
    let e = b.on("dc1", true, None).await.unwrap_err();
    assert_eq!((e.status, e.key), (502, "error.power.denied"));
    assert!(e.params.iter().any(|(k, v)| *k == "number" && v == "1"));
    assert_eq!(b.file("dc1", "enable"), "0");
    // the chip reads the real state: still off
    assert!(!b.power.view(&Status::default()).unwrap().ports[0].on);
    // the other ports are not touched by it
    b.on("dc2", true, None).await.unwrap();
    assert_eq!(b.file("dc2", "enable"), "1");
}

#[tokio::test]
async fn switching_a_port_also_keeps_its_state_for_the_next_power_on() {
    let b = Bench::new();
    let boot_file = b.dir.join("power.toml");
    b.role("dc3", Role::DewHeater).await.unwrap();
    let v = b.on("dc1", true, None).await.unwrap();
    assert_eq!(b.file("dc1", "enable"), "1");
    assert_eq!(boot::read(&boot_file).unwrap()["dc1"], 100);
    assert!(v.ports[0].boot_on);
    // a heater keeps its level, and a change of level alone is kept too
    b.on("dc3", true, Some(40)).await.unwrap();
    assert_eq!(boot::read(&boot_file).unwrap()["dc3"], 40);
    b.on("dc3", true, Some(65)).await.unwrap();
    assert_eq!(boot::read(&boot_file).unwrap()["dc3"], 65);
    // off is kept as off, and the level it had comes back with the next on
    let v = b.on("dc3", false, None).await.unwrap();
    assert_eq!(boot::read(&boot_file).unwrap()["dc3"], 0);
    assert_eq!((v.ports[2].boot_on, v.ports[2].level), (false, 65));
    b.on("dc1", false, None).await.unwrap();
    assert_eq!(boot::read(&boot_file).unwrap()["dc1"], 0);
    // a computer that restarts reads the file: what was left on comes back on
    b.on("dc2", true, None).await.unwrap();
    assert_eq!(boot::read(&boot_file).unwrap()["dc2"], 100);
}

#[tokio::test]
async fn a_port_that_does_not_switch_saves_nothing_and_a_file_that_cannot_be_written_says_so() {
    use std::os::unix::fs::PermissionsExt;
    let b = Bench::new();
    let period = b.dir.join("dc1").join("period");
    std::fs::set_permissions(&period, std::fs::Permissions::from_mode(0o444)).unwrap();
    if std::fs::OpenOptions::new().write(true).open(&period).is_ok() {
        return; // root ignores the mode
    }
    assert_eq!(b.on("dc1", true, None).await.unwrap_err().key, "error.power.denied");
    assert!(!b.dir.join("power.toml").exists(), "nothing saved when the port did not switch");
    // the port switches but the power-on file is a folder: the person is told it will not come back
    std::fs::create_dir(b.dir.join("power.toml")).unwrap();
    let e = b.on("dc2", true, None).await.unwrap_err();
    assert_eq!((e.status, e.key), (500, "error.power.state_not_saved"));
    assert_eq!(b.file("dc2", "enable"), "1");
}

#[tokio::test]
async fn the_ports_switched_off_before_a_shut_down_come_back_as_they_were_left() {
    let b = Bench::new();
    b.on("dc1", true, None).await.unwrap();
    b.power.switch("dc1".into(), Switch { on: Some(false), duty: None, keep_boot: true }).await.unwrap();
    assert_eq!(b.file("dc1", "enable"), "0");
    assert_eq!(boot::read(&b.dir.join("power.toml")).unwrap()["dc1"], 100);
}
