//! The box's other network interfaces, for the Wi-Fi page (`GET /api/network`): what is up, with its addresses, the routes, the DNS servers and, for a
//! Wi-Fi radio, the mode, the name of the network, the channel and the signal.
//!
//! Read-only and without a root helper. Everything comes from the kernel's own files (`/sys/class/net`, `/proc/net/route`, `/proc/net/ipv6_route`,
//! the resolver's file) and from `getifaddrs`; only a Wi-Fi interface asks `iw` (found on a fixed path, a cleared environment, three seconds at most).
//! A program that is missing or slow leaves its fields out: it is never an error. No MAC address, no key and no password is read or returned (the
//! parsers take the few fields they need, never the whole line). A box that cannot say answers `{available: false, reason}` like `GET /api/wifi`.
//!
//! Not known from the kernel (and so not guessed): whether an address came from DHCP (only the hotspot's, which the helper serves, is `static`) and the
//! `src` of a route that goes through a gateway (an on-link route gets the interface's own address).

use serde_json::{json, Value};
use skyctl_core::text::{clean_text, TextLimit};
use skyctl_wifi_helper::radio::{parse_channel, parse_iw_dev};
use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub(super) const SSID: TextLimit = TextLimit { chars: 32, bytes: 128 };

/// One address as `getifaddrs` gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct RawAddr {
    pub iface: String,
    pub ip: IpAddr,
    pub prefix: u8,
}

/// Where the facts come from (the machine, or a fixture in a test).
pub trait Probe {
    /// A text file by absolute path (`/sys/class/net/eth0/operstate`).
    fn read(&self, path: &str) -> Option<String>;
    /// The names in a folder.
    fn list(&self, path: &str) -> Vec<String>;
    /// Where a symbolic link points.
    fn link(&self, path: &str) -> Option<String>;
    fn addrs(&self) -> Vec<RawAddr>;
    /// The output of `iw <args>` when it ran and answered.
    fn iw(&self, args: &[&str]) -> Option<String>;
}

/// The machine this runs on.
pub struct System {
    pub root: PathBuf,
}

impl System {
    pub fn new() -> System {
        System { root: PathBuf::from("/") }
    }
    fn p(&self, path: &str) -> PathBuf {
        self.root.join(path.trim_start_matches('/'))
    }
}

impl Default for System {
    fn default() -> Self {
        System::new()
    }
}

impl Probe for System {
    fn read(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(self.p(path)).ok()
    }
    fn list(&self, path: &str) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.p(path)).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
        v.sort();
        v
    }
    fn link(&self, path: &str) -> Option<String> {
        std::fs::read_link(self.p(path)).ok().map(|p| p.to_string_lossy().into_owned())
    }
    fn addrs(&self) -> Vec<RawAddr> {
        system_addrs()
    }
    fn iw(&self, args: &[&str]) -> Option<String> {
        let bin = ["/usr/sbin/iw", "/usr/bin/iw", "/sbin/iw", "/bin/iw"].into_iter().map(PathBuf::from).find(|p| p.is_file())?;
        run(bin, args, Duration::from_secs(3))
    }
}

/// Runs a program with an empty environment (a fixed `PATH` and the C locale) and kills it at the deadline. `None` when it did not start, did not end in
/// time or failed.
fn run(bin: PathBuf, args: &[&str], limit: Duration) -> Option<String> {
    use std::io::Read;
    let mut child = Command::new(bin)
        .args(args)
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut so = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = so.read_to_string(&mut s);
        s
    });
    let deadline = Instant::now() + limit;
    let ok = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s.success(),
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(_) => break false,
        }
    };
    let out = reader.join().unwrap_or_default();
    ok.then_some(out)
}

