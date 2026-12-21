use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};

use serde::Serialize;

use crate::icmp;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Interface {
    pub name: String,
    pub ip: String,
    pub prefix: u8,
    pub cidr: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub icmp: bool,
    pub traceroute: bool,
    pub arp: bool,
    pub httpbench: bool,
    pub wifi: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetInfo {
    pub interfaces: Vec<Interface>,
    pub platform: &'static str,
    pub capabilities: Capabilities,
}

pub const ARP_SUPPORTED: bool = cfg!(any(target_os = "macos", target_os = "windows", target_os = "linux"));

pub fn network_of(ip: Ipv4Addr, prefix: u8) -> Ipv4Addr {
    let mask = if prefix == 0 {
        0
    } else {
        u32::MAX << (32 - u32::from(prefix.min(32)))
    };
    Ipv4Addr::from(u32::from(ip) & mask)
}

pub fn parse_cidr(s: &str) -> Result<(Ipv4Addr, u8), String> {
    let s = s.trim();
    let (ip, prefix) = match s.split_once('/') {
        Some((ip, p)) => (
            ip,
            p.trim().parse::<u8>().map_err(|_| format!("invalid prefix in {s}"))?,
        ),
        None => (s, 24),
    };
    let ip: Ipv4Addr = ip.trim().parse().map_err(|_| format!("invalid IPv4 address in {s}"))?;
    if prefix > 32 {
        return Err(format!("invalid prefix in {s}"));
    }
    Ok((network_of(ip, prefix), prefix))
}

/// Usable host addresses of a subnet (without network and broadcast for /30 and wider).
pub fn hosts(net: Ipv4Addr, prefix: u8) -> Vec<Ipv4Addr> {
    let base = u32::from(network_of(net, prefix));
    let size = 1u64 << (32 - u32::from(prefix));
    if prefix >= 31 {
        return (0..size).map(|i| Ipv4Addr::from(base + i as u32)).collect();
    }
    (1..size - 1).map(|i| Ipv4Addr::from(base + i as u32)).collect()
}

fn interface_rank(name: &str) -> u8 {
    let n = name.to_ascii_lowercase();
    if n.starts_with("en")
        || n.starts_with("eth")
        || n.starts_with("wlan")
        || n.starts_with("wi-fi")
        || n.starts_with("wlp")
    {
        0
    } else if n.starts_with("utun")
        || n.starts_with("tun")
        || n.starts_with("tap")
        || n.contains("vpn")
        || n.starts_with("bridge")
        || n.starts_with("docker")
        || n.starts_with("veth")
    {
        2
    } else {
        1
    }
}

/// IPv4 LAN interfaces, best candidate first.
pub fn interfaces() -> Vec<Interface> {
    let mut list: Vec<Interface> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|iface| match iface.addr {
            if_addrs::IfAddr::V4(v4) if !v4.ip.is_loopback() && !v4.ip.is_link_local() && v4.prefixlen < 32 => {
                let net = network_of(v4.ip, v4.prefixlen);
                Some(Interface {
                    name: iface.name,
                    ip: v4.ip.to_string(),
                    prefix: v4.prefixlen,
                    cidr: format!("{net}/{}", v4.prefixlen),
                })
            }
            _ => None,
        })
        .collect();
    list.sort_by_key(|i| (interface_rank(&i.name), i.name.clone()));
    list
}

pub fn info() -> NetInfo {
    let icmp = icmp::available(IpAddr::V4(Ipv4Addr::LOCALHOST));
    NetInfo {
        interfaces: interfaces(),
        platform: std::env::consts::OS,
        capabilities: Capabilities {
            icmp,
            traceroute: icmp,
            arp: ARP_SUPPORTED,
            httpbench: crate::HTTPBENCH_SUPPORTED,
            wifi: crate::wifi::supported(),
        },
    }
}

/// Normalises a MAC address to lowercase colon form (`a4:2b:0:1` -> `a4:2b:00:01`).
pub fn normalize_mac(raw: &str) -> Option<String> {
    let parts: Vec<&str> = raw.split([':', '-']).collect();
    if parts.len() != 6 {
        return None;
    }
    let mut out = Vec::with_capacity(6);
    for p in parts {
        let v = u8::from_str_radix(p, 16).ok()?;
        out.push(format!("{v:02x}"));
    }
    let mac = out.join(":");
    (mac != "00:00:00:00:00:00" && mac != "ff:ff:ff:ff:ff:ff").then_some(mac)
}

/// Parses `arp -an` (macOS), `/proc/net/arp` (Linux) or `arp -a` (Windows) output.
pub fn parse_arp(text: &str) -> HashMap<Ipv4Addr, String> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let mut ip = None;
        let mut mac = None;
        for token in line.split_whitespace() {
            let t = token.trim_matches(|c| c == '(' || c == ')');
            if ip.is_none()
                && let Ok(addr) = t.parse::<Ipv4Addr>()
            {
                ip = Some(addr);
                continue;
            }
            if mac.is_none() {
                mac = normalize_mac(t);
            }
        }
        if let (Some(ip), Some(mac)) = (ip, mac) {
            map.insert(ip, mac);
        }
    }
    map
}

/// Reads the system ARP cache. Empty on platforms that do not expose it.
pub fn arp_table() -> HashMap<Ipv4Addr, String> {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/proc/net/arp")
            .map(|t| parse_arp(&t))
            .unwrap_or_default()
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("/usr/sbin/arp")
            .arg("-an")
            .output()
            .map(|o| parse_arp(&String::from_utf8_lossy(&o.stdout)))
            .unwrap_or_default()
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("arp")
            .arg("-a")
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map(|o| parse_arp(&String::from_utf8_lossy(&o.stdout)))
            .unwrap_or_default()
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        HashMap::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cidr_and_hosts() {
        assert_eq!(
            parse_cidr("192.168.1.77/24").unwrap(),
            (Ipv4Addr::new(192, 168, 1, 0), 24)
        );
        assert_eq!(parse_cidr("10.0.0.5").unwrap(), (Ipv4Addr::new(10, 0, 0, 0), 24));
        assert!(parse_cidr("10.0.0.5/40").is_err());
        let h = hosts(Ipv4Addr::new(192, 168, 1, 0), 24);
        assert_eq!(h.len(), 254);
        assert_eq!(h[0], Ipv4Addr::new(192, 168, 1, 1));
        assert_eq!(hosts(Ipv4Addr::new(10, 0, 0, 0), 31).len(), 2);
    }

    #[test]
    fn arp_formats() {
        let mac = "? (192.168.1.1) at a4:2b:b0:1:2:3 on en0 ifscope [ethernet]\n? (192.168.1.255) at ff:ff:ff:ff:ff:ff on en0";
        let m = parse_arp(mac);
        assert_eq!(m.get(&Ipv4Addr::new(192, 168, 1, 1)).unwrap(), "a4:2b:b0:01:02:03");
        assert_eq!(m.len(), 1);

        let linux = "IP address       HW type     Flags       HW address            Mask     Device\n192.168.1.10     0x1         0x2         00:11:22:33:44:55     *        wlan0";
        assert_eq!(
            parse_arp(linux).get(&Ipv4Addr::new(192, 168, 1, 10)).unwrap(),
            "00:11:22:33:44:55"
        );

        let win =
            "  Internet Address      Physical Address      Type\n  192.168.1.20          aa-bb-cc-dd-ee-ff     dynamic";
        assert_eq!(
            parse_arp(win).get(&Ipv4Addr::new(192, 168, 1, 20)).unwrap(),
            "aa:bb:cc:dd:ee:ff"
        );
    }
}
