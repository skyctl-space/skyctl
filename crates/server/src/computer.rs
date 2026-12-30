//! Settings > Computer: what the box is and the few things the person may do to it (restart, shut down, choose the Wi-Fi antenna), the same on an ASIAIR
//! running Nightbase, a Raspberry Pi and any other computer (the page says what it cannot know). Routes: `GET /api/computer`, `PUT /api/computer/antenna`,
//! `POST /api/computer/restart`, `POST /api/computer/shutdown`.
//!
//! Everything is read from files the system keeps world-readable: Nightbase's `box.json` (the model, whether it was checked on a real unit, the firmware it
//! wants, the antenna choices and the boot file they are written to), the kernel's own files (memory, temperature, the PCI devices, the network interfaces),
//! `/etc/nightbase/release` and `/usr/lib/firmware`. Nothing is invented: a fact the system does not give is `null` and the page says so. The web app never
//! gets root: the antenna is one fixed verb of Nightbase's helper (`nightbase-box`, started as the unit `nightbase-box@antenna-<choice>.service`; polkit lets
//! the service account start those two units and nothing else), restarting and shutting down are `systemctl reboot` / `poweroff` (the same polkit rule as
//! "Power off when done"). Where the helper or the permission is missing the control is greyed with its reason, never faked.
//!
//! `SKYCTL_COMPUTER_SIM=1` is a stand-in for the browser tests: it answers made-up facts for an ASIAIR or a Raspberry Pi (`POST /api/debug/sim-computer`
//! chooses), changes nothing on the machine, and a restart or a shut down is only written down (`last_action`), never run.

use crate::api::AppState;
use crate::powerout::{lock_of, Lock, Switch};
use axum::extract::rejection::JsonRejection;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use skyctl_core::{clean_text, TextLimit};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The settings file's key for what this module remembers.
const CONFIG_KEY: &str = "computer";
/// Where Nightbase's helper is (a box without it cannot change the antenna).
const HELPER: &str = "usr/sbin/nightbase-box";
/// How long the answer to the person is given before the computer is told to restart or power off.
const DELAY: Duration = Duration::from_millis(1500);

/// What the antenna choices are called on the wire; the box's own words are the keys of `boot_config.options.antenna` in `box.json`.
const ANTENNAS: [&str; 2] = ["internal", "external"];

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Antenna {
    /// The choices this box has (`internal`, `external`): empty on a Raspberry Pi that has only its own antenna.
    pub options: Vec<String>,
    /// What the boot file asks for now; null when the file cannot be read.
    pub choice: Option<String>,
    /// The box's own default (ZWO's: external).
    pub default: Option<String>,
    /// The choice was changed since the box started: it takes effect at the next start.
    pub pending_restart: bool,
    /// Nightbase's helper is there to write the choice.
    pub can_set: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Actions {
    pub restart: bool,
    pub shutdown: bool,
    /// Why they are not offered: `no_permission` (the polkit rule is not there) or `not_here` (a Windows or macOS computer).
    pub reason: Option<&'static str>,
    /// Why they cannot be pressed now (the same interlocks as the 12 V ports): a recording, a flip, a run, a slew or guiding.
    pub locked: Option<Lock>,
    /// How many 12 V ports are on now: what "Switch the 12 V ports off first" would switch.
    pub ports_on: u32,
    /// The box has 12 V ports at all.
    pub has_ports: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Facts {
    pub model: Option<String>,
    pub box_id: Option<String>,
    /// Nightbase's own word on whether the box's description was checked on a real unit; null on a computer without one.
    pub verified_on_hardware: Option<bool>,
    pub memory_mb: Option<u64>,
    pub is_pi: bool,
    /// `ok`, `no_firmware` (the controller is there and its firmware file is not) or `not_working`; null: this box lists no USB 3 controller.
    pub usb3: Option<&'static str>,
    /// `ok` or `not_working` (no network interface for the radio); null: the box does not describe its radio.
    pub wifi_radio: Option<&'static str>,
    /// `on` or `off`; null: the box does not describe a Bluetooth chip.
    pub bluetooth: Option<&'static str>,
    /// Null on a computer that has no such thing (a laptop, Windows); present, with no options, on any Raspberry Pi.
    pub antenna: Option<Antenna>,
    pub temperature_c: Option<f64>,
    pub nightbase: Option<String>,
    /// The SkyCtl OS release (the image the box was made from), from `/etc/skyctl-os/release`; null on any other install.
    pub skyctl_os: Option<String>,
    pub kernel: Option<String>,
    pub debian: Option<String>,
    pub uptime_s: Option<u64>,
    pub actions: Actions,
    /// This is the browser tests' stand-in, not a computer.
    pub simulated: bool,
}

fn read_trim(p: &Path) -> Option<String> {
    std::fs::read_to_string(p).ok().map(|s| s.trim().trim_end_matches('\0').to_string()).filter(|s| !s.is_empty())
}

fn short(s: String) -> String {
    clean_text(&s, TextLimit::LABEL)
}

/// `KEY=value` lines (Nightbase's release file).
fn key_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('=')).map(|v| v.trim().trim_matches('"').to_string()).filter(|v| !v.is_empty())
}

