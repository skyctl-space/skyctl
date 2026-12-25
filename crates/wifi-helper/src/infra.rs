//! The small actions every verb is made of: NetworkManager, the virtual `ap0`, the hotspot's own DHCP server and forwarding drop, and the
//! transient timers. Each one is idempotent, so a run that was killed can be run again.

use crate::error::{HelperError, Result};
use crate::keyfile::AP_IFACE;
use crate::radio::{split_terse, Radio};
use crate::sys::{write_atomic, Ctx};

pub const REVERT_TIMER: &str = "skyctl-wifi-revert";
pub const HOTSPOT_TIMER: &str = "skyctl-wifi-hotspot";
/// Not "skyctl-wifi-start": a transient unit cannot have the name of a packaged one (systemd refuses it).
pub const RESCUE_TIMER: &str = "skyctl-wifi-rescue";
pub const DHCP_UNIT: &str = "skyctl-wifi-dhcp.service";
/// The follower of dual mode (`follow`): runs while there is a dual hotspot, up or waiting.
pub const FOLLOW_UNIT: &str = "skyctl-wifi-follow.service";
pub const NFT_TABLE: &str = "skyctl_wifi";

pub fn active_connections(ctx: &Ctx) -> Vec<(String, String)> {
    let o = ctx.run("nmcli", &["-t", "-f", "NAME,DEVICE", "connection", "show", "--active"], None);
    o.stdout
        .lines()
        .map(split_terse)
        .filter(|f| f.len() >= 2 && !f[0].is_empty())
        .map(|f| (f[0].clone(), f[1].clone()))
        .collect()
}

pub fn devices(ctx: &Ctx) -> Vec<(String, String, String)> {
    let o = ctx.run("nmcli", &["-t", "-f", "DEVICE,TYPE,STATE", "device"], None);
    o.stdout.lines().map(split_terse).filter(|f| f.len() >= 3).map(|f| (f[0].clone(), f[1].clone(), f[2].clone())).collect()
}

/// A way in other than Wi-Fi: an Ethernet link that is up.
pub fn ethernet_up(ctx: &Ctx) -> bool {
    devices(ctx).iter().any(|(_, t, s)| t == "ethernet" && s == "connected")
}

/// Wi-Fi or Ethernet connected, not counting the virtual `ap0` (the hotspot is no way in for the box itself).
pub fn any_uplink(ctx: &Ctx) -> bool {
    let active = active_connections(ctx);
    // a radio that is serving the hotspot is "connected" to nothing
    let serving = |dev: &str| active.iter().any(|(n, d)| d == dev && (n == crate::keyfile::HOTSPOT_PROFILE || n == crate::keyfile::HOTSPOT_RADIO_PROFILE));
    devices(ctx).iter().any(|(d, t, s)| (t == "ethernet" || t == "wifi") && s == "connected" && d != AP_IFACE && !serving(d))
}

pub fn nm_reload(ctx: &Ctx) -> Result<()> {
    ctx.must("nmcli", &["connection", "reload"]).map(|_| ())
}

pub fn nm_up(ctx: &Ctx, name: &str, iface: Option<&str>) -> Result<()> {
    let mut a = vec!["connection", "up", "id", name];
    if let Some(i) = iface {
        a.push("ifname");
        a.push(i);
    }
    let o = ctx.run("nmcli", &a, None);
    if o.ok() {
        Ok(())
    } else {
        let msg = format!("{}\n{}", o.stderr, o.stdout);
        if crate::radio::looks_like_ap_not_allowed(&msg) {
            return Err(HelperError::new("ap_channel_not_allowed", "the radio does not allow a hotspot on this channel"));
        }
        Err(HelperError::new("command_failed", format!("could not bring {name} up: {}", o.stderr.trim().lines().next().unwrap_or(""))))
    }
}

pub fn nm_down(ctx: &Ctx, name: &str) {
    let _ = ctx.run("nmcli", &["connection", "down", "id", name], None);
}

pub fn ap0_exists(ctx: &Ctx) -> bool {
    let o = ctx.run("iw", &["dev"], None);
    crate::radio::parse_iw_dev(&o.stdout).iter().any(|i| i.name == AP_IFACE)
}

/// Creates `ap0` on the managed radio and waits until NetworkManager lists it as `disconnected` (measured on the Pi: activating at once fails with
/// "device is not available"). Returns whether it was created now.
pub fn ensure_ap0(ctx: &Ctx, radio: &Radio) -> Result<bool> {
    let mut created = false;
    if !ap0_exists(ctx) {
        ctx.must("iw", &["dev", &radio.iface, "interface", "add", AP_IFACE, "type", "__ap"])?;
        created = true;
    }
    for _ in 0..20 {
        // an already active ap0 is fine too
        if devices(ctx).iter().any(|(d, _, s)| d == AP_IFACE && (s == "disconnected" || s == "connected")) {
            // NetworkManager must never join a network on `ap0` by itself: a second client on the one radio crashed the Pi's Wi-Fi firmware
            let _ = ctx.run("nmcli", &["device", "set", AP_IFACE, "autoconnect", "no"], None);
            return Ok(created);
        }
        ctx.clock.sleep_ms(500);
    }
    Err(HelperError::new("ap0_not_ready", "NetworkManager did not list the virtual hotspot interface in time"))
}

/// How long a radio may take to be back after its firmware restarted (measured on the Pi: under a second, NetworkManager a few more).
pub const RADIO_WAIT_MS: u64 = 15_000;

