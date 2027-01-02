//! The verbs (ADR 0081). Every change to the live network is a transaction: the last known good is copied, the way back is scheduled, the trial is
//! written down, and only then the change is made. A change that fails half-way goes back at once; a process that is killed half-way is brought
//! back by the timer, or by the boot check if the box restarted. Nothing here trusts the wall clock.

use crate::error::{HelperError, Result};
use crate::infra::*;
use crate::keyfile::{self, ClientProfile, HotspotProfile, Radio as KfRadio, Security, AP_IFACE, HOTSPOT_PROFILE};
use crate::model::{Mode, NetworkPlan, Plan, Request, StartRule};
use crate::radio::{self, Radio};
use crate::state::*;
use crate::sys::{write_atomic, Ctx};
use serde_json::{json, Value};
use std::path::PathBuf;

mod follow;
pub use follow::{follow, tick, Memo, Tick};

pub const RESCUE_AFTER_MS: u64 = 90_000;
pub const RESCUE_MINUTES: u32 = 30;
/// How often an apply tries the dual hotspot, and for how long it may still begin another try (the app waits 150 s for an apply).
const HOTSPOT_TRIES: u32 = 3;
const HOTSPOT_TRY_MS: u64 = 60_000;

// ---------------------------------------------------------------------------------------------------------------------------------
// the lock and the entry point

struct Lock(#[allow(dead_code)] std::fs::File);

impl Lock {
    fn take(ctx: &Ctx) -> Result<Lock> {
        use std::os::fd::AsRawFd;
        let _ = std::fs::create_dir_all(ctx.paths.state_dir());
        let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(ctx.paths.lock())?;
        if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX) } != 0 {
            return Err(HelperError::new("io", "cannot lock the Wi-Fi state"));
        }
        Ok(Lock(f))
    }
}

/// Runs one verb. `req` is the validated request (or `None` for the verbs that need none). The answer is what the app reads.
pub fn run_verb(ctx: &Ctx, verb: &str, req: Option<&Request>) -> Result<Value> {
    if !crate::model::is_verb(verb) {
        return Err(HelperError::new("not_a_verb", "not a verb of this helper"));
    }
    if let Some(r) = req {
        r.validate(verb)?;
        ctx.add_secrets(r.secrets());
    }
    // the start unit's waiting (the rescue's 90 seconds, the client's channel) happens BEFORE the lock, so the app's own verbs are never held up by it
    if verb == "start" {
        // the installer's seed is adopted FIRST: the waiting below reads the hotspot's start rule, which does not exist before it (first boot)
        {
            let _lock = Lock::take(ctx)?;
            adopt_installer_hotspot(ctx)?;
        }
        join_client_first(ctx);
        prewait_start(ctx);
        ctx.client_wait_ms.set(0);
    }
    let _lock = Lock::take(ctx)?;
    // a retried request with the same id is the same change
    if let (Some(id), true) = (req.and_then(|r| r.id.as_ref()), matches!(verb, "apply" | "hotspot-on" | "hotspot-off" | "hotspot-extend" | "password" | "adopt" | "country" | "unblock")) {
        if let Some((last, ans)) = load_state(&ctx.paths).last_request {
            if &last == id {
                let mut a = ans;
                a["repeat"] = json!(true);
                return Ok(a);
            }
        }
    }
    let answer = match verb {
        "status" => status(ctx)?,
        "plan" => plan_verb(ctx, need_plan(req)?)?,
        "apply" => apply(ctx, need_plan(req)?, req.and_then(|r| r.id.clone()))?,
        "confirm" => confirm(ctx, req)?,
        "revert" => revert_verb(ctx, req.and_then(|r| r.who.clone()).unwrap_or_else(|| "person".into()), true)?,
        "revert-timer" => revert_timer(ctx)?,
        // for the package's prerm: the keyfiles of a pending trial go back, and the live network is not touched
        "revert-files" => {
            let r = do_revert(ctx, "package", false)?;
            json!({"ok": true, "reverted": r})
        }
        "scan" => scan(ctx)?,
        "hotspot-on" => hotspot_on_verb(ctx, req.and_then(|r| r.minutes), req.and_then(|r| r.id.clone()))?,
        "hotspot-off" => hotspot_off(ctx, false)?,
        "hotspot-expire" => hotspot_expire(ctx)?,
        "hotspot-extend" => hotspot_extend(ctx, req.and_then(|r| r.minutes))?,
        "password" => password(ctx, req.and_then(|r| r.password.clone()), req.and_then(|r| r.id.clone()))?,
        "reveal" => reveal(ctx)?,
        "country" => country(ctx, req.and_then(|r| r.country.clone()))?,
        "unblock" => {
            ctx.must("rfkill", &["unblock", "wifi"])?;
            json!({"ok": true})
        }
        "adopt" => adopt(ctx, req.and_then(|r| r.profile.clone()), req.and_then(|r| r.id.clone()))?,
        "own-names" => own_names(ctx, req.and_then(|r| r.names.clone()).unwrap_or_default())?,
        "boot" => boot(ctx)?,
        "start" => start(ctx)?,
        _ => return Err(HelperError::new("not_a_verb", "not a verb of this helper")),
    };
    if let Some(id) = req.and_then(|r| r.id.clone()) {
        if matches!(verb, "apply" | "hotspot-on" | "hotspot-off" | "hotspot-extend" | "password" | "adopt" | "country" | "unblock") {
            let mut st = load_state(&ctx.paths);
            let mut stored = answer.clone();
            if verb == "password" {
                // the new password is shown once: a repeat of the request must not repeat it
                stored = json!({"ok": true, "password_set": true});
            }
            st.last_request = Some((id, stored));
            save_state(&ctx.paths, &st)?;
        }
    }
    Ok(answer)
}

fn need_plan(req: Option<&Request>) -> Result<&Plan> {
    req.and_then(|r| r.plan.as_ref()).ok_or_else(|| HelperError::invalid("plan", "this verb needs a plan"))
}

fn need_radio(ctx: &Ctx) -> Result<Radio> {
    radio::managed_radio(ctx).ok_or_else(|| HelperError::new("no_radio", "this computer has no Wi-Fi radio that SkyCtl can manage"))
}

// ---------------------------------------------------------------------------------------------------------------------------------
// resolving a plan into the profiles it means

struct ClientEff {
    profile: String,
    ssid: String,
    content: String,
    autoconnect: bool,
    fixed_ip: Option<String>,
}

struct HotspotEff {
    profile: String,
    ssid: String,
    psk: String,
    band: String,
    start_rule: StartRule,
}

struct Eff {
    mode: Mode,
    lock_24: bool,
    client: Option<ClientEff>,
    hotspot: Option<HotspotEff>,
    rescue: bool,
    confirm_minutes: u32,
}

fn read_profile(ctx: &Ctx, name: &str) -> Option<String> {
    std::fs::read_to_string(ctx.paths.nm_dir().join(format!("{name}.nmconnection"))).ok()
}

fn client_eff(ctx: &Ctx, n: &NetworkPlan, lock_24: bool, mac: Option<&str>) -> ClientEff {
    let name = keyfile::client_profile_name(&n.ssid);
    let existing = read_profile(ctx, &name);
    let psk = n.password.clone().or_else(|| existing.as_deref().and_then(keyfile::psk_of));
    let dns: Vec<String> = n.address.as_ref().map(|a| a.dns.clone()).unwrap_or_default();
    let fixed = n.address.as_ref().map(|a| (a.address.as_str(), a.gateway.as_str(), dns.as_slice()));
    let content = keyfile::client_keyfile(&ClientProfile {
        name: &name,
        ssid: &n.ssid,
        security: match &psk {
            Some(p) => Security::Psk(p),
            None => Security::Open,
        },
        autoconnect: n.autoconnect,
        priority: n.priority.unwrap_or(0),
        lock_24,
        fixed,
        mac,
    });
    ClientEff { profile: name, ssid: n.ssid.clone(), content, autoconnect: n.autoconnect, fixed_ip: n.address.as_ref().map(|a| a.address.split('/').next().unwrap_or("").to_string()) }
}

fn resolve(ctx: &Ctx, plan: &Plan, old: &Config, radio: &Radio) -> Result<Eff> {
    let mac = radio.mac.as_deref();
    let client = match &plan.network {
        Some(n) => Some(client_eff(ctx, n, plan.lock_24, mac)),
        None => match &old.client {
            Some(c) => {
                let text = read_profile(ctx, &c.profile).ok_or_else(|| HelperError::invalid("plan.network", "the saved network is gone: send it again"))?;
                let content = keyfile::with_band(&text, if plan.lock_24 { Some("bg") } else { None });
                Some(ClientEff { profile: c.profile.clone(), ssid: c.ssid.clone(), content, autoconnect: c.autoconnect, fixed_ip: None })
            }
            None => None,
        },
    };
    if matches!(plan.mode, Mode::Client | Mode::Both) && client.is_none() {
        return Err(HelperError::invalid("plan.network", "this mode needs a network to join"));
    }
    let hotspot = match &plan.hotspot {
        Some(h) => {
            let existing = read_profile(ctx, HOTSPOT_PROFILE);
            let psk = h.password.clone().or_else(|| existing.as_deref().and_then(keyfile::psk_of)).ok_or_else(|| HelperError::invalid("plan.hotspot.password", "a new hotspot needs a password"))?;
            Some(HotspotEff {
                profile: HOTSPOT_PROFILE.into(),
                ssid: h.ssid.clone(),
                psk,
                band: h.band.clone().unwrap_or_else(|| "bg".into()),
                start_rule: h.start_rule.unwrap_or(StartRule::Manual),
            })
        }
        None => match &old.hotspot {
            Some(c) => {
                let text = read_profile(ctx, &c.profile).ok_or_else(|| HelperError::invalid("plan.hotspot", "the saved hotspot is gone: send it again"))?;
                let psk = keyfile::psk_of(&text).ok_or_else(|| HelperError::invalid("plan.hotspot.password", "the saved hotspot has no password: send one"))?;
                Some(HotspotEff { profile: c.profile.clone(), ssid: c.ssid.clone(), psk, band: c.band.clone(), start_rule: c.start_rule })
            }
            None => None,
        },
    };
    if matches!(plan.mode, Mode::Hotspot | Mode::Both) && hotspot.is_none() {
        return Err(HelperError::invalid("plan.hotspot", "this mode needs a hotspot"));
    }
    Ok(Eff {
        mode: plan.mode,
        lock_24: plan.lock_24,
        client,
        hotspot,
        rescue: plan.rescue.unwrap_or(old.rescue),
        confirm_minutes: plan.confirm_minutes.unwrap_or(5),
    })
}

