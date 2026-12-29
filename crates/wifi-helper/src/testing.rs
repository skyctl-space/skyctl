//! Stand-ins for the tests: a fake `nmcli`, `iw`, `systemd-run`, `systemctl`, `nft`, `rfkill` and a controllable clock, in one small simulated Raspberry Pi.
//! Compiled always (the integration tests use it); nothing in the helper's own path refers to it.

use crate::sys::{Clock, Output, Paths, Runner};
use std::cell::{Cell, RefCell};
use std::path::Path;

pub const PHY_INFO_PI: &str = "Wiphy phy0\n\tSupported interface modes:\n\t\t * IBSS\n\t\t * managed\n\t\t * AP\n\t\t * P2P-client\n\tvalid interface combinations:\n\t\t * #{ managed } <= 1, #{ AP } <= 1, #{ P2P-client } <= 1, #{ P2P-device } <= 1,\n\t\t   total <= 4, #channels <= 1\n\tFrequencies:\n\t\t\t* 2412.0 MHz [1] (20.0 dBm)\n\t\t\t* 2462.0 MHz [11] (20.0 dBm)\n\t\t\t* 5180.0 MHz [36] (20.0 dBm)\n\t\t\t* 5300.0 MHz [60] (20.0 dBm) (no IR, radar detection)\n";

pub struct World {
    pub active: Vec<(String, String)>,
    pub ap0: bool,
    /// How many device listings say `unavailable` before `ap0` shows as `disconnected`.
    pub ap0_delay: Cell<u32>,
    pub client_channel: Option<(u32, u32)>,
    pub country: String,
    pub ethernet: bool,
    pub phy_info: String,
    pub nm_running: bool,
    pub calls: Vec<String>,
    pub stdins: Vec<String>,
    /// (timer unit, seconds, target unit)
    pub timers: Vec<(String, u64, String)>,
    pub services: Vec<String>,
    pub nft_table: bool,
    /// Calls whose text starts with the prefix fail (status 1), `remaining` times (`None` = always).
    pub fail: Vec<(String, Option<u32>)>,
    pub second_radio: bool,
    pub raspi_config: bool,
    /// `iw dev` does not list the built-in radio (only a second one does, when `second_radio` is set).
    pub no_builtin: bool,
    /// `nft` and `dnsmasq` are not installed.
    pub missing_tools: bool,
    /// `rfkill` says the Wi-Fi radio is soft / hard blocked (`rfkill unblock wifi` clears the soft one).
    pub rfkill_soft: bool,
    pub rfkill_hard: bool,
    /// `nmcli device set ap0 autoconnect no` was given for the `ap0` that exists.
    pub ap0_no_autoconnect: bool,
    /// Another saved network NetworkManager joins on an idle `ap0` (as on the owner's Pi, 2026-12-25); a client brought up beside it crashes the firmware.
    pub spare_network: bool,
    /// The next client `up` crashes the firmware whatever `ap0` does, and the radio is away this long.
    pub crash_next_client_up: Option<u64>,
    /// The radio is not there before this (monotonic ms).
    pub radio_back_at: u64,
    /// How many times the firmware crashed.
    pub crashes: u32,
}

/// The network of [`World::spare_network`].
pub const SPARE_NETWORK: &str = "netplan-home";

impl World {
    /// The firmware traps: every interface and connection is gone, the radio is back after `away_ms`.
    fn crash(&mut self, now: u64, away_ms: u64) {
        self.crashes += 1;
        self.radio_back_at = now + away_ms;
        self.ap0 = false;
        self.active.clear();
        self.client_channel = None;
    }
}

pub struct Fake {
    pub w: RefCell<World>,
    pub mono: Cell<u64>,
    pub boot: RefCell<String>,
    pub root: std::path::PathBuf,
    /// Set when the clock is told to sleep while another process holds the helper's lock (the start verb must wait BEFORE it takes it).
    pub slept_with_lock: Cell<bool>,
    pub slept: Cell<bool>,
}

