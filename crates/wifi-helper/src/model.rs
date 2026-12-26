//! The request file and its validation (ADR 0081, decision 3). A closed schema: an unknown key is refused. Nothing here is ever a command line,
//! a path or an interface name; the helper finds the radio itself. Errors name the field and never repeat the value.

use crate::error::{HelperError, Result};
use serde::{Deserialize, Serialize};

pub const MAX_REQUEST_BYTES: u64 = 8 * 1024;

/// Every instance name the template unit accepts. The first group may be started by the app (the polkit rule lists exactly these);
/// the second group is started by systemd itself (timers, the boot) and is not in the rule.
pub const APP_VERBS: &[&str] = &[
    "status", "plan", "apply", "confirm", "revert", "scan", "hotspot-on", "hotspot-off", "hotspot-extend", "password", "reveal", "country", "unblock",
    "adopt", "own-names",
];
pub const SYSTEM_VERBS: &[&str] = &["boot", "start", "revert-timer", "hotspot-expire", "revert-files", "follow"];

pub fn is_verb(v: &str) -> bool {
    APP_VERBS.contains(&v) || SYSTEM_VERBS.contains(&v)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub v: u32,
    pub verb: String,
    /// The idempotency key of the route: the same id twice does the change once.
    pub id: Option<String>,
    pub plan: Option<Plan>,
    pub trial_id: Option<String>,
    pub force: Option<bool>,
    pub minutes: Option<u32>,
    pub password: Option<String>,
    pub country: Option<String>,
    pub profile: Option<String>,
    /// `person` (the default) for a revert asked by a person.
    pub who: Option<String>,
    /// For `own-names`: the box's own secure names (ADR 0085) that the hotspot's DNS answers. Empty (or absent) turns the DNS off again.
    pub names: Option<Vec<String>>,
}

/// The only zone the hotspot's DNS may ever answer for: the project's dedicated domain for box names (ADR 0085).
pub const OWN_ZONE: &str = "skyctl.link";