fn band_of(channel: u32) -> &'static str {
    if channel > 14 {
        "a"
    } else {
        "bg"
    }
}

/// The hotspot's keyfile for the mode: in dual mode on the virtual `ap0` (bound by name, the channel of the client), else on the radio (bound by its permanent MAC).
fn hotspot_file(h: &HotspotEff, mode: Mode, radio: &Radio, channel: Option<u32>) -> String {
    let dual = mode == Mode::Both;
    keyfile::hotspot_keyfile(&HotspotProfile {
        name: &h.profile,
        ssid: &h.ssid,
        psk: &h.psk,
        band: match channel {
            Some(c) if dual => band_of(c),
            _ => &h.band,
        },
        channel,
        autoconnect: false,
        radio: if dual { KfRadio { mac: None, iface: Some(AP_IFACE) } } else { KfRadio { mac: radio.mac.as_deref(), iface: None } },
    })
}

/// "Never locked out": some way in must remain (Ethernet, a network that joins by itself, or a hotspot that starts by itself or as the rescue).
fn way_in_remains(eff: &Eff, ethernet: bool) -> bool {
    if ethernet {
        return true;
    }
    if matches!(eff.mode, Mode::Client | Mode::Both) && eff.client.as_ref().map(|c| c.autoconnect).unwrap_or(false) {
        return true;
    }
    match &eff.hotspot {
        Some(h) => matches!(eff.mode, Mode::Hotspot | Mode::Both) || h.start_rule != StartRule::Manual || eff.rescue,
        None => false,
    }
}

struct Checked {
    eff: Eff,
    radio: Radio,
    find_me: Vec<Value>,
}

fn check_plan(ctx: &Ctx, plan: &Plan, old: &Config) -> Result<Checked> {
    let radio = need_radio(ctx)?;
    let eff = resolve(ctx, plan, old, &radio)?;
    let wants_hotspot = matches!(eff.mode, Mode::Hotspot | Mode::Both);
    if wants_hotspot || plan.hotspot_minutes.is_some() {
        check_hotspot_possible(ctx, &radio)?;
    }
    if eff.mode == Mode::Both {
        let cap = radio::dual_capability(ctx, &radio);
        if !cap.available {
            return Err(HelperError::new("dual_not_available", cap.why_not.unwrap_or("unknown")));
        }
        if !eff.lock_24 {
            if let (Some((ch, mhz)), Some(info)) = (radio::client_channel(ctx, &radio), radio::phy_info(ctx, &radio)) {
                if let Some(why) = radio::ap_channel_problem(&radio::parse_phy_channels(&info), ch, mhz) {
                    return Err(HelperError::new("ap_channel_not_allowed", why));
                }
            }
        }
    }
    if !way_in_remains(&eff, ethernet_up(ctx)) {
        return Err(HelperError::new("would_lock_out", "this would leave no way to reach the computer (no network, no hotspot, no Ethernet)"));
    }
    let mut find_me = Vec::new();
    if let Some(c) = &eff.client {
        if matches!(eff.mode, Mode::Client | Mode::Both) {
            find_me.push(json!({"kind": "network", "ssid": c.ssid, "address": c.fixed_ip}));
        }
    }
    if let (Some(h), true) = (&eff.hotspot, matches!(eff.mode, Mode::Hotspot | Mode::Both)) {
        find_me.push(json!({"kind": "hotspot", "ssid": h.ssid, "address": "10.42.0.1"}));
    }
    Ok(Checked { eff, radio, find_me })
}

fn check_hotspot_possible(ctx: &Ctx, radio: &Radio) -> Result<()> {
    if !hotspot_tools_present(ctx) {
        return Err(HelperError::new("tools_missing", "the hotspot needs the programs dnsmasq and nft: install the packages dnsmasq-base and nftables"));
    }
    match radio::country(ctx) {
        Some(c) if c != "00" => {}
        _ => return Err(HelperError::new("country_unset", "set the country first: the radio may not transmit as a hotspot until then")),
    }
    if let Some(info) = radio::phy_info(ctx, radio) {
        if !radio::phy_supports_ap(&info) {
            return Err(HelperError::new("no_ap_mode", "this Wi-Fi radio's driver does not offer access point mode"));
        }
    }
    Ok(())
}

fn plan_verb(ctx: &Ctx, plan: &Plan) -> Result<Value> {
    let old = load_config(&ctx.paths);
    let st = load_state(&ctx.paths);
    if st.trial.is_some() {
        return Err(HelperError::new("trial_pending", "keep or go back first"));
    }
    let c = check_plan(ctx, plan, &old)?;
    Ok(json!({"ok": true, "find_me": c.find_me, "confirm_minutes": c.eff.confirm_minutes}))
}

// ---------------------------------------------------------------------------------------------------------------------------------
// the transaction

fn seconds_left(ctx: &Ctx, t: &Trial) -> u64 {
    if t.boot_id != ctx.clock.boot_id() {
        return 0;
    }
    t.deadline_ms.saturating_sub(ctx.clock.mono_ms()) / 1000
}

/// LKG, the way back, the trial, in that order. Returns the trial that is now written.
#[allow(clippy::too_many_arguments)] // one transaction's whole description, called from five places
fn begin_change(ctx: &Ctx, id: &str, summary: &str, names: &[String], minutes: u32, new_config: Config, finalize: Vec<Fin>, planned_up: Vec<String>) -> Result<Trial> {
    let mut st = load_state(&ctx.paths);
    if st.trial.is_some() {
        return Err(HelperError::new("trial_pending", "keep or go back first"));
    }
    ctx.step("lkg")?;
    let mut manifest = take_lkg(&ctx.paths, names, active_connections(ctx))?;
    // a hotspot that waits to come back was on as far as the person knows: a way back brings it back too
    let on = st.hotspot.clone().or_else(|| {
        st.suspended.as_ref().filter(|w| w.boot_id == ctx.clock.boot_id()).map(|w| HotspotRun {
            boot_id: w.boot_id.clone(),
            iface: AP_IFACE.into(),
            profile: w.profile.clone(),
            deadline_ms: w.deadline_ms,
            rescue: w.rescue,
            previous: None,
            channel: w.channel,
            rechannelled: 0,
        })
    });
    if let Some(h) = on {
        let now = ctx.clock.mono_ms();
        manifest.hotspot_minutes_left = h.deadline_ms.map(|d| (d.saturating_sub(now) / 60_000 + 1) as u32);
        manifest.hotspot = Some(h);
        save_manifest(&ctx.paths, &manifest)?;
    }
    ctx.step("timer")?;
    schedule(ctx, REVERT_TIMER, minutes as u64 * 60, "revert-timer")?;
    ctx.step("state")?;
    let now = ctx.clock.mono_ms();
    let trial = Trial {
        id: id.to_string(),
        boot_id: ctx.clock.boot_id(),
        started_ms: now,
        deadline_ms: now + minutes as u64 * 60_000,
        summary: summary.to_string(),
        finalize,
        planned_up,
        created_ap0: false,
        new_config,
        remove: vec![],
    };
    st.trial = Some(trial.clone());
    st.client_join = None; // the person is changing the network: an old "could not join" is no longer the news
    save_state(&ctx.paths, &st)?;
    Ok(trial)
}

fn new_trial_id(ctx: &Ctx, req_id: Option<String>) -> String {
    let base = req_id.unwrap_or_else(|| format!("t{}", ctx.clock.mono_ms()));
    base.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').take(64).collect()
}

fn write_profile(ctx: &Ctx, name: &str, content: &str) -> Result<()> {
    check_name(name)?;
    write_atomic(&ctx.paths.nm_dir().join(format!("{name}.nmconnection")), content, 0o600)?;
    Ok(())
}