fn read_box(file: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()
}

fn pci_ids(root: &Path) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(root.join("sys/bus/pci/devices")) else { return out };
    for e in rd.flatten() {
        let (Some(v), Some(d)) = (read_trim(&e.path().join("vendor")), read_trim(&e.path().join("device"))) else { continue };
        let id = format!("{}:{}", v.trim_start_matches("0x"), d.trim_start_matches("0x")).to_ascii_lowercase();
        out.push((id, e.path().join("driver").exists()));
    }
    out
}

/// USB 3 from the box's firmware list: the controller is there, has a driver (ok), or has none because its firmware file is missing or for another reason.
fn usb3_of(root: &Path, boxd: &Value) -> Option<&'static str> {
    let list = boxd.get("firmware")?.as_array()?;
    let f = list.iter().find(|f| f.get("for").and_then(Value::as_str) == Some("usb"))?;
    let ids: Vec<String> = f.pointer("/probe/ids")?.as_array()?.iter().filter_map(|v| v.as_str().map(|s| s.to_ascii_lowercase())).collect();
    let present: Vec<(String, bool)> = pci_ids(root).into_iter().filter(|(id, _)| ids.contains(id)).collect();
    if present.is_empty() {
        // the controller is not on the bus at all: with no firmware it may not show up; the firmware file is then the only thing to judge by
        return Some("not_working");
    }
    if present.iter().all(|(_, bound)| *bound) {
        return Some("ok");
    }
    let have = f.get("install_as").and_then(Value::as_array).is_some_and(|a| !a.is_empty() && a.iter().filter_map(Value::as_str).all(|n| root.join("usr/lib/firmware").join(n).exists()));
    Some(if have { "not_working" } else { "no_firmware" })
}

/// What Nightbase recorded at this start (`nightbase-box-boot.service`): the antenna the running firmware uses. Null when the file is missing or unreadable.
fn running_antenna(root: &Path) -> Option<String> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(root.join("run/nightbase/boot-config.json")).ok()?).ok()?;
    v.get("antenna")?.as_str().map(str::to_string)
}

fn antenna_of(root: &Path, boxd: Option<&Value>, is_pi: bool, helper: bool, pending: bool) -> Option<Antenna> {
    let opts = boxd.and_then(|b| b.pointer("/boot_config/options/antenna")).and_then(Value::as_object);
    let Some(opts) = opts else { return is_pi.then(Antenna::default) };
    let options: Vec<String> = ANTENNAS.iter().filter(|a| opts.contains_key(**a)).map(|a| a.to_string()).collect();
    if options.is_empty() {
        return is_pi.then(Antenna::default);
    }
    let boot_file = boxd.and_then(|b| b.pointer("/boot_config/file")).and_then(Value::as_str).map(|f| root.join(f.trim_start_matches('/')));
    let text = boot_file.and_then(|f| std::fs::read_to_string(f).ok());
    let default = boxd.and_then(|b| b.pointer("/boot_config/defaults/antenna")).and_then(Value::as_str).map(str::to_string).filter(|d| options.contains(d));
    // the file holds one antenna line (Nightbase rewrites it whole): the option whose every line is in it. A readable file with none is the box's default.
    let choice = text.map(|t| {
        let lines: Vec<&str> = t.lines().map(str::trim).collect();
        options
            .iter()
            .find(|o| opts[o.as_str()].as_array().is_some_and(|a| !a.is_empty() && a.iter().filter_map(Value::as_str).all(|l| lines.contains(&l))))
            .cloned()
            .or_else(|| default.clone())
    });
    let choice = choice.flatten();
    // the boot file says one thing and the running system started with another: a restart is pending, whoever changed the file (Nightbase's record, when there is one, is the truth)
    let differs = matches!((running_antenna(root), choice.as_ref()), (Some(r), Some(c)) if options.contains(&r) && &r != c);
    Some(Antenna { options, choice, default, pending_restart: pending || differs, can_set: helper })
}

