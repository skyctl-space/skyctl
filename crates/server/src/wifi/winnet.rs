//! The Windows computer's network (ADR 0094): the answer of `GET /api/network` there, and whether a phone or tablet can reach SkyCtl at all. Windows
//! marking a network Public, or its firewall having no rule that lets the server in, is the usual reason it cannot (seen on a real PC: connections
//! to 80 and 8080 timed out until the network was Private). Everything is READ: the app never changes a network's category or a firewall rule.
//!
//! The facts come from `platform/network.rs`; the decisions are here, so they are tested on every system.

use super::netinfo::{v4_scope, v6_is_link_local, SSID};
use serde::Serialize;
use serde_json::{json, Value};
use skyctl_core::text::{clean_text, TextLimit};
use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Mutex;

/// One adapter as Windows lists it.
#[derive(Clone, Debug, Default)]
pub struct Adapter {
    /// The adapter's GUID, upper case and without braces: how the network list names it.
    pub id: String,
    /// The name Windows' settings show ("Wi-Fi", "Ethernet").
    pub name: String,
    /// The driver's words ("Microsoft Wi-Fi Direct Virtual Adapter").
    pub description: String,
    /// The IANA interface type: 6 Ethernet, 24 loopback, 71 Wi-Fi, 131 tunnel.
    pub if_type: u32,
    pub up: bool,
    pub mtu: u32,
    /// Bits per second; `u64::MAX` when Windows does not know.
    pub speed_bps: u64,
    pub dhcp: bool,
    pub addresses: Vec<(IpAddr, u8)>,
    pub gateways: Vec<IpAddr>,
    pub dns: Vec<IpAddr>,
    pub metric_v4: u32,
    pub metric_v6: u32,
}

/// What Windows' network list says of the network an adapter is on.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub category: Category,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Public,
    Private,
    Domain,
}

impl Category {
    /// The firewall's bit for it (`NET_FW_PROFILE_TYPE2`).
    pub fn bit(self) -> i32 {
        match self {
            Category::Domain => 1,
            Category::Private => 2,
            Category::Public => 4,
        }
    }
}

/// An inbound rule of Windows Firewall that is switched on, for TCP or any protocol.
#[derive(Clone, Debug, Default)]
pub struct Rule {
    /// The program it is for, empty for any.
    pub program: String,
    /// The local ports it names, empty when it names none.
    pub ports: String,
    pub allow: bool,
    /// The profiles' bits.
    pub profiles: i32,
}

/// What the firewall says, as far as it can be read without administrator rights.
#[derive(Clone, Debug, Default)]
pub struct Firewall {
    /// The bits of the profiles it is switched on for.
    pub on: i32,
    /// The bits of the profiles that let an inbound connection in when no rule speaks.
    pub default_allow: i32,
    pub rules: Vec<Rule>,
}

impl Firewall {
    /// Whether another computer's connection to `program` on `port` gets in on a network of this category. A block rule beats an allow rule.
    pub fn lets_in(&self, category: Category, program: &str, port: u16) -> bool {
        let bit = category.bit();
        if self.on & bit == 0 {
            return true;
        }
        let ours = |r: &&Rule| r.profiles & bit != 0 && r.program.eq_ignore_ascii_case(program);
        if self.rules.iter().filter(ours).any(|r| !r.allow) {
            return false;
        }
        let port_rule = |r: &Rule| r.allow && r.program.is_empty() && r.profiles & bit != 0 && r.ports.split(',').any(|p| p.trim() == port.to_string());
        self.rules.iter().filter(ours).any(|r| r.allow) || self.rules.iter().any(port_rule) || self.default_allow & bit != 0
    }
}

/// Why a phone or tablet cannot reach the computer.
#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct PhoneBlocked {
    /// `public`: Windows marks the network Public and SkyCtl is not let in there. `firewall`: the firewall does not let it in on this network.
    pub reason: &'static str,
    /// The network's name, as Windows has it.
    pub network: String,
}

/// The network a phone would come through: of the real adapters that are up with a gateway, the one the computer reaches the world through first.
fn active(adapters: &[Adapter]) -> Option<&Adapter> {
    adapters.iter().filter(|a| a.up && a.if_type != 24 && kind(a) != "virtual" && a.gateways.iter().any(|g| g.is_ipv4() && !g.is_unspecified())).min_by_key(|a| a.metric_v4)
}