#[cfg(target_os = "linux")]
fn system_addrs() -> Vec<RawAddr> {
    use std::ffi::CStr;
    let mut out = Vec::new();
    // SAFETY: the list that getifaddrs allocates is read only until freeifaddrs; every pointer is checked for null before it is read.
    unsafe {
        let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut head) != 0 {
            return out;
        }
        let mut p = head;
        while !p.is_null() {
            let a = &*p;
            p = a.ifa_next;
            if a.ifa_addr.is_null() || a.ifa_name.is_null() {
                continue;
            }
            let iface = CStr::from_ptr(a.ifa_name).to_string_lossy().into_owned();
            match (*a.ifa_addr).sa_family as i32 {
                libc::AF_INET => {
                    let sa = &*(a.ifa_addr as *const libc::sockaddr_in);
                    let prefix = if a.ifa_netmask.is_null() { 32 } else { u32::from_be((*(a.ifa_netmask as *const libc::sockaddr_in)).sin_addr.s_addr).count_ones() as u8 };
                    out.push(RawAddr { iface, ip: IpAddr::V4(Ipv4Addr::from(u32::from_be(sa.sin_addr.s_addr))), prefix });
                }
                libc::AF_INET6 => {
                    let sa = &*(a.ifa_addr as *const libc::sockaddr_in6);
                    let prefix = if a.ifa_netmask.is_null() { 128 } else { (*(a.ifa_netmask as *const libc::sockaddr_in6)).sin6_addr.s6_addr.iter().map(|b| b.count_ones()).sum::<u32>() as u8 };
                    out.push(RawAddr { iface, ip: IpAddr::V6(Ipv6Addr::from(sa.sin6_addr.s6_addr)), prefix });
                }
                _ => {}
            }
        }
        libc::freeifaddrs(head);
    }
    out
}

#[cfg(not(target_os = "linux"))]
fn system_addrs() -> Vec<RawAddr> {
    Vec::new()
}

/// Whether this computer can say anything: Linux with `/sys/class/net`.
pub fn supported(p: &dyn Probe) -> bool {
    cfg!(target_os = "linux") && !p.list("/sys/class/net").is_empty()
}

// ---- parsers -------------------------------------------------------------------------------------------------------------------------

/// One route.
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    pub family: &'static str,
    /// `default` or `address/prefix`.
    pub destination: String,
    pub gateway: Option<String>,
    pub iface: String,
    pub metric: u32,
}

fn hex_u32(s: &str) -> Option<u32> {
    u32::from_str_radix(s, 16).ok()
}

/// `/proc/net/route`: the addresses are little-endian hexadecimal; flag 1 is up, 2 is a gateway.
pub fn parse_route_v4(text: &str) -> Vec<Route> {
    let mut out = Vec::new();
    for line in text.lines().skip(1) {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 8 {
            continue;
        }
        let (Some(dest), Some(gw), Some(flags), Some(metric), Some(mask)) = (hex_u32(f[1]), hex_u32(f[2]), hex_u32(f[3]), f[6].parse::<u32>().ok(), hex_u32(f[7])) else { continue };
        if flags & 1 == 0 {
            continue;
        }
        let prefix = mask.count_ones();
        let ip = |v: u32| Ipv4Addr::from(u32::from_be(v));
        let destination = if prefix == 0 { "default".to_string() } else { format!("{}/{}", ip(dest), prefix) };
        let gateway = (flags & 2 != 0 && gw != 0).then(|| ip(gw).to_string());
        out.push(Route { family: "ipv4", destination, gateway, iface: f[0].to_string(), metric });
    }
    out
}

/// `/proc/net/ipv6_route`: dest, prefix, src, src prefix, next hop (32 hexadecimal digits each), metric, refcount, use, flags, interface. Local, reject,
/// multicast and link-local entries are left out.
pub fn parse_route_v6(text: &str) -> Vec<Route> {
    let addr = |h: &str| -> Option<Ipv6Addr> { u128::from_str_radix(h, 16).ok().filter(|_| h.len() == 32).map(Ipv6Addr::from) };
    let mut out = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 10 {
            continue;
        }
        let (Some(dest), Some(prefix), Some(next), Some(metric), Some(flags)) = (addr(f[0]), hex_u32(f[1]), addr(f[4]), hex_u32(f[5]), hex_u32(f[8])) else { continue };
        // up, and neither a reject, a local nor a cache entry
        if flags & 1 == 0 || flags & (0x0200 | 0x8000_0000 | 0x0100_0000) != 0 {
            continue;
        }
        if f[9] == "lo" || (dest.segments()[0] & 0xffc0) == 0xfe80 || dest.segments()[0] >> 8 == 0xff {
            continue;
        }
        let destination = if prefix == 0 { "default".to_string() } else { format!("{dest}/{prefix}") };
        let gateway = (!next.is_unspecified()).then(|| next.to_string());
        out.push(Route { family: "ipv6", destination, gateway, iface: f[9].to_string(), metric });
    }
    out
}