/// `<id>.skyctl.link`: one lower-case label (letters and digits, 1 to 32) under the zone and nothing else, so a request can never make the box answer for
/// any other name.
pub fn validate_own_name(field: &str, s: &str) -> Result<()> {
    let bad = || HelperError::invalid(field, "a computer name is <id>.skyctl.link: lower-case letters and digits");
    let id = s.strip_suffix(&format!(".{OWN_ZONE}")).ok_or_else(bad)?;
    if id.is_empty() || id.len() > 32 || !id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()) {
        return Err(bad());
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Client,
    Hotspot,
    Both,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartRule {
    Manual,
    Boot,
    NoKnown,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub mode: Mode,
    #[serde(default)]
    pub lock_24: bool,
    pub network: Option<NetworkPlan>,
    pub hotspot: Option<HotspotPlan>,
    /// 2, 5 or 10; default 5.
    pub confirm_minutes: Option<u32>,
    /// A duration for the hotspot (minutes), `None` until it is turned off.
    pub hotspot_minutes: Option<u32>,
    pub rescue: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NetworkPlan {
    pub ssid: String,
    /// Only when new or replaced. `None` keeps what the saved profile has (or an open network when there is none).
    pub password: Option<String>,
    pub address: Option<AddressPlan>,
    #[serde(default = "yes")]
    pub autoconnect: bool,
    pub priority: Option<i32>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddressPlan {
    /// `a.b.c.d/p`
    pub address: String,
    pub gateway: String,
    #[serde(default)]
    pub dns: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HotspotPlan {
    pub ssid: String,
    pub password: Option<String>,
    /// `bg` (2.4 GHz, the default) or `a` (5 GHz, a non-radar channel).
    pub band: Option<String>,
    pub start_rule: Option<StartRule>,
}

/// SSIDs: 1 to 32 bytes of UTF-8 without control characters.
pub fn validate_ssid(field: &str, s: &str) -> Result<()> {
    if s.is_empty() || s.len() > 32 {
        return Err(HelperError::invalid(field, "a network name is 1 to 32 bytes long"));
    }
    if s.chars().any(|c| c.is_control()) {
        return Err(HelperError::invalid(field, "a network name has no control characters"));
    }
    Ok(())
}

/// WPA2-Personal: 8 to 63 printable ASCII characters, no space at either end (a keyfile may trim it).
pub fn validate_passphrase(field: &str, s: &str) -> Result<()> {
    if s.len() < 8 || s.len() > 63 {
        return Err(HelperError::invalid(field, "a Wi-Fi password is 8 to 63 characters long"));
    }
    if !s.bytes().all(|b| (0x20..=0x7e).contains(&b)) {
        return Err(HelperError::invalid(field, "a Wi-Fi password uses printable ASCII characters only"));
    }
    if s.starts_with(' ') || s.ends_with(' ') {
        return Err(HelperError::invalid(field, "a Wi-Fi password does not start or end with a space"));
    }
    Ok(())
}

/// A saved network's password may also be the 64 hexadecimal digits of a raw key.
pub fn validate_client_secret(field: &str, s: &str) -> Result<()> {
    if s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Ok(());
    }
    validate_passphrase(field, s)
}

pub fn parse_ipv4(s: &str) -> Option<[u8; 4]> {
    let mut out = [0u8; 4];
    let mut n = 0;
    for part in s.split('.') {
        if n == 4 || part.is_empty() || part.len() > 3 || !part.bytes().all(|b| b.is_ascii_digit()) || (part.len() > 1 && part.starts_with('0')) {
            return None;
        }
        out[n] = part.parse::<u16>().ok().filter(|v| *v <= 255)? as u8;
        n += 1;
    }
    if n == 4 {
        Some(out)
    } else {
        None
    }
}

/// `a.b.c.d/p` with a prefix of 8 to 30. Returns the address and the prefix.
pub fn parse_cidr(field: &str, s: &str) -> Result<([u8; 4], u8)> {
    let bad = || HelperError::invalid(field, "an address looks like 192.168.1.20/24 (a prefix from 8 to 30)");
    let (a, p) = s.split_once('/').ok_or_else(bad)?;
    let addr = parse_ipv4(a).ok_or_else(bad)?;
    if p.is_empty() || p.len() > 2 || !p.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad());
    }
    let prefix: u8 = p.parse().map_err(|_| bad())?;
    if !(8..=30).contains(&prefix) {
        return Err(bad());
    }
    check_unicast(field, addr)?;
    let mask = u32::MAX << (32 - prefix as u32);
    let v = u32::from_be_bytes(addr);
    if v & !mask == 0 || v & !mask == !mask {
        return Err(HelperError::invalid(field, "that is the network's own or broadcast address, not a host address"));
    }
    Ok((addr, prefix))
}

fn check_unicast(field: &str, a: [u8; 4]) -> Result<()> {
    if a[0] == 0 || a[0] == 127 || a[0] >= 224 || (a[0] == 169 && a[1] == 254) {
        return Err(HelperError::invalid(field, "that address cannot be used by a computer on a network"));
    }
    Ok(())
}

pub fn validate_address(field: &str, a: &AddressPlan) -> Result<()> {
    let (addr, prefix) = parse_cidr(&format!("{field}.address"), &a.address)?;
    let gw = parse_ipv4(&a.gateway).ok_or_else(|| HelperError::invalid(&format!("{field}.gateway"), "a gateway is four numbers like 192.168.1.1"))?;
    check_unicast(&format!("{field}.gateway"), gw)?;
    let mask = u32::MAX << (32 - prefix as u32);
    if u32::from_be_bytes(addr) & mask != u32::from_be_bytes(gw) & mask {
        return Err(HelperError::invalid(&format!("{field}.gateway"), "the gateway is not on the same network as the address"));
    }
    if gw == addr {
        return Err(HelperError::invalid(&format!("{field}.gateway"), "the gateway is the computer's own address"));
    }
    if a.dns.len() > 3 {
        return Err(HelperError::invalid(&format!("{field}.dns"), "at most three DNS servers"));
    }
    for d in &a.dns {
        let ip = parse_ipv4(d).ok_or_else(|| HelperError::invalid(&format!("{field}.dns"), "a DNS server is four numbers like 192.168.1.1"))?;
        check_unicast(&format!("{field}.dns"), ip)?;
    }
    Ok(())
}

/// Two capital letters (ISO 3166 alpha-2). `00` and the user-assigned codes are not countries.
pub fn validate_country(field: &str, s: &str) -> Result<()> {
    let b = s.as_bytes();
    if b.len() != 2 || !b.iter().all(|c| c.is_ascii_uppercase()) || matches!(s, "XX" | "ZZ" | "AA" | "QM" | "QZ") {
        return Err(HelperError::invalid(field, "a country is its two-letter code, in capitals (FR, US, DE)"));
    }
    Ok(())
}

pub fn validate_id(field: &str, s: &str) -> Result<()> {
    if s.is_empty() || s.len() > 64 || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return Err(HelperError::invalid(field, "an id is 1 to 64 letters, digits, - or _"));
    }
    Ok(())
}