fn delete_profile(ctx: &Ctx, name: &str) -> Result<()> {
    check_name(name)?;
    let p: PathBuf = ctx.paths.nm_dir().join(format!("{name}.nmconnection"));
    match std::fs::remove_file(&p) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// During a trial the profiles never join by themselves: the final value is written when the change is kept.
fn trial_form(content: &str) -> String {
    keyfile::set(content, "connection", "autoconnect", "false")
}

fn apply(ctx: &Ctx, plan: &Plan, req_id: Option<String>) -> Result<Value> {
    let old = load_config(&ctx.paths);
    if load_state(&ctx.paths).trial.is_some() {
        return Err(HelperError::new("trial_pending", "keep or go back first"));
    }
    let Checked { eff, radio, find_me } = check_plan(ctx, plan, &old)?;
    let new_cfg = Config {
        mode: eff.mode,
        lock_24: eff.lock_24,
        client: eff.client.as_ref().map(|c| ClientCfg { profile: c.profile.clone(), ssid: c.ssid.clone(), autoconnect: c.autoconnect }),
        hotspot: eff.hotspot.as_ref().map(|h| HotspotCfg { profile: h.profile.clone(), ssid: h.ssid.clone(), band: h.band.clone(), start_rule: h.start_rule }),
        rescue: eff.rescue,
        confirm_minutes: eff.confirm_minutes,
    };
    // the files, as they will be once kept
    let live_channel = if eff.mode == Mode::Both { radio::client_channel(ctx, &radio).map(|c| c.0) } else { None };
    let mut files: Vec<(String, String)> = Vec::new();
    if let Some(c) = &eff.client {
        files.push((c.profile.clone(), c.content.clone()));
    }
    if let Some(h) = &eff.hotspot {
        files.push((h.profile.clone(), hotspot_file(h, eff.mode, &radio, live_channel)));
    }
    let unchanged = new_cfg == old
        && files.iter().all(|(n, c)| read_profile(ctx, n).as_deref() == Some(c.as_str()))
        && plan.hotspot_minutes.is_none()
        && state_matches_mode(ctx, eff.mode);
    if unchanged {
        return Ok(json!({"ok": true, "changed": false, "trial": null, "find_me": find_me}));
    }
    let names: Vec<String> = files.iter().map(|(n, _)| n.clone()).collect();
    let finalize: Vec<Fin> = eff
        .client
        .iter()
        .map(|c| Fin { profile: c.profile.clone(), autoconnect: c.autoconnect && matches!(eff.mode, Mode::Client | Mode::Both) })
        .chain(eff.hotspot.iter().map(|h| Fin { profile: h.profile.clone(), autoconnect: false }))
        .collect();
    let mut planned_up: Vec<String> = Vec::new();
    if matches!(eff.mode, Mode::Client | Mode::Both) {
        planned_up.extend(eff.client.iter().map(|c| c.profile.clone()));
    }
    if matches!(eff.mode, Mode::Hotspot | Mode::Both) {
        planned_up.extend(eff.hotspot.iter().map(|h| h.profile.clone()));
    }
    let summary = format!("mode {:?}", eff.mode);
    let tid = new_trial_id(ctx, req_id);
    // a box knows one client network: joining another one replaces the old profile (deleted when the change is kept, not before)
    let replaced: Vec<String> = match (&old.client, &new_cfg.client) {
        (Some(o), Some(n)) if o.profile != n.profile && o.profile != HOTSPOT_PROFILE && o.profile != keyfile::HOTSPOT_RADIO_PROFILE && check_name(&o.profile).is_ok() => vec![o.profile.clone()],
        _ => vec![],
    };
    let mut trial = begin_change(ctx, &tid, &summary, &names, eff.confirm_minutes, new_cfg, finalize, planned_up)?;
    if !replaced.is_empty() {
        trial.remove = replaced;
        let mut st = load_state(&ctx.paths);
        st.trial = Some(trial.clone());
        save_state(&ctx.paths, &st)?;
    }

    let result = (|| -> Result<()> {
        for (n, c) in &files {
            ctx.step("write")?;
            write_profile(ctx, n, &trial_form(c))?;
        }
        ctx.step("reload")?;
        nm_reload(ctx)?;
        bring_up(ctx, &eff, &radio, plan.hotspot_minutes)
    })();
    if let Err(e) = result {
        if e.code == "crashed" {
            return Err(e); // a killed process: the timer (or the boot check) brings it back
        }
        ctx.log(&format!("the change failed ({}), going back", e.code));
        let _ = do_revert(ctx, "error", true);
        return Err(e);
    }
    Ok(json!({"ok": true, "changed": true, "trial": {"id": trial.id, "seconds_left": seconds_left(ctx, &trial)}, "find_me": find_me}))
}

fn state_matches_mode(ctx: &Ctx, mode: Mode) -> bool {
    let st = load_state(&ctx.paths);
    match mode {
        Mode::Hotspot | Mode::Both => st.hotspot.is_some(),
        Mode::Client | Mode::Off => st.hotspot.is_none(),
    }
}

fn bring_up(ctx: &Ctx, eff: &Eff, radio: &Radio, hotspot_minutes: Option<u32>) -> Result<()> {
    match eff.mode {
        Mode::Client => {
            stop_hotspot_run(ctx, false)?;
            if let Some(c) = &eff.client {
                ctx.step("up-client")?;
                nm_up(ctx, &c.profile, None)?;
            }
        }
        Mode::Off => {
            stop_hotspot_run(ctx, false)?;
            for (name, dev) in active_connections(ctx) {
                if dev == radio.iface {
                    nm_down(ctx, &name);
                }
            }
        }
        Mode::Hotspot => {
            let h = eff.hotspot.as_ref().unwrap();
            ctx.step("up-hotspot")?;
            start_hotspot_on_radio(ctx, radio, &h.profile, hotspot_minutes, false)?;
        }
        Mode::Both => {
            let c = eff.client.as_ref().unwrap();
            let h = eff.hotspot.as_ref().unwrap();
            // the client may move to another band: the access point is off the one radio while it does
            if ap0_exists(ctx) {
                if let Some(run) = load_state(&ctx.paths).hotspot {
                    nm_down(ctx, &run.profile);
                }
                stop_dhcp(ctx);
                remove_ap0(ctx);
            }
            ctx.step("up-client")?;
            let start = ctx.clock.mono_ms();
            if let Err(e) = nm_up(ctx, &c.profile, None) {
                // a roam or a busy radio: once more before the change is given up
                ctx.log(&format!("the network did not join at the first try: {}", e.code));
                ctx.clock.sleep_ms(5000);
                wait_for_radio(ctx);
                nm_up(ctx, &c.profile, None)?;
            }
            // the access point can fail to come up while the network roams or the radio restarts: tried again, not the whole change undone
            for attempt in 1.. {
                let Err(e) = start_hotspot_dual(ctx, radio, eff, h, hotspot_minutes, false) else { break };
                let transient = matches!(e.code, "command_failed" | "ap0_not_ready" | "client_not_up");
                if !transient || attempt >= HOTSPOT_TRIES || ctx.clock.mono_ms().saturating_sub(start) >= HOTSPOT_TRY_MS {
                    return Err(e);
                }
                ctx.log(&format!("the hotspot did not start yet ({}); trying again", e.code));
                remove_ap0(ctx);
                ctx.clock.sleep_ms(5000);
                wait_for_radio(ctx);
                // a trial's profile does not join by itself after the radio restarted
                if !active_connections(ctx).iter().any(|(n, _)| n == &c.profile) {
                    let _ = nm_up(ctx, &c.profile, None);
                }
            }
        }
    }
    Ok(())
}

fn wait_client_channel(ctx: &Ctx, radio: &Radio, limit_ms: u64) -> Result<(u32, u32)> {
    let start = ctx.clock.mono_ms();
    loop {
        if let Some(c) = radio::client_channel(ctx, radio) {
            return Ok(c);
        }
        if ctx.clock.mono_ms().saturating_sub(start) >= limit_ms {
            return Err(HelperError::new("client_not_up", "the network is not joined, so the hotspot has no channel to follow"));
        }
        ctx.clock.sleep_ms(1000);
    }
}

/// Dual mode: follow the client's channel, refuse one an access point may not use, create `ap0`, wait for it, write the profile, bring it up.
fn start_hotspot_dual(ctx: &Ctx, radio: &Radio, eff: &Eff, h: &HotspotEff, minutes: Option<u32>, rescue: bool) -> Result<()> {
    let (ch, mhz) = wait_client_channel(ctx, radio, ctx.client_wait_ms.get())?;
    if let Some(info) = radio::phy_info(ctx, radio) {
        if let Some(why) = radio::ap_channel_problem(&radio::parse_phy_channels(&info), ch, mhz) {
            return Err(HelperError::new("ap_channel_not_allowed", why));
        }
    }
    // the profile first: a reload while `ap0` is free made NetworkManager join a saved network on it, and the hotspot brought up on top of that
    // crashed the radio's firmware (seen at an apply, 2026-12-25)
    let wanted = hotspot_file(h, eff.mode, radio, Some(ch));
    let current = read_profile(ctx, &h.profile);
    let in_trial = load_state(&ctx.paths).trial.is_some();
    let on_disk = if in_trial { trial_form(&wanted) } else { wanted };
    if current.as_deref() != Some(on_disk.as_str()) {
        write_profile(ctx, &h.profile, &on_disk)?;
        nm_reload(ctx)?;
    }
    ctx.step("ap0")?;
    let created = ensure_ap0(ctx, radio)?;
    if created {
        let mut st = load_state(&ctx.paths);
        if let Some(t) = st.trial.as_mut() {
            t.created_ap0 = true;
            save_state(&ctx.paths, &st)?;
        }
    }
    ctx.step("forward-drop")?;
    install_forward_drop(ctx, AP_IFACE)?;
    ctx.step("up-hotspot")?;
    nm_up(ctx, &h.profile, Some(AP_IFACE))?;
    ctx.step("dhcp")?;
    start_dhcp(ctx, AP_IFACE)?;
    record_hotspot(ctx, AP_IFACE, &h.profile, minutes, rescue, None)?;
    let mut st = load_state(&ctx.paths);
    if let Some(run) = st.hotspot.as_mut() {
        run.channel = Some(ch);
        save_state(&ctx.paths, &st)?;
    }
    start_follower(ctx);
    Ok(())
}

/// The process that keeps the dual hotspot on the network's channel. A restart, so that one that is just ending is replaced.
fn start_follower(ctx: &Ctx) {
    if !ctx.run("systemctl", &["--no-block", "restart", FOLLOW_UNIT], None).ok() {
        ctx.log("the follower could not be started: the hotspot stays on its channel when the network moves");
    }
}

fn start_hotspot_on_radio(ctx: &Ctx, radio: &Radio, profile: &str, minutes: Option<u32>, rescue: bool) -> Result<()> {
    let previous = active_connections(ctx).into_iter().find(|(n, d)| d == &radio.iface && n != profile).map(|(n, _)| n);
    install_forward_drop(ctx, &radio.iface)?;
    nm_up(ctx, profile, None)?;
    ctx.step("dhcp")?;
    start_dhcp(ctx, &radio.iface)?;
    record_hotspot(ctx, &radio.iface, profile, minutes, rescue, previous)
}

fn record_hotspot(ctx: &Ctx, iface: &str, profile: &str, minutes: Option<u32>, rescue: bool, previous: Option<String>) -> Result<()> {
    let mut st = load_state(&ctx.paths);
    let prev = previous.or_else(|| st.hotspot.as_ref().and_then(|h| h.previous.clone()));
    let deadline = minutes.map(|m| ctx.clock.mono_ms() + m as u64 * 60_000);
    st.hotspot = Some(HotspotRun { boot_id: ctx.clock.boot_id(), iface: iface.into(), profile: profile.into(), deadline_ms: deadline, rescue, previous: prev, channel: None, rechannelled: 0 });
    st.suspended = None;
    save_state(&ctx.paths, &st)?;
    match minutes {
        Some(m) => schedule(ctx, HOTSPOT_TIMER, m as u64 * 60, "hotspot-expire")?,
        None => cancel(ctx, HOTSPOT_TIMER),
    }
    Ok(())
}

/// Stops a running hotspot: its profile, its DHCP, its forwarding drop, its timer. `rejoin` brings the client the radio had back.
fn stop_hotspot_run(ctx: &Ctx, rejoin: bool) -> Result<()> {
    let mut st = load_state(&ctx.paths);
    let run = st.hotspot.take();
    st.suspended = None; // whoever stops the hotspot also stops the waiting for it
    cancel(ctx, HOTSPOT_TIMER);
    // the access point goes down first, then its DHCP and the forwarding drop (never a moment with the hotspot up and unguarded)
    if let Some(r) = &run {
        nm_down(ctx, &r.profile);
    }
    stop_dhcp(ctx);
    if run.as_ref().is_some_and(|r| r.iface == AP_IFACE) {
        remove_ap0(ctx); // an idle `ap0` is a second Wi-Fi device NetworkManager may join a network with
    }
    if let Some(r) = &run {
        if rejoin && r.iface != AP_IFACE {
            if let Some(p) = &r.previous {
                let _ = nm_up(ctx, p, None);
            }
        }
    }
    save_state(&ctx.paths, &st)?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------------------------
// keep and go back

fn confirm(ctx: &Ctx, req: Option<&Request>) -> Result<Value> {
    let mut st = load_state(&ctx.paths);
    let Some(trial) = st.trial.clone() else { return Err(HelperError::new("no_trial", "there is no change waiting to be kept")) };
    if let Some(id) = req.and_then(|r| r.trial_id.as_ref()) {
        if id != &trial.id {
            return Err(HelperError::new("no_trial", "that change is not the one waiting"));
        }
    }
    if trial.boot_id != ctx.clock.boot_id() || ctx.clock.mono_ms() >= trial.deadline_ms {
        // too late: the way back is already due, and a late Keep must not win a race with it
        revert_verb(ctx, "timer".into(), true)?;
        return Err(HelperError::new("no_trial", "the time to keep this change has passed; the computer went back"));
    }
    let force = req.and_then(|r| r.force).unwrap_or(false);
    if !force {
        let active: Vec<String> = active_connections(ctx).into_iter().map(|(n, _)| n).collect();
        if let Some(missing) = trial.planned_up.iter().find(|p| !active.contains(p)) {
            return Err(HelperError::new("not_up", format!("{missing} is not up yet")));
        }
    }
    // the final autoconnect values, then the state, then the timer: a kill in between leaves a trial that the timer reverts (not kept), never a half-kept one
    for f in &trial.finalize {
        if let Some(text) = read_profile(ctx, &f.profile) {
            ctx.step("finalize")?;
            write_profile(ctx, &f.profile, &keyfile::set(&text, "connection", "autoconnect", if f.autoconnect { "true" } else { "false" }))?;
        }
    }
    ctx.step("config")?;
    save_config(&ctx.paths, &trial.new_config)?;
    ctx.step("kept")?;
    st.trial = None;
    st.last = Some(LastEvent { kind: "kept".into(), by: "person".into(), trial_id: trial.id.clone() });
    save_state(&ctx.paths, &st)?;
    ctx.step("timer-off")?;
    cancel(ctx, REVERT_TIMER);
    drop_lkg(&ctx.paths);
    // the network this change replaced goes only now that the new one is kept (a kill before this leaves a harmless unused profile)
    let keep_names: Vec<&str> = trial.new_config.client.iter().map(|c| c.profile.as_str()).chain(trial.new_config.hotspot.iter().map(|h| h.profile.as_str())).collect();
    for n in &trial.remove {
        if n != HOTSPOT_PROFILE && !keep_names.contains(&n.as_str()) {
            delete_profile(ctx, n)?;
        }
    }
    let _ = nm_reload(ctx);
    Ok(json!({"ok": true, "kept": true}))
}

/// The timer's run: only when the trial's time is really up (a queued run of an old timer must not undo a change that was kept and a new one begun).
fn revert_timer(ctx: &Ctx) -> Result<Value> {
    if let Some(t) = load_state(&ctx.paths).trial {
        if t.boot_id == ctx.clock.boot_id() && ctx.clock.mono_ms() < t.deadline_ms {
            return Ok(json!({"ok": true, "reverted": false, "early": true}));
        }
    }
    revert_verb(ctx, "timer".into(), true)
}

fn revert_verb(ctx: &Ctx, by: String, nm_running: bool) -> Result<Value> {
    let reverted = do_revert(ctx, &by, nm_running)?;
    Ok(json!({"ok": true, "reverted": reverted, "by": by}))
}

/// Puts the last known good back. Safe to run again after a kill: every step can be repeated. Returns whether a trial was pending.
fn do_revert(ctx: &Ctx, by: &str, nm_running: bool) -> Result<bool> {
    let st = load_state(&ctx.paths);
    let manifest = load_manifest(&ctx.paths);
    let trial = match (st.trial.clone(), &manifest) {
        (Some(t), _) => t,
        // the state file was lost or unreadable but a snapshot is waiting: a change was in progress, and it goes back
        (None, Some(_)) => Trial {
            id: "unknown".into(),
            boot_id: String::new(),
            started_ms: 0,
            deadline_ms: 0,
            summary: String::new(),
            finalize: vec![],
            planned_up: vec![],
            created_ap0: false,
            new_config: load_config(&ctx.paths),
            remove: vec![],
        },
        (None, None) => {
            cancel(ctx, REVERT_TIMER);
            return Ok(false);
        }
    };
    ctx.step("revert-stop")?;
    let boot = ctx.clock.boot_id();
    let was_on = manifest.as_ref().and_then(|m| m.hotspot.clone()).filter(|h| h.boot_id == boot);
    let deadline = was_on.as_ref().and(manifest.as_ref().and_then(|m| m.hotspot_minutes_left)).map(|m| ctx.clock.mono_ms() + m as u64 * 60_000);
    // the radio's name before anything moves (it may be gone for a moment later)
    let iface = if nm_running { radio::managed_radio(ctx).map(|r| r.iface) } else { None };
    // the access point first, then its DHCP and the forwarding drop, then `ap0` itself: while the client's profile is put back, nothing but the
    // client may use the one radio (an idle `ap0` was joined by NetworkManager to another saved network and the firmware crashed, 2026-12-25)
    if nm_running {
        if let Some(h) = &st.hotspot {
            nm_down(ctx, &h.profile);
        }
    }
    stop_dhcp(ctx);
    if nm_running {
        remove_ap0(ctx);
    }
    cancel(ctx, HOTSPOT_TIMER);
    if let Some(m) = &manifest {
        for n in &m.files {
            check_name(n)?;
            if let Ok(text) = std::fs::read_to_string(lkg_files(&ctx.paths).join(format!("{n}.nmconnection"))) {
                ctx.step("revert-restore")?;
                write_profile(ctx, n, &text)?;
            }
        }
        for n in &m.created {
            ctx.step("revert-delete")?;
            delete_profile(ctx, n)?;
        }
        if m.config_present {
            if let Ok(c) = std::fs::read_to_string(ctx.paths.lkg_dir().join("config.json")) {
                write_atomic(&ctx.paths.config(), &c, 0o644)?;
            }
        }
        if nm_running {
            ctx.step("revert-reload")?;
            let _ = nm_reload(ctx);
            for (name, dev) in &m.active {
                // only what was on the Wi-Fi radio: the helper changes nothing else. A hotspot comes back through its own path below.
                let on_radio = iface.as_ref().map_or_else(|| dev.starts_with("wl"), |i| i == dev);
                if on_radio && name != keyfile::HOTSPOT_PROFILE && name != keyfile::HOTSPOT_RADIO_PROFILE {
                    reconnect(ctx, name);
                }
            }
        }
    }
    ctx.step("revert-state")?;
    let mut st = load_state(&ctx.paths);
    st.trial = None;
    st.hotspot = None;
    // written before it is tried: whatever happens next, the hotspot that was on is not forgotten
    st.suspended = was_on.as_ref().filter(|_| nm_running).map(|h| Suspended {
        boot_id: boot.clone(),
        profile: h.profile.clone(),
        deadline_ms: deadline,
        rescue: h.rescue,
        reason: Waiting::Restore,
        channel: h.channel,
        since_ms: ctx.clock.mono_ms(),
    });
    st.last = Some(LastEvent { kind: "reverted".into(), by: by.to_string(), trial_id: trial.id });
    save_state(&ctx.paths, &st)?;
    cancel(ctx, REVERT_TIMER);
    drop_lkg(&ctx.paths);
    if nm_running {
        match &st.suspended {
            Some(w) => restore_now(ctx, w),
            // what the saved configuration starts by itself comes back
            None => {
                let _ = start_by_config(ctx);
            }
        }
    }
    Ok(true)
}

/// A network that was joined is joined again. NetworkManager may answer "activation failed" (exit 4) while the radio is busy or restarting.
fn reconnect(ctx: &Ctx, name: &str) {
    for attempt in 0..3 {
        if attempt > 0 {
            ctx.clock.sleep_ms(5000);
        }
        if wait_for_radio(ctx).is_none() {
            continue;
        }
        // it may have joined by itself in the meantime
        if attempt > 0 && active_connections(ctx).iter().any(|(n, _)| n == name) {
            return;
        }
        match nm_up(ctx, name, None) {
            Ok(()) => return,
            Err(e) => ctx.log(&format!("the network could not be joined again yet: {}", e.code)),
        }
    }
}

/// Starts the waiting hotspot the way it was: the rescue's own profile on the radio, else the saved hotspot. Success clears the waiting.
fn restore_hotspot(ctx: &Ctx, cfg: &Config, w: &Suspended) -> Result<()> {
    let minutes = w.deadline_ms.map(|d| (d.saturating_sub(ctx.clock.mono_ms()) / 60_000).max(1) as u32);
    if w.profile == keyfile::HOTSPOT_RADIO_PROFILE {
        hotspot_on_radio_fallback(ctx, cfg, minutes, w.rescue)
    } else {
        hotspot_up(ctx, cfg, minutes, w.rescue)
    }
}

/// One try at once, when the radio is back; the follower goes on trying until it is.
fn restore_now(ctx: &Ctx, w: &Suspended) {
    let cfg = load_config(&ctx.paths);
    let r = match wait_for_radio(ctx) {
        Some(_) => restore_hotspot(ctx, &cfg, w),
        None => Err(HelperError::new("no_radio", "the radio is not back yet")),
    };
    if let Err(e) = r {
        ctx.log(&format!("wifi_ap_waiting: the hotspot that was on did not start yet ({}); it is tried again until it does", e.code));
        start_follower(ctx);
    }
}

/// The boot check, before NetworkManager reads its files: a trial left from another boot is "not kept". The hotspot of the last boot is not running now.
fn boot(ctx: &Ctx) -> Result<Value> {
    let _ = std::fs::create_dir_all(ctx.paths.dhcp_dir());
    let st = load_state(&ctx.paths);
    let mut reverted = false;
    match &st.trial {
        Some(t) if t.boot_id != ctx.clock.boot_id() => reverted = do_revert(ctx, "boot", false)?,
        // no readable trial but a snapshot is waiting: a change was cut short and the state file with it
        None if load_manifest(&ctx.paths).is_some() => reverted = do_revert(ctx, "boot", false)?,
        _ => {}
    }
    let mut st = load_state(&ctx.paths);
    if st.hotspot.as_ref().map(|h| h.boot_id != ctx.clock.boot_id()).unwrap_or(false) {
        st.hotspot = None;
        save_state(&ctx.paths, &st)?;
    }
    if st.suspended.as_ref().map(|s| s.boot_id != ctx.clock.boot_id()).unwrap_or(false) {
        st.suspended = None;
        save_state(&ctx.paths, &st)?;
    }
    Ok(json!({"ok": true, "reverted_at_boot": reverted}))
}

// ---------------------------------------------------------------------------------------------------------------------------------
// the hotspot on its own, the rescue, the duration

/// After NetworkManager is up: the hotspot that starts by itself, or the rescue.
fn start(ctx: &Ctx) -> Result<Value> {
    // (the seed was adopted, and the client network tried, before the waiting: `run_verb`)
    start_by_config(ctx)
}

/// The profile the base layer (Nightbase) writes at first boot from the installer's hotspot request.
const BASE_HOTSPOT_PROFILE: &str = "nightbase-hotspot";
/// The prefix of the home networks the base layer writes from the seed (`nightbase-wifi-<n>`, autoconnect, DHCP).
const BASE_WIFI_PREFIX: &str = "nightbase-wifi-";

/// The home networks the installer gave the base layer (`nightbase-wifi-<n>`): (profile, ssid, password), in the order of the seed.
fn base_home_networks(ctx: &Ctx) -> Vec<(String, String, String)> {
    let mut out: Vec<(u32, String, String, String)> = Vec::new();
    let Ok(rd) = std::fs::read_dir(ctx.paths.nm_dir()) else { return vec![] };
    for e in rd.flatten() {
        let fname = e.file_name().to_string_lossy().into_owned();
        let Some(name) = fname.strip_suffix(".nmconnection") else { continue };
        let Some(n) = name.strip_prefix(BASE_WIFI_PREFIX).and_then(|n| n.parse::<u32>().ok()) else { continue };
        let Ok(text) = std::fs::read_to_string(e.path()) else { continue };
        if matches!(keyfile::mode_of(&text).as_deref(), Some("ap" | "adhoc")) {
            continue;
        }
        let (Some(ssid), Some(psk)) = (keyfile::ssid_of(&text), keyfile::psk_of(&text)) else { continue };
        if crate::model::validate_ssid("profile", &ssid).is_err() || crate::model::validate_passphrase("profile", &psk).is_err() {
            continue;
        }
        out.push((n, name.to_string(), ssid, psk));
    }
    out.sort();
    out.into_iter().map(|(_, n, s, p)| (n, s, p)).collect()
}

/// The layer contract's handover (Nightbase `docs/layer-contract.md`), once, at the first start, when this box has no settings of its own yet:
///
/// - **Home network**: the FIRST `nightbase-wifi-<n>` profile of the seed becomes this helper's one client network (the same profile a plan would write
///   for that name, joined by itself); the others are deleted (ADR 0103: a box knows one network). The base profiles are deleted, so there are never two.
/// - **The installer's hotspot**: when the base hotspot is handed over (`hotspot.enabled` is `false`), `nightbase-hotspot` (name, password, band,
///   channel) becomes this helper's hotspot and the base profile is deleted. With a home network the hotspot follows the helper's own rule for it,
///   *when no known Wi-Fi is found* (`StartRule::NoKnown`, the rescue: the home network first, the hotspot only if nothing is joined 90 seconds
///   after the start), never an unconditional start that would take the radio off the home network; with none it starts at every boot.
///
/// Nothing is adopted over settings of the person's own, from an unusable profile or with no radio yet (looked at again at the next start). No
/// confirm window: nothing was running that a mistake could lock out. Passwords are never logged.
fn adopt_installer_hotspot(ctx: &Ctx) -> Result<()> {
    let hotspot_handed = std::fs::read_to_string(ctx.paths.nightbase_hotspot_switch()).map(|s| matches!(s.trim().to_lowercase().as_str(), "false" | "no" | "0" | "off")).unwrap_or(false);
    let base_hotspot = if hotspot_handed { read_profile(ctx, BASE_HOTSPOT_PROFILE) } else { None };
    let homes = base_home_networks(ctx);
    let mut cfg = load_config(&ctx.paths);
    let want_homes = cfg.client.is_none() && !homes.is_empty();
    let want_hotspot = cfg.hotspot.is_none() && base_hotspot.is_some();
    // the seed is only a seed: a box that already has its own network never takes a second one from it, and a seed that arrives later is dropped
    if cfg.client.is_some() && !homes.is_empty() && load_state(&ctx.paths).trial.is_none() {
        for (base, _, psk) in &homes {
            ctx.add_secrets(vec![psk.clone()]);
            delete_profile(ctx, base)?;
        }
        ctx.log(&format!("{} home network(s) of the installer dropped: this box already has its own network (a box knows one)", homes.len()));
        nm_reload(ctx)?;
    }
    if !(want_homes || want_hotspot) || load_state(&ctx.paths).trial.is_some() {
        return Ok(());
    }
    for (_, _, psk) in &homes {
        ctx.add_secrets(vec![psk.clone()]);
    }
    let hotspot_src = if want_hotspot {
        let old = base_hotspot.unwrap();
        match (keyfile::ssid_of(&old), keyfile::psk_of(&old)) {
            (Some(ssid), Some(psk)) => {
                ctx.add_secrets(vec![psk.clone()]);
                if keyfile::mode_of(&old).as_deref() != Some("ap") || crate::model::validate_ssid("profile", &ssid).is_err() || crate::model::validate_passphrase("profile", &psk).is_err() {
                    ctx.log("the installer's hotspot profile is not a WPA2 access point this helper can use: not adopted");
                    None
                } else {
                    let band = keyfile::get(&old, "wifi", "band").filter(|b| b == "a").unwrap_or_else(|| "bg".into());
                    let channel = keyfile::get(&old, "wifi", "channel").and_then(|c| c.parse::<u32>().ok());
                    Some((ssid, psk, band, channel))
                }
            }
            _ => {
                ctx.log("the installer's hotspot profile has no name or password: not adopted");
                None
            }
        }
    } else {
        None
    };
    if !want_homes && hotspot_src.is_none() {
        return Ok(());
    }
    let Ok(radio) = need_radio(ctx) else {
        ctx.log("no Wi-Fi radio yet: the installer's networks are looked at again at the next start");
        return Ok(());
    };
    let _ = std::fs::create_dir_all(ctx.paths.state_dir());
    if want_homes {
        // a box knows ONE client network (ADR 0103): only the first of the seed is adopted, the others are dropped
        for (i, (_, ssid, psk)) in homes.iter().enumerate().take(1) {
            let name = keyfile::client_profile_name(ssid);
            let content = keyfile::client_keyfile(&ClientProfile { name: &name, ssid, security: Security::Psk(psk), autoconnect: true, priority: 0, lock_24: false, fixed: None, mac: radio.mac.as_deref() });
            write_profile(ctx, &name, &content)?;
            if i == 0 {
                cfg.client = Some(ClientCfg { profile: name, ssid: ssid.clone(), autoconnect: true });
            }
        }
        if cfg.hotspot.is_none() && hotspot_src.is_none() {
            cfg.mode = Mode::Client;
        }
    }
    let adopted_hotspot = hotspot_src.is_some();
    if let Some((ssid, psk, band, channel)) = hotspot_src {
        // a home network to join first: the hotspot is the rescue, not the boot rule
        let (mode, rule) = if cfg.client.is_some() { (Mode::Client, StartRule::NoKnown) } else { (Mode::Hotspot, StartRule::Boot) };
        cfg.mode = mode;
        cfg.hotspot = Some(HotspotCfg { profile: HOTSPOT_PROFILE.into(), ssid: ssid.clone(), band: band.clone(), start_rule: rule });
        let eff_h = HotspotEff { profile: HOTSPOT_PROFILE.into(), ssid, psk, band, start_rule: rule };
        write_profile(ctx, HOTSPOT_PROFILE, &hotspot_file(&eff_h, Mode::Hotspot, &radio, channel))?;
    }
    save_config(&ctx.paths, &cfg)?;
    // the base profiles go only after the config that replaces them is saved; a kill in between leaves a harmless leftover, never a lost request
    if want_homes {
        for (base, _, _) in &homes {
            delete_profile(ctx, base)?;
        }
        ctx.log(&format!("the first home network of the installer is now this box's network (the base profiles are gone; {} more dropped: a box knows one network)", homes.len() - 1));
    }
    if adopted_hotspot {
        delete_profile(ctx, BASE_HOTSPOT_PROFILE)?;
        ctx.log("the hotspot asked for in the installer is now this box's hotspot (the base profile is gone)");
    }
    nm_reload(ctx)?;
    Ok(())
}

/// How long the box tries its client network at a start before the rescue rule may take the radio (the rescue itself waits for the 90th second).
const JOIN_BUDGET_MS: u64 = 60_000;
/// One `nmcli up` gives up after this many seconds (a join is normally 3 to 10).
const JOIN_TRY_SECS: &str = "15";
const JOIN_PAUSE_MS: u64 = 5_000;

/// What NetworkManager's refusal means, in the words the page has a sentence for. `None`: it is not a refusal (the text is empty or unknown).
fn join_reason(stderr: &str) -> &'static str {
    let s = stderr.to_lowercase();
    if s.contains("unknown connection") || s.contains("no such connection") {
        "never_tried"
    } else if s.contains("secrets were required") || s.contains("(7)") || s.contains("no-secrets") || s.contains("supplicant") || s.contains("(9)") || s.contains("password") {
        "password"
    } else if s.contains("could not be found") || s.contains("no network with ssid") || s.contains("(53)") || s.contains("ssid-not-found") || s.contains("no suitable device") {
        "not_found"
    } else if s.contains("ip configuration") || s.contains("dhcp") || s.contains("(5)") || s.contains("ip-config") {
        "no_dhcp"
    } else {
        "other"
    }
}

fn set_client_join(ctx: &Ctx, reason: Option<&str>) {
    let mut st = load_state(&ctx.paths);
    let new = reason.map(|r| ClientJoin { boot_id: ctx.clock.boot_id(), reason: r.to_string() });
    if st.client_join != new {
        st.client_join = new;
        let _ = save_state(&ctx.paths, &st);
    }
}

/// At a start, with a client network set to join by itself: tries it, for up to [`JOIN_BUDGET_MS`], before the rescue hotspot is even considered, and
/// records why it did not come up (the page shows it to whoever joined the hotspot). NetworkManager autoconnects the same profile by itself; this
/// asks it again every few seconds (the radio may still be scanning) and reads the answer, which is the only place the reason is said.
/// Nothing is done while a change of the person's is on trial, and nothing with no client, a hotspot-only or off mode. Never logs a name or password.
fn join_client_first(ctx: &Ctx) {
    let cfg = load_config(&ctx.paths);
    let Some(client) = cfg.client.as_ref().filter(|c| c.autoconnect) else { return };
    if !matches!(cfg.mode, Mode::Client | Mode::Both) || load_state(&ctx.paths).trial.is_some() || need_radio(ctx).is_err() {
        return;
    }
    let deadline = ctx.clock.mono_ms() + JOIN_BUDGET_MS;
    let mut reason: &str;
    loop {
        if any_uplink(ctx) {
            set_client_join(ctx, None);
            return;
        }
        let o = ctx.run("nmcli", &["-w", JOIN_TRY_SECS, "connection", "up", "id", &client.profile], None);
        if o.ok() {
            ctx.log("the client network is joined");
            set_client_join(ctx, None);
            return;
        }
        reason = join_reason(&format!("{}\n{}", o.stderr, o.stdout));
        if ctx.clock.mono_ms() + JOIN_PAUSE_MS >= deadline || reason == "never_tried" {
            break;
        }
        ctx.clock.sleep_ms(JOIN_PAUSE_MS);
    }
    ctx.log(&format!("the client network was not joined: {reason}"));
    set_client_join(ctx, Some(reason));
}

/// The waiting of the start unit, done before the lock is taken: the 90 seconds of the rescue, or the client's channel in dual mode.
fn prewait_start(ctx: &Ctx) {
    let cfg = load_config(&ctx.paths);
    let st = load_state(&ctx.paths);
    let Some(h) = &cfg.hotspot else { return };
    if st.hotspot.is_some() {
        return;
    }
    if matches!(cfg.mode, Mode::Hotspot | Mode::Both) || h.start_rule == StartRule::Boot {
        if cfg.mode == Mode::Both {
            if let Some(radio) = radio::managed_radio(ctx) {
                let _ = wait_client_channel(ctx, &radio, 60_000);
            }
        }
        return;
    }
    if cfg.rescue || h.start_rule == StartRule::NoKnown {
        while ctx.clock.mono_ms() < RESCUE_AFTER_MS {
            let left = RESCUE_AFTER_MS - ctx.clock.mono_ms();
            ctx.clock.sleep_ms(left.min(5000));
            if any_uplink(ctx) && ctx.clock.mono_ms() >= RESCUE_AFTER_MS / 3 {
                break; // a connection came up by itself: nothing to rescue
            }
        }
    }
}

/// A hotspot that should start by itself and does not (the radio not ready, NetworkManager refusing) waits and is tried again.
fn start_by_config(ctx: &Ctx) -> Result<Value> {
    let r = try_start_by_config(ctx);
    let Err(e) = &r else { return r };
    if e.code == "crashed" {
        return r;
    }
    let cfg = load_config(&ctx.paths);
    let mut st = load_state(&ctx.paths);
    let (Some(h), None) = (&cfg.hotspot, &st.hotspot) else { return r };
    ctx.log(&format!("wifi_ap_waiting: the hotspot did not start ({}); it is tried again until it does", e.code));
    let rescue = !(matches!(cfg.mode, Mode::Hotspot | Mode::Both) || h.start_rule == StartRule::Boot);
    let deadline_ms = rescue.then(|| ctx.clock.mono_ms() + RESCUE_MINUTES as u64 * 60_000);
    st.suspended = Some(Suspended { boot_id: ctx.clock.boot_id(), profile: h.profile.clone(), deadline_ms, rescue, reason: Waiting::Restore, channel: None, since_ms: ctx.clock.mono_ms() });
    save_state(&ctx.paths, &st)?;
    start_follower(ctx);
    Ok(json!({"ok": true, "started": false, "waiting": true}))
}

fn try_start_by_config(ctx: &Ctx) -> Result<Value> {
    let cfg = load_config(&ctx.paths);
    let st = load_state(&ctx.paths);
    if st.trial.as_ref().map(|t| t.boot_id == ctx.clock.boot_id()).unwrap_or(false) || st.hotspot.is_some() {
        return Ok(json!({"ok": true, "started": false}));
    }
    let Some(h) = &cfg.hotspot else { return Ok(json!({"ok": true, "started": false})) };
    if matches!(cfg.mode, Mode::Hotspot | Mode::Both) || h.start_rule == StartRule::Boot {
        match hotspot_up(ctx, &cfg, None, false) {
            Ok(()) => return Ok(json!({"ok": true, "started": true, "rescue": false})),
            // dual mode with the base station out of range (the box is in a field): the hotspot takes the radio itself, as the rescue
            Err(e) if e.code == "client_not_up" => {
                ctx.log("the network is not in range: the hotspot takes the radio (rescue)");
                hotspot_on_radio_fallback(ctx, &cfg, Some(RESCUE_MINUTES), true)?;
                return Ok(json!({"ok": true, "started": true, "rescue": true}));
            }
            // dual mode with the network on a channel no hotspot may use: it waits, and the follower starts it when the channel allows
            Err(e) if e.code == "ap_channel_not_allowed" && cfg.mode == Mode::Both => {
                let channel = radio::managed_radio(ctx).and_then(|r| radio::client_channel(ctx, &r)).map(|c| c.0);
                let mut st = load_state(&ctx.paths);
                st.suspended = Some(Suspended { boot_id: ctx.clock.boot_id(), profile: h.profile.clone(), deadline_ms: None, rescue: false, reason: Waiting::Channel, channel, since_ms: ctx.clock.mono_ms() });
                save_state(&ctx.paths, &st)?;
                start_follower(ctx);
                return Ok(json!({"ok": true, "started": false, "waiting": true}));
            }
            Err(e) => return Err(e),
        }
    }
    if (cfg.rescue || h.start_rule == StartRule::NoKnown) && !any_uplink(ctx) {
        hotspot_up(ctx, &cfg, Some(RESCUE_MINUTES), true)?;
        return Ok(json!({"ok": true, "started": true, "rescue": true}));
    }
    Ok(json!({"ok": true, "started": false}))
}

/// The hotspot on the radio itself, from the saved (dual) hotspot's name and password: a profile of its own, bound by the permanent MAC.
fn hotspot_on_radio_fallback(ctx: &Ctx, cfg: &Config, minutes: Option<u32>, rescue: bool) -> Result<()> {
    let radio = need_radio(ctx)?;
    check_hotspot_possible(ctx, &radio)?;
    let h = cfg.hotspot.as_ref().ok_or_else(|| HelperError::new("no_hotspot", "there is no hotspot yet"))?;
    let text = read_profile(ctx, &h.profile).ok_or_else(|| HelperError::new("no_hotspot", "the hotspot's profile is gone"))?;
    let psk = keyfile::psk_of(&text).ok_or_else(|| HelperError::new("no_hotspot", "the hotspot has no password"))?;
    let eff = HotspotEff { profile: keyfile::HOTSPOT_RADIO_PROFILE.into(), ssid: h.ssid.clone(), psk, band: "bg".into(), start_rule: h.start_rule };
    write_profile(ctx, keyfile::HOTSPOT_RADIO_PROFILE, &hotspot_file(&eff, Mode::Hotspot, &radio, None))?;
    nm_reload(ctx)?;
    start_hotspot_on_radio(ctx, &radio, keyfile::HOTSPOT_RADIO_PROFILE, minutes, rescue)
}

/// Brings the saved hotspot up now (dual mode on `ap0`, else on the radio).
fn hotspot_up(ctx: &Ctx, cfg: &Config, minutes: Option<u32>, rescue: bool) -> Result<()> {
    let radio = need_radio(ctx)?;
    check_hotspot_possible(ctx, &radio)?;
    let h = cfg.hotspot.as_ref().ok_or_else(|| HelperError::new("no_hotspot", "there is no hotspot yet: make one first"))?;
    let text = read_profile(ctx, &h.profile).ok_or_else(|| HelperError::new("no_hotspot", "the hotspot's profile is gone"))?;
    let psk = keyfile::psk_of(&text).ok_or_else(|| HelperError::new("no_hotspot", "the hotspot has no password"))?;
    let eff_h = HotspotEff { profile: h.profile.clone(), ssid: h.ssid.clone(), psk, band: h.band.clone(), start_rule: h.start_rule };
    if cfg.mode == Mode::Both {
        let cap = radio::dual_capability(ctx, &radio);
        if !cap.available {
            return Err(HelperError::new("dual_not_available", cap.why_not.unwrap_or("unknown")));
        }
        let eff = Eff { mode: Mode::Both, lock_24: cfg.lock_24, client: None, hotspot: None, rescue: cfg.rescue, confirm_minutes: cfg.confirm_minutes };
        start_hotspot_dual(ctx, &radio, &eff, &eff_h, minutes, rescue)
    } else {
        start_hotspot_on_radio(ctx, &radio, &h.profile, minutes, rescue)
    }
}

fn hotspot_on_verb(ctx: &Ctx, minutes: Option<u32>, req_id: Option<String>) -> Result<Value> {
    let cfg = load_config(&ctx.paths);
    let st = load_state(&ctx.paths);
    if st.trial.is_some() {
        return Err(HelperError::new("trial_pending", "keep or go back first"));
    }
    if cfg.hotspot.is_none() {
        return Err(HelperError::new("no_hotspot", "there is no hotspot yet: make one first"));
    }
    if st.hotspot.is_some() {
        return Ok(json!({"ok": true, "already": true}));
    }
    let dual = cfg.mode == Mode::Both;
    // without dual mode the hotspot takes the radio off its network: with no duration there is no way back of its own, so it is a trial
    if !dual && minutes.is_none() {
        let h = cfg.hotspot.clone().unwrap();
        let tid = new_trial_id(ctx, req_id);
        let trial = begin_change(ctx, &tid, "hotspot on", &[], cfg.confirm_minutes, cfg.clone(), vec![], vec![h.profile])?;
        if let Err(e) = hotspot_up(ctx, &cfg, None, false) {
            if e.code != "crashed" {
                let _ = do_revert(ctx, "error", true);
            }
            return Err(e);
        }
        return Ok(json!({"ok": true, "trial": {"id": trial.id, "seconds_left": seconds_left(ctx, &trial)}}));
    }
    hotspot_up(ctx, &cfg, minutes, false)?;
    Ok(json!({"ok": true, "trial": null}))
}

fn hotspot_off(ctx: &Ctx, _expired: bool) -> Result<Value> {
    let st = load_state(&ctx.paths);
    let had = st.hotspot.is_some() || st.suspended.is_some();
    stop_hotspot_run(ctx, true)?;
    Ok(json!({"ok": true, "was_on": had}))
}

fn hotspot_expire(ctx: &Ctx) -> Result<Value> {
    let mut st = load_state(&ctx.paths);
    let Some(run) = st.hotspot.clone() else {
        // a waiting hotspot's time runs out too
        let due = st.suspended.as_ref().and_then(|s| s.deadline_ms).is_some_and(|d| ctx.clock.mono_ms() >= d);
        if due {
            st.suspended = None;
            save_state(&ctx.paths, &st)?;
        }
        return Ok(json!({"ok": true, "expired": due}));
    };
    let due = run.boot_id != ctx.clock.boot_id() || run.deadline_ms.map(|d| ctx.clock.mono_ms() >= d).unwrap_or(false);
    if !due {
        return Ok(json!({"ok": true, "expired": false}));
    }
    stop_hotspot_run(ctx, true)?;
    if run.rescue {
        // the rescue repeats: the radio tries the known networks, and if there is still nothing the hotspot comes back
        // (a failure is logged by `schedule`; the next boot starts the rescue again at the latest)
        let _ = schedule(ctx, RESCUE_TIMER, 60, "start");
    }
    Ok(json!({"ok": true, "expired": true}))
}

/// Saves the box's own secure names for the hotspot's DNS (ADR 0085) and, when a hotspot is running, rewrites its DHCP/DNS configuration and restarts it
/// (a phone on the hotspot loses its lease for a moment and asks again). Nothing else changes: no network, no profile, no firewall rule.
fn own_names(ctx: &Ctx, names: Vec<String>) -> Result<Value> {
    let mut names = names;
    names.sort();
    names.dedup();
    if load_own_names(&ctx.paths) == names {
        return Ok(json!({"ok": true, "changed": false, "names": names}));
    }
    let _ = std::fs::create_dir_all(ctx.paths.state_dir());
    write_atomic(&ctx.paths.own_names(), &serde_json::to_string(&names).unwrap_or_else(|_| "[]".into()), 0o644)?;
    let running = load_state(&ctx.paths).hotspot;
    let restarted = if let Some(run) = running {
        start_dhcp(ctx, &run.iface)?;
        true
    } else {
        false
    };
    Ok(json!({"ok": true, "changed": true, "names": names, "restarted": restarted}))
}

fn hotspot_extend(ctx: &Ctx, minutes: Option<u32>) -> Result<Value> {
    let m = minutes.ok_or_else(|| HelperError::invalid("minutes", "how many minutes to add"))?;
    let mut st = load_state(&ctx.paths);
    let run = st.hotspot.as_mut().ok_or_else(|| HelperError::new("no_hotspot", "the hotspot is not on"))?;
    let Some(d) = run.deadline_ms else { return Err(HelperError::new("no_duration", "the hotspot runs until it is turned off")) };
    let now = ctx.clock.mono_ms();
    let nd = d.max(now) + m as u64 * 60_000;
    if nd - now > 24 * 3600 * 1000 {
        return Err(HelperError::invalid("minutes", "a hotspot runs for 24 hours at most at a time"));
    }
    run.deadline_ms = Some(nd);
    save_state(&ctx.paths, &st)?;
    schedule(ctx, HOTSPOT_TIMER, (nd - now) / 1000, "hotspot-expire")?;
    Ok(json!({"ok": true, "seconds_left": (nd - now) / 1000}))
}

// ---------------------------------------------------------------------------------------------------------------------------------
// password, reveal, country, scan, status, adopt

fn generate_password() -> String {
    const ALPHABET: &[u8] = b"abcdefghjkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut buf = [0u8; 10];
    let ok = std::fs::File::open("/dev/urandom").and_then(|mut f| std::io::Read::read_exact(&mut f, &mut buf));
    if ok.is_err() {
        // never a fixed password: without randomness the caller gets an error instead (see `password`)
        return String::new();
    }
    buf.iter().map(|b| ALPHABET[*b as usize % ALPHABET.len()] as char).collect()
}

fn password(ctx: &Ctx, given: Option<String>, req_id: Option<String>) -> Result<Value> {
    let cfg = load_config(&ctx.paths);
    let h = cfg.hotspot.clone().ok_or_else(|| HelperError::new("no_hotspot", "there is no hotspot yet"))?;
    let new = match given {
        Some(p) => p,
        None => {
            let g = generate_password();
            if g.is_empty() {
                return Err(HelperError::new("io", "no randomness to make a password from"));
            }
            g
        }
    };
    ctx.add_secrets(vec![new.clone()]);
    let text = read_profile(ctx, &h.profile).ok_or_else(|| HelperError::new("no_hotspot", "the hotspot's profile is gone"))?;
    let updated = keyfile::set(&text, "wifi-security", "psk", &keyfile::escape_psk(&new));
    if keyfile::psk_of(&updated).as_deref() != Some(new.as_str()) {
        return Err(HelperError::new("internal", "the new password could not be written into the profile"));
    }
    let running = load_state(&ctx.paths).hotspot.is_some();
    if !running {
        write_profile(ctx, &h.profile, &updated)?;
        let _ = nm_reload(ctx);
        return Ok(json!({"ok": true, "password": new, "trial": null}));
    }
    if load_state(&ctx.paths).trial.is_some() {
        return Err(HelperError::new("trial_pending", "keep or go back first"));
    }
    let tid = new_trial_id(ctx, req_id);
    let trial = begin_change(ctx, &tid, "new hotspot password", std::slice::from_ref(&h.profile), cfg.confirm_minutes, cfg.clone(), vec![Fin { profile: h.profile.clone(), autoconnect: false }], vec![h.profile.clone()])?;
    let r = (|| -> Result<()> {
        ctx.step("write")?;
        write_profile(ctx, &h.profile, &updated)?;
        nm_reload(ctx)?;
        let st = load_state(&ctx.paths);
        let iface = st.hotspot.as_ref().map(|r| r.iface.clone());
        nm_up(ctx, &h.profile, iface.as_deref().filter(|i| *i == AP_IFACE))
    })();
    if let Err(e) = r {
        if e.code != "crashed" {
            let _ = do_revert(ctx, "error", true);
        }
        return Err(e);
    }
    Ok(json!({"ok": true, "password": new, "trial": {"id": trial.id, "seconds_left": seconds_left(ctx, &trial)}}))
}

fn reveal(ctx: &Ctx) -> Result<Value> {
    let cfg = load_config(&ctx.paths);
    let h = cfg.hotspot.ok_or_else(|| HelperError::new("no_hotspot", "there is no hotspot yet"))?;
    let text = read_profile(ctx, &h.profile).ok_or_else(|| HelperError::new("no_hotspot", "the hotspot's profile is gone"))?;
    let psk = keyfile::psk_of(&text).ok_or_else(|| HelperError::new("no_hotspot", "the hotspot has no password"))?;
    ctx.add_secrets(vec![psk.clone()]);
    Ok(json!({"ok": true, "ssid": h.ssid, "password": psk, "qr": keyfile::wifi_qr(&h.ssid, &psk)}))
}

fn country(ctx: &Ctx, cc: Option<String>) -> Result<Value> {
    let cc = cc.ok_or_else(|| HelperError::invalid("country", "which country"))?;
    // Raspberry Pi OS keeps it in its own configuration; elsewhere the regulatory domain is set now and kept in the distribution's file when there is one
    let o = ctx.run("raspi-config", &["nonint", "do_wifi_country", &cc], None);
    if o.status == 127 {
        ctx.must("iw", &["reg", "set", &cc])?;
        if let Ok(text) = std::fs::read_to_string(ctx.paths.crda_default()) {
            let mut out = String::new();
            let mut done = false;
            for l in text.lines() {
                if l.trim_start().starts_with("REGDOMAIN=") {
                    out += &format!("REGDOMAIN={cc}\n");
                    done = true;
                } else {
                    out += l;
                    out.push('\n');
                }
            }
            if !done {
                out += &format!("REGDOMAIN={cc}\n");
            }
            write_atomic(&ctx.paths.crda_default(), &out, 0o644)?;
        }
    } else if !o.ok() {
        return Err(HelperError::new("command_failed", "the country could not be set"));
    } else {
        let _ = ctx.run("iw", &["reg", "set", &cc], None);
    }
    Ok(json!({"ok": true, "country": cc}))
}

fn scan(ctx: &Ctx) -> Result<Value> {
    let radio = need_radio(ctx)?;
    if let Some(h) = load_state(&ctx.paths).hotspot {
        if h.iface != AP_IFACE {
            return Err(HelperError::new("hotspot_on", "the radio is serving the hotspot: turn it off to look for networks"));
        }
    }
    let o = ctx.must("nmcli", &["-t", "-f", "SSID,SIGNAL,SECURITY,CHAN,FREQ", "device", "wifi", "list", "ifname", &radio.iface, "--rescan", "yes"])?;
    let mut nets = Vec::new();
    for line in o.stdout.lines() {
        let f = radio::split_terse(line);
        if f.len() < 5 || f[0].is_empty() {
            continue;
        }
        let ssid: String = f[0].chars().filter(|c| !c.is_control()).take(32).collect();
        nets.push(json!({"ssid": ssid, "signal": f[1].parse::<u32>().unwrap_or(0), "security": f[2], "channel": f[3].parse::<u32>().unwrap_or(0), "freq": f[4]}));
    }
    Ok(json!({"ok": true, "networks": nets}))
}

fn adoptable(ctx: &Ctx) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(ctx.paths.nm_dir()) else { return out };
    for e in rd.flatten() {
        let fname = e.file_name().to_string_lossy().into_owned();
        let Some(name) = fname.strip_suffix(".nmconnection") else { continue };
        if name == HOTSPOT_PROFILE || crate::model::validate_profile_name("p", name).is_err() {
            continue;
        }
        if let Ok(text) = std::fs::read_to_string(e.path()) {
            if keyfile::mode_of(&text).as_deref() == Some("ap") {
                if let Some(ssid) = keyfile::ssid_of(&text) {
                    out.push((name.to_string(), ssid));
                }
            }
        }
    }
    out.sort();
    out
}