/// Everything the page shows, read from the system under `root` (a test gives a folder of fake files).
pub fn read_facts(root: &Path, box_file: &Path, pending_antenna: bool) -> Facts {
    let boxd = read_box(box_file);
    let is_pi = std::fs::read(root.join("proc/device-tree/model")).map(|b| String::from_utf8_lossy(&b).trim_end_matches('\0').starts_with("Raspberry Pi")).unwrap_or(false);
    let helper = root.join(HELPER).is_file();
    let model = boxd.as_ref().and_then(|b| b.get("name")).and_then(Value::as_str).map(|s| short(s.to_string())).or_else(|| read_trim(&root.join("proc/device-tree/model")).map(short));
    let memory_mb = read_trim(&root.join("proc/meminfo")).and_then(|t| t.lines().find_map(|l| l.strip_prefix("MemTotal:")?.split_whitespace().next()?.parse::<u64>().ok())).map(|kb| kb / 1024);
    let radio = boxd.as_ref().and_then(|b| b.get("radio"));
    let wifi_radio = radio.and_then(|r| r.get("wifi_interface")).and_then(Value::as_str).filter(|i| !i.is_empty() && i.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')).map(|i| if root.join("sys/class/net").join(i).exists() { "ok" } else { "not_working" });
    let bluetooth = radio.and_then(|r| r.get("bluetooth_chip")).map(|_| if std::fs::read_dir(root.join("sys/class/bluetooth")).is_ok_and(|mut d| d.next().is_some()) { "on" } else { "off" });
    let nb = read_trim(&root.join("etc/nightbase/release")).and_then(|t| key_value(&t, "NIGHTBASE_VERSION"));
    // SkyCtl OS's own file; any other install has none, and a file with no version in it says nothing
    let os = read_trim(&root.join("etc/skyctl-os/release")).and_then(|t| key_value(&t, "SKYCTL_OS_VERSION")).filter(|v| v != "unknown");
    Facts {
        model,
        box_id: boxd.as_ref().and_then(|b| b.get("id")).and_then(Value::as_str).map(|s| short(s.to_string())),
        verified_on_hardware: boxd.as_ref().and_then(|b| b.get("verified_on_hardware")).and_then(Value::as_bool),
        memory_mb,
        is_pi,
        usb3: boxd.as_ref().and_then(|b| usb3_of(root, b)),
        wifi_radio,
        bluetooth,
        antenna: antenna_of(root, boxd.as_ref(), is_pi, helper, pending_antenna),
        temperature_c: read_trim(&root.join("sys/class/thermal/thermal_zone0/temp")).and_then(|t| t.parse::<f64>().ok()).map(|m| (m / 100.0).round() / 10.0),
        nightbase: nb.map(short),
        skyctl_os: os.map(short),
        kernel: read_trim(&root.join("proc/sys/kernel/osrelease")).map(short),
        debian: read_trim(&root.join("etc/debian_version")).map(short),
        uptime_s: read_trim(&root.join("proc/uptime")).and_then(|t| t.split_whitespace().next()?.parse::<f64>().ok()).map(|s| s as u64),
        actions: Actions::default(),
        simulated: false,
    }
}

/// Whether polkit lets this process do `action` (asked of polkit itself: the rules folder is not readable by the service account). A yes is kept, a no is
/// asked again after a minute (polkit may not have loaded the package's rule when the server started).
fn permitted(action: &'static str) -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    static ASKED: Mutex<Vec<(&'static str, Instant, bool)>> = Mutex::new(Vec::new());
    let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, at, ok)) = asked.iter().find(|(a, _, _)| *a == action) {
        if *ok || at.elapsed() < Duration::from_secs(60) {
            return *ok;
        }
    }
    let ok = std::process::Command::new("pkcheck")
        .args(["--action-id", action, "--process", &std::process::id().to_string()])
        .stdin(std::process::Stdio::null())
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    asked.retain(|(a, _, _)| *a != action);
    asked.push((action, Instant::now(), ok));
    ok
}

/// The browser tests' stand-in: made-up facts, and what was asked written down. Nothing is run.
#[derive(Debug, Clone)]
pub struct Sim {
    pub facts: Facts,
    pub last_action: Option<Value>,
    /// Whether the antenna was changed since the (simulated) start.
    pub pending: bool,
}

