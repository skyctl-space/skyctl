//! The Mac's network (ADR 0094): the interfaces for `GET /api/network`, and whether macOS's application firewall keeps a phone out. Accepting
//! connections needs no Local Network permission (Apple TN3179), so the firewall, off by default, is the one thing on the Mac that can. All of it
//! is READ: the app never changes a setting.

use crate::wifi::winnet::{Adapter, PhoneBlocked, Reach};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Arc;

const FIREWALL: &str = "/usr/libexec/ApplicationFirewall/socketfilterfw";

/// The interfaces that are up and running, with their addresses; the one of the default route has its gateway.
pub fn adapters() -> Vec<Adapter> {
    let mut out: Vec<Adapter> = Vec::new();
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
            if a.ifa_addr.is_null() || a.ifa_name.is_null() || a.ifa_flags & libc::IFF_UP as u32 == 0 || a.ifa_flags & libc::IFF_RUNNING as u32 == 0 {
                continue;
            }
            let name = std::ffi::CStr::from_ptr(a.ifa_name).to_string_lossy().into_owned();
            let address = match (*a.ifa_addr).sa_family as i32 {
                libc::AF_INET => {
                    let sa = &*(a.ifa_addr as *const libc::sockaddr_in);
                    let prefix = if a.ifa_netmask.is_null() { 32 } else { u32::from_be((*(a.ifa_netmask as *const libc::sockaddr_in)).sin_addr.s_addr).count_ones() as u8 };
                    (IpAddr::V4(Ipv4Addr::from(u32::from_be(sa.sin_addr.s_addr))), prefix)
                }
                libc::AF_INET6 => {
                    let sa = &*(a.ifa_addr as *const libc::sockaddr_in6);
                    let prefix = if a.ifa_netmask.is_null() { 128 } else { (*(a.ifa_netmask as *const libc::sockaddr_in6)).sin6_addr.s6_addr.iter().map(|b| b.count_ones()).sum::<u32>() as u8 };
                    (IpAddr::V6(Ipv6Addr::from(sa.sin6_addr.s6_addr)), prefix)
                }
                _ => continue,
            };
            match out.iter_mut().find(|x| x.id == name) {
                Some(x) => x.addresses.push(address),
                None => {
                    let if_type = if a.ifa_flags & libc::IFF_LOOPBACK as u32 != 0 { 24 } else { interface_type(&name) };
                    out.push(Adapter { id: name.clone(), name: name.clone(), description: String::new(), if_type, up: true, mtu: u32::MAX, speed_bps: u64::MAX, dhcp: true, addresses: vec![address], ..Default::default() });
                }
            }
        }
        libc::freeifaddrs(head);
    }
    // the interfaces with nothing but a link-local address are macOS's own (AirDrop's awdl0, llw0, the utun tunnels)
    out.retain(|a| a.if_type == 24 || a.addresses.iter().any(|(ip, _)| !matches!(ip, IpAddr::V6(v) if (v.segments()[0] & 0xffc0) == 0xfe80)));
    if let Some((iface, gateway)) = run("/sbin/route", &["-n", "get", "default"]).as_deref().and_then(parse_route) {
        if let Some(a) = out.iter_mut().find(|a| a.id == iface) {
            a.gateways = vec![gateway];
        }
    }
    out
}

/// The IANA type from the interface's name: `en*` is Ethernet or Wi-Fi (macOS does not say which without its own frameworks), tunnels are 131.
fn interface_type(name: &str) -> u32 {
    if name.starts_with("en") {
        6
    } else if ["utun", "ipsec", "tun", "tap", "gif", "stf"].iter().any(|p| name.starts_with(p)) {
        131
    } else {
        1
    }
}

/// The interface and gateway of `route -n get default`.
pub fn parse_route(out: &str) -> Option<(String, IpAddr)> {
    let field = |k: &str| out.lines().find_map(|l| l.trim().strip_prefix(k)).map(|v| v.trim().to_string());
    Some((field("interface:")?, field("gateway:")?.parse().ok()?))
}

fn run(program: &str, args: &[&str]) -> Option<String> {
    let o = std::process::Command::new(program).args(args).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// Whether the firewall keeps `skyctl-server` out, from what `socketfilterfw` prints for `--getglobalstate`, `--getblockall` and
/// `--getappblocked`. Anything it does not clearly say counts as "not blocked": no warning is better than a wrong one.
pub fn firewall_blocks(global: &str, block_all: &str, app: &str) -> bool {
    let on = global.contains("enabled") && !global.contains("State = 0");
    let all = block_all.contains("enabled") || block_all.contains("is set to block all non-essential");
    let app = app.to_ascii_lowercase();
    on && (all || (app.contains("is blocked") || app.contains("are blocked")))
}

fn blocked(program: &str) -> Option<PhoneBlocked> {
    let global = run(FIREWALL, &["--getglobalstate"])?;
    let all = run(FIREWALL, &["--getblockall"]).unwrap_or_default();
    let app = run(FIREWALL, &["--getappblocked", program]).unwrap_or_default();
    firewall_blocks(&global, &all, &app).then(|| PhoneBlocked { reason: "macos_firewall", network: String::new() })
}

pub fn watch(reach: Arc<Reach>, _port: u16) {
    let program = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
    tokio::spawn(async move {
        loop {
            let (r, program) = (reach.clone(), program.clone());
            let _ = tokio::task::spawn_blocking(move || r.set(blocked(&program))).await;
            tokio::time::sleep(std::time::Duration::from_secs(20)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_route_names_its_interface_and_gateway() {
        let out = "   route to: default\ndestination: default\n    gateway: 192.0.2.1\n  interface: en0\n      flags: <UP,GATEWAY>\n";
        assert_eq!(parse_route(out), Some(("en0".to_string(), "192.0.2.1".parse().unwrap())));
        assert_eq!(parse_route("route: writing to routing socket: not in table"), None);
    }

    #[test]
    fn only_a_firewall_that_clearly_keeps_us_out_is_said() {
        let on = "Firewall is enabled. (State = 1)";
        let off = "Firewall is disabled. (State = 0)";
        let not_all = "Firewall has block all state set to disabled.";
        let permitted = "Incoming connection to the application is permitted.";
        let refused = "Incoming connection to the application is blocked.";
        assert!(!firewall_blocks(off, not_all, refused));
        assert!(!firewall_blocks(on, not_all, permitted));
        assert!(!firewall_blocks(on, not_all, "The file path you specified does not exist"));
        assert!(firewall_blocks(on, not_all, refused));
        assert!(firewall_blocks(on, "Firewall has block all state set to enabled.", permitted));
    }
}
