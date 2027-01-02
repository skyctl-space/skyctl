//! The 12 V power outputs of a box that declares them (ADR 0095). One thread, `powerout`, owns the outputs and is the only thing that writes them;
//! the engine never touches them. It reads the engine's status for the interlocks, and publishes what the kernel holds.
//!
//! Nothing here switches a port by itself: a start, a stop, a crash or a restart of SkyCtl leaves every port as it is. What a port does when the box
//! gets power is the box's own file ([`boot`]), applied by the box before SkyCtl runs.

pub mod boot;
pub mod boxfile;
pub mod routes;

use crate::status::Status;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use skyctl_core::powerout::{PowerOutputs, SimOutputs, SysfsPwm};
use skyctl_core::{clean_text, OutputState, TextLimit};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The key of the names, roles and heater levels in the settings file.
const CONFIG_KEY: &str = "power_outputs";
/// The longest name a port is given.
const NAME_CHARS: usize = 40;
/// How often the outputs are read again: another program (the computer's own command line) may switch them.
const REFRESH: Duration = Duration::from_secs(2);

/// What a port is used for. It decides what is locked while the telescope works, and which ports dim.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Mount,
    Camera,
    DewHeater,
    Other,
    #[default]
    None,
}

impl Role {
    /// A mount or a camera must not lose power while the telescope works.
    fn guarded(self) -> bool {
        matches!(self, Role::Mount | Role::Camera)
    }
}

/// Why a mount's or a camera's port cannot be switched off now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Lock {
    Recording,
    Slewing,
    Guiding,
    Flip,
    Run,
}

impl Lock {
    fn refusal_key(self) -> &'static str {
        match self {
            Lock::Recording => "error.power.locked_recording",
            Lock::Slewing => "error.power.locked_slewing",
            Lock::Guiding => "error.power.locked_guiding",
            Lock::Flip => "error.power.locked_flip",
            Lock::Run => "error.power.locked_run",
        }
    }
}

