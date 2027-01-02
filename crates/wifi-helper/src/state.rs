//! What the helper remembers between runs, in `/var/lib/skyctl-wifi/` on the internal disk (never the capture drive; root's own folder, because the app's account owns `/var/lib/skyctl` and could swap anything inside it): `config.json` (what the
//! person chose, no secret), `state.json` (the trial, the running hotspot, the last event; no secret) and `lkg/` (the last known good: copies of the
//! keyfiles a trial will touch, root-only). Deadlines are monotonic milliseconds under a boot id, never the wall clock.

use crate::error::{HelperError, Result};
use crate::model::{Mode, StartRule};
use crate::sys::{write_atomic, Paths};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ClientCfg {
    pub profile: String,
    pub ssid: String,
    pub autoconnect: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HotspotCfg {
    pub profile: String,
    pub ssid: String,
    pub band: String,
    pub start_rule: StartRule,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Config {
    pub mode: Mode,
    pub lock_24: bool,
    pub client: Option<ClientCfg>,
    pub hotspot: Option<HotspotCfg>,
    pub rescue: bool,
    pub confirm_minutes: u32,
}

impl Default for Config {
    fn default() -> Self {
        Config { mode: Mode::Client, lock_24: false, client: None, hotspot: None, rescue: true, confirm_minutes: 5 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Fin {
    pub profile: String,
    pub autoconnect: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Trial {
    pub id: String,
    pub boot_id: String,
    pub started_ms: u64,
    pub deadline_ms: u64,
    pub summary: String,
    /// The autoconnect values the profiles get when the change is kept (they are written `false` during the trial).
    pub finalize: Vec<Fin>,
    /// Profiles that must be up for *Keep* to be honest.
    pub planned_up: Vec<String>,
    pub created_ap0: bool,
    /// The configuration that becomes the saved one when kept.
    pub new_config: Config,
    /// The client profile this change replaces (a box knows ONE network, ADR 0103): deleted once the change is kept, never before, so a way back
    /// finds it as it was. Never the hotspot's profile.
    #[serde(default)]
    pub remove: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HotspotRun {
    pub boot_id: String,
    pub iface: String,
    pub profile: String,
    pub deadline_ms: Option<u64>,
    pub rescue: bool,
    /// The client connection this radio had before the hotspot took it (without dual mode), to rejoin.
    pub previous: Option<String>,
    /// Dual mode: the channel the hotspot was last started on, which follows the network's.
    #[serde(default)]
    pub channel: Option<u32>,
    /// How many times the follower moved this hotspot to another channel.
    #[serde(default)]
    pub rechannelled: u32,
}

/// Why a hotspot that should be on is waiting.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Waiting {
    /// The network is on a channel where an access point is not allowed (radar, no-IR, disabled in this country).
    Channel,
    /// The radio refused to start it on the network's channel.
    Failed,
    /// The network did not come back while the hotspot was on: the radio is left to it for a moment.
    Client,
    /// It was on (or starts by itself) and did not start, after a change went back or at boot: tried until it is back.
    Restore,
}

/// A hotspot that is off for now and that the follower will bring back: the person did not turn it off.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Suspended {
    pub boot_id: String,
    pub profile: String,
    pub deadline_ms: Option<u64>,
    pub rescue: bool,
    pub reason: Waiting,
    /// The channel the network was on (for `client`: the hotspot's own last channel).
    pub channel: Option<u32>,
    pub since_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LastEvent {
    /// `kept`, `reverted`
    pub kind: String,
    /// `person`, `timer`, `boot`
    pub by: String,
    pub trial_id: String,
}

/// Why the box did not join its client network at this start (recorded so the Settings page can say it to a person who came in through the hotspot).
/// No name and no password: the page names the network from the config.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ClientJoin {
    pub boot_id: String,
    /// `password` (refused), `not_found` (no such network in reach), `no_dhcp` (joined, no address), `never_tried` (nothing could be attempted), `other`.
    pub reason: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct State {
    /// The last join attempt of this boot that failed; cleared when the network is joined or the person changes it.
    #[serde(default)]
    pub client_join: Option<ClientJoin>,
    pub trial: Option<Trial>,
    pub hotspot: Option<HotspotRun>,
    #[serde(default)]
    pub suspended: Option<Suspended>,
    pub last: Option<LastEvent>,
    /// The last idempotency id and the answer it got, so the same request twice is one change.
    pub last_request: Option<(String, serde_json::Value)>,
}

pub fn load_config(paths: &Paths) -> Config {
    std::fs::read_to_string(paths.config()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn save_config(paths: &Paths, c: &Config) -> Result<()> {
    write_atomic(&paths.config(), &serde_json::to_string_pretty(c).unwrap(), 0o644)?;
    Ok(())
}

pub fn load_state(paths: &Paths) -> State {
    std::fs::read_to_string(paths.state()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn save_state(paths: &Paths, s: &State) -> Result<()> {
    write_atomic(&paths.state(), &serde_json::to_string_pretty(s).unwrap(), 0o644)?;
    Ok(())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LkgManifest {
    /// Keyfile names that existed before the change (their copies are in `lkg/files/`).
    pub files: Vec<String>,
    /// Keyfile names the change created: a revert deletes them.
    pub created: Vec<String>,
    /// Connections that were active, as (name, device): a revert brings them up again.
    pub active: Vec<(String, String)>,
    pub config_present: bool,
    /// The hotspot that was running before the change, and how many minutes of it were left (`None`: until turned off): a revert starts it again properly.
    #[serde(default)]
    pub hotspot: Option<HotspotRun>,
    #[serde(default)]
    pub hotspot_minutes_left: Option<u32>,
}

pub fn lkg_files(paths: &Paths) -> PathBuf {
    paths.lkg_dir().join("files")
}

pub fn load_manifest(paths: &Paths) -> Option<LkgManifest> {
    std::fs::read_to_string(paths.lkg_dir().join("manifest.json")).ok().and_then(|s| serde_json::from_str(&s).ok())
}

pub fn save_manifest(paths: &Paths, m: &LkgManifest) -> Result<()> {
    write_atomic(&paths.lkg_dir().join("manifest.json"), &serde_json::to_string_pretty(m).unwrap(), 0o600)?;
    Ok(())
}

/// A name of the helper's own making: nothing but letters, digits, `.`, `_`, `-`.
pub fn check_name(n: &str) -> Result<()> {
    crate::model::validate_profile_name("profile", n).map_err(|_| HelperError::new("internal", "an unsafe profile name"))
}

/// Takes the last known good: copies the keyfiles `names` that exist and records the ones that do not. The old snapshot goes first, the new
/// manifest is written last, so a crash in between leaves either the old snapshot or no manifest (and then nothing was changed yet).
pub fn take_lkg(paths: &Paths, names: &[String], active: Vec<(String, String)>) -> Result<LkgManifest> {
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    let dir = paths.lkg_dir();
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(lkg_files(paths))?;
    #[cfg(unix)]
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    let mut m = LkgManifest { active, ..Default::default() };
    for n in names {
        check_name(n)?;
        let src = paths.nm_dir().join(format!("{n}.nmconnection"));
        match std::fs::read_to_string(&src) {
            Ok(text) => {
                write_atomic(&lkg_files(paths).join(format!("{n}.nmconnection")), &text, 0o600)?;
                m.files.push(n.clone());
            }
            Err(_) => m.created.push(n.clone()),
        }
    }
    if let Ok(c) = std::fs::read_to_string(paths.config()) {
        write_atomic(&dir.join("config.json"), &c, 0o600)?;
        m.config_present = true;
    }
    save_manifest(paths, &m)?;
    Ok(m)
}

pub fn drop_lkg(paths: &Paths) {
    let _ = std::fs::remove_dir_all(paths.lkg_dir());
}
