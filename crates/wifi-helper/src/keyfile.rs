//! NetworkManager keyfiles (`/etc/NetworkManager/system-connections/<name>.nmconnection`), written by the helper itself so that a password never
//! travels in a command line. The caller's text is validated before it gets here (no control characters); `esc` still guards the one escape GKeyFile has.

use crate::model::parse_cidr;

pub const HOTSPOT_PROFILE: &str = "skyctl-hotspot-ap";
/// The hotspot on the radio itself (no dual mode, or the fallback when the client network is out of range): bound by the radio's permanent MAC.
pub const HOTSPOT_RADIO_PROFILE: &str = "skyctl-hotspot-radio";
pub const AP_IFACE: &str = "ap0";
pub const AP_ADDRESS: &str = "10.42.0.1/24";

/// A stable id from a name (not a secret): the same profile gets the same UUID every time, so writing it twice changes nothing.
pub fn uuid_for(name: &str) -> String {
    let mut h: u128 = 0x6c62272e07bb014262b821756295c58d;
    for b in b"skyctl-wifi:".iter().chain(name.as_bytes()) {
        h ^= *b as u128;
        h = h.wrapping_mul(0x0000000001000000000000000000013b);
    }
    h = (h & !(0xf000u128 << 64)) | (0x5000u128 << 64); // version 5 style
    h = (h & !(0xc000u128 << 48)) | (0x8000u128 << 48); // variant
    let s = format!("{h:032x}");
    format!("{}-{}-{}-{}-{}", &s[0..8], &s[8..12], &s[12..16], &s[16..20], &s[20..32])
}

/// The profile name for a saved network: a short hash of the SSID, never the SSID itself (it may hold any characters).
pub fn client_profile_name(ssid: &str) -> String {
    let u = uuid_for(&format!("client:{ssid}"));
    format!("skyctl-net-{}", &u[0..8])
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\")
}

/// The SSID as a list of byte values: unambiguous, and no character of it can end a line or start a section.
pub fn ssid_bytes(ssid: &str) -> String {
    ssid.bytes().map(|b| format!("{b};")).collect()
}

pub fn ssid_from_bytes(list: &str) -> Option<String> {
    let t = list.trim();
    if t.is_empty() {
        return None;
    }
    if t.contains(';') && t.split(';').filter(|x| !x.is_empty()).all(|x| x.parse::<u8>().is_ok()) {
        let bytes: Vec<u8> = t.split(';').filter(|x| !x.is_empty()).map(|x| x.parse().unwrap()).collect();
        return String::from_utf8(bytes).ok();
    }
    Some(t.replace("\\\\", "\\"))
}

pub struct Radio<'a> {
    /// The permanent MAC of the built-in radio: every profile is bound to it. `None` for the virtual `ap0`, bound by name.
    pub mac: Option<&'a str>,
    pub iface: Option<&'a str>,
}

pub enum Security<'a> {
    Open,
    Psk(&'a str),
}

pub struct ClientProfile<'a> {
    pub name: &'a str,
    pub ssid: &'a str,
    pub security: Security<'a>,
    pub autoconnect: bool,
    pub priority: i32,
    pub lock_24: bool,
    /// (address/prefix, gateway, dns) for a fixed address.
    pub fixed: Option<(&'a str, &'a str, &'a [String])>,
    pub mac: Option<&'a str>,
}

pub fn client_keyfile(p: &ClientProfile) -> String {
    let mut s = String::new();
    s += &format!("[connection]\nid={}\nuuid={}\ntype=wifi\nautoconnect={}\nautoconnect-priority={}\n", p.name, uuid_for(p.name), p.autoconnect, p.priority);
    s += &format!("\n[wifi]\nmode=infrastructure\nssid={}\n", ssid_bytes(p.ssid));
    if p.lock_24 {
        s += "band=bg\n";
    }
    if let Some(m) = p.mac {
        s += &format!("mac-address={m}\n");
    }
    if let Security::Psk(k) = p.security {
        s += &format!("\n[wifi-security]\nkey-mgmt=wpa-psk\npsk={}\n", esc(k));
    }
    match p.fixed {
        Some((addr, gw, dns)) => {
            s += &format!("\n[ipv4]\nmethod=manual\naddress1={addr},{gw}\n");
            if !dns.is_empty() {
                s += &format!("dns={};\n", dns.join(";"));
            }
            // a collision fails visibly instead of silently sharing an address (the rescue hotspot then comes up)
            s += "dad-timeout=3000\n";
        }
        None => s += "\n[ipv4]\nmethod=auto\n",
    }
    s += "\n[ipv6]\nmethod=auto\n";
    s
}

