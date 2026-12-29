//! What the radio and NetworkManager say, read through the runner: the managed radio (the built-in one, found by its permanent MAC, never by
//! its name), the client's channel, whether an access point is allowed on it, the country, and the capability for dual mode (ADR 0081, decision 2).

use crate::sys::Ctx;
use serde::Serialize;

/// `nmcli -t` fields: separated by `:`, with `\:` and `\\` escaped.
pub fn split_terse(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut it = line.chars();
    while let Some(c) = it.next() {
        match c {
            '\\' => {
                if let Some(n) = it.next() {
                    out.last_mut().unwrap().push(n);
                }
            }
            ':' => out.push(String::new()),
            c => out.last_mut().unwrap().push(c),
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Iface {
    pub name: String,
    pub phy: String,
    pub kind: String,
}

/// `iw dev`: "phy#0 / Interface wlan0 / type managed".
pub fn parse_iw_dev(text: &str) -> Vec<Iface> {
    let mut out = Vec::new();
    let mut phy = String::new();
    let mut cur: Option<Iface> = None;
    for line in text.lines() {
        let l = line.trim();
        if let Some(p) = l.strip_prefix("phy#") {
            if let Some(c) = cur.take() {
                out.push(c);
            }
            phy = format!("phy{}", p.trim());
        } else if let Some(n) = l.strip_prefix("Interface ") {
            if let Some(c) = cur.take() {
                out.push(c);
            }
            cur = Some(Iface { name: n.trim().to_string(), phy: phy.clone(), kind: String::new() });
        } else if let Some(t) = l.strip_prefix("type ") {
            if let Some(c) = cur.as_mut() {
                c.kind = t.trim().to_string();
            }
        }
    }
    if let Some(c) = cur.take() {
        out.push(c);
    }
    out
}

/// `iw dev wlan0 info`: the channel number and frequency in MHz.
pub fn parse_channel(text: &str) -> Option<(u32, u32)> {
    for line in text.lines() {
        let l = line.trim();
        if let Some(r) = l.strip_prefix("channel ") {
            // "channel 11 (2462 MHz), width: 20 MHz, center1: 2462 MHz"
            let ch: u32 = r.split_whitespace().next()?.parse().ok()?;
            let mhz: u32 = r.split('(').nth(1)?.split_whitespace().next()?.parse().ok()?;
            return Some((ch, mhz));
        }
    }
    None
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChannelFlags {
    pub channel: u32,
    pub mhz: u32,
    pub disabled: bool,
    pub no_ir: bool,
    pub radar: bool,
}

/// `iw phy <phy> info`, frequency lines: "* 5300.0 MHz [60] (20.0 dBm) (no IR, radar detection)" and "* 2467.0 MHz [12] (disabled)".
pub fn parse_phy_channels(text: &str) -> Vec<ChannelFlags> {
    let mut out = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        let Some(r) = l.strip_prefix("* ") else { continue };
        if !r.contains(" MHz [") {
            continue;
        }
        let mhz = r.split_whitespace().next().and_then(|m| m.split('.').next()).and_then(|m| m.parse::<u32>().ok());
        let ch = r.split('[').nth(1).and_then(|c| c.split(']').next()).and_then(|c| c.parse::<u32>().ok());
        if let (Some(mhz), Some(channel)) = (mhz, ch) {
            out.push(ChannelFlags { channel, mhz, disabled: r.contains("disabled"), no_ir: r.contains("no IR"), radar: r.contains("radar detection") });
        }
    }
    out
}

/// "Supported interface modes:" lists `* AP`.
pub fn phy_supports_ap(text: &str) -> bool {
    let mut in_modes = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("Supported interface modes") {
            in_modes = true;
            continue;
        }
        if in_modes {
            if let Some(m) = t.strip_prefix("* ") {
                if m.trim() == "AP" {
                    return true;
                }
            } else {
                in_modes = false;
            }
        }
    }
    false
}

/// "valid interface combinations": some combination allows a client (`managed`) and an `AP` together.
pub fn phy_allows_client_and_ap(text: &str) -> bool {
    let mut in_comb = false;
    let mut group: Vec<String> = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("valid interface combinations") {
            in_comb = true;
            continue;
        }
        if !in_comb {
            continue;
        }
        if t.starts_with("* ") {
            group.clear(); // a new combination
        } else if !(t.starts_with("total") || t.starts_with('#')) {
            if !t.is_empty() {
                in_comb = false; // the next heading
            }
            continue;
        }
        for set in t.split("#{").skip(1) {
            group.extend(set.split('}').next().unwrap_or("").split(',').map(|x| x.trim().to_string()));
        }
        if group.iter().any(|x| x == "managed") && group.iter().any(|x| x == "AP") {
            return true;
        }
    }
    false
}

/// `iw reg get`: "country FR: DFS-ETSI" for the first (global) domain; `00` is the unset world domain.
pub fn parse_country(text: &str) -> Option<String> {
    for line in text.lines() {
        if let Some(r) = line.trim().strip_prefix("country ") {
            return r.split(':').next().map(|c| c.trim().to_string());
        }
    }
    None
}

/// Why an access point cannot use a channel, in the plain words the page shows; `None` when it can.
pub fn ap_channel_problem(channels: &[ChannelFlags], channel: u32, mhz: u32) -> Option<String> {
    let found = channels.iter().find(|c| c.channel == channel && (mhz == 0 || c.mhz == mhz)).or_else(|| channels.iter().find(|c| c.mhz == mhz && mhz != 0));
    match found {
        None => None, // not listed: nothing known against it
        Some(c) if c.radar => Some(format!("channel {channel} is a radar (DFS) channel, where a hotspot is not allowed")),
        Some(c) if c.no_ir => Some(format!("channel {channel} does not allow starting a hotspot in this country")),
        Some(c) if c.disabled => Some(format!("channel {channel} is not allowed in this country")),
        _ => None,
    }
}

/// Helps the supplicant's own words become ours.
pub fn looks_like_ap_not_allowed(stderr_or_log: &str) -> bool {
    stderr_or_log.contains("not allowed for AP mode") || stderr_or_log.contains("NO-IR") || stderr_or_log.contains("RADAR")
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Radio {
    pub iface: String,
    pub phy: String,
    pub mac: Option<String>,
    pub builtin: bool,
}

fn bus_of(ctx: &Ctx, iface: &str) -> Option<String> {
    let link = std::fs::read_link(ctx.paths.net_class().join(iface).join("device").join("subsystem")).ok()?;
    link.file_name().map(|n| n.to_string_lossy().into_owned())
}

/// The permanent MAC: the interface's address while it has not been changed (`addr_assign_type` 0), else `ethtool -P`.
pub fn permanent_mac(ctx: &Ctx, iface: &str) -> Option<String> {
    let base = ctx.paths.net_class().join(iface);
    let assign = std::fs::read_to_string(base.join("addr_assign_type")).ok().map(|s| s.trim().to_string());
    if assign.as_deref() == Some("0") {
        if let Ok(a) = std::fs::read_to_string(base.join("address")) {
            let a = a.trim().to_lowercase();
            if is_mac(&a) {
                return Some(a);
            }
        }
    }
    let o = ctx.run("ethtool", &["-P", iface], None);
    if o.ok() {
        let m = o.stdout.trim().rsplit(' ').next().unwrap_or("").to_lowercase();
        if is_mac(&m) {
            return Some(m);
        }
    }
    None
}

pub fn is_mac(s: &str) -> bool {
    let p: Vec<&str> = s.split(':').collect();
    p.len() == 6 && p.iter().all(|x| x.len() == 2 && x.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()))
}

/// A radio's own interface: `managed`, or `AP` while the hotspot sits on the radio itself. `ap0` (made by the helper) is never the radio.
fn is_radio_iface(i: &Iface) -> bool {
    matches!(i.kind.as_str(), "managed" | "AP") && i.name != crate::keyfile::AP_IFACE
}

/// The one radio the helper manages: the first non-USB one (on a Pi the built-in one on the SDIO bus). A USB radio is never managed on a Pi (no dongle
/// support: it is listed read-only by the caller as "not used"); on another computer with no built-in radio the first one is used.
pub fn managed_radio(ctx: &Ctx) -> Option<Radio> {
    let o = ctx.run("iw", &["dev"], None);
    if !o.ok() {
        return None;
    }
    let ifs: Vec<Iface> = parse_iw_dev(&o.stdout).into_iter().filter(is_radio_iface).collect();
    let builtin = ifs.iter().find(|i| bus_of(ctx, &i.name).as_deref() != Some("usb"));
    let pick = match builtin {
        Some(b) => b,
        None if is_raspberry_pi(ctx) => return None,
        None => ifs.first()?,
    };
    Some(Radio { iface: pick.name.clone(), phy: pick.phy.clone(), mac: permanent_mac(ctx, &pick.name), builtin: bus_of(ctx, &pick.name).as_deref() != Some("usb") })
}

pub fn other_radios(ctx: &Ctx, managed: &Radio) -> Vec<String> {
    let o = ctx.run("iw", &["dev"], None);
    parse_iw_dev(&o.stdout).into_iter().filter(|i| is_radio_iface(i) && i.name != managed.iface).map(|i| i.name).collect()
}

pub fn is_raspberry_pi(ctx: &Ctx) -> bool {
    std::fs::read(ctx.paths.device_tree_model()).map(|b| b.starts_with(b"Raspberry Pi")).unwrap_or(false)
}

pub fn client_channel(ctx: &Ctx, radio: &Radio) -> Option<(u32, u32)> {
    let o = ctx.run("iw", &["dev", &radio.iface, "info"], None);
    if o.ok() {
        parse_channel(&o.stdout)
    } else {
        None
    }
}

pub fn phy_info(ctx: &Ctx, radio: &Radio) -> Option<String> {
    let o = ctx.run("iw", &["phy", &radio.phy, "info"], None);
    if o.ok() {
        Some(o.stdout)
    } else {
        None
    }
}

/// `rfkill list wifi`: (soft blocked, hard blocked) when any Wi-Fi switch says yes.
pub fn parse_rfkill(text: &str) -> (bool, bool) {
    let yes = |label: &str| text.lines().any(|l| l.trim().strip_prefix(label).is_some_and(|v| v.trim() == "yes"));
    (yes("Soft blocked:"), yes("Hard blocked:"))
}

/// Whether the Wi-Fi radio is switched off by rfkill: `Some((soft, hard))`, `None` when rfkill is not there (nothing to say then).
pub fn rfkill_state(ctx: &Ctx) -> Option<(bool, bool)> {
    let o = ctx.run("rfkill", &["list", "wifi"], None);
    o.ok().then(|| parse_rfkill(&o.stdout))
}

pub fn country(ctx: &Ctx) -> Option<String> {
    let o = ctx.run("iw", &["reg", "get"], None);
    if o.ok() {
        parse_country(&o.stdout)
    } else {
        None
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Capability {
    pub available: bool,
    pub why_not: Option<&'static str>,
}

/// The server's `dual.why_not` words: `not_a_pi`, `no_ap_mode`, `combination_not_offered`, `iw_missing`. (`client_on_dfs_channel` is decided with the plan.)
pub fn dual_capability(ctx: &Ctx, radio: &Radio) -> Capability {
    let no = |w| Capability { available: false, why_not: Some(w) };
    if !is_raspberry_pi(ctx) {
        return no("not_a_pi");
    }
    let Some(info) = phy_info(ctx, radio) else { return no("iw_missing") };
    if !phy_supports_ap(&info) {
        return no("no_ap_mode");
    }
    if !phy_allows_client_and_ap(&info) {
        return no("combination_not_offered");
    }
    Capability { available: true, why_not: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const IW_INFO: &str = "Wiphy phy0\n\tSupported interface modes:\n\t\t * IBSS\n\t\t * managed\n\t\t * AP\n\t\t * P2P-client\n\tvalid interface combinations:\n\t\t * #{ managed } <= 1, #{ AP } <= 1, #{ P2P-client } <= 1, #{ P2P-device } <= 1,\n\t\t   total <= 4, #channels <= 1\n\tFrequencies:\n\t\t\t* 2462.0 MHz [11] (20.0 dBm)\n\t\t\t* 5180.0 MHz [36] (20.0 dBm)\n\t\t\t* 5300.0 MHz [60] (20.0 dBm) (no IR, radar detection)\n\t\t\t* 5260.0 MHz [52] (disabled)\n";

    #[test]
    fn terse() {
        assert_eq!(split_terse("a\\:b:c:\\\\d"), vec!["a:b", "c", "\\d"]);
        assert_eq!(split_terse("wlan0:wifi:connected"), vec!["wlan0", "wifi", "connected"]);
    }

    #[test]
    fn iw_dev() {
        let t = "phy#0\n\tInterface ap0\n\t\tifindex 4\n\t\ttype __ap\nphy#0\n\tInterface wlan0\n\t\ttype managed\nphy#1\n\tInterface wlan1\n\t\ttype managed\n";
        let v = parse_iw_dev(t);
        assert_eq!(v.len(), 3);
        assert_eq!(v[0], Iface { name: "ap0".into(), phy: "phy0".into(), kind: "__ap".into() });
        assert_eq!(v[2].phy, "phy1");
    }

    #[test]
    fn channel_and_flags() {
        assert_eq!(parse_channel("Interface wlan0\n\tchannel 11 (2462 MHz), width: 20 MHz, center1: 2462 MHz\n"), Some((11, 2462)));
        assert_eq!(parse_channel("Interface wlan0\n\ttype managed\n"), None);
        let ch = parse_phy_channels(IW_INFO);
        assert_eq!(ch.len(), 4);
        assert!(ch[2].radar && ch[2].no_ir && !ch[0].radar && ch[3].disabled);
        assert_eq!(ap_channel_problem(&ch, 11, 2462), None);
        assert!(ap_channel_problem(&ch, 60, 5300).unwrap().contains("radar"));
        assert!(ap_channel_problem(&ch, 52, 5260).unwrap().contains("not allowed"));
        assert_eq!(ap_channel_problem(&ch, 7, 2442), None);
    }

    #[test]
    fn capability_text_of_the_real_pi() {
        assert!(phy_supports_ap(IW_INFO));
        assert!(phy_allows_client_and_ap(IW_INFO));
        let one_job = "\tSupported interface modes:\n\t\t * managed\n\t\t * AP\n\tvalid interface combinations:\n\t\t * #{ managed } <= 1,\n\t\t   total <= 1, #channels <= 1\n\t\t * #{ AP } <= 1,\n\t\t   total <= 1, #channels <= 1\n";
        assert!(phy_supports_ap(one_job));
        assert!(!phy_allows_client_and_ap(one_job));
        assert!(!phy_supports_ap("\tSupported interface modes:\n\t\t * managed\n\tvalid interface combinations:\n"));
    }

    #[test]
    fn rfkill_lists() {
        assert_eq!(parse_rfkill("0: phy0: Wireless LAN\n\tSoft blocked: yes\n\tHard blocked: no\n"), (true, false));
        assert_eq!(parse_rfkill("0: phy0: Wireless LAN\n\tSoft blocked: no\n\tHard blocked: yes\n"), (false, true));
        assert_eq!(parse_rfkill("0: phy0: Wireless LAN\n\tSoft blocked: no\n\tHard blocked: no\n"), (false, false));
        assert_eq!(parse_rfkill(""), (false, false));
    }

    #[test]
    fn country() {
        assert_eq!(parse_country("global\ncountry 00: DFS-UNSET\n"), Some("00".into()));
        assert_eq!(parse_country("global\ncountry FR: DFS-ETSI\n"), Some("FR".into()));
        assert_eq!(parse_country(""), None);
    }

    #[test]
    fn macs() {
        assert!(is_mac("2c:cf:67:aa:bb:cc"));
        assert!(!is_mac("2C:CF:67:AA:BB:CC"));
        assert!(!is_mac("2c:cf:67:aa:bb"));
        assert!(looks_like_ap_not_allowed("Frequency 5300 (primary) not allowed for AP mode, flags: NO-IR RADAR"));
    }
}