fn sim_facts(kind: &str) -> Facts {
    let mut f = Facts {
        memory_mb: Some(3800),
        temperature_c: Some(52.5),
        nightbase: Some("0.0.0-sim".into()),
        kernel: Some("6.12.0-sim".into()),
        debian: Some("13.0-sim".into()),
        uptime_s: Some(5400),
        simulated: true,
        actions: Actions { restart: true, shutdown: true, ..Default::default() },
        ..Default::default()
    };
    if kind == "pi" {
        f.model = Some("Raspberry Pi 5 Model B (simulated)".into());
        f.is_pi = true;
        f.antenna = Some(Antenna::default());
    } else {
        f.model = Some("ZWO ASIAIR Plus (Raspberry Pi CM4) (simulated)".into());
        f.box_id = Some("asiair-plus-cm4".into());
        f.verified_on_hardware = Some(false);
        f.is_pi = true;
        f.usb3 = Some("ok");
        f.wifi_radio = Some("ok");
        f.bluetooth = Some("on");
        f.antenna = Some(Antenna { options: ANTENNAS.iter().map(|a| a.to_string()).collect(), choice: Some("external".into()), default: Some("external".into()), pending_restart: false, can_set: true });
    }
    f
}

enum Mode {
    Real { root: PathBuf, box_file: PathBuf },
    Sim(Mutex<Sim>),
}

pub struct Computer {
    mode: Mode,
}

impl Default for Computer {
    fn default() -> Self {
        // a unit test (and the route walk of the API shapes) sees an empty computer that may not restart: the same on every machine, and nothing it calls can reboot this one
        if cfg!(test) {
            return Computer::real(PathBuf::from("/nonexistent-skyctl-test-root"), PathBuf::from("/nonexistent-skyctl-test-root/box.json"));
        }
        Computer::real(PathBuf::from("/"), std::env::var_os("SKYCTL_BOX_FILE").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(crate::powerout::boxfile::DEFAULT_PATH)))
    }
}

impl Computer {
    pub fn real(root: PathBuf, box_file: PathBuf) -> Computer {
        Computer { mode: Mode::Real { root, box_file } }
    }

    /// `SKYCTL_COMPUTER_SIM=1` (an ASIAIR), `=pi` (a Raspberry Pi) for the browser tests; otherwise this computer.
    pub fn from_env() -> Computer {
        match std::env::var("SKYCTL_COMPUTER_SIM").ok().as_deref() {
            Some("1") | Some("true") | Some("asiair") => Computer { mode: Mode::Sim(Mutex::new(Sim { facts: sim_facts("asiair"), last_action: None, pending: false })) },
            Some("pi") => Computer { mode: Mode::Sim(Mutex::new(Sim { facts: sim_facts("pi"), last_action: None, pending: false })) },
            _ => Computer::default(),
        }
    }

    fn pending_now(config_file: &Path) -> bool {
        let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").map(|s| s.trim().to_string()).unwrap_or_default();
        !boot.is_empty() && crate::config::read(config_file).get(CONFIG_KEY).and_then(|v| v.get("antenna_changed_boot")).and_then(Value::as_str) == Some(boot.as_str())
    }

    fn facts(&self, config_file: &Path) -> Facts {
        match &self.mode {
            Mode::Real { root, box_file } => {
                let mut f = read_facts(root, box_file, Self::pending_now(config_file));
                if cfg!(test) {
                    f.actions.reason = Some("no_permission");
                } else if cfg!(target_os = "linux") {
                    f.actions.restart = permitted("org.freedesktop.login1.reboot");
                    f.actions.shutdown = permitted("org.freedesktop.login1.power-off");
                    if !f.actions.restart && !f.actions.shutdown {
                        f.actions.reason = Some("no_permission");
                    }
                } else {
                    f.actions.reason = Some("not_here");
                }
                f
            }
            Mode::Sim(s) => {
                let s = s.lock().unwrap_or_else(|e| e.into_inner());
                let mut f = s.facts.clone();
                if let Some(a) = f.antenna.as_mut() {
                    a.pending_restart = s.pending;
                }
                f
            }
        }
    }

    /// The facts with the interlocks of this status and the 12 V ports that are on.
    fn view(&self, config_file: &Path, s: &crate::status::Status, power: &crate::powerout::Power) -> Facts {
        let mut f = self.facts(config_file);
        f.actions.locked = lock_of(s);
        if let Some(p) = power.view(s) {
            f.actions.has_ports = !p.ports.is_empty();
            f.actions.ports_on = p.ports.iter().filter(|x| x.on).count() as u32;
        }
        f
    }