/// What the telescope is doing that a mount or a camera must not lose power in, from the status as the page gets it.
pub fn lock_of(s: &Status) -> Option<Lock> {
    let ran = |phase: &str| matches!(phase, "done" | "ended" | "stopped" | "failed");
    let polar = s.polar.as_ref().and_then(|p| p.get("state")).and_then(Value::as_str);
    if s.capture.state != "idle" || s.capture.plan.is_some() || s.capture.paused || s.capture.stopping.is_some() {
        Some(Lock::Recording)
    } else if s.flip.is_some() {
        Some(Lock::Flip)
    } else if s.plan_run.as_ref().is_some_and(|r| !ran(r.state))
        || s.filter_plan.as_ref().is_some_and(|p| p.phase == "running")
        || s.recentre.as_ref().is_some_and(|r| r.phase == "running")
        || s.star_focus.as_ref().is_some_and(|f| f.phase == "running")
    {
        Some(Lock::Run)
    } else if s.goto.is_some()
        || s.mount.as_ref().is_some_and(|m| m.slewing == Some(true))
        || polar.is_some_and(|p| !matches!(p, "idle" | "done" | "stopped" | "failed"))
    {
        Some(Lock::Slewing)
    } else if s.guiding.state != "off" || s.guide.as_ref().is_some_and(|g| g.state != "idle") {
        Some(Lock::Guiding)
    } else {
        None
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    name: Option<String>,
    role: Role,
    /// The heater power it was last on at, percent.
    level: Option<u8>,
    /// The heater power it starts at when set on at power-on (the computer's file holds none while it is off).
    boot_level: Option<u8>,
}

/// One port as the page and the API see it.
#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
pub struct PortStatus {
    /// The computer's own id (`dc1`): what the routes take.
    pub id: String,
    /// 1 for the first.
    pub number: u32,
    /// The name the person gave it; null: the page calls it "Port {number}".
    pub name: Option<String>,
    pub role: Role,
    pub on: bool,
    /// Percent of full power while on (100 unless it is a dew heater that was turned down); 0 while off.
    pub duty: u8,
    /// The heater power it comes back on at.
    pub level: u8,
    pub can_dim: bool,
    /// False when the computer's channel for it cannot be read: `on` then says nothing.
    pub available: bool,
    /// What it does when the computer gets power.
    pub boot_on: bool,
    pub boot_duty: u8,
    /// Why it cannot be switched off or turned down now; null when it can.
    pub locked: Option<Lock>,
}

/// `status.power_outputs` and `GET /api/power/outputs`.
#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
pub struct PowerOutputsStatus {
    pub ports: Vec<PortStatus>,
    /// False when the computer's boot file cannot be read: the boot states shown are then not known.
    pub boot_known: bool,
}

#[derive(Debug)]
pub struct Refusal {
    pub status: u16,
    pub key: &'static str,
    pub params: Vec<(&'static str, String)>,
}

fn refuse(status: u16, key: &'static str) -> Refusal {
    Refusal { status, key, params: vec![] }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Switch {
    pub on: Option<bool>,
    pub duty: Option<u8>,
    /// Not from the API: a switch that must not change what the port does at power-on (the ports switched off before a shut down come back as they were left).
    #[serde(skip)]
    pub keep_boot: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Empty text takes the name away.
    pub name: Option<String>,
    pub role: Option<Role>,
    pub boot_on: Option<bool>,
    pub boot_duty: Option<u8>,
}

enum Change {
    Switch(Switch),
    Settings(Settings),
}

type Reply = tokio::sync::oneshot::Sender<Result<PowerOutputsStatus, Refusal>>;
type StatusFn = Box<dyn Fn() -> Status + Send>;

struct Owner {
    ports: Vec<boxfile::Port>,
    outputs: Box<dyn PowerOutputs>,
    boot_config: PathBuf,
    config_file: PathBuf,
    status: StatusFn,
    shared: Arc<Mutex<PowerOutputsStatus>>,
}

impl Owner {
    fn saved(&self) -> BTreeMap<String, Saved> {
        crate::config::read(&self.config_file).get(CONFIG_KEY).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
    }

    fn save(&self, id: &str, s: &Saved) -> Result<(), Refusal> {
        crate::config::update(&self.config_file, |m| {
            let all = m.entry(CONFIG_KEY).or_insert_with(|| Value::Object(Map::new()));
            if let Some(all) = all.as_object_mut() {
                all.insert(id.to_string(), serde_json::to_value(s).unwrap_or_default());
            }
        })
        .map_err(|e| {
            log::warn!("{e}");
            refuse(500, "error.power.cannot_save")
        })
    }

    /// Reads everything again and publishes it.
    fn refresh(&mut self) -> PowerOutputsStatus {
        let saved = self.saved();
        let boot = boot::read(&self.boot_config);
        if let Err(e) = &boot {
            log::debug!("{e}");
        }
        let boot_known = boot.is_ok();
        let boot = boot.unwrap_or_default();
        let ports = self
            .ports
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let s = saved.get(&p.id).cloned().unwrap_or_default();
                let in_file = boot.get(&p.id).copied();
                let read = self.outputs.read(i);
                let available = read.is_ok();
                let state = read.unwrap_or(OutputState::OFF);
                let heater = s.role == Role::DewHeater && p.can_dim;
                let boot_on = in_file.is_some_and(|d| d > 0);
                // a heater starts at half power until the person says otherwise
                let boot_duty = in_file.filter(|d| *d > 0 && heater).unwrap_or(if heater { s.boot_level.unwrap_or(50) } else { 100 });
                PortStatus {
                    id: p.id.clone(),
                    number: i as u32 + 1,
                    name: s.name,
                    role: s.role,
                    on: state.on,
                    duty: state.duty,
                    level: if heater && state.on { state.duty } else if heater { s.level.unwrap_or(50) } else { 100 },
                    can_dim: p.can_dim,
                    available,
                    boot_on,
                    boot_duty,
                    locked: None,
                }
            })
            .collect();
        let now = PowerOutputsStatus { ports, boot_known };
        *self.shared.lock().unwrap_or_else(|e| e.into_inner()) = now.clone();
        now
    }

    fn index(&self, id: &str) -> Result<usize, Refusal> {
        self.ports.iter().position(|p| p.id == id).ok_or_else(|| refuse(404, "error.power.unknown_port"))
    }

    fn write(&mut self, i: usize, state: OutputState) -> Result<(), Refusal> {
        log::info!("power port {}: {}", self.ports[i].id, if state.on { format!("on at {} %", state.duty) } else { "off".into() });
        self.outputs.write(i, state).map_err(|e| self.driver_refusal(i, e))
    }

    /// A failed write is said in the log (it was not) and to the person, in a message of its own when the computer does not let SkyCtl write the port.
    fn driver_refusal(&self, i: usize, e: skyctl_core::Error) -> Refusal {
        log::warn!("power port {}: {e}", self.ports[i].id);
        match e {
            skyctl_core::Error::PowerDenied(m) => Refusal { status: 502, key: "error.power.denied", params: vec![("number", (i + 1).to_string()), ("message", m)] },
            e => Refusal { status: 502, key: "error.power.driver", params: vec![("message", e.to_string())] },
        }
    }

    fn switch(&mut self, id: &str, c: Switch) -> Result<(), Refusal> {
        let i = self.index(id)?;
        if c.duty.is_some_and(|d| !(1..=100).contains(&d)) {
            return Err(refuse(400, "error.power.duty_range"));
        }
        let mut s = self.saved().get(id).cloned().unwrap_or_default();
        let heater = s.role == Role::DewHeater && self.ports[i].can_dim;
        if c.duty.is_some_and(|d| d < 100) && !heater {
            return Err(refuse(400, "error.power.duty_not_heater"));
        }
        let now = self.outputs.read(i).map_err(|e| self.driver_refusal(i, e))?;
        let on = c.on.unwrap_or(now.on);
        let level = c.duty.unwrap_or(if !heater { 100 } else if now.on { now.duty } else { s.level.unwrap_or(50) });
        // less power than now on a mount's or camera's port: refused while the telescope works
        let less = now.on && (!on || level < now.duty);
        if less && s.role.guarded() {
            if let Some(lock) = lock_of(&(self.status)()) {
                return Err(Refusal { status: 409, key: lock.refusal_key(), params: vec![("number", (i + 1).to_string())] });
            }
        }
        if c.on.is_some() || now.on {
            // the port first: if the computer refuses, nothing is saved
            self.write(i, if on { OutputState::at(level) } else { OutputState::OFF })?;
            // then what the person left it at is what it comes back as after a power cut or a reboot (one control, one truth)
            let boot_level = if on { level } else { 0 };
            if !c.keep_boot {
                boot::write(&self.boot_config, id, boot_level).map_err(|e| {
                    log::warn!("power port {id}: {e}");
                    Refusal { status: 500, key: "error.power.state_not_saved", params: vec![("number", (i + 1).to_string())] }
                })?;
            }
        }
        // the heater's power is remembered for the next time it is switched on
        if heater && (s.level != Some(level) || on && s.boot_level != Some(level)) {
            s.level = Some(level);
            if on {
                s.boot_level = Some(level);
            }
            self.save(id, &s)?;
        }
        Ok(())
    }

    fn settings(&mut self, id: &str, c: Settings) -> Result<(), Refusal> {
        let i = self.index(id)?;
        if c.boot_duty.is_some_and(|d| !(1..=100).contains(&d)) {
            return Err(refuse(400, "error.power.duty_range"));
        }
        let mut s = self.saved().get(id).cloned().unwrap_or_default();
        let was = s.role;
        if let Some(role) = c.role {
            // or a lock could be taken off by saying the port is something else (a port that is off has nothing to protect)
            if was.guarded() && !role.guarded() && self.outputs.read(i).map_or(true, |n| n.on) {
                if let Some(lock) = lock_of(&(self.status)()) {
                    return Err(Refusal { status: 409, key: lock.refusal_key(), params: vec![("number", (i + 1).to_string())] });
                }
            }
            s.role = role;
        }
        if let Some(name) = &c.name {
            let name: String = clean_text(name, TextLimit::LABEL).chars().take(NAME_CHARS).collect();
            let name = name.trim().to_string();
            s.name = (!name.is_empty()).then_some(name);
        }
        let heater = s.role == Role::DewHeater && self.ports[i].can_dim;
        if c.boot_duty.is_some_and(|d| d < 100) && !heater {
            return Err(refuse(400, "error.power.duty_not_heater"));
        }
        // the box's file first: if it cannot be written, nothing is changed
        if c.boot_on.is_some() || c.boot_duty.is_some() || (c.role.is_some() && was != s.role) {
            let failed = |e: String| {
                log::warn!("{e}");
                refuse(500, "error.power.boot_not_saved")
            };
            let had = boot::read(&self.boot_config).map_err(failed)?.get(id).copied();
            let on = c.boot_on.unwrap_or(had.is_some_and(|d| d > 0));
            let level = if !heater { 100 } else { c.boot_duty.or(had.filter(|d| *d > 0 && was == Role::DewHeater)).or(s.boot_level).unwrap_or(50) };
            if heater {
                s.boot_level = Some(level);
            }
            // a change of role alone does not add a port to the file
            if had.is_some() || c.boot_on.is_some() {
                boot::write(&self.boot_config, id, if on { level } else { 0 }).map_err(failed)?;
            }
        }
        // a port that stops being a heater gets full power: a mount or a camera is never left on a fraction of it
        if !heater && self.outputs.read(i).is_ok_and(|n| n.on && n.duty < 100) {
            self.write(i, OutputState::at(100))?;
        }
        self.save(id, &s)
    }
}

/// The handle the HTTP side holds. The default is a computer with no power outputs: nothing is read, started or shown.
#[derive(Clone, Default)]
pub struct Power {
    inner: Option<Inner>,
}

#[derive(Clone)]
struct Inner {
    tx: Sender<(String, Change, Reply)>,
    shared: Arc<Mutex<PowerOutputsStatus>>,
}

impl Power {
    /// What this computer has: a simulated box (`SKYCTL_POWER_SIM=1`, four ports), or the computer its description declares (`SKYCTL_BOX_FILE`, default
    /// `/usr/share/nightbase/box.json`), or none.
    pub fn from_env(state_dir: &Path, config_file: &Path, status: impl Fn() -> Status + Send + 'static) -> Power {
        if std::env::var("SKYCTL_POWER_SIM").is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true")) {
            let ports: Vec<boxfile::Port> = (1..=4).map(|n| boxfile::Port { id: format!("dc{n}"), can_dim: true, path: PathBuf::new(), period_ns: 10_000_000 }).collect();
            let boot_config = state_dir.join("power-sim.toml");
            // a simulated box starts as a box does: with its boot states
            let boot = boot::read(&boot_config).unwrap_or_default();
            let states = ports.iter().map(|p| OutputState::at(boot.get(&p.id).copied().unwrap_or(0))).collect();
            return Power::start(ports, Box::new(SimOutputs::new(states)), boot_config, config_file.to_path_buf(), status);
        }
        let file = std::env::var_os("SKYCTL_BOX_FILE").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(boxfile::DEFAULT_PATH));
        match boxfile::load(&file) {
            Some(b) => {
                log::info!("{} power outputs ({})", b.ports.len(), b.id);
                let outputs = SysfsPwm::new(b.ports.iter().map(|p| (p.path.clone(), p.period_ns)).collect());
                Power::start(b.ports, Box::new(outputs), boot::resolve(Path::new(boxfile::BOOT_CONFIG), Path::new(boxfile::BOOT_CONFIG_OLD)), config_file.to_path_buf(), status)
            }
            None => Power::default(),
        }
    }

    pub fn start(ports: Vec<boxfile::Port>, outputs: Box<dyn PowerOutputs>, boot_config: PathBuf, config_file: PathBuf, status: impl Fn() -> Status + Send + 'static) -> Power {
        let shared = Arc::new(Mutex::new(PowerOutputsStatus { ports: Vec::new(), boot_known: true }));
        let mut owner = Owner { ports, outputs, boot_config, config_file, status: Box::new(status), shared: shared.clone() };
        owner.refresh();
        let (tx, rx) = channel::<(String, Change, Reply)>();
        std::thread::Builder::new()
            .name("powerout".into())
            .spawn(move || loop {
                match rx.recv_timeout(REFRESH) {
                    Ok((id, change, reply)) => {
                        let done = match change {
                            Change::Switch(c) => owner.switch(&id, c),
                            Change::Settings(c) => owner.settings(&id, c),
                        };
                        let now = owner.refresh();
                        let _ = reply.send(done.map(|()| with_locks(now, &(owner.status)())));
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        owner.refresh();
                    }
                    // the server is going: the outputs stay as they are
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            })
            .expect("the powerout thread");
        Power { inner: Some(Inner { tx, shared }) }
    }

    /// The ports with their locks for this status; `None` on a computer with no power outputs.
    pub fn view(&self, s: &Status) -> Option<PowerOutputsStatus> {
        let i = self.inner.as_ref()?;
        Some(with_locks(i.shared.lock().unwrap_or_else(|e| e.into_inner()).clone(), s))
    }

    async fn send(&self, id: String, change: Change) -> Result<PowerOutputsStatus, Refusal> {
        let i = self.inner.as_ref().ok_or_else(|| refuse(404, "error.power.none"))?;
        let (reply, rx) = tokio::sync::oneshot::channel();
        i.tx.send((id, change, reply)).map_err(|_| refuse(500, "error.power.stopped"))?;
        // a write of a sysfs file returns at once; a box whose kernel does not is said, not waited for
        match tokio::time::timeout(Duration::from_secs(5), rx).await {
            Ok(Ok(r)) => r,
            _ => Err(refuse(504, "error.power.stopped")),
        }
    }

    pub async fn switch(&self, id: String, c: Switch) -> Result<PowerOutputsStatus, Refusal> {
        self.send(id, Change::Switch(c)).await
    }

    pub async fn configure(&self, id: String, c: Settings) -> Result<PowerOutputsStatus, Refusal> {
        self.send(id, Change::Settings(c)).await
    }
}

fn with_locks(mut v: PowerOutputsStatus, s: &Status) -> PowerOutputsStatus {
    let lock = lock_of(s);
    for p in &mut v.ports {
        p.locked = if p.role.guarded() && p.on { lock } else { None };
    }
    v
}

pub fn stamp(s: &mut Status, p: &Power) {
    s.power_outputs = p.view(s);
}

#[cfg(test)]
mod tests;