/// `None`: reachable, or Windows does not say (no warning is better than a wrong one). `firewall` is `None` when it cannot be read: then a Public
/// network is warned about, as SkyCtl asks for private networks only.
pub fn phone_blocked(adapters: &[Adapter], profiles: &BTreeMap<String, Profile>, firewall: Option<&Firewall>, program: &str, port: u16) -> Option<PhoneBlocked> {
    let p = profiles.get(&active(adapters)?.id)?;
    let blocked = match firewall {
        Some(f) => !f.lets_in(p.category, program, port),
        None => p.category == Category::Public,
    };
    blocked.then(|| PhoneBlocked { reason: if p.category == Category::Public { "public" } else { "firewall" }, network: clean_text(&p.name, SSID) })
}

/// The last answer, kept for the status: a task asks Windows now and then (`platform/network.rs`), and a test puts its own here.
#[derive(Default)]
pub struct Reach(Mutex<Option<PhoneBlocked>>);

impl Reach {
    pub fn set(&self, b: Option<PhoneBlocked>) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = b;
    }
    pub fn get(&self) -> Option<PhoneBlocked> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

fn kind(a: &Adapter) -> &'static str {
    // Windows' Mobile hotspot always takes this address
    if a.addresses.iter().any(|(ip, _)| *ip == IpAddr::V4(Ipv4Addr::new(192, 168, 137, 1))) {
        return "hotspot";
    }
    let words = format!("{} {}", a.name, a.description).to_ascii_lowercase();
    if matches!(a.if_type, 53 | 131) || ["hyper-v", "virtual", "vethernet", "vpn", "tap-", "tailscale", "wintun", "zerotier", "vmware"].iter().any(|w| words.contains(w)) {
        return "virtual";
    }
    match a.if_type {
        71 => "wifi",
        6 => "ethernet",
        _ => "other",
    }
}

