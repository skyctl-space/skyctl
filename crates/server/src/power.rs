//! What the computer runs on, and what to do when that goes wrong (issue #206, and the keep-awake lock of #201).
//!
//! Read, without needing anything installed, from what Linux publishes:
//! * **A Raspberry Pi's under-voltage**: the kernel's `rpi_volt` sensor (`/sys/class/hwmon/*/in0_lcrit_alarm`, world-readable) and `vcgencmd get_throttled`
//!   (bit 0 under-voltage now, 1 frequency capped, 2 throttled, 3 soft temperature limit; bits 16 to 19 the same "has happened since boot").
//! * **A Pi 5's input voltage**: `vcgencmd pmic_read_adc`, the `EXT5V_V` line (5.23 V on the machine this was written on).
//! * **A battery** (a laptop, some UPS boards): `/sys/class/power_supply/BAT*` and the mains adapter's `online`.
//! * **Whether the machine can sleep and has a lid**: logind's `CanSuspend` (a Pi answers `na`) and `/proc/acpi/button/lid`.
//!
//! The readings are taken by a small thread every two seconds (`vcgencmd` every ten: it is a process) so that the engine thread, which handles every
//! camera frame, only copies a snapshot. Fields a machine does not have are absent: the screen shows only what exists. Not here: a camera's voltage (no
//! camera SDK reports one: ZWO's controls are temperature and cooler power, Player One's cooler and heater power).
//!
//! The decisions are pure functions, tested on their own: when a falling battery means "stop now", and whether the computer should be kept awake.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What the person chose, kept in the settings file (`power`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PowerSettings {
    /// When to keep the computer awake: `recording` (while a recording, tracking, guiding or the stacker is busy), `always` (while SkyCtl runs), `never`.
    pub keep_awake: String,
    /// Stop recordings cleanly and flush them when the battery is nearly empty (only where there is a battery, and only while it discharges).
    pub low_battery_stop: bool,
    /// The percentage at which that happens.
    pub low_battery_percent: f64,
    /// Also power the computer off after the stop (off by default).
    pub low_battery_poweroff: bool,
    /// Stop and flush a recording after this many seconds of continuous under-voltage (0: never; a stop does not make a brown-out safer, so it is off by default).
    pub undervoltage_stop_s: f64,
}

impl Default for PowerSettings {
    fn default() -> Self {
        PowerSettings { keep_awake: "recording".into(), low_battery_stop: true, low_battery_percent: 5.0, low_battery_poweroff: false, undervoltage_stop_s: 0.0 }
    }
}