pub struct HotspotProfile<'a> {
    pub name: &'a str,
    pub ssid: &'a str,
    pub psk: &'a str,
    pub band: &'a str,
    pub channel: Option<u32>,
    pub autoconnect: bool,
    pub radio: Radio<'a>,
}

/// The no-routing hotspot (ADR 0081, decision 8): a manual address, never a default route, no NetworkManager `shared` (which forwards and NATs), WPA2 only.
pub fn hotspot_keyfile(p: &HotspotProfile) -> String {
    let mut s = String::new();
    s += &format!("[connection]\nid={}\nuuid={}\ntype=wifi\nautoconnect={}\n", p.name, uuid_for(p.name), p.autoconnect);
    if let Some(i) = p.radio.iface {
        s += &format!("interface-name={i}\n");
    }
    s += &format!("\n[wifi]\nmode=ap\nssid={}\nband={}\n", ssid_bytes(p.ssid), p.band);
    if let Some(c) = p.channel {
        s += &format!("channel={c}\n");
    }
    if let Some(m) = p.radio.mac {
        s += &format!("mac-address={m}\n");
    }
    s += &format!("\n[wifi-security]\nkey-mgmt=wpa-psk\nproto=rsn;\npairwise=ccmp;\ngroup=ccmp;\npmf=1\npsk={}\n", esc(p.psk));
    s += &format!("\n[ipv4]\nmethod=manual\naddress1={AP_ADDRESS}\nnever-default=true\nmay-fail=false\n");
    s += "\n[ipv6]\nmethod=link-local\n";
    s
}

/// `key` of `[section]` in a keyfile, as written (an escaped backslash is undone).
pub fn get(content: &str, section: &str, key: &str) -> Option<String> {
    let mut in_sec = false;
    for line in content.lines() {
        let l = line.trim_end();
        if l.starts_with('[') && l.ends_with(']') {
            in_sec = &l[1..l.len() - 1] == section;
            continue;
        }
        if in_sec {
            if let Some((k, v)) = l.split_once('=') {
                if k.trim() == key {
                    return Some(v.replace("\\\\", "\\"));
                }
            }
        }
    }
    None
}

pub fn ssid_of(content: &str) -> Option<String> {
    get(content, "wifi", "ssid").or_else(|| get(content, "802-11-wireless", "ssid")).and_then(|s| ssid_from_bytes(&s))
}

pub fn mode_of(content: &str) -> Option<String> {
    get(content, "wifi", "mode").or_else(|| get(content, "802-11-wireless", "mode"))
}

pub fn psk_of(content: &str) -> Option<String> {
    get(content, "wifi-security", "psk").or_else(|| get(content, "802-11-wireless-security", "psk"))
}

/// Sets `key` in `[section]`: replaced where it is, inserted when the section lacks it (NetworkManager drops default-valued keys when it rewrites a
/// profile), the section appended when there is none. The rest of the text is kept as it is.
pub fn set(content: &str, section: &str, key: &str, value: &str) -> String {
    let mut out = String::new();
    let mut in_sec = false;
    let mut done = false;
    let mut seen_section = false;
    for line in content.lines() {
        let l = line.trim_end();
        if l.starts_with('[') && l.ends_with(']') {
            if in_sec && !done {
                out += &format!("{key}={value}\n");
                done = true;
            }
            in_sec = &l[1..l.len() - 1] == section;
            if in_sec {
                seen_section = true;
            }
        } else if in_sec && !done {
            if let Some((k, _)) = l.split_once('=') {
                if k.trim() == key {
                    out += &format!("{key}={value}\n");
                    done = true;
                    continue;
                }
            }
        }
        out += line;
        out.push('\n');
    }
    if !done {
        if !seen_section {
            out += &format!("\n[{section}]\n");
        }
        out += &format!("{key}={value}\n");
    }
    out
}