/// Channels an access point may ever be asked for (the radio and the country decide the rest): 2.4 GHz 1 to 13, 5 GHz the non-radar ones.
pub fn channel_allowed_for_band(band: &str, ch: u32) -> bool {
    match band {
        "bg" => (1..=13).contains(&ch),
        "a" => matches!(ch, 36 | 40 | 44 | 48 | 149 | 153 | 157 | 161 | 165),
        _ => false,
    }
}

impl Plan {
    pub fn validate(&self) -> Result<()> {
        if let Some(m) = self.confirm_minutes {
            if !matches!(m, 2 | 5 | 10) {
                return Err(HelperError::invalid("plan.confirm_minutes", "the confirm window is 2, 5 or 10 minutes"));
            }
        }
        if let Some(m) = self.hotspot_minutes {
            if !(1..=24 * 60).contains(&m) {
                return Err(HelperError::invalid("plan.hotspot_minutes", "a hotspot duration is 1 minute to 24 hours"));
            }
        }
        if let Some(n) = &self.network {
            validate_ssid("plan.network.ssid", &n.ssid)?;
            if let Some(p) = &n.password {
                validate_client_secret("plan.network.password", p)?;
            }
            if let Some(a) = &n.address {
                validate_address("plan.network.address", a)?;
            }
            if let Some(p) = n.priority {
                if !(-999..=999).contains(&p) {
                    return Err(HelperError::invalid("plan.network.priority", "a priority is between -999 and 999"));
                }
            }
        }
        if let Some(h) = &self.hotspot {
            validate_ssid("plan.hotspot.ssid", &h.ssid)?;
            if let Some(p) = &h.password {
                validate_passphrase("plan.hotspot.password", p)?;
            }
            let band = h.band.as_deref().unwrap_or("bg");
            if band != "bg" && band != "a" {
                return Err(HelperError::invalid("plan.hotspot.band", "the hotspot band is bg (2.4 GHz) or a (5 GHz)"));
            }
        }
        Ok(())
    }
}

impl Request {
    pub fn validate(&self, unit_verb: &str) -> Result<()> {
        if self.v != 1 {
            return Err(HelperError::invalid("v", "unknown request version"));
        }
        if self.verb != unit_verb {
            return Err(HelperError::invalid("verb", "the request is for another verb than the unit that was started"));
        }
        if let Some(id) = &self.id {
            validate_id("id", id)?;
        }
        if let Some(id) = &self.trial_id {
            validate_id("trial_id", id)?;
        }
        if let Some(m) = self.minutes {
            if !(1..=24 * 60).contains(&m) {
                return Err(HelperError::invalid("minutes", "a duration is 1 minute to 24 hours"));
            }
        }
        if let Some(p) = &self.password {
            validate_passphrase("password", p)?;
        }
        if let Some(c) = &self.country {
            validate_country("country", c)?;
        }
        if let Some(p) = &self.profile {
            validate_profile_name("profile", p)?;
        }
        if let Some(w) = &self.who {
            // the app can only ever be a person: `timer`, `boot` and `package` are what the helper writes itself
            if w != "person" {
                return Err(HelperError::invalid("who", "who is person"));
            }
        }
        if let Some(p) = &self.plan {
            p.validate()?;
        }
        if let Some(n) = &self.names {
            if n.len() > 2 {
                return Err(HelperError::invalid("names", "at most two names"));
            }
            for x in n {
                validate_own_name("names", x)?;
            }
        }
        Ok(())
    }