/// The name servers of a resolver file, in order (`nameserver 192.0.2.1`).
pub fn parse_resolv(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            (w.next() == Some("nameserver")).then(|| w.next()).flatten().and_then(|a| a.split('%').next()?.parse::<IpAddr>().ok()).map(|a| a.to_string())
        })
        .collect()
}

/// What `iw dev <if> link` says of a joined network: the name, the frequency, the signal and the bit rates. The address of the access point on the
/// first line is never read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Link {
    pub ssid: Option<String>,
    pub freq: Option<u32>,
    pub signal_dbm: Option<i32>,
    pub rx_mbps: Option<f64>,
    pub tx_mbps: Option<f64>,
}

pub fn parse_iw_link(text: &str) -> Link {
    let mut l = Link::default();
    if text.trim_start().starts_with("Not connected") {
        return l;
    }
    for line in text.lines() {
        let t = line.trim();
        if let Some(r) = t.strip_prefix("SSID:") {
            l.ssid = Some(clean_text(r.trim(), SSID)).filter(|s| !s.is_empty());
        } else if let Some(r) = t.strip_prefix("freq:") {
            l.freq = r.trim().split('.').next().and_then(|v| v.parse().ok());
        } else if let Some(r) = t.strip_prefix("signal:") {
            l.signal_dbm = r.split_whitespace().next().and_then(|v| v.parse().ok());
        } else if let Some(r) = t.strip_prefix("rx bitrate:") {
            l.rx_mbps = r.split_whitespace().next().and_then(|v| v.parse().ok());
        } else if let Some(r) = t.strip_prefix("tx bitrate:") {
            l.tx_mbps = r.split_whitespace().next().and_then(|v| v.parse().ok());
        }
    }
    l
}

/// The name of the network an interface serves or joins, from `iw dev <if> info` (`ssid X`).
pub fn parse_iw_info_ssid(text: &str) -> Option<String> {
    text.lines().find_map(|l| l.trim().strip_prefix("ssid ")).map(|s| clean_text(s.trim(), SSID)).filter(|s| !s.is_empty())
}

fn band_of(mhz: u32) -> Option<&'static str> {
    match mhz {
        2400..=2500 => Some("2.4"),
        4900..=5900 => Some("5"),
        5925..=7125 => Some("6"),
        _ => None,
    }
}

// ---- the answer ----------------------------------------------------------------------------------------------------------------------

pub(super) fn v4_scope(a: &Ipv4Addr) -> &'static str {
    if a.is_loopback() {
        "host"
    } else if a.is_link_local() {
        "link"
    } else {
        "global"
    }
}

pub(super) fn v6_is_link_local(a: &Ipv6Addr) -> bool {
    (a.segments()[0] & 0xffc0) == 0xfe80
}

fn read_trim(p: &dyn Probe, path: &str) -> Option<String> {
    p.read(path).map(|s| s.trim().to_string())
}

fn prefix_covers(addr: &RawAddr, dest: &str) -> bool {
    let (Some((d, len)), IpAddr::V4(me)) = (dest.split_once('/'), addr.ip) else { return false };
    let (Ok(d), Ok(len)) = (d.parse::<Ipv4Addr>(), len.parse::<u32>()) else { return false };
    let mask = if len == 0 { 0 } else { u32::MAX << (32 - len.min(32)) };
    u32::from(me) & mask == u32::from(d) & mask
}

fn kind_of(p: &dyn Probe, name: &str, wifi_type: Option<&str>) -> &'static str {
    let dir = format!("/sys/class/net/{name}");
    let entries = p.list(&dir);
    let has = |e: &str| entries.iter().any(|x| x == e);
    let link = p.link(&dir).unwrap_or_default();
    let uevent = p.read(&format!("{dir}/uevent")).unwrap_or_default();
    if has("phy80211") || has("wireless") || wifi_type.is_some() {
        return if matches!(wifi_type, Some("AP") | Some("__ap") | Some("P2P-GO")) { "hotspot" } else { "wifi" };
    }
    if uevent.lines().any(|l| l.trim() == "DEVTYPE=gadget") || link.contains("gadget") {
        return "usb_gadget";
    }
    if ["docker", "veth", "br-", "virbr", "cni", "flannel", "podman", "lxc", "tailscale", "tun", "tap", "wg", "zt"].iter().any(|pre| name.starts_with(pre)) {
        return "virtual";
    }
    if has("bridge") {
        return "bridge";
    }
    if link.contains("/virtual/") {
        return "virtual";
    }
    if read_trim(p, &format!("{dir}/type")).as_deref() == Some("1") {
        return "ethernet";
    }
    "other"
}