impl Fake {
    /// A Pi 5 with its built-in radio `wlan0` on the SDIO bus, country FR, a home network joined on channel 11.
    pub fn pi(root: &Path) -> Fake {
        let f = Fake {
            w: RefCell::new(World {
                active: vec![],
                ap0: false,
                ap0_delay: Cell::new(0),
                client_channel: None,
                country: "FR".into(),
                ethernet: false,
                phy_info: PHY_INFO_PI.into(),
                nm_running: true,
                calls: vec![],
                stdins: vec![],
                timers: vec![],
                services: vec![],
                nft_table: false,
                fail: vec![],
                second_radio: false,
                raspi_config: false,
                no_builtin: false,
                missing_tools: false,
                rfkill_soft: false,
                rfkill_hard: false,
                ap0_no_autoconnect: false,
                spare_network: false,
                crash_next_client_up: None,
                radio_back_at: 0,
                crashes: 0,
            }),
            mono: Cell::new(1_000_000),
            boot: RefCell::new("boot-1".into()),
            root: root.to_path_buf(),
            slept_with_lock: Cell::new(false),
            slept: Cell::new(false),
        };
        let net = root.join("sys/class/net/wlan0");
        std::fs::create_dir_all(net.join("device")).unwrap();
        std::fs::create_dir_all(root.join("sys/bus/sdio")).unwrap();
        std::os::unix::fs::symlink(root.join("sys/bus/sdio"), net.join("device/subsystem")).unwrap();
        std::fs::write(net.join("addr_assign_type"), "0\n").unwrap();
        std::fs::write(net.join("address"), "2c:cf:67:aa:bb:cc\n").unwrap();
        std::fs::create_dir_all(root.join("proc/device-tree")).unwrap();
        std::fs::write(root.join("proc/device-tree/model"), b"Raspberry Pi 5 Model B Rev 1.0\0").unwrap();
        std::fs::create_dir_all(root.join("etc/NetworkManager/system-connections")).unwrap();
        std::fs::create_dir_all(root.join("run/skyctl-wifi")).unwrap();
        std::fs::create_dir_all(root.join("run/skyctl-wifi-dhcp")).unwrap();
        f
    }

    pub fn paths(&self) -> Paths {
        Paths { root: self.root.clone() }
    }

    pub fn set_boot(&self, id: &str) {
        *self.boot.borrow_mut() = id.into();
    }

    pub fn calls(&self) -> Vec<String> {
        self.w.borrow().calls.clone()
    }

    pub fn called(&self, prefix: &str) -> bool {
        self.w.borrow().calls.iter().any(|c| c.starts_with(prefix))
    }

    pub fn fail(&self, prefix: &str, times: Option<u32>) {
        self.w.borrow_mut().fail.push((prefix.to_string(), times));
    }

    pub fn clear_fail(&self) {
        self.w.borrow_mut().fail.clear();
    }

    /// A reboot: the boot id changes, the monotonic clock starts again, active connections and the virtual interface and every timer are gone.
    pub fn reboot(&self) {
        let mut w = self.w.borrow_mut();
        w.active.clear();
        w.ap0 = false;
        w.timers.clear();
        w.services.clear();
        w.nft_table = false;
        w.client_channel = None;
        w.radio_back_at = 0;
        drop(w);
        self.mono.set(5_000);
        let n = self.boot.borrow().len();
        *self.boot.borrow_mut() = format!("boot-{n}x");
    }

    pub fn timer(&self, name: &str) -> Option<(u64, String)> {
        self.w.borrow().timers.iter().find(|t| t.0 == name).map(|t| (t.1, t.2.clone()))
    }

    fn profile_on_disk(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.root.join("etc/NetworkManager/system-connections").join(format!("{name}.nmconnection"))).ok()
    }
}

fn out(status: i32, stdout: &str, stderr: &str) -> Output {
    Output { status, stdout: stdout.into(), stderr: stderr.into() }
}