    fn write_antenna(&self, choice: &str, config_file: &Path) -> Result<(), (u16, &'static str)> {
        match &self.mode {
            Mode::Sim(s) => {
                let mut s = s.lock().unwrap_or_else(|e| e.into_inner());
                let Some(a) = s.facts.antenna.as_mut().filter(|a| a.options.iter().any(|o| o == choice)) else { return Err((409, "error.computer.no_antenna_choice")) };
                if !a.can_set {
                    return Err((409, "error.computer.no_helper"));
                }
                if a.choice.as_deref() != Some(choice) {
                    a.choice = Some(choice.to_string());
                    s.pending = true;
                }
                s.last_action = Some(json!({ "action": "antenna", "choice": choice }));
                Ok(())
            }
            Mode::Real { root, box_file } => {
                let before = read_facts(root, box_file, false);
                let Some(a) = before.antenna.filter(|a| a.options.iter().any(|o| o == choice)) else { return Err((409, "error.computer.no_antenna_choice")) };
                if !a.can_set {
                    return Err((409, "error.computer.no_helper"));
                }
                // the verb is the whole request: a unit name made from a choice this function just matched against the box's own list
                let unit = format!("nightbase-box@antenna-{choice}.service");
                log::info!("computer: Wi-Fi antenna: {choice}");
                let ok = std::process::Command::new("systemctl").args(["start", &unit]).stdin(std::process::Stdio::null()).output().map(|o| o.status.success()).unwrap_or(false);
                if !ok {
                    return Err((502, "error.computer.antenna_not_saved"));
                }
                // read it back: a helper that said yes and wrote nothing is not a change
                let after = read_facts(root, box_file, false).antenna.and_then(|a| a.choice);
                if after.is_some() && after.as_deref() != Some(choice) {
                    return Err((502, "error.computer.antenna_not_saved"));
                }
                if a.choice.as_deref() != Some(choice) {
                    let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").map(|s| s.trim().to_string()).unwrap_or_default();
                    // the person is told it takes effect after a restart; if this cannot be remembered the line is only missing after a restart of SkyCtl
                    if let Err(e) = crate::config::update(config_file, |m| {
                        m.insert(CONFIG_KEY.to_string(), json!({ "antenna_changed_boot": boot }));
                    }) {
                        log::warn!("{e}");
                    }
                }
                Ok(())
            }
        }
    }

    /// Restart or power off, a moment after the answer. A simulated box only writes it down.
    fn power_command(&self, verb: &'static str, ports_off: bool) {
        match &self.mode {
            Mode::Sim(s) => s.lock().unwrap_or_else(|e| e.into_inner()).last_action = Some(json!({ "action": verb, "ports_off_first": ports_off })),
            Mode::Real { .. } => {
                log::info!("computer: {verb} (ports off first: {ports_off})");
                std::thread::spawn(move || {
                    std::thread::sleep(DELAY);
                    match std::process::Command::new("systemctl").arg(verb).output() {
                        Ok(o) if o.status.success() => {}
                        Ok(o) => log::warn!("systemctl {verb} refused: {}", String::from_utf8_lossy(&o.stderr).trim()),
                        Err(e) => log::warn!("systemctl {verb}: {e}"),
                    }
                });
            }
        }
    }
}

fn refused(status: u16, key: &str, params: &[(&str, String)]) -> Response {
    let text = crate::msg::keyed(key, params);
    (StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_REQUEST), Json(crate::api::error_body(&text))).into_response()
}

fn bad_body(e: JsonRejection) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({ "error": e.body_text() }))).into_response()
}

fn lock_key(l: Lock) -> &'static str {
    match l {
        Lock::Recording => "error.computer.locked_recording",
        Lock::Slewing => "error.computer.locked_slewing",
        Lock::Guiding => "error.computer.locked_guiding",
        Lock::Flip => "error.computer.locked_flip",
        Lock::Run => "error.computer.locked_run",
    }
}

fn status_of(st: &AppState) -> crate::status::Status {
    let mut s = st.engine.status_now();
    crate::night::stamp(&mut s, &st.opts.night);
    s
}