    /// Every secret the request carries, so the logs can blank them.
    pub fn secrets(&self) -> Vec<String> {
        let mut v = Vec::new();
        if let Some(p) = &self.password {
            v.push(p.clone());
        }
        if let Some(p) = &self.plan {
            if let Some(n) = &p.network {
                v.extend(n.password.clone());
            }
            if let Some(h) = &p.hotspot {
                v.extend(h.password.clone());
            }
        }
        v
    }
}

/// A profile (file) name the helper may touch: starts with a letter or digit, then letters, digits, `.`, `_`, `-`. Nothing that is a path or an option.
pub fn validate_profile_name(field: &str, s: &str) -> Result<()> {
    if s.is_empty() || s.len() > 64 || !s.as_bytes()[0].is_ascii_alphanumeric() || !s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')) {
        return Err(HelperError::invalid(field, "a profile name is letters, digits, . _ - only"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssid_rules() {
        assert!(validate_ssid("s", "Home").is_ok());
        assert!(validate_ssid("s", "").is_err());
        assert!(validate_ssid("s", &"x".repeat(33)).is_err());
        assert!(validate_ssid("s", &"x".repeat(32)).is_ok());
        assert!(validate_ssid("s", "a\nb").is_err());
        assert!(validate_ssid("s", "a\u{7f}").is_err());
        // 32 BYTES, not characters
        assert!(validate_ssid("s", &"é".repeat(17)).is_err());
        assert!(validate_ssid("s", "Café du Ciel").is_ok());
    }

    #[test]
    fn passphrase_rules() {
        assert!(validate_passphrase("p", "1234567").is_err());
        assert!(validate_passphrase("p", "12345678").is_ok());
        assert!(validate_passphrase("p", &"a".repeat(63)).is_ok());
        assert!(validate_passphrase("p", &"a".repeat(64)).is_err());
        assert!(validate_passphrase("p", "pass\nword1").is_err());
        assert!(validate_passphrase("p", "pässword12").is_err());
        assert!(validate_passphrase("p", " password1").is_err());
        assert!(validate_passphrase("p", "password1 ").is_err());
        assert!(validate_passphrase("p", "pass word 1").is_ok());
        // the client's raw key
        assert!(validate_client_secret("p", &"ab".repeat(32)).is_ok());
        assert!(validate_client_secret("p", &"zz".repeat(32)).is_err());
    }

    #[test]
    fn errors_never_repeat_the_value() {
        let e = validate_passphrase("password", "secret\u{1}value").unwrap_err();
        assert!(!format!("{e:?}").contains("secret"));
    }

    #[test]
    fn address_rules() {
        assert!(parse_cidr("a", "192.168.1.20/24").is_ok());
        for bad in ["192.168.1.20", "192.168.1.20/33", "192.168.1.20/7", "192.168.1.20/31", "192.168.1.20/", "192.168.1.256/24", "192.168.1/24",
            "192.168.1.020/24", "192.168.1.0/24", "192.168.1.255/24", "0.0.0.1/24", "127.0.0.1/8", "224.0.0.1/24", "169.254.1.1/16", "a.b.c.d/24",
            "192.168.1.20/ 24", "192.168.1.20/24;ls", "1.2.3.4.5/24", ""] {
            assert!(parse_cidr("a", bad).is_err(), "{bad}");
        }
        let ok = AddressPlan { address: "172.20.10.14/28".into(), gateway: "172.20.10.1".into(), dns: vec!["172.20.10.1".into()] };
        assert!(validate_address("a", &ok).is_ok());
        let off = AddressPlan { gateway: "172.20.11.1".into(), ..ok.clone() };
        assert!(validate_address("a", &off).is_err());
        let me = AddressPlan { gateway: "172.20.10.14".into(), ..ok.clone() };
        assert!(validate_address("a", &me).is_err());
        let dns = AddressPlan { dns: vec!["1.1.1.1".into(), "8.8.8.8".into(), "9.9.9.9".into(), "4.4.4.4".into()], ..ok.clone() };
        assert!(validate_address("a", &dns).is_err());
        let baddns = AddressPlan { dns: vec!["x".into()], ..ok };
        assert!(validate_address("a", &baddns).is_err());
    }

    #[test]
    fn country_rules() {
        assert!(validate_country("c", "FR").is_ok());
        for bad in ["fr", "F", "FRA", "00", "XX", "", "F1", "F R"] {
            assert!(validate_country("c", bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn unknown_keys_and_verb_mismatch_are_refused() {
        assert!(serde_json::from_str::<Request>(r#"{"v":1,"verb":"apply","iface":"wlan0"}"#).is_err());
        assert!(serde_json::from_str::<Request>(r#"{"v":1,"verb":"apply","plan":{"mode":"client","evil":1}}"#).is_err());
        let r: Request = serde_json::from_str(r#"{"v":1,"verb":"apply"}"#).unwrap();
        assert!(r.validate("apply").is_ok());
        assert!(r.validate("revert").is_err());
        let r: Request = serde_json::from_str(r#"{"v":2,"verb":"apply"}"#).unwrap();
        assert!(r.validate("apply").is_err());
        assert!(serde_json::from_str::<Request>(r#"{"v":1,"verb":"apply","profile":"../etc/passwd"}"#).unwrap().validate("apply").is_err());
    }

    #[test]
    fn who_and_names() {
        for who in ["timer", "boot", "package", "x"] {
            let r: Request = serde_json::from_str(&format!(r#"{{"v":1,"verb":"revert","who":"{who}"}}"#)).unwrap();
            assert!(r.validate("revert").is_err(), "{who}");
        }
        assert!(validate_profile_name("p", "-evil").is_err());
        assert!(validate_profile_name("p", ".hidden").is_err());
        assert!(validate_profile_name("p", "SkyCtl-hotspot").is_ok());
    }

    #[test]
    fn channels() {
        assert!(channel_allowed_for_band("bg", 11));
        assert!(!channel_allowed_for_band("bg", 14));
        assert!(channel_allowed_for_band("a", 149));
        assert!(!channel_allowed_for_band("a", 60));
        assert!(!channel_allowed_for_band("x", 1));
    }

    #[test]
    fn own_names_are_one_label_under_the_zone() {
        assert!(validate_own_name("n", "abc123def456.skyctl.link").is_ok());
        for bad in ["", "skyctl.link", ".skyctl.link", "a.b.skyctl.link", "ABC.skyctl.link", "a-b.skyctl.link", "abc.skyctl.link.evil.com", "abc.example.com", "captive.apple.com", "a b.skyctl.link", "abc.skyctl.link\nserver=1.1.1.1"] {
            assert!(validate_own_name("n", bad).is_err(), "{bad}");
        }
        let r: Request = serde_json::from_str(r#"{"v":1,"verb":"own-names","names":["a.skyctl.link","b.skyctl.link","c.skyctl.link"]}"#).unwrap();
        assert!(r.validate("own-names").is_err());
    }

    #[test]
    fn verbs() {
        for v in APP_VERBS.iter().chain(SYSTEM_VERBS) {
            assert!(is_verb(v));
        }
        for v in ["", "Apply", "apply ", "apply;id", "../apply", "rm"] {
            assert!(!is_verb(v));
        }
    }
}