/// The answer for Windows, in the shape of [`super::netinfo::collect`] plus each connection's `category`. Only what is up.
pub fn answer(adapters: &[Adapter], profiles: &BTreeMap<String, Profile>) -> Value {
    let mut ifaces: Vec<(u8, String, Value)> = Vec::new();
    let mut routes: Vec<(&'static str, u32, String, String)> = Vec::new();
    let mut dns: Vec<String> = Vec::new();
    for a in adapters.iter().filter(|a| a.up && a.if_type != 24) {
        let name = clean_text(&a.name, TextLimit { chars: 60, bytes: 240 });
        let kind = kind(a);
        let addresses: Vec<Value> = a
            .addresses
            .iter()
            .filter_map(|(ip, prefix)| match ip {
                IpAddr::V4(v4) => Some(json!({ "family": "ipv4", "address": v4.to_string(), "prefix": prefix, "scope": v4_scope(v4) })),
                IpAddr::V6(v6) => (!v6_is_link_local(v6)).then(|| json!({ "family": "ipv6", "address": v6.to_string(), "prefix": prefix, "scope": "global" })),
            })
            .collect();
        let profile = profiles.get(&a.id);
        let mut o = json!({
            "name": name, "kind": kind, "up": true, "state": "up", "carrier": true,
            "speed_mbps": (a.speed_bps != u64::MAX).then(|| a.speed_bps / 1_000_000).filter(|s| *s > 0), "mtu": (a.mtu != u32::MAX).then_some(a.mtu),
            "addresses": addresses, "addressing": if a.dhcp { "dhcp" } else { "static" }, "category": profile.map(|p| p.category),
        });
        if kind == "hotspot" {
            o["wifi"] = json!({ "role": "hotspot", "connected": true, "ssid": Value::Null });
        } else if let Some(p) = profile.filter(|p| kind == "wifi" && !p.name.is_empty()) {
            o["wifi"] = json!({ "role": "client", "connected": true, "ssid": clean_text(&p.name, SSID) });
        }
        for g in a.gateways.iter().filter(|g| !g.is_unspecified()) {
            let (family, metric) = if g.is_ipv4() { ("ipv4", a.metric_v4) } else { ("ipv6", a.metric_v6) };
            routes.push((family, metric, name.clone(), g.to_string()));
        }
        // the fec0:0:0:ffff:: addresses are Windows' placeholders where no IPv6 name server is set
        for d in a.dns.iter().filter(|d| !matches!(d, IpAddr::V6(v6) if v6.segments()[0] == 0xfec0)) {
            if !dns.contains(&d.to_string()) {
                dns.push(d.to_string());
            }
        }
        let rank = match kind {
            "ethernet" => 0,
            "wifi" => 1,
            "hotspot" => 2,
            "other" => 3,
            _ => 4,
        };
        ifaces.push((rank, name, o));
    }
    ifaces.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    routes.sort();
    let route_json = |r: &(&'static str, u32, String, String)| json!({ "family": r.0, "destination": "default", "gateway": r.3, "interface": r.2, "metric": r.1, "source": Value::Null });
    let default_of = |family: &str| routes.iter().find(|r| r.0 == family).map(route_json);
    json!({
        "interfaces": ifaces.into_iter().map(|i| i.2).collect::<Vec<_>>(),
        "default_route": default_of("ipv4"),
        "default_route_v6": default_of("ipv6"),
        "routes": routes.iter().map(route_json).collect::<Vec<_>>(),
        "dns": dns,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = r"C:\Apps\SkyCtl\skyctl-server.exe";

    fn adapter(id: &str, name: &str, description: &str, if_type: u32, ip: &str) -> Adapter {
        Adapter { id: id.into(), name: name.into(), description: description.into(), if_type, up: true, mtu: 1500, speed_bps: u64::MAX, dhcp: true, addresses: vec![(ip.parse().unwrap(), 24)], ..Default::default() }
    }

    fn wifi(gateway: bool) -> Adapter {
        let mut a = adapter("W", "Wi-Fi", "Some Wireless Card", 71, "192.0.2.20");
        if gateway {
            a.gateways = vec!["192.0.2.1".parse().unwrap()];
        }
        a.dns = vec!["192.0.2.1".parse().unwrap(), "fec0:0:0:ffff::1".parse().unwrap()];
        a
    }

    fn profiles(category: Category) -> BTreeMap<String, Profile> {
        BTreeMap::from([("W".to_string(), Profile { category, name: "Sim Home".into() })])
    }

    fn rule(allow: bool, profiles: i32) -> Rule {
        Rule { program: EXE.to_uppercase(), ports: String::new(), allow, profiles }
    }

    fn reason(category: Category, f: Option<&Firewall>) -> Option<&'static str> {
        phone_blocked(&[wifi(true)], &profiles(category), f, EXE, 8080).map(|b| b.reason)
    }

    #[test]
    fn a_public_network_that_only_private_ones_may_use_is_said() {
        let allowed_private = Firewall { on: 7, default_allow: 0, rules: vec![rule(true, 2)] };
        assert_eq!(reason(Category::Public, Some(&allowed_private)), Some("public"));
        assert_eq!(reason(Category::Private, Some(&allowed_private)), None);
        assert_eq!(reason(Category::Public, None), Some("public"), "the firewall cannot be read");
        assert_eq!(reason(Category::Private, None), None);
        // the person ticked both boxes, or has a rule for the port, or no firewall: nothing to say
        for f in [Firewall { on: 7, default_allow: 0, rules: vec![rule(true, 6)] }, Firewall { on: 7, default_allow: 0, rules: vec![Rule { program: String::new(), ports: "80, 8080".into(), allow: true, profiles: 4 }] }, Firewall::default()] {
            assert_eq!(reason(Category::Public, Some(&f)), None, "{f:?}");
        }
    }

    #[test]
    fn a_block_rule_beats_an_allow_rule_and_no_rule_keeps_others_out() {
        let blocked = Firewall { on: 7, default_allow: 0, rules: vec![rule(true, 2), rule(false, 2)] };
        assert_eq!(reason(Category::Private, Some(&blocked)), Some("firewall"));
        assert_eq!(reason(Category::Private, Some(&Firewall { on: 7, default_allow: 0, rules: vec![] })), Some("firewall"));
    }

    #[test]
    fn nothing_is_said_without_a_network_or_what_windows_thinks_of_it() {
        let shut = Firewall { on: 7, default_allow: 0, rules: vec![] };
        assert_eq!(phone_blocked(&[wifi(false)], &profiles(Category::Public), Some(&shut), EXE, 8080), None);
        assert_eq!(phone_blocked(&[wifi(true)], &BTreeMap::new(), Some(&shut), EXE, 8080), None);
    }

    #[test]
    fn windows_adapters_become_the_network_answer() {
        let hotspot = adapter("H", "Local Area Connection* 2", "Microsoft Wi-Fi Direct Virtual Adapter", 71, "192.168.137.1");
        let vm = adapter("V", "vEthernet (WSL)", "Hyper-V Virtual Ethernet Adapter", 6, "198.51.100.1");
        let mut down = adapter("D", "Ethernet", "Some Card", 6, "169.254.1.1");
        down.up = false;
        let v = answer(&[vm, down, hotspot, wifi(true)], &profiles(Category::Public));
        let kinds: Vec<&str> = v["interfaces"].as_array().unwrap().iter().map(|i| i["kind"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["wifi", "hotspot", "virtual"], "what is up, the real ones first");
        assert_eq!((v["interfaces"][0]["category"].as_str(), v["interfaces"][0]["wifi"]["ssid"].as_str()), (Some("public"), Some("Sim Home")));
        assert_eq!(v["interfaces"][0]["speed_mbps"], Value::Null);
        assert_eq!(v["default_route"]["gateway"], "192.0.2.1");
        assert_eq!(v["dns"], json!(["192.0.2.1"]));
    }
}