impl Runner for Fake {
    fn run(&self, prog: &str, args: &[&str], stdin: Option<&str>) -> Output {
        let line = format!("{prog} {}", args.join(" "));
        let mut w = self.w.borrow_mut();
        w.calls.push(line.clone());
        if let Some(s) = stdin {
            w.stdins.push(s.to_string());
        }
        // injected failures
        let mut hit = false;
        for f in w.fail.iter_mut() {
            if line.starts_with(&f.0) {
                match f.1 {
                    Some(0) => continue,
                    Some(n) => f.1 = Some(n - 1),
                    None => {}
                }
                hit = true;
                break;
            }
        }
        if hit {
            return out(1, "", "injected failure");
        }
        let a: Vec<&str> = args.to_vec();
        let now = self.mono.get();
        let gone = now < w.radio_back_at;
        if gone && prog == "iw" && a.first() == Some(&"dev") {
            return if a.len() == 1 { out(0, "", "") } else { out(237, "", "No such device (-19)") };
        }
        match (prog, a.as_slice()) {
            ("iw", ["dev"]) => {
                // while the hotspot sits on the radio itself, `iw` says the interface is an access point
                let hosting = w.active.iter().any(|(n, d)| d == "wlan0" && self.profile_on_disk(n).map(|t| t.contains("mode=ap")).unwrap_or(false));
                let kind = if hosting { "AP" } else { "managed" };
                let mut s = if w.no_builtin { String::new() } else { format!("phy#0\n\tInterface wlan0\n\t\tifindex 3\n\t\ttype {kind}\n") };
                if w.ap0 {
                    s += "phy#0\n\tInterface ap0\n\t\tifindex 4\n\t\ttype __ap\n";
                }
                if w.second_radio {
                    s += "phy#1\n\tInterface wlan1\n\t\tifindex 5\n\t\ttype managed\n";
                }
                out(0, &s, "")
            }
            ("iw", ["dev", "wlan0", "info"]) => match w.client_channel {
                Some((c, m)) => out(0, &format!("Interface wlan0\n\ttype managed\n\tchannel {c} ({m} MHz), width: 20 MHz, center1: {m} MHz\n"), ""),
                None => out(0, "Interface wlan0\n\ttype managed\n", ""),
            },
            ("iw", ["phy", "phy0", "info"]) => out(0, &w.phy_info, ""),
            ("iw", ["dev", "wlan0", "interface", "add", "ap0", "type", "__ap"]) => {
                if w.ap0 {
                    return out(1, "", "File exists");
                }
                w.ap0 = true;
                w.ap0_no_autoconnect = false;
                w.ap0_delay.set(2);
                out(0, "", "")
            }
            ("iw", ["dev", "ap0", "del"]) => {
                w.ap0 = false;
                w.active.retain(|(_, d)| d != "ap0");
                out(0, "", "")
            }
            ("iw", ["reg", "get"]) => out(0, &format!("global\ncountry {}: DFS-UNSET\n", w.country), ""),
            ("iw", ["reg", "set", cc]) => {
                w.country = cc.to_string();
                out(0, "", "")
            }
            ("nmcli", ["-t", "-f", "DEVICE,TYPE,STATE", "device"]) => {
                if !w.nm_running {
                    return out(8, "", "NetworkManager is not running");
                }
                if gone {
                    return out(0, if w.ethernet { "eth0:ethernet:connected\n" } else { "eth0:ethernet:unavailable\n" }, "");
                }
                let wl = if w.active.iter().any(|(_, d)| d == "wlan0") { "connected" } else { "disconnected" };
                let mut s = format!("wlan0:wifi:{wl}\n");
                if w.ap0 {
                    let left = w.ap0_delay.get();
                    if left > 0 {
                        w.ap0_delay.set(left - 1);
                        s += "ap0:wifi:unavailable\n";
                    } else if w.active.iter().any(|(_, d)| d == "ap0") {
                        s += "ap0:wifi:connected\n";
                    } else {
                        s += "ap0:wifi:disconnected\n";
                    }
                }
                if w.ethernet {
                    s += "eth0:ethernet:connected\n";
                } else {
                    s += "eth0:ethernet:unavailable\n";
                }
                out(0, &s, "")
            }
            ("nmcli", ["-t", "-f", "NAME,DEVICE", "connection", "show", "--active"]) => {
                let mut s = String::new();
                for (n, d) in &w.active {
                    s += &format!("{n}:{d}\n");
                }
                out(0, &s, "")
            }
            ("nmcli", ["device", "set", "ap0", "autoconnect", "no"]) => {
                w.ap0_no_autoconnect = true;
                out(0, "", "")
            }
            ("nmcli", ["connection", "reload"]) => {
                if w.spare_network && w.ap0 && !w.ap0_no_autoconnect && !w.active.iter().any(|(_, d)| d == "ap0") {
                    w.active.push((SPARE_NETWORK.into(), "ap0".into()));
                }
                if w.nm_running {
                    out(0, "", "")
                } else {
                    out(8, "", "NetworkManager is not running")
                }
            }
            ("nmcli", ["connection", "up", "id", name, rest @ ..]) => {
                let Some(text) = self.profile_on_disk(name) else { return out(10, "", "unknown connection") };
                let dev = match rest {
                    ["ifname", d] => d.to_string(),
                    _ => if text.contains("interface-name=ap0") { "ap0".into() } else { "wlan0".to_string() },
                };
                if dev == "ap0" && (!w.ap0 || w.ap0_delay.get() > 0) {
                    return out(4, "", "Error: Connection activation failed: device is not available");
                }
                if text.contains("mode=ap") && dev == "wlan0" && w.client_channel.is_none() {
                    // on its own radio the hotspot picks a channel
                }
                if text.contains("mode=ap") && dev == "ap0" {
                    if let Some((c, _)) = w.client_channel {
                        if c == 60 {
                            return out(4, "", "Frequency 5300 (primary) not allowed for AP mode, flags: NO-IR RADAR");
                        }
                    }
                }
                if gone {
                    return out(4, "", "Error: Connection activation failed: device is not available");
                }
                if dev == "ap0" && w.active.iter().any(|(n, d)| n == SPARE_NETWORK && d == "ap0") {
                    w.crash(now, 500);
                    return out(4, "", "Error: Connection activation failed: The base network connection was interrupted");
                }
                if dev == "wlan0" && !text.contains("mode=ap") {
                    let beside = w.active.iter().any(|(n, d)| n == SPARE_NETWORK && d == "ap0");
                    if let Some(away) = w.crash_next_client_up.take().or(beside.then_some(500)) {
                        w.crash(now, away);
                        return out(4, "", "Error: Connection activation failed: the Wi-Fi network could not be found");
                    }
                }
                w.active.retain(|(_, d)| d != &dev);
                w.active.push((name.to_string(), dev.clone()));
                if dev == "wlan0" && !text.contains("mode=ap") {
                    w.client_channel = Some(if text.contains("band=bg") { (11, 2462) } else { w.client_channel.unwrap_or((11, 2462)) });
                }
                if dev == "wlan0" && text.contains("mode=ap") {
                    w.client_channel = None;
                }
                out(0, "", "")
            }
            ("nmcli", ["connection", "down", "id", name]) => {
                w.active.retain(|(n, _)| n != name);
                out(0, "", "")
            }
            ("nmcli", ["-t", "-f", "SSID,SIGNAL,SECURITY,CHAN,FREQ", "device", "wifi", "list", "ifname", "wlan0", "--rescan", "yes"]) => {
                out(0, "Home\\:Net:78:WPA2:11:2462 MHz\nCafe:40:WPA2:36:5180 MHz\n:10::1:2412 MHz\n", "")
            }
            ("systemd-run", rest) => {
                let unit = rest.iter().find_map(|x| x.strip_prefix("--unit=")).unwrap_or("").to_string();
                // systemd refuses a transient unit that has the name of a packaged one
                let packaged = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging");
                if packaged.join(format!("{unit}.service")).exists() || packaged.join(format!("{unit}.timer")).exists() {
                    return out(1, "", &format!("Failed to start transient timer unit: Unit {unit}.service already exists."));
                }
                let secs = rest.iter().find_map(|x| x.strip_prefix("--on-active=")).and_then(|x| x.trim_end_matches('s').parse().ok()).unwrap_or(0);
                let target = rest.last().unwrap_or(&"").to_string();
                w.timers.retain(|t| t.0 != unit);
                w.timers.push((unit, secs, target));
                out(0, "", "")
            }
            ("systemctl", ["stop", t]) if t.ends_with(".timer") => {
                let name = t.trim_end_matches(".timer");
                w.timers.retain(|x| x.0 != name);
                out(0, "", "")
            }
            ("systemctl", ["--no-block", "restart", u]) | ("systemctl", ["restart", u]) | ("systemctl", ["start", u]) => {
                w.services.push(u.to_string());
                out(0, "", "")
            }
            ("systemctl", ["stop", u]) => {
                w.services.retain(|s| s != u);
                out(0, "", "")
            }
            ("nft", ["--version"]) | ("dnsmasq", ["--version"]) => {
                if w.missing_tools {
                    out(127, "", "not found")
                } else {
                    out(0, "version", "")
                }
            }
            ("nft", ["-f", "-"]) => {
                w.nft_table = true;
                out(0, "", "")
            }
            ("nft", ["delete", "table", ..]) => {
                w.nft_table = false;
                out(0, "", "")
            }
            ("rfkill", ["unblock", "wifi"]) => {
                if !w.rfkill_hard {
                    w.rfkill_soft = false;
                }
                out(0, "", "")
            }
            ("rfkill", ["list", "wifi"]) => {
                let yn = |b: bool| if b { "yes" } else { "no" };
                out(0, &format!("0: phy0: Wireless LAN\n\tSoft blocked: {}\n\tHard blocked: {}\n", yn(w.rfkill_soft), yn(w.rfkill_hard)), "")
            }
            ("raspi-config", rest) => {
                if w.raspi_config {
                    w.country = rest.last().unwrap_or(&"").to_string();
                    out(0, "", "")
                } else {
                    out(127, "", "not found")
                }
            }
            ("ethtool", _) => out(127, "", "not found"),
            _ => out(127, "", &format!("fake: unexpected command {line}")),
        }
    }
}

impl Clock for Fake {
    fn mono_ms(&self) -> u64 {
        self.mono.get()
    }
    fn boot_id(&self) -> String {
        self.boot.borrow().clone()
    }
    fn sleep_ms(&self, ms: u64) {
        use std::os::fd::AsRawFd;
        self.slept.set(true);
        if let Ok(f) = std::fs::OpenOptions::new().write(true).open(self.root.join("var/lib/skyctl-wifi/lock")) {
            // a second descriptor on the same file: if the lock is taken (by this very run), it cannot be had
            if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
                self.slept_with_lock.set(true);
            }
        }
        self.mono.set(self.mono.get() + ms);
    }
}