/// *Use this hotspot*: an access-point profile made by the old command becomes the hotspot, with its network name and password unchanged and
/// the no-routing setup instead of NetworkManager's `shared`, through the normal confirm window (the old file comes back if it is not kept).
fn adopt(ctx: &Ctx, profile: Option<String>, req_id: Option<String>) -> Result<Value> {
    let profile = profile.ok_or_else(|| HelperError::invalid("profile", "which hotspot"))?;
    if !adoptable(ctx).iter().any(|(n, _)| n == &profile) {
        return Err(HelperError::new("not_editable", "that is not a hotspot profile this helper can adopt"));
    }
    if load_state(&ctx.paths).trial.is_some() {
        return Err(HelperError::new("trial_pending", "keep or go back first"));
    }
    let old = read_profile(ctx, &profile).unwrap();
    let ssid = keyfile::ssid_of(&old).ok_or_else(|| HelperError::new("not_editable", "that profile has no network name"))?;
    let psk = keyfile::psk_of(&old).ok_or_else(|| HelperError::new("not_editable", "that profile has no WPA2 password"))?;
    ctx.add_secrets(vec![psk.clone()]);
    crate::model::validate_ssid("profile", &ssid)?;
    crate::model::validate_passphrase("profile", &psk).map_err(|_| HelperError::new("not_editable", "that profile's password is not a WPA2 passphrase"))?;
    let band = keyfile::get(&old, "wifi", "band").or_else(|| keyfile::get(&old, "802-11-wireless", "band")).filter(|b| b == "a").unwrap_or_else(|| "bg".into());
    let radio = need_radio(ctx)?;
    let mut cfg = load_config(&ctx.paths);
    cfg.hotspot = Some(HotspotCfg { profile: HOTSPOT_PROFILE.into(), ssid: ssid.clone(), band: band.clone(), start_rule: StartRule::Manual });
    let eff_h = HotspotEff { profile: HOTSPOT_PROFILE.into(), ssid, psk, band, start_rule: StartRule::Manual };
    let content = hotspot_file(&eff_h, cfg.mode, &radio, None);
    let tid = new_trial_id(ctx, req_id);
    let names = vec![HOTSPOT_PROFILE.to_string(), profile.clone()];
    let trial = begin_change(ctx, &tid, "use the old hotspot", &names, cfg.confirm_minutes, cfg, vec![Fin { profile: HOTSPOT_PROFILE.into(), autoconnect: false }], vec![])?;
    let r = (|| -> Result<()> {
        ctx.step("write")?;
        write_profile(ctx, HOTSPOT_PROFILE, &trial_form(&content))?;
        ctx.step("delete-old")?;
        nm_down(ctx, &profile);
        delete_profile(ctx, &profile)?;
        nm_reload(ctx)
    })();
    if let Err(e) = r {
        if e.code != "crashed" {
            let _ = do_revert(ctx, "error", true);
        }
        return Err(e);
    }
    Ok(json!({"ok": true, "trial": {"id": trial.id, "seconds_left": seconds_left(ctx, &trial)}}))
}