/// The whole answer (without `available`, `backend`, `recording`: the route adds what is its own).
pub fn collect(p: &dyn Probe) -> Value {
    let raw = p.addrs();
    let mut routes = parse_route_v4(&p.read("/proc/net/route").unwrap_or_default());
    routes.extend(parse_route_v6(&p.read("/proc/net/ipv6_route").unwrap_or_default()));
    let iw_dev = p.iw(&["dev"]).map(|t| parse_iw_dev(&t)).unwrap_or_default();
    let dns_text = p.read("/run/systemd/resolve/resolv.conf").filter(|t| !parse_resolv(t).is_empty()).or_else(|| p.read("/etc/resolv.conf")).unwrap_or_default();
    let dns = parse_resolv(&dns_text);

    let mut ifaces: Vec<(u8, String, Value)> = Vec::new();
    let mut kept: Vec<String> = Vec::new();
    for name in p.list("/sys/class/net") {
        let dir = format!("/sys/class/net/{name}");
        if name == "lo" || read_trim(p, &format!("{dir}/type")).as_deref() == Some("772") {
            continue;
        }
        let mine: Vec<&RawAddr> = raw.iter().filter(|a| a.iface == name).collect();
        let shown: Vec<&&RawAddr> = mine
            .iter()
            .filter(|a| match a.ip {
                IpAddr::V4(_) => true,
                IpAddr::V6(v6) => !v6_is_link_local(&v6),
            })
            .collect();
        let flags = read_trim(p, &format!("{dir}/flags")).and_then(|f| u32::from_str_radix(f.trim_start_matches("0x"), 16).ok()).unwrap_or(0);
        let admin_up = flags & 1 != 0;
        if !admin_up && shown.is_empty() {
            continue;
        }
        let operstate = read_trim(p, &format!("{dir}/operstate")).unwrap_or_else(|| "unknown".into());
        let carrier = read_trim(p, &format!("{dir}/carrier")).map(|c| c == "1");
        let speed = read_trim(p, &format!("{dir}/speed")).and_then(|s| s.parse::<i64>().ok()).filter(|s| *s > 0);
        let mtu = read_trim(p, &format!("{dir}/mtu")).and_then(|s| s.parse::<u32>().ok());
        let iw_if = iw_dev.iter().find(|i| i.name == name);
        let kind = kind_of(p, &name, iw_if.map(|i| i.kind.as_str()).map(|k| if k == "AP" || k == "__ap" { "AP" } else { k }));

        let addresses: Vec<Value> = shown
            .iter()
            .map(|a| match a.ip {
                IpAddr::V4(v4) => json!({ "family": "ipv4", "address": v4.to_string(), "prefix": a.prefix, "scope": v4_scope(&v4) }),
                IpAddr::V6(v6) => json!({ "family": "ipv6", "address": v6.to_string(), "prefix": a.prefix, "scope": if v6.is_loopback() { "host" } else { "global" } }),
            })
            .collect();

        let mut o = json!({
            "name": name, "kind": kind, "up": operstate == "up" || (operstate == "unknown" && carrier == Some(true)), "state": operstate, "carrier": carrier,
            "speed_mbps": speed, "mtu": mtu, "addresses": addresses,
            "addressing": if kind == "hotspot" { json!("static") } else { Value::Null },
        });
        if kind == "wifi" || kind == "hotspot" {
            let info = p.iw(&["dev", &name, "info"]).unwrap_or_default();
            let link = if kind == "wifi" { p.iw(&["dev", &name, "link"]).map(|t| parse_iw_link(&t)).unwrap_or_default() } else { Link::default() };
            let ch = parse_channel(&info);
            let freq = ch.map(|c| c.1).or(link.freq);
            let ssid = link.ssid.clone().or_else(|| parse_iw_info_ssid(&info));
            let connected = kind == "hotspot" || link.ssid.is_some();
            o["wifi"] = json!({
                "phy": iw_if.map(|i| i.phy.clone()), "mode": if kind == "hotspot" { "ap" } else { "client" },
                "role": if kind == "hotspot" { "hotspot" } else if connected { "client" } else { "idle" },
                "connected": connected, "ssid": ssid, "frequency_mhz": freq, "channel": ch.map(|c| c.0), "band": freq.and_then(band_of),
                "signal_dbm": link.signal_dbm, "rx_mbps": link.rx_mbps, "tx_mbps": link.tx_mbps,
            });
        }
        let rank = match kind {
            "ethernet" => 0,
            "wifi" => 1,
            "hotspot" => 2,
            "usb_gadget" => 3,
            "bridge" => 4,
            "other" => 5,
            _ => 6,
        };
        ifaces.push((rank, name.clone(), o));
        kept.push(name);
    }
    ifaces.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));

    // the interfaces' own addresses, to name the source of a route that stays on the link
    let by_if: BTreeMap<&str, Vec<&RawAddr>> = raw.iter().fold(BTreeMap::new(), |mut m, a| {
        m.entry(a.iface.as_str()).or_default().push(a);
        m
    });
    let mut shown_routes: Vec<&Route> = routes.iter().filter(|r| kept.contains(&r.iface)).collect();
    shown_routes.sort_by(|a, b| (a.family, a.destination != "default", a.metric, &a.iface, &a.destination).cmp(&(b.family, b.destination != "default", b.metric, &b.iface, &b.destination)));
    let route_json = |r: &Route| {
        let source = if r.gateway.is_none() && r.family == "ipv4" {
            by_if.get(r.iface.as_str()).and_then(|v| v.iter().find(|a| r.destination == "default" || prefix_covers(a, &r.destination))).map(|a| a.ip.to_string())
        } else {
            None
        };
        json!({ "family": r.family, "destination": r.destination, "gateway": r.gateway, "interface": r.iface, "metric": r.metric, "source": source })
    };
    let default_of = |family: &str| shown_routes.iter().filter(|r| r.family == family && r.destination == "default").min_by_key(|r| r.metric).map(|r| route_json(r));
    json!({
        "interfaces": ifaces.into_iter().map(|i| i.2).collect::<Vec<_>>(),
        "default_route": default_of("ipv4"),
        "default_route_v6": default_of("ipv6"),
        "routes": shown_routes.iter().map(|r| route_json(r)).collect::<Vec<_>>(),
        "dns": dns,
    })
}

