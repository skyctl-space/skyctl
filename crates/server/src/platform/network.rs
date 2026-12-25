//! What Windows says of the computer's network, read without administrator rights and never changed (the decisions are in `wifi/winnet.rs`):
//! `GetAdaptersAddresses` for the adapters, the Network List Manager for whether a network is Public or Private, and the firewall's own list of
//! rules.

use crate::wifi::winnet::{Adapter, Category, Firewall, Profile, Reach, Rule};
use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Arc;
use windows::core::{Interface, GUID};
use windows::Win32::NetworkManagement::WindowsFirewall::{INetFwPolicy2, INetFwRule, NetFwPolicy2, NET_FW_ACTION_ALLOW, NET_FW_PROFILE_TYPE2, NET_FW_RULE_DIR_IN};
use windows::Win32::Networking::NetworkListManager::{INetworkConnection, INetworkListManager, NetworkListManager, NLM_NETWORK_CATEGORY_DOMAIN_AUTHENTICATED, NLM_NETWORK_CATEGORY_PRIVATE};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::Ole::IEnumVARIANT;
use windows::Win32::System::Variant::VARIANT;
use windows_sys::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, NO_ERROR};
use windows_sys::Win32::NetworkManagement::IpHelper::{GetAdaptersAddresses, GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_MULTICAST, IP_ADAPTER_ADDRESSES_LH};
use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN, SOCKADDR_IN6, SOCKET_ADDRESS};

/// `IP_ADAPTER_DHCP_ENABLED` of the adapter's flags.
const DHCP: u32 = 0x04;

/// # Safety
/// `a` is an address the system filled in (or null).
unsafe fn ip(a: &SOCKET_ADDRESS) -> Option<IpAddr> {
    if a.lpSockaddr.is_null() {
        return None;
    }
    match (*a.lpSockaddr).sa_family {
        AF_INET => Some(IpAddr::V4(Ipv4Addr::from((*a.lpSockaddr.cast::<SOCKADDR_IN>()).sin_addr.S_un.S_addr.to_ne_bytes()))),
        AF_INET6 => Some(IpAddr::V6(Ipv6Addr::from((*a.lpSockaddr.cast::<SOCKADDR_IN6>()).sin6_addr.u.Byte))),
        _ => None,
    }
}

/// # Safety
/// `p` is null or a terminated UTF-16 string.
unsafe fn text(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let len = (0..).take_while(|i| *p.add(*i) != 0).count();
    String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
}

/// The spelling of a GUID both sides are compared in.
fn guid(g: &GUID) -> String {
    format!("{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}", g.data1, g.data2, g.data3, g.data4[0], g.data4[1], g.data4[2], g.data4[3], g.data4[4], g.data4[5], g.data4[6], g.data4[7])
}

pub fn adapters() -> Vec<Adapter> {
    let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST;
    let mut size: u32 = 16 * 1024;
    // u64: the structures want that alignment
    let mut buf: Vec<u64> = Vec::new();
    let mut result = ERROR_BUFFER_OVERFLOW;
    for _ in 0..4 {
        buf = vec![0; (size as usize).div_ceil(8)];
        // SAFETY: the buffer is `size` bytes long and `size` says so.
        result = unsafe { GetAdaptersAddresses(AF_UNSPEC as u32, flags, std::ptr::null(), buf.as_mut_ptr().cast(), &mut size) };
        if result != ERROR_BUFFER_OVERFLOW {
            break;
        }
    }
    let mut out = Vec::new();
    if result != NO_ERROR {
        return out;
    }
    let mut p = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    // SAFETY: a successful call left a linked list inside `buf`, which lives until the end of this function; each pointer is checked for null.
    unsafe {
        while !p.is_null() {
            let a = &*p;
            let name = a.AdapterName;
            let len = if name.is_null() { 0 } else { (0..).take_while(|i| *name.add(*i) != 0).count() };
            let id = if len == 0 { String::new() } else { String::from_utf8_lossy(std::slice::from_raw_parts(name, len)).trim_matches(['{', '}']).to_ascii_uppercase() };
            let mut one = Adapter {
                id,
                name: text(a.FriendlyName),
                description: text(a.Description),
                if_type: a.IfType,
                up: a.OperStatus == IfOperStatusUp,
                mtu: a.Mtu,
                speed_bps: a.TransmitLinkSpeed,
                dhcp: a.Anonymous2.Flags & DHCP != 0,
                metric_v4: a.Ipv4Metric,
                metric_v6: a.Ipv6Metric,
                ..Default::default()
            };
            let mut u = a.FirstUnicastAddress;
            while !u.is_null() {
                if let Some(x) = ip(&(*u).Address) {
                    one.addresses.push((x, (*u).OnLinkPrefixLength));
                }
                u = (*u).Next;
            }
            let mut g = a.FirstGatewayAddress;
            while !g.is_null() {
                one.gateways.extend(ip(&(*g).Address));
                g = (*g).Next;
            }
            let mut d = a.FirstDnsServerAddress;
            while !d.is_null() {
                one.dns.extend(ip(&(*d).Address));
                d = (*d).Next;
            }
            out.push(one);
            p = a.Next;
        }
    }
    out
}