fn status(ctx: &Ctx) -> Result<Value> {
    let st = load_state(&ctx.paths);
    let cfg = load_config(&ctx.paths);
    let radio = radio::managed_radio(ctx);
    let (dual, others, country_code, channel) = match &radio {
        Some(r) => (
            Some(radio::dual_capability(ctx, r)),
            radio::other_radios(ctx, r),
            radio::country(ctx),
            radio::client_channel(ctx, r).map(|c| c.0),
        ),
        None => (None, vec![], radio::country(ctx), None),
    };
    Ok(json!({
        "ok": true,
        "radio": radio,
        "other_radios": others,
        "dual": dual,
        "country": country_code,
        "client_channel": channel,
        "config": cfg,
        "trial": st.trial.as_ref().map(|t| json!({"id": t.id, "seconds_left": seconds_left(ctx, t), "summary": t.summary})),
        "hotspot": st.hotspot.as_ref().map(|h| json!({"on": true, "iface": h.iface, "rescue": h.rescue, "seconds_left": h.deadline_ms.map(|d| d.saturating_sub(ctx.clock.mono_ms()) / 1000)})),
        "hotspot_waiting": st.suspended.as_ref().filter(|s| s.boot_id == ctx.clock.boot_id()).map(|s| json!({"reason": s.reason, "channel": s.channel})),
        "last": st.last,
        // why the client network was not joined at this start, while it still is not (the page says it; no name here, the page has the config's)
        "client_join": st.client_join.as_ref().filter(|j| j.boot_id == ctx.clock.boot_id()).filter(|_| !cfg.client.as_ref().map(|c| active_connections(ctx).iter().any(|(n, _)| n == &c.profile)).unwrap_or(false)).map(|j| json!({"reason": j.reason})),
        "adoptable": adoptable(ctx).into_iter().map(|(n, s)| json!({"profile": n, "ssid": s})).collect::<Vec<_>>(),
    }))
}