/// The `[wifi-security]` block of an existing profile, kept when a plan sends no new password.
pub fn security_block(content: &str) -> Option<String> {
    let mut out = String::new();
    let mut in_sec = false;
    for line in content.lines() {
        let l = line.trim_end();
        if l.starts_with('[') && l.ends_with(']') {
            in_sec = &l[1..l.len() - 1] == "wifi-security" || &l[1..l.len() - 1] == "802-11-wireless-security";
        }
        if in_sec {
            out += l;
            out.push('\n');
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

pub fn escape_psk(s: &str) -> String {
    esc(s)
}

/// The join QR text (`WIFI:T:WPA;S:<ssid>;P:<password>;;`): `\ ; , : "` are escaped.
pub fn wifi_qr(ssid: &str, psk: &str) -> String {
    fn q(s: &str) -> String {
        let mut o = String::new();
        for c in s.chars() {
            if matches!(c, '\\' | ';' | ',' | ':' | '"') {
                o.push('\\');
            }
            o.push(c);
        }
        o
    }
    format!("WIFI:T:WPA;S:{};P:{};;", q(ssid), q(psk))
}

/// Used by the hotspot adoption: the `address/prefix` of the old profile, if it was fixed.
pub fn old_address(content: &str) -> Option<([u8; 4], u8)> {
    let a = get(content, "ipv4", "address1")?;
    parse_cidr("a", a.split(',').next()?).ok()
}

/// Sets or removes `band=` in the `[wifi]` section of a client profile (the 2.4 GHz lock), the rest of the text kept as it is.
pub fn with_band(content: &str, band: Option<&str>) -> String {
    let mut out = String::new();
    let mut in_wifi = false;
    for line in content.lines() {
        let l = line.trim_end();
        if l.starts_with('[') && l.ends_with(']') {
            in_wifi = &l[1..l.len() - 1] == "wifi" || &l[1..l.len() - 1] == "802-11-wireless";
            out += line;
            out.push('\n');
            if in_wifi {
                if let Some(b) = band {
                    out += &format!("band={b}\n");
                }
            }
            continue;
        }
        if in_wifi && l.split_once('=').map(|(k, _)| k.trim() == "band").unwrap_or(false) {
            continue;
        }
        out += line;
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_is_stable_and_shaped() {
        let a = uuid_for("x");
        assert_eq!(a, uuid_for("x"));
        assert_ne!(a, uuid_for("y"));
        assert_eq!(a.len(), 36);
        assert_eq!(a.matches('-').count(), 4);
    }

    #[test]
    fn ssid_round_trips_even_when_hostile() {
        for s in ["Home", "a=b", "[evil]", "x;y", "é ü", "12345", "back\\slash"] {
            let k = client_keyfile(&ClientProfile {
                name: "n", ssid: s, security: Security::Open, autoconnect: true, priority: 0, lock_24: false, fixed: None, mac: None,
            });
            assert_eq!(ssid_of(&k).as_deref(), Some(s));
            // one section header per section, nothing injected
            assert_eq!(k.matches("\n[").count() + 1, 4, "{k}");
        }
    }

    #[test]
    fn password_cannot_break_out() {
        let k = hotspot_keyfile(&HotspotProfile {
            name: HOTSPOT_PROFILE, ssid: "S", psk: "a\\b=c;d[e]f", band: "bg", channel: Some(6), autoconnect: false, radio: Radio { mac: None, iface: Some("ap0") },
        });
        assert_eq!(psk_of(&k).as_deref(), Some("a\\b=c;d[e]f"));
        assert!(k.contains("method=manual") && k.contains("never-default=true") && k.contains("address1=10.42.0.1/24"));
        assert!(!k.contains("shared"));
        assert!(k.contains("proto=rsn;") && k.contains("pairwise=ccmp;"));
        assert!(!k.contains("sae") && !k.contains("hidden"));
    }

    #[test]
    fn fixed_address_and_lock() {
        let dns = vec!["172.20.10.1".to_string()];
        let k = client_keyfile(&ClientProfile {
            name: "n", ssid: "Phone", security: Security::Psk("12345678"), autoconnect: false, priority: 5, lock_24: true,
            fixed: Some(("172.20.10.14/28", "172.20.10.1", &dns)), mac: Some("aa:bb:cc:dd:ee:ff"),
        });
        assert!(k.contains("band=bg") && k.contains("address1=172.20.10.14/28,172.20.10.1") && k.contains("dns=172.20.10.1;"));
        assert!(k.contains("mac-address=aa:bb:cc:dd:ee:ff") && k.contains("autoconnect=false") && k.contains("dad-timeout=3000"));
    }

    #[test]
    fn set_and_get() {
        let k = "[connection]\nid=a\nautoconnect=false\n\n[wifi-security]\npsk=old\n";
        assert_eq!(get(k, "connection", "autoconnect").as_deref(), Some("false"));
        let k2 = set(k, "connection", "autoconnect", "true");
        assert_eq!(get(&k2, "connection", "autoconnect").as_deref(), Some("true"));
        assert_eq!(psk_of(&set(&k2, "wifi-security", "psk", "new")).as_deref(), Some("new"));
        assert!(security_block(k).unwrap().contains("psk=old"));
    }

    #[test]
    fn qr() {
        assert_eq!(wifi_qr("a;b", "p:q\\"), "WIFI:T:WPA;S:a\\;b;P:p\\:q\\\\;;");
    }
}