/// COM for the length of one question, on the calling thread.
fn with_com<T>(f: impl FnOnce() -> windows::core::Result<T>) -> Option<T> {
    // SAFETY: paired with CoUninitialize below when it succeeded; `f`'s objects are gone by then (only plain values come out).
    let started = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let out = f().map_err(|e| log::debug!("reading Windows' network settings: {e}")).ok();
    if started.is_ok() {
        unsafe { CoUninitialize() };
    }
    out
}

/// The network of each connected adapter, by the adapter's GUID; empty when Windows does not say.
pub fn profiles() -> BTreeMap<String, Profile> {
    with_com(|| {
        let mut out = BTreeMap::new();
        // SAFETY: COM calls on objects this function owns.
        unsafe {
            let list: INetworkListManager = CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL)?;
            let all = list.GetNetworkConnections()?;
            loop {
                let mut one: [Option<INetworkConnection>; 1] = [None];
                let mut n = 0;
                all.Next(&mut one, Some(&mut n))?;
                let Some(c) = one[0].take().filter(|_| n == 1) else { break };
                let network = c.GetNetwork()?;
                let category = match network.GetCategory()? {
                    NLM_NETWORK_CATEGORY_PRIVATE => Category::Private,
                    NLM_NETWORK_CATEGORY_DOMAIN_AUTHENTICATED => Category::Domain,
                    _ => Category::Public,
                };
                out.insert(guid(&c.GetAdapterId()?), Profile { category, name: network.GetName()?.to_string() });
            }
        }
        Ok(out)
    })
    .unwrap_or_default()
}

/// The firewall's state and its inbound rules that are on; `None` when it cannot be read.
pub fn firewall() -> Option<Firewall> {
    with_com(|| {
        // SAFETY: COM calls on objects this function owns; a variant is read as the kind it says it is by `IDispatch::try_from`.
        unsafe {
            let policy: INetFwPolicy2 = CoCreateInstance(&NetFwPolicy2, None, CLSCTX_ALL)?;
            let mut out = Firewall::default();
            for bit in [1, 2, 4] {
                let profile = NET_FW_PROFILE_TYPE2(bit);
                if policy.get_FirewallEnabled(profile)?.as_bool() {
                    out.on |= bit;
                }
                if policy.get_DefaultInboundAction(profile)? == NET_FW_ACTION_ALLOW && !policy.get_BlockAllInboundTraffic(profile)?.as_bool() {
                    out.default_allow |= bit;
                }
            }
            let every: IEnumVARIANT = policy.Rules()?._NewEnum()?.cast()?;
            loop {
                let mut one = [VARIANT::default()];
                let mut n = 0;
                if every.Next(&mut one, &mut n).is_err() || n != 1 {
                    break;
                }
                let Ok(dispatch) = windows::Win32::System::Com::IDispatch::try_from(&one[0]) else { continue };
                let r: INetFwRule = dispatch.cast()?;
                // TCP (6) or any (256)
                if !r.Enabled()?.as_bool() || r.Direction()? != NET_FW_RULE_DIR_IN || !matches!(r.Protocol()?, 6 | 256) {
                    continue;
                }
                let program = r.ApplicationName().map(|s| expand(&s.to_string())).unwrap_or_default();
                // a rule for a service or a store app names no program and is not about us
                if program.is_empty() && r.ServiceName().is_ok_and(|s| !s.is_empty()) {
                    continue;
                }
                out.rules.push(Rule { program, ports: r.LocalPorts().map(|s| s.to_string()).unwrap_or_default(), allow: r.Action()? == NET_FW_ACTION_ALLOW, profiles: r.Profiles()? });
            }
            Ok(out)
        }
    })
}

/// `%SystemRoot%\...` in a rule's program, written out.
fn expand(path: &str) -> String {
    let parts: Vec<&str> = path.split('%').collect();
    if parts.len() < 3 {
        return path.to_string();
    }
    parts.iter().enumerate().map(|(i, p)| if i % 2 == 1 { std::env::var(p).unwrap_or_else(|_| format!("%{p}%")) } else { p.to_string() }).collect()
}

/// Asks every 20 seconds whether a phone can get in, so a change the person makes in Windows shows soon.
pub fn watch(reach: Arc<Reach>, port: u16) {
    let program = std::env::current_exe().map(|p| super::plain(&p).display().to_string()).unwrap_or_default();
    tokio::spawn(async move {
        loop {
            let (r, program) = (reach.clone(), program.clone());
            let _ = tokio::task::spawn_blocking(move || r.set(crate::wifi::winnet::phone_blocked(&adapters(), &profiles(), firewall().as_ref(), &program, port))).await;
            tokio::time::sleep(std::time::Duration::from_secs(20)).await;
        }
    });
}