pub async fn get(State(st): State<AppState>) -> Response {
    let s = status_of(&st);
    let (c, cfg, power) = (st.opts.computer.clone(), st.storage.config_file().to_path_buf(), st.opts.power.clone());
    match tokio::task::spawn_blocking(move || c.view(&cfg, &s, &power)).await {
        Ok(f) => Json(f).into_response(),
        Err(_) => refused(500, "error.computer.not_available", &[]),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AntennaBody {
    pub choice: String,
}

pub async fn antenna(State(st): State<AppState>, body: Result<Json<AntennaBody>, JsonRejection>) -> Response {
    let Json(b) = match body {
        Ok(b) => b,
        Err(e) => return bad_body(e),
    };
    if !ANTENNAS.contains(&b.choice.as_str()) {
        return refused(400, "error.computer.bad_antenna", &[]);
    }
    let (c, cfg) = (st.opts.computer.clone(), st.storage.config_file().to_path_buf());
    let choice = b.choice.clone();
    let done = tokio::task::spawn_blocking(move || c.write_antenna(&choice, &cfg)).await;
    match done {
        Ok(Ok(())) => get(State(st)).await,
        Ok(Err((status, key))) => refused(status, key, &[]),
        Err(_) => refused(500, "error.computer.antenna_not_saved", &[]),
    }
}

async fn power_action(st: AppState, verb: &'static str, ports_off: bool) -> Response {
    let s = status_of(&st);
    let (c, cfg, power) = (st.opts.computer.clone(), st.storage.config_file().to_path_buf(), st.opts.power.clone());
    let facts = {
        let (c, s, power) = (c.clone(), s.clone(), power.clone());
        match tokio::task::spawn_blocking(move || c.view(&cfg, &s, &power)).await {
            Ok(f) => f,
            Err(_) => return refused(500, "error.computer.not_available", &[]),
        }
    };
    let offered = if verb == "reboot" { facts.actions.restart } else { facts.actions.shutdown };
    if !offered {
        return refused(409, "error.computer.not_available", &[]);
    }
    // the same interlocks as the 12 V ports: never while the telescope works
    if let Some(l) = facts.actions.locked {
        return refused(409, lock_key(l), &[]);
    }
    // the ports first, one at a time, before anything is powered off: a port that will not switch off stops the shut down (the person asked for the ports off)
    if ports_off && verb == "poweroff" {
        if let Some(v) = power.view(&s) {
            for p in v.ports.iter().filter(|p| p.on) {
                if let Err(r) = power.switch(p.id.clone(), Switch { on: Some(false), duty: None }).await {
                    let text = crate::msg::keyed("error.computer.ports_off_failed", &[("number", p.number.to_string()), ("message", crate::msg::render(r.key, &r.params))]);
                    return (StatusCode::BAD_GATEWAY, Json(crate::api::error_body(&text))).into_response();
                }
            }
        }
    }
    c.power_command(verb, ports_off && verb == "poweroff");
    (StatusCode::ACCEPTED, Json(json!({ "ok": true, "action": if verb == "reboot" { "restart" } else { "shutdown" }, "ports_off_first": ports_off && verb == "poweroff" }))).into_response()
}

pub async fn restart(State(st): State<AppState>) -> Response {
    power_action(st, "reboot", false).await
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ShutdownBody {
    /// Switch every 12 V port that is on off before powering off (default: leave them).
    #[serde(default)]
    pub ports_off_first: bool,
}

pub async fn shutdown(State(st): State<AppState>, body: Result<Json<ShutdownBody>, JsonRejection>) -> Response {
    let b = match body {
        Ok(Json(b)) => b,
        // an empty body is "leave the ports"
        Err(JsonRejection::MissingJsonContentType(_)) => ShutdownBody::default(),
        Err(e) => return bad_body(e),
    };
    power_action(st, "poweroff", b.ports_off_first).await
}

#[derive(Deserialize, Default)]
pub struct SimBody {
    /// `asiair` or `pi`: the made-up computer to be.
    pub kind: Option<String>,
    pub verified_on_hardware: Option<bool>,
    pub usb3: Option<String>,
    pub wifi_radio: Option<String>,
    /// Nightbase's helper is there or not.
    pub helper: Option<bool>,
    /// Restart and Shut down are offered or not.
    pub actions: Option<bool>,
    pub antenna: Option<String>,
}

/// Test hook: change the simulated computer, and answer with it and what was last asked (`last_action`).
pub async fn sim_hook(State(st): State<AppState>, body: Result<Json<SimBody>, JsonRejection>) -> Response {
    let Json(b) = match body {
        Ok(b) => b,
        Err(e) => return bad_body(e),
    };
    let Mode::Sim(sim) = &st.opts.computer.mode else {
        return (StatusCode::CONFLICT, Json(json!({ "error": "this server has no simulated computer (SKYCTL_COMPUTER_SIM)" }))).into_response();
    };
    let mut s = sim.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(k) = &b.kind {
        s.facts = sim_facts(k);
        s.pending = false;
        s.last_action = None;
    }
    if let Some(v) = b.verified_on_hardware {
        s.facts.verified_on_hardware = Some(v);
    }
    let word = |v: &Option<String>, ok: &[&'static str]| v.as_deref().and_then(|x| ok.iter().find(|o| **o == x).copied());
    if let Some(v) = word(&b.usb3, &["ok", "no_firmware", "not_working"]) {
        s.facts.usb3 = Some(v);
    }
    if let Some(v) = word(&b.wifi_radio, &["ok", "not_working"]) {
        s.facts.wifi_radio = Some(v);
    }
    if let Some(h) = b.helper {
        if let Some(a) = s.facts.antenna.as_mut() {
            a.can_set = h;
        }
    }
    if let Some(a) = b.actions {
        s.facts.actions.restart = a;
        s.facts.actions.shutdown = a;
        s.facts.actions.reason = (!a).then_some("no_permission");
    }
    if let (Some(c), Some(a)) = (b.antenna.as_deref(), s.facts.antenna.as_mut()) {
        if a.options.iter().any(|o| o == c) {
            a.choice = Some(c.to_string());
        }
    }
    Json(json!({ "last_action": s.last_action, "pending": s.pending, "facts": s.facts })).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let d = std::env::temp_dir().join(format!("skyctl-computer-{name}-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    /// A box.json shaped like Nightbase's `asiair-plus-cm4` (only the parts this module reads; made up, nothing of a real unit).
    const BOX: &str = r#"{"schema_version":1,"id":"asiair-plus-cm4","name":"ZWO ASIAIR Plus (Raspberry Pi CM4)","verified_on_hardware":false,
      "firmware":[{"seed_name":"renesas_usb_fw.mem","install_as":["renesas_usb_fw.mem"],"for":"usb","required":false,"probe":{"bus":"pci","ids":["1912:0014","1912:0015"]}}],
      "boot_config":{"file":"/boot/firmware/nightbase-user.txt","defaults":{"antenna":"external"},"options":{"antenna":{"internal":["dtparam=ant1"],"external":["dtparam=ant2"]}}},
      "radio":{"wifi_interface":"wlan0","bluetooth_chip":"x"}}"#;

    #[test]
    fn nightbases_description_is_read_and_nothing_is_invented() {
        let root = tmp("box");
        put(&root, "box.json", BOX);
        put(&root, "boot/firmware/nightbase-user.txt", "# nightbase\ndtparam=ant1\n");
        put(&root, "etc/nightbase/release", "NIGHTBASE_BOX=asiair-plus-cm4\nNIGHTBASE_VERSION=0.3.1\n");
        put(&root, "proc/meminfo", "MemTotal:        3884032 kB\n");
        put(&root, "sys/class/thermal/thermal_zone0/temp", "51234\n");
        put(&root, "sys/class/net/wlan0/address", "x");
        let f = read_facts(&root, &root.join("box.json"), false);
        assert_eq!(f.model.as_deref(), Some("ZWO ASIAIR Plus (Raspberry Pi CM4)"));
        assert_eq!(f.verified_on_hardware, Some(false));
        assert_eq!(f.memory_mb, Some(3793));
        assert_eq!(f.temperature_c, Some(51.2));
        assert_eq!(f.nightbase.as_deref(), Some("0.3.1"));
        assert_eq!(f.wifi_radio, Some("ok"));
        assert_eq!(f.bluetooth, Some("off"));
        let a = f.antenna.unwrap();
        assert_eq!((a.options.as_slice(), a.choice.as_deref(), a.can_set), (&["internal".to_string(), "external".to_string()][..], Some("internal"), false));
        // what the system does not say is null
        assert_eq!((f.kernel, f.debian, f.uptime_s), (None, None, None));
    }

    #[test]
    fn the_skyctl_os_version_is_read_when_there_is_one_and_is_null_otherwise() {
        let root = tmp("os");
        put(&root, "box.json", BOX);
        assert_eq!(read_facts(&root, &root.join("box.json"), false).skyctl_os, None);
        put(&root, "etc/skyctl-os/release", "SKYCTL_OS_VERSION=0.1.0-beta.4\nSKYCTL_VERSION=1.0.0~beta5-1\n");
        assert_eq!(read_facts(&root, &root.join("box.json"), false).skyctl_os.as_deref(), Some("0.1.0-beta.4"));
        put(&root, "etc/skyctl-os/release", "SKYCTL_OS_VERSION=unknown\n");
        assert_eq!(read_facts(&root, &root.join("box.json"), false).skyctl_os, None);
        put(&root, "etc/skyctl-os/release", "\u{0}garbage\n");
        assert_eq!(read_facts(&root, &root.join("box.json"), false).skyctl_os, None);
    }

    #[test]
    fn a_restart_is_pending_when_the_boot_file_differs_from_what_nightbase_recorded_at_start() {
        let root = tmp("running");
        put(&root, "box.json", BOX);
        put(&root, "boot/firmware/nightbase-user.txt", "dtparam=ant1\n");
        // no record (an older Nightbase): nothing is claimed
        assert!(!read_facts(&root, &root.join("box.json"), false).antenna.unwrap().pending_restart);
        put(&root, "run/nightbase/boot-config.json", r#"{"antenna":"internal"}"#);
        assert!(!read_facts(&root, &root.join("box.json"), false).antenna.unwrap().pending_restart);
        put(&root, "run/nightbase/boot-config.json", r#"{"antenna":"external"}"#);
        assert!(read_facts(&root, &root.join("box.json"), false).antenna.unwrap().pending_restart);
        // a record that is not one of the box's choices, or not JSON, is ignored
        put(&root, "run/nightbase/boot-config.json", r#"{"antenna":"both"}"#);
        assert!(!read_facts(&root, &root.join("box.json"), false).antenna.unwrap().pending_restart);
        put(&root, "run/nightbase/boot-config.json", "{");
        assert!(!read_facts(&root, &root.join("box.json"), false).antenna.unwrap().pending_restart);
    }

    #[test]
    fn a_boot_file_with_no_antenna_line_is_the_boxs_default_and_an_unreadable_one_is_unknown() {
        let root = tmp("default");
        put(&root, "box.json", BOX);
        put(&root, "boot/firmware/nightbase-user.txt", "# nothing\n");
        assert_eq!(read_facts(&root, &root.join("box.json"), false).antenna.unwrap().choice.as_deref(), Some("external"));
        std::fs::remove_file(root.join("boot/firmware/nightbase-user.txt")).unwrap();
        assert_eq!(read_facts(&root, &root.join("box.json"), false).antenna.unwrap().choice, None);
    }

    #[test]
    fn the_usb_3_controller_is_judged_by_its_driver_and_its_firmware_file() {
        let root = tmp("usb");
        put(&root, "box.json", BOX);
        // not on the bus at all
        assert_eq!(read_facts(&root, &root.join("box.json"), false).usb3, Some("not_working"));
        // there, with no driver and no firmware file
        put(&root, "sys/bus/pci/devices/0000:01:00.0/vendor", "0x1912\n");
        put(&root, "sys/bus/pci/devices/0000:01:00.0/device", "0x0014\n");
        assert_eq!(read_facts(&root, &root.join("box.json"), false).usb3, Some("no_firmware"));
        // the file is there but the driver did not bind
        put(&root, "usr/lib/firmware/renesas_usb_fw.mem", "x");
        assert_eq!(read_facts(&root, &root.join("box.json"), false).usb3, Some("not_working"));
        // bound
        std::fs::create_dir_all(root.join("sys/bus/pci/devices/0000:01:00.0/driver")).unwrap();
        assert_eq!(read_facts(&root, &root.join("box.json"), false).usb3, Some("ok"));
    }

    #[test]
    fn a_computer_with_no_description_says_only_what_it_knows() {
        let root = tmp("none");
        let f = read_facts(&root, &root.join("absent.json"), false);
        assert_eq!((f.model, f.box_id, f.verified_on_hardware, f.usb3, f.wifi_radio, f.bluetooth, f.antenna), (None, None, None, None, None, None, None));
        // a Raspberry Pi with no description has an antenna row with no choices
        put(&root, "proc/device-tree/model", "Raspberry Pi 5 Model B Rev 1.0\0");
        let f = read_facts(&root, &root.join("absent.json"), false);
        assert_eq!(f.model.as_deref(), Some("Raspberry Pi 5 Model B Rev 1.0"));
        assert_eq!(f.antenna, Some(Antenna::default()));
    }

    #[test]
    fn the_helper_makes_the_choice_settable() {
        let root = tmp("helper");
        put(&root, "box.json", BOX);
        put(&root, HELPER, "#!/bin/sh\n");
        assert!(read_facts(&root, &root.join("box.json"), true).antenna.is_some_and(|a| a.can_set && a.pending_restart));
    }

    #[test]
    fn the_simulated_antenna_changes_and_waits_for_a_restart() {
        let c = Computer { mode: Mode::Sim(Mutex::new(Sim { facts: sim_facts("asiair"), last_action: None, pending: false })) };
        let cfg = tmp("sim").join("cfg.json");
        assert!(c.write_antenna("bogus", &cfg).is_err());
        c.write_antenna("internal", &cfg).unwrap();
        let a = c.facts(&cfg).antenna.unwrap();
        assert_eq!((a.choice.as_deref(), a.pending_restart), (Some("internal"), true));
        let pi = Computer { mode: Mode::Sim(Mutex::new(Sim { facts: sim_facts("pi"), last_action: None, pending: false })) };
        assert_eq!(pi.write_antenna("internal", &cfg).unwrap_err().0, 409);
    }
}