/// The fixed set the browser tests see (`SKYCTL_WIFI_SIM=1`): documentation addresses only.
pub fn sim_answer() -> Value {
    json!({
        "interfaces": [
            { "name": "eth0", "kind": "ethernet", "up": true, "state": "up", "carrier": true, "speed_mbps": 1000, "mtu": 1500, "addressing": null,
              "addresses": [
                  { "family": "ipv4", "address": "192.0.2.10", "prefix": 24, "scope": "global" },
                  { "family": "ipv6", "address": "2001:db8::10", "prefix": 64, "scope": "global" } ] },
            { "name": "wlan0", "kind": "wifi", "up": true, "state": "up", "carrier": true, "speed_mbps": null, "mtu": 1500, "addressing": null,
              "addresses": [ { "family": "ipv4", "address": "198.51.100.23", "prefix": 24, "scope": "global" } ],
              "wifi": { "phy": "phy0", "mode": "client", "role": "client", "connected": true, "ssid": "Sim Home", "frequency_mhz": 5180, "channel": 36, "band": "5",
                        "signal_dbm": -52, "rx_mbps": 433.3, "tx_mbps": 390.0 } },
            { "name": "ap0", "kind": "hotspot", "up": true, "state": "up", "carrier": true, "speed_mbps": null, "mtu": 1500, "addressing": "static",
              "addresses": [ { "family": "ipv4", "address": "203.0.113.1", "prefix": 24, "scope": "global" } ],
              "wifi": { "phy": "phy0", "mode": "ap", "role": "hotspot", "connected": true, "ssid": "SkyCtl-sim", "frequency_mhz": 5180, "channel": 36, "band": "5",
                        "signal_dbm": null, "rx_mbps": null, "tx_mbps": null } }
        ],
        "default_route": { "family": "ipv4", "destination": "default", "gateway": "192.0.2.1", "interface": "eth0", "metric": 100, "source": null },
        "default_route_v6": null,
        "routes": [
            { "family": "ipv4", "destination": "default", "gateway": "192.0.2.1", "interface": "eth0", "metric": 100, "source": null },
            { "family": "ipv4", "destination": "default", "gateway": "198.51.100.1", "interface": "wlan0", "metric": 600, "source": null },
            { "family": "ipv4", "destination": "192.0.2.0/24", "gateway": null, "interface": "eth0", "metric": 100, "source": "192.0.2.10" },
            { "family": "ipv4", "destination": "198.51.100.0/24", "gateway": null, "interface": "wlan0", "metric": 600, "source": "198.51.100.23" },
            { "family": "ipv4", "destination": "203.0.113.0/24", "gateway": null, "interface": "ap0", "metric": 0, "source": "203.0.113.1" },
            { "family": "ipv6", "destination": "2001:db8::/64", "gateway": null, "interface": "eth0", "metric": 256, "source": null }
        ],
        "dns": ["192.0.2.1", "2001:db8::1"],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// A machine made of text: files, links, addresses and what `iw` says. Every address is from a documentation range.
    #[derive(Default)]
    struct Fake {
        files: HashMap<String, String>,
        links: HashMap<String, String>,
        addrs: Vec<RawAddr>,
        iw: HashMap<String, String>,
    }

    impl Probe for Fake {
        fn read(&self, path: &str) -> Option<String> {
            self.files.get(path).cloned()
        }
        fn list(&self, path: &str) -> Vec<String> {
            let pre = format!("{}/", path.trim_end_matches('/'));
            let mut v: Vec<String> = self.files.keys().chain(self.links.keys()).filter_map(|k| k.strip_prefix(&pre)).map(|r| r.split('/').next().unwrap().to_string()).collect();
            v.sort();
            v.dedup();
            v
        }
        fn link(&self, path: &str) -> Option<String> {
            self.links.get(path).cloned()
        }
        fn addrs(&self) -> Vec<RawAddr> {
            self.addrs.clone()
        }
        fn iw(&self, args: &[&str]) -> Option<String> {
            self.iw.get(&args.join(" ")).cloned()
        }
    }

    const MAC: &str = "aa:bb:cc:dd:ee:ff";

    fn a(iface: &str, ip: &str, prefix: u8) -> RawAddr {
        RawAddr { iface: iface.into(), ip: ip.parse().unwrap(), prefix }
    }

    fn machine() -> Fake {
        let mut f = Fake::default();
        let put = |f: &mut Fake, k: &str, v: &str| {
            f.files.insert(k.into(), v.into());
        };
        for (n, state, flags, ty) in [("eth0", "up", "0x1003", "1"), ("wlan0", "up", "0x1003", "1"), ("ap0", "up", "0x1003", "1"), ("lo", "unknown", "0x9", "772"), ("docker0", "down", "0x1002", "1"), ("eth1", "down", "0x1002", "1")] {
            put(&mut f, &format!("/sys/class/net/{n}/operstate"), state);
            put(&mut f, &format!("/sys/class/net/{n}/flags"), flags);
            put(&mut f, &format!("/sys/class/net/{n}/type"), ty);
            put(&mut f, &format!("/sys/class/net/{n}/mtu"), "1500");
            put(&mut f, &format!("/sys/class/net/{n}/address"), MAC);
        }
        put(&mut f, "/sys/class/net/eth0/carrier", "1");
        put(&mut f, "/sys/class/net/eth0/speed", "1000");
        put(&mut f, "/sys/class/net/wlan0/phy80211/name", "phy0");
        put(&mut f, "/sys/class/net/ap0/phy80211/name", "phy0");
        f.links.insert("/sys/class/net/docker0".into(), "../../devices/virtual/net/docker0".into());
        f.addrs = vec![a("lo", "127.0.0.1", 8), a("eth0", "192.0.2.10", 24), a("eth0", "2001:db8::10", 64), a("eth0", "fe80::1", 64), a("wlan0", "198.51.100.23", 24), a("ap0", "203.0.113.1", 24), a("docker0", "172.17.0.1", 16)];
        // 192.0.2.0/24 is 0002 00C0 in little endian hex (C0 00 02 00 read as a number: 0002 00C0)
        put(
            &mut f,
            "/proc/net/route",
            "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT\n\
             eth0\t00000000\t0102 00C0\t0003\t0\t0\t100\t00000000\t0\t0\t0\n\
             eth0\t000200C0\t00000000\t0001\t0\t0\t100\t00FFFFFF\t0\t0\t0\n\
             wlan0\t00000000\t016433C6\t0003\t0\t0\t600\t00000000\t0\t0\t0\n\
             wlan0\t006433C6\t00000000\t0001\t0\t0\t600\t00FFFFFF\t0\t0\t0\n\
             eth1\t000000AC\t00000000\t0001\t0\t0\t0\t0000FFFF\t0\t0\t0\n"
                .replace("0102 00C0", "010200C0")
                .as_str(),
        );
        put(
            &mut f,
            "/proc/net/ipv6_route",
            "20010db8000000000000000000000000 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001 eth0\n\
             fe800000000000000000000000000000 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001 eth0\n\
             00000000000000000000000000000000 00 00000000000000000000000000000000 00 00000000000000000000000000000000 ffffffff 00000001 00000000 00200200 lo\n",
        );
        put(&mut f, "/etc/resolv.conf", "# a comment\nnameserver 192.0.2.1\nnameserver 2001:db8::1\nsearch example.test\n");
        f.iw.insert("dev".into(), "phy#0\n\tInterface ap0\n\t\tifindex 4\n\t\twdev 0x2\n\t\taddr aa:bb:cc:dd:ee:ff\n\t\ttype AP\nphy#0\n\tInterface wlan0\n\t\tifindex 3\n\t\taddr aa:bb:cc:dd:ee:ff\n\t\ttype managed\n".into());
        f.iw.insert("dev wlan0 info".into(), "Interface wlan0\n\tifindex 3\n\taddr aa:bb:cc:dd:ee:ff\n\tssid Example Home\n\ttype managed\n\tchannel 36 (5180 MHz), width: 80 MHz, center1: 5210 MHz\n".into());
        f.iw.insert(
            "dev wlan0 link".into(),
            "Connected to aa:bb:cc:dd:ee:ff (on wlan0)\n\tSSID: Example Home\n\tfreq: 5180.0\n\tsignal: -52 dBm\n\trx bitrate: 433.3 MBit/s VHT-MCS 4\n\ttx bitrate: 390.0 MBit/s VHT-MCS 4\n".into(),
        );
        f.iw.insert("dev ap0 info".into(), "Interface ap0\n\tssid SkyCtl-test\n\ttype AP\n\tchannel 36 (5180 MHz), width: 80 MHz, center1: 5210 MHz\n".into());
        f
    }

    #[test]
    fn the_route_files_are_read_as_the_kernel_writes_them() {
        let r = parse_route_v4(&machine().files["/proc/net/route"]);
        assert_eq!(r.len(), 5);
        assert_eq!(r[0], Route { family: "ipv4", destination: "default".into(), gateway: Some("192.0.2.1".into()), iface: "eth0".into(), metric: 100 });
        assert_eq!(r[1].destination, "192.0.2.0/24");
        assert_eq!(r[1].gateway, None);
        assert_eq!(r[2].gateway.as_deref(), Some("198.51.100.1"));
        let v6 = parse_route_v6(&machine().files["/proc/net/ipv6_route"]);
        assert_eq!(v6.len(), 1, "link-local and the local/reject entry are left out: {v6:?}");
        assert_eq!((v6[0].destination.as_str(), v6[0].metric), ("2001:db8::/64", 256));
        assert!(parse_route_v4("garbage\nnot a route\n").is_empty());
    }

    #[test]
    fn the_resolver_and_iw_are_parsed_and_the_access_point_address_is_not_kept() {
        assert_eq!(parse_resolv("nameserver 192.0.2.1\nnameserver bogus\n; x\nnameserver 2001:db8::53%eth0\n"), vec!["192.0.2.1", "2001:db8::53"]);
        let l = parse_iw_link(&machine().iw["dev wlan0 link"]);
        assert_eq!(l, Link { ssid: Some("Example Home".into()), freq: Some(5180), signal_dbm: Some(-52), rx_mbps: Some(433.3), tx_mbps: Some(390.0) });
        assert_eq!(parse_iw_link("Not connected.\n"), Link::default());
        assert_eq!(parse_iw_info_ssid("Interface ap0\n\tssid SkyCtl-test\n\ttype AP\n").as_deref(), Some("SkyCtl-test"));
    }

    #[test]
    fn the_interfaces_that_are_up_are_listed_with_their_roles_and_no_mac_address_anywhere() {
        let v = collect(&machine());
        let text = v.to_string();
        assert!(!text.to_lowercase().contains("aa:bb"), "a MAC address is in the answer: {text}");
        let names: Vec<&str> = v["interfaces"].as_array().unwrap().iter().map(|i| i["name"].as_str().unwrap()).collect();
        // lo is never shown, eth1 is down with no address; docker0 is an interface with an address and is marked virtual
        assert_eq!(names, vec!["eth0", "wlan0", "ap0", "docker0"]);
        let by = |n: &str| v["interfaces"].as_array().unwrap().iter().find(|i| i["name"] == n).unwrap().clone();
        let eth = by("eth0");
        assert_eq!((eth["kind"].as_str(), eth["up"].as_bool(), eth["speed_mbps"].as_i64(), eth["carrier"].as_bool()), (Some("ethernet"), Some(true), Some(1000), Some(true)));
        // fe80 is left out
        let addrs: Vec<&str> = eth["addresses"].as_array().unwrap().iter().map(|a| a["address"].as_str().unwrap()).collect();
        assert_eq!(addrs, vec!["192.0.2.10", "2001:db8::10"]);
        let w = by("wlan0");
        assert_eq!(w["kind"], "wifi");
        assert_eq!(w["wifi"]["role"], "client");
        assert_eq!((w["wifi"]["ssid"].as_str(), w["wifi"]["channel"].as_u64(), w["wifi"]["band"].as_str(), w["wifi"]["signal_dbm"].as_i64()), (Some("Example Home"), Some(36), Some("5"), Some(-52)));
        assert_eq!(w["wifi"]["phy"], "phy0");
        let ap = by("ap0");
        assert_eq!((ap["kind"].as_str(), ap["wifi"]["role"].as_str(), ap["wifi"]["mode"].as_str(), ap["wifi"]["ssid"].as_str(), ap["addressing"].as_str()), (Some("hotspot"), Some("hotspot"), Some("ap"), Some("SkyCtl-test"), Some("static")));
        assert_eq!(by("docker0")["kind"], "virtual");
        // routes: only the listed interfaces', the default is the lowest metric, an on-link route names its source
        assert_eq!(v["default_route"]["gateway"], "192.0.2.1");
        assert_eq!(v["default_route"]["interface"], "eth0");
        assert!(v["default_route_v6"].is_null());
        let routes = v["routes"].as_array().unwrap();
        assert!(routes.iter().all(|r| r["interface"] != "eth1"));
        let local = routes.iter().find(|r| r["destination"] == "192.0.2.0/24").unwrap();
        assert_eq!(local["source"], "192.0.2.10");
        assert_eq!(v["dns"], json!(["192.0.2.1", "2001:db8::1"]));
    }

    #[test]
    fn a_missing_iw_or_missing_files_leave_fields_out_and_are_not_an_error() {
        let mut f = machine();
        f.iw.clear();
        f.files.remove("/proc/net/route");
        f.files.remove("/etc/resolv.conf");
        let v = collect(&f);
        let w = v["interfaces"].as_array().unwrap().iter().find(|i| i["name"] == "wlan0").unwrap().clone();
        assert_eq!(w["kind"], "wifi");
        assert_eq!(w["wifi"]["connected"], false);
        assert!(w["wifi"]["ssid"].is_null());
        assert_eq!(v["dns"], json!([]));
        assert!(v["default_route"].is_null());
        assert!(!supported(&Fake::default()));
    }

    #[test]
    fn the_simulator_set_uses_documentation_addresses_only_and_no_mac() {
        let t = sim_answer().to_string();
        assert!(!t.contains("aa:bb"));
        for ip in ["192.0.2.", "198.51.100.", "203.0.113.", "2001:db8:"] {
            assert!(t.contains(ip), "{ip}");
        }
    }
}