/// Waits for the managed radio to exist and be usable by NetworkManager again (it disappears for a moment when its firmware restarts).
pub fn wait_for_radio(ctx: &Ctx) -> Option<Radio> {
    let start = ctx.clock.mono_ms();
    loop {
        if let Some(r) = crate::radio::managed_radio(ctx) {
            if devices(ctx).iter().any(|(d, _, s)| d == &r.iface && s != "unavailable" && s != "unmanaged") {
                return Some(r);
            }
        }
        if ctx.clock.mono_ms().saturating_sub(start) >= RADIO_WAIT_MS {
            return None;
        }
        ctx.clock.sleep_ms(1000);
    }
}

pub fn remove_ap0(ctx: &Ctx) {
    if ap0_exists(ctx) {
        let _ = ctx.run("iw", &["dev", AP_IFACE, "del"], None);
    }
}

/// The hotspot's own DHCP: this interface only. With no names (the Secure address is off) there is no DNS server at all, no router and no DNS server in
/// the lease (so a phone keeps its mobile data). With names (ADR 0085, addendum to ADR 0081) it also answers DNS for those names only, with the
/// hotspot's address: no upstream (`no-resolv`, no `server=`, so every other query is REFUSED), no names from leases or files, no router still.
pub fn dnsmasq_conf(iface: &str, names: &[String]) -> String {
    let head = format!("# written by skyctl-wifi-helper; do not edit\nconf-file=/dev/null\ninterface={iface}\nbind-dynamic\nno-resolv\nno-hosts\n");
    let dhcp = "dhcp-range=10.42.0.10,10.42.0.100,12h\ndhcp-option=3\n";
    let tail = "dhcp-authoritative\ndhcp-leasefile=/run/skyctl-wifi-dhcp/leases\n";
    if names.is_empty() {
        return format!("{head}port=0\n{dhcp}dhcp-option=6\n{tail}");
    }
    let mut dns = String::from("port=53\ndomain-needed\ndhcp-ignore-names\n");
    for n in names {
        // a name is checked by `validate_own_name` before it gets here; this is the second lock on a config file
        if crate::model::validate_own_name("names", n).is_ok() {
            dns.push_str(&format!("address=/{n}/{HOTSPOT_ADDRESS}\n"));
        }
    }
    format!("{head}{dns}{dhcp}dhcp-option=6,{HOTSPOT_ADDRESS}\n{tail}")
}

/// The hotspot's own address.
pub const HOTSPOT_ADDRESS: &str = "10.42.0.1";

/// The saved names (empty when none, or when the file is unreadable: the hotspot then has no DNS, as before).
pub fn load_own_names(paths: &crate::sys::Paths) -> Vec<String> {
    let v: Vec<String> = std::fs::read_to_string(paths.own_names()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    v.into_iter().filter(|n| crate::model::validate_own_name("names", n).is_ok()).take(2).collect()
}

/// Forwarded traffic into and out of the hotspot interface is dropped, so nothing else on the box that turns forwarding on can route it.
pub fn nft_rules(iface: &str) -> String {
    format!(
        "table inet {NFT_TABLE}\ndelete table inet {NFT_TABLE}\ntable inet {NFT_TABLE} {{\n\tchain forward {{\n\t\ttype filter hook forward priority -10; policy accept;\n\t\tiifname \"{iface}\" drop\n\t\toifname \"{iface}\" drop\n\t}}\n}}\n"
    )
}

fn check_iface(iface: &str) -> Result<()> {
    if iface.is_empty() || iface.len() > 15 || !iface.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
        return Err(HelperError::new("internal", "an unsafe interface name"));
    }
    Ok(())
}

/// The forwarding drop goes in BEFORE the access point comes up, so there is no window in which the hotspot could be routed.
pub fn install_forward_drop(ctx: &Ctx, iface: &str) -> Result<()> {
    check_iface(iface)?;
    let o = ctx.run("nft", &["-f", "-"], Some(&nft_rules(iface)));
    if !o.ok() {
        return Err(HelperError::new("command_failed", "could not install the forwarding drop (nft)"));
    }
    Ok(())
}

pub fn start_dhcp(ctx: &Ctx, iface: &str) -> Result<()> {
    check_iface(iface)?;
    write_atomic(&ctx.paths.dhcp_dir().join("dnsmasq.conf"), &dnsmasq_conf(iface, &load_own_names(&ctx.paths)), 0o644)?;
    ctx.must("systemctl", &["restart", DHCP_UNIT])?;
    Ok(())
}

/// The hotspot needs `nft` and `dnsmasq`: say so before anything is changed.
pub fn hotspot_tools_present(ctx: &Ctx) -> bool {
    ctx.run("nft", &["--version"], None).ok() && ctx.run("dnsmasq", &["--version"], None).ok()
}

pub fn stop_dhcp(ctx: &Ctx) {
    let _ = ctx.run("systemctl", &["stop", DHCP_UNIT], None);
    let _ = ctx.run("nft", &["delete", "table", "inet", NFT_TABLE], None);
}

/// A transient timer that starts the helper's own verb later. `--on-active` counts on the monotonic clock. The timer is replaced when it exists.
pub fn schedule(ctx: &Ctx, timer: &str, secs: u64, verb: &str) -> Result<()> {
    cancel(ctx, timer);
    let unit = format!("--unit={timer}");
    let on = format!("--on-active={}s", secs.max(1));
    let target = format!("skyctl-wifi@{verb}.service");
    let r = ctx.must("systemd-run", &[&unit, &on, "--collect", "systemctl", "start", "--no-block", &target]).map(|_| ());
    if let Err(e) = &r {
        ctx.log(&format!("could not schedule {timer}: {e}"));
    }
    r
}

pub fn cancel(ctx: &Ctx, timer: &str) {
    let t = format!("{timer}.timer");
    let _ = ctx.run("systemctl", &["stop", &t], None);
}