impl PowerSettings {
    pub fn validate(&self) -> Result<(), String> {
        if !matches!(self.keep_awake.as_str(), "recording" | "always" | "never") {
            return Err("keep_awake is recording, always or never".into());
        }
        if !(1.0..=50.0).contains(&self.low_battery_percent) {
            return Err("the low battery percentage is between 1 and 50".into());
        }
        if !(0.0..=3600.0).contains(&self.undervoltage_stop_s) {
            return Err("the under-voltage stop is 0 (never) to 3600 seconds".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, JsonSchema)]
pub struct Battery {
    pub percent: f64,
    /// Charging or full on the mains: the opposite of discharging.
    pub charging: bool,
    pub on_ac: bool,
    /// Minutes left at the present draw, when the battery says (discharging only).
    pub minutes_left: Option<f64>,
}

/// A Raspberry Pi's own account of its supply.
#[derive(Clone, Debug, Default, PartialEq, Serialize, JsonSchema)]
pub struct PiPower {
    /// The 5 V input rail in volts (a Pi 5 reports it; a Pi 4 does not).
    pub input_v: Option<f64>,
    /// A Pi 5's `usb_max_current_enable` (firmware setting): `Some(true)` lifts the USB ports' total limit from 600 mA to 1.6 A, which is
    /// only safe on a supply that really delivers 5 V at 5 A; `Some(false)` is the default limit. `None` where the Pi does not say (not a Pi 5).
    pub usb_max_current: Option<bool>,
    pub undervoltage_now: bool,
    /// Under-voltage has happened since the Pi booted.
    pub undervoltage_since_boot: bool,
    pub throttled_now: bool,
    pub throttled_since_boot: bool,
    pub freq_capped_now: bool,
    pub soft_temp_limit_now: bool,
}

/// What the readings say now: the thread's snapshot, which the engine completes with what it knows (the settings, the lock).
#[derive(Clone, Debug, Default, PartialEq, Serialize, JsonSchema)]
pub struct Snapshot {
    pub is_pi: bool,
    pub pi: Option<PiPower>,
    pub battery: Option<Battery>,
    /// The machine can be suspended (logind says so): a Pi, a server or a virtual machine usually cannot, and a mini PC usually can.
    pub can_sleep: bool,
    pub has_lid: bool,
}

// ----------------------------------------------------------------------------------------------------------------------- parsers

/// The flags `vcgencmd get_throttled` prints: `throttled=0x50005`.
pub fn parse_throttled(text: &str) -> Option<PiPower> {
    let hex = text.trim().strip_prefix("throttled=")?.trim().trim_start_matches("0x");
    let v = u32::from_str_radix(hex, 16).ok()?;
    Some(PiPower {
        input_v: None,
        usb_max_current: None,
        undervoltage_now: v & 0x1 != 0,
        freq_capped_now: v & 0x2 != 0,
        throttled_now: v & 0x4 != 0,
        soft_temp_limit_now: v & 0x8 != 0,
        undervoltage_since_boot: v & 0x1_0000 != 0,
        throttled_since_boot: v & 0x4_0000 != 0,
    })
}

/// The `EXT5V_V` line of `vcgencmd pmic_read_adc`: `     EXT5V_V volt(24)=5.23136000V`.
pub fn parse_ext5v(text: &str) -> Option<f64> {
    let line = text.lines().find(|l| l.trim_start().starts_with("EXT5V_V"))?;
    let v = line.split('=').nth(1)?.trim().trim_end_matches('V').parse::<f64>().ok()?;
    (v > 0.5 && v < 30.0).then_some(v)
}

/// `vcgencmd get_config usb_max_current_enable`: `usb_max_current_enable=1`. Only a Pi 5 has the setting: nothing else answers it.
pub fn parse_usb_max_current(text: &str) -> Option<bool> {
    match text.trim().strip_prefix("usb_max_current_enable=")?.trim() {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    }
}

fn read_trim(p: &Path) -> Option<String> {
    std::fs::read_to_string(p).ok().map(|s| s.trim().to_string())
}

fn read_num(p: &Path) -> Option<f64> {
    read_trim(p)?.parse::<f64>().ok()
}

/// The first battery in a `power_supply` folder (the machine's own: not a mouse or a headset, whose `scope` is `Device`) and whether a mains adapter is plugged in.
pub fn read_battery(root: &Path) -> Option<Battery> {
    let mut batt: Option<std::path::PathBuf> = None;
    let mut on_ac = false;
    let mut entries: Vec<_> = std::fs::read_dir(root).ok()?.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        match read_trim(&p.join("type")).as_deref() {
            Some("Battery") if read_trim(&p.join("scope")).as_deref() != Some("Device") && batt.is_none() => batt = Some(p),
            Some("Mains") | Some("USB") if read_trim(&p.join("online")).as_deref() == Some("1") => on_ac = true,
            _ => {}
        }
    }
    let b = batt?;
    let percent = read_num(&b.join("capacity")).or_else(|| {
        // no `capacity`: energy or charge, now over full
        let (now, full) = (read_num(&b.join("energy_now")).zip(read_num(&b.join("energy_full"))), read_num(&b.join("charge_now")).zip(read_num(&b.join("charge_full"))));
        now.or(full).filter(|(_, f)| *f > 0.0).map(|(n, f)| 100.0 * n / f)
    })?;
    let status = read_trim(&b.join("status")).unwrap_or_default();
    let charging = matches!(status.as_str(), "Charging" | "Full") || (on_ac && status != "Discharging");
    let minutes_left = (!charging).then(|| {
        let (e, p) = (read_num(&b.join("energy_now")), read_num(&b.join("power_now")));
        let (c, i) = (read_num(&b.join("charge_now")), read_num(&b.join("current_now")));
        match (e, p, c, i) {
            (Some(e), Some(p), _, _) if p > 0.0 => Some(e / p * 60.0),
            (_, _, Some(c), Some(i)) if i > 0.0 => Some(c / i * 60.0),
            _ => None,
        }
    }).flatten();
    Some(Battery { percent, charging, on_ac, minutes_left })
}

/// logind's answer to `CanSuspend`, as `busctl` prints it: `s "yes"`; `yes` and `challenge` mean the machine can sleep, `na` and `no` that it cannot.
pub fn parse_can_suspend(text: &str) -> bool {
    let a = text.split('"').nth(1).unwrap_or("");
    matches!(a, "yes" | "challenge")
}

pub fn is_pi() -> bool {
    std::fs::read("/proc/device-tree/model").map(|b| String::from_utf8_lossy(&b).trim_end_matches('\0').starts_with("Raspberry Pi")).unwrap_or(false)
}

pub fn has_lid() -> bool {
    std::fs::read_dir("/proc/acpi/button/lid").map(|mut d| d.next().is_some()).unwrap_or(false)
}

#[cfg(any(windows, target_os = "macos"))]
fn can_sleep() -> bool { true } // a PC or a Mac can: the request that keeps it awake costs nothing where it cannot

#[cfg(not(any(windows, target_os = "macos")))]
fn can_sleep() -> bool {
    std::process::Command::new("busctl")
        .args(["--system", "call", "org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager", "CanSuspend"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| parse_can_suspend(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or(false)
}

/// The kernel's under-voltage alarm of a Raspberry Pi (`rpi_volt`).
fn hwmon_undervoltage() -> Option<bool> {
    for e in std::fs::read_dir("/sys/class/hwmon").ok()?.flatten() {
        if read_trim(&e.path().join("name")).as_deref() == Some("rpi_volt") {
            return read_trim(&e.path().join("in0_lcrit_alarm")).map(|v| v == "1");
        }
    }
    None
}

fn vcgencmd(args: &[&str]) -> Option<String> {
    let o = std::process::Command::new("vcgencmd").args(args).output().ok().filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&o.stdout).to_string())
}

fn read_pi() -> Option<PiPower> {
    let flags = vcgencmd(&["get_throttled"]).and_then(|t| parse_throttled(&t));
    let alarm = hwmon_undervoltage();
    if flags.is_none() && alarm.is_none() {
        return None;
    }
    let mut p = flags.unwrap_or_default();
    // the kernel's alarm needs no tools and no group: it counts as "under-voltage now" even when `vcgencmd` is not allowed
    if alarm == Some(true) { p.undervoltage_now = true; }
    Some(p)
}

/// Is the machine's clock synchronised to a time server? `timedatectl` is a process (it wakes systemd-timedated and fills the journal), so it is run
/// by the sampler's thread (`NtpPoll`) and by the commands that need the answer now, never by the engine's `publish`. `None` where it cannot be read.
pub fn read_ntp_synchronized() -> Option<bool> {
    #[cfg(test)]
    ntp_test::started();
    std::process::Command::new("timedatectl")
        .args(["show", "-p", "NTPSynchronized", "--value"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| match String::from_utf8_lossy(&o.stdout).trim() {
            "yes" => Some(true),
            "no" => Some(false),
            _ => None,
        })
}

/// What the sampler last found out about the clock (`None`: not known, or not read yet).
pub type NtpCell = Arc<Mutex<Option<bool>>>;

/// When the sampler asks about the clock: at once, then every minute while it is not known to be synced and every ten once it is.
#[derive(Default)]
pub struct NtpPoll { last: Option<Instant>, synced: bool }

impl NtpPoll {
    pub fn due(&self, now: Instant) -> bool {
        let every = Duration::from_secs(if self.synced { 600 } else { 60 });
        self.last.map_or(true, |t| now.saturating_duration_since(t) >= every)
    }
    /// Reads (with `read`) and stores the answer in `out` when it is due.
    pub fn poll(&mut self, now: Instant, read: impl FnOnce() -> Option<bool>, out: &NtpCell) {
        if !self.due(now) { return; }
        self.last = Some(now);
        let v = read();
        self.synced = v == Some(true);
        if let Ok(mut g) = out.lock() { *g = v; }
    }
}

/// Starts the thread that takes the readings and returns what it publishes, and the clock's answer. `None` readings are normal (a machine without a battery).
pub fn spawn() -> (Arc<Mutex<Snapshot>>, NtpCell) {
    let shared = Arc::new(Mutex::new(Snapshot { is_pi: is_pi(), has_lid: has_lid(), ..Default::default() }));
    let ntp: NtpCell = Arc::new(Mutex::new(None));
    let ntp_out = ntp.clone();
    let out = shared.clone();
    let _ = std::thread::Builder::new().name("power".into()).spawn(move || {
        let sleep = can_sleep();
        let pi = is_pi();
        let lid = has_lid();
        let mut tick = 0u32;
        let mut input_v: Option<f64> = None;
        let mut usb_max_current: Option<bool> = None;
        let mut ntp = NtpPoll::default();
        loop {
            ntp.poll(Instant::now(), read_ntp_synchronized, &ntp_out);
            // the input voltage is a process (`vcgencmd`): every tenth second, and only on a Pi
            if pi && tick % 5 == 0 {
                input_v = vcgencmd(&["pmic_read_adc"]).and_then(|t| parse_ext5v(&t));
                // only a Pi 5 (the one that reports its input voltage) has the USB current setting
                usb_max_current = if input_v.is_some() { vcgencmd(&["get_config", "usb_max_current_enable"]).and_then(|t| parse_usb_max_current(&t)) } else { None };
            }
            let mut p = if pi { read_pi() } else { None };
            if let Some(pp) = p.as_mut() { pp.input_v = input_v; pp.usb_max_current = usb_max_current; }
            let snap = Snapshot { is_pi: pi, pi: p, battery: read_battery(Path::new("/sys/class/power_supply")), can_sleep: sleep, has_lid: lid };
            if let Ok(mut g) = out.lock() { *g = snap; }
            tick = tick.wrapping_add(1);
            std::thread::sleep(Duration::from_secs(2));
        }
    });
    (shared, ntp)
}

/// Test-only count of the `timedatectl` processes started by the thread that is inside `publish` (it must stay at zero).
#[cfg(test)]
pub mod ntp_test {
    use std::cell::Cell;
    use std::sync::atomic::{AtomicUsize, Ordering};
    thread_local! { pub static IN_PUBLISH: Cell<bool> = const { Cell::new(false) }; }
    pub static STARTED_IN_PUBLISH: AtomicUsize = AtomicUsize::new(0);
    pub fn started() {
        if IN_PUBLISH.with(|c| c.get()) { STARTED_IN_PUBLISH.fetch_add(1, Ordering::SeqCst); }
    }
}

// ----------------------------------------------------------------------------------------------------------------------- decisions

/// Counts consecutive readings under the stop level, so that one noisy percentage never stops a recording.
#[derive(Debug, Default)]
pub struct LowBatteryRule {
    below: u32,
}

/// Three readings in a row (six seconds).
const READINGS_NEEDED: u32 = 3;

impl LowBatteryRule {
    /// True when the recording should be stopped now: the stop is switched on, there is a battery that is discharging (never on the mains, never a machine
    /// without a battery), and the percentage has been at or under the level for three readings in a row, or the battery says it has under three minutes left.
    pub fn stop_now(&mut self, enabled: bool, level: f64, b: Option<&Battery>) -> bool {
        let Some(b) = b.filter(|_| enabled) else {
            self.below = 0;
            return false;
        };
        if b.charging || b.on_ac {
            self.below = 0;
            return false;
        }
        if b.percent <= level || b.minutes_left.is_some_and(|m| m < 3.0) {
            self.below += 1;
        } else {
            self.below = 0;
        }
        self.below >= READINGS_NEEDED
    }
}

/// The warnings on the way down, each said once per fall: at 15 and at 10 percent while discharging, rearmed when the battery is above 20 or charging.
#[derive(Debug, Default)]
pub struct BatteryWarnings {
    said15: bool,
    said10: bool,
}

impl BatteryWarnings {
    /// The level to warn about now (15 or 10), or `None`.
    pub fn next(&mut self, b: Option<&Battery>) -> Option<u32> {
        let Some(b) = b else { return None };
        if b.charging || b.on_ac || b.percent > 20.0 {
            self.said15 = false;
            self.said10 = false;
            return None;
        }
        if b.percent <= 10.0 && !self.said10 {
            self.said10 = true;
            self.said15 = true;
            return Some(10);
        }
        if b.percent <= 15.0 && !self.said15 {
            self.said15 = true;
            return Some(15);
        }
        None
    }
}

/// Should the computer be kept awake now? `busy` is a recording, tracking, guiding or the stacker at work. Only where there is something to prevent.
pub fn want_awake(mode: &str, busy: bool, can_sleep: bool, has_lid: bool) -> bool {
    (can_sleep || has_lid) && (mode == "always" || (mode == "recording" && busy))
}

// ----------------------------------------------------------------------------------------------------------------------- the awake lock

/// A logind inhibitor lock (`idle:sleep:handle-lid-switch`, mode `block`), held while this value lives. The lock is a file descriptor logind keeps
/// open on our behalf: dropping the value, or the recorder dying, releases it, so it can never leave a machine that never sleeps.
pub enum AwakeLock {
    #[cfg(windows)]
    Windows { _request: crate::platform::power::AwakeRequest },
    #[cfg(target_os = "macos")]
    MacOs { _request: crate::platform::power::AwakeRequest },
    #[cfg(all(unix, not(target_os = "macos")))]
    Held { _fd: zbus::zvariant::OwnedFd, _conn: zbus::blocking::Connection },
    /// What a simulated machine holds: it must not depend on the real machine's D-Bus.
    Fake,
}

impl AwakeLock {
    /// What a simulated machine holds (the tests and the browser tests' power hook): no D-Bus is touched.
    pub fn fake() -> AwakeLock {
        AwakeLock::Fake
    }

    #[cfg(windows)]
    pub fn take(why: &str) -> Result<AwakeLock, String> { crate::platform::power::keep_awake(why).map(|r| AwakeLock::Windows { _request: r }) }

    #[cfg(target_os = "macos")]
    pub fn take(why: &str) -> Result<AwakeLock, String> { crate::platform::power::keep_awake(why).map(|r| AwakeLock::MacOs { _request: r }) }

    #[cfg(all(unix, not(target_os = "macos")))]
    pub fn take(why: &str) -> Result<AwakeLock, String> {
        let conn = zbus::blocking::Connection::system().map_err(|e| format!("no system bus: {e}"))?;
        let reply = conn
            .call_method(Some("org.freedesktop.login1"), "/org/freedesktop/login1", Some("org.freedesktop.login1.Manager"), "Inhibit",
                &("idle:sleep:handle-lid-switch", "SkyCtl", why, "block"))
            .map_err(|e| format!("logind refused the lock: {e}"))?;
        let fd: zbus::zvariant::OwnedFd = reply.body().deserialize().map_err(|e| format!("logind's answer: {e}"))?;
        Ok(AwakeLock::Held { _fd: fd, _conn: conn })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sampler_asks_about_the_clock_at_once_then_every_minute_until_it_is_synced_then_every_ten() {
        let cell: NtpCell = Arc::new(Mutex::new(None));
        let mut p = NtpPoll::default();
        let t0 = Instant::now();
        let mut asked = 0;
        let mut at = |p: &mut NtpPoll, secs: u64, answer: Option<bool>| { p.poll(t0 + Duration::from_secs(secs), || { asked += 1; answer }, &cell); };
        at(&mut p, 0, Some(false));
        assert_eq!(*cell.lock().unwrap(), Some(false), "the answer arrives in the cell the engine reads");
        at(&mut p, 59, Some(true));
        assert_eq!(*cell.lock().unwrap(), Some(false), "not asked again within the minute");
        at(&mut p, 60, Some(true));
        assert_eq!(*cell.lock().unwrap(), Some(true));
        at(&mut p, 120, Some(false));
        assert_eq!(*cell.lock().unwrap(), Some(true), "synced: next in ten minutes");
        at(&mut p, 660, Some(false));
        assert_eq!(*cell.lock().unwrap(), Some(false));
        assert_eq!(asked, 3);
    }

    fn batt(percent: f64, charging: bool, on_ac: bool, minutes: Option<f64>) -> Battery {
        Battery { percent, charging, on_ac, minutes_left: minutes }
    }

    #[test]
    fn the_throttled_flags_are_read_now_and_since_boot() {
        let p = parse_throttled("throttled=0x0\n").unwrap();
        assert_eq!(p, PiPower::default());
        let p = parse_throttled("throttled=0x50005\n").unwrap();
        assert!(p.undervoltage_now && p.throttled_now && p.undervoltage_since_boot && p.throttled_since_boot && !p.freq_capped_now);
        let p = parse_throttled("throttled=0x10000").unwrap();
        assert!(!p.undervoltage_now && p.undervoltage_since_boot, "it happened, and is over");
        let p = parse_throttled("throttled=0xe").unwrap();
        assert!(p.freq_capped_now && p.throttled_now && p.soft_temp_limit_now && !p.undervoltage_now);
        assert!(parse_throttled("nonsense").is_none() && parse_throttled("throttled=0xzz").is_none());
    }

    #[test]
    fn the_usb_current_setting_is_read_from_vcgencmd_and_nothing_else_answers_it() {
        assert_eq!(parse_usb_max_current("usb_max_current_enable=1\n"), Some(true));
        assert_eq!(parse_usb_max_current("usb_max_current_enable=0"), Some(false));
        assert_eq!(parse_usb_max_current(""), None);
        assert_eq!(parse_usb_max_current("usb_max_current_enable=maybe"), None);
        assert_eq!(parse_usb_max_current("error=1 error_msg=Command not registered"), None);
    }

    #[test]
    fn the_input_voltage_is_the_ext5v_line_of_the_pmic_listing() {
        let t = "   3V3_SYS_V volt(9)=3.30632200V\n     EXT5V_V volt(24)=5.23136000V\n      BATT_V volt(25)=0.00000000V\n";
        assert_eq!(parse_ext5v(t), Some(5.23136));
        assert_eq!(parse_ext5v("   3V3_SYS_V volt(9)=3.3V\n"), None);
        assert_eq!(parse_ext5v("EXT5V_V volt(24)=0.00000000V"), None, "a zero is no reading");
    }

    #[test]
    fn a_suspend_answer_of_na_means_this_machine_does_not_sleep() {
        assert!(parse_can_suspend("s \"yes\"\n") && parse_can_suspend("s \"challenge\""));
        assert!(!parse_can_suspend("s \"na\"\n") && !parse_can_suspend("s \"no\"") && !parse_can_suspend(""));
    }

    fn fixture(files: &[(&str, &str)]) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!("skyctl-power-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = std::fs::remove_dir_all(&root);
        for (path, text) in files {
            let p = root.join(path);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        root
    }

    #[test]
    fn a_laptop_battery_is_read_with_its_adapter_and_a_mouses_battery_is_not_the_computers() {
        let root = fixture(&[
            ("AC/type", "Mains\n"), ("AC/online", "0\n"),
            ("BAT0/type", "Battery\n"), ("BAT0/capacity", "42\n"), ("BAT0/status", "Discharging\n"), ("BAT0/energy_now", "20000000\n"), ("BAT0/power_now", "10000000\n"),
            ("hidpp_battery_0/type", "Battery\n"), ("hidpp_battery_0/scope", "Device\n"), ("hidpp_battery_0/capacity", "7\n"),
        ]);
        let b = read_battery(&root).expect("the laptop's battery");
        assert_eq!((b.percent, b.charging, b.on_ac), (42.0, false, false));
        assert_eq!(b.minutes_left, Some(120.0), "20 Wh at 10 W");
        // plugged in and charging
        let root = fixture(&[("ADP1/type", "Mains\n"), ("ADP1/online", "1\n"), ("BAT0/type", "Battery\n"), ("BAT0/capacity", "80\n"), ("BAT0/status", "Charging\n")]);
        let b = read_battery(&root).unwrap();
        assert!(b.charging && b.on_ac && b.minutes_left.is_none());
        // no battery at all (a desktop, a Pi): nothing
        assert!(read_battery(&fixture(&[("AC/type", "Mains\n"), ("AC/online", "1\n")])).is_none());
        assert!(read_battery(Path::new("/nonexistent/power_supply")).is_none());
        // a battery with no `capacity` file is worked out from energy
        let root = fixture(&[("BAT1/type", "Battery\n"), ("BAT1/status", "Discharging\n"), ("BAT1/energy_now", "5000000\n"), ("BAT1/energy_full", "50000000\n")]);
        assert_eq!(read_battery(&root).unwrap().percent, 10.0);
    }

    #[test]
    fn the_low_battery_stop_needs_a_discharging_battery_three_readings_in_a_row_and_never_fires_on_the_mains() {
        let mut r = LowBatteryRule::default();
        let low = batt(4.0, false, false, None);
        assert!(!r.stop_now(true, 5.0, Some(&low)) && !r.stop_now(true, 5.0, Some(&low)), "two readings are not enough");
        assert!(r.stop_now(true, 5.0, Some(&low)), "the third is");
        // a noisy reading above the level starts the count again
        let mut r = LowBatteryRule::default();
        for _ in 0..2 { assert!(!r.stop_now(true, 5.0, Some(&low))); }
        assert!(!r.stop_now(true, 5.0, Some(&batt(9.0, false, false, None))));
        assert!(!r.stop_now(true, 5.0, Some(&low)) && !r.stop_now(true, 5.0, Some(&low)));
        // on the mains or charging: never, however low
        let mut r = LowBatteryRule::default();
        for _ in 0..5 { assert!(!r.stop_now(true, 5.0, Some(&batt(1.0, true, true, None)))); }
        for _ in 0..5 { assert!(!r.stop_now(true, 5.0, Some(&batt(1.0, false, true, None)))); }
        // switched off, or no battery: never
        for _ in 0..5 { assert!(!r.stop_now(false, 5.0, Some(&low))); }
        for _ in 0..5 { assert!(!r.stop_now(true, 5.0, None)); }
        // a battery that says it has two minutes left is a reason even above the level
        let mut r = LowBatteryRule::default();
        let dying = batt(12.0, false, false, Some(2.0));
        assert!(!r.stop_now(true, 5.0, Some(&dying)) && !r.stop_now(true, 5.0, Some(&dying)) && r.stop_now(true, 5.0, Some(&dying)));
    }

    #[test]
    fn the_warnings_come_once_per_fall_and_again_after_a_charge() {
        let mut w = BatteryWarnings::default();
        assert_eq!(w.next(Some(&batt(30.0, false, false, None))), None);
        assert_eq!(w.next(Some(&batt(15.0, false, false, None))), Some(15));
        assert_eq!(w.next(Some(&batt(14.0, false, false, None))), None, "said once");
        assert_eq!(w.next(Some(&batt(10.0, false, false, None))), Some(10));
        assert_eq!(w.next(Some(&batt(9.0, false, false, None))), None);
        // plugged in: rearmed
        assert_eq!(w.next(Some(&batt(9.0, true, true, None))), None);
        assert_eq!(w.next(Some(&batt(9.0, false, false, None))), Some(10), "a new fall says it again");
        // straight to 8 percent: one warning, the stronger
        let mut w = BatteryWarnings::default();
        assert_eq!(w.next(Some(&batt(8.0, false, false, None))), Some(10));
        assert_eq!(w.next(None), None);
    }

    #[test]
    fn the_awake_lock_is_wanted_only_where_something_could_sleep_and_by_the_mode() {
        // a Pi (cannot sleep, no lid): never
        assert!(!want_awake("always", true, false, false));
        // a laptop or a mini PC that can sleep
        assert!(want_awake("recording", true, true, true) && want_awake("recording", true, true, false));
        assert!(!want_awake("recording", false, true, true), "not while idle in the default mode");
        assert!(want_awake("always", false, true, false));
        assert!(!want_awake("never", true, true, true));
        // a lid but no suspend (a lid switch that only blanks the screen) still counts
        assert!(want_awake("recording", true, false, true));
    }

    #[test]
    fn the_settings_are_checked() {
        assert!(PowerSettings::default().validate().is_ok());
        assert_eq!(PowerSettings::default().low_battery_percent, 5.0);
        let mut s = PowerSettings::default();
        s.keep_awake = "sometimes".into();
        assert!(s.validate().is_err());
        s = PowerSettings::default(); s.low_battery_percent = 0.0;
        assert!(s.validate().is_err());
        s = PowerSettings::default(); s.undervoltage_stop_s = -1.0;
        assert!(s.validate().is_err());
    }
}
