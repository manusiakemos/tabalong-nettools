//! Well-known TCP services and port presets.

const SERVICES: &[(u16, &str)] = &[
    (20, "ftp-data"),
    (21, "ftp"),
    (22, "ssh"),
    (23, "telnet"),
    (25, "smtp"),
    (53, "dns"),
    (67, "dhcp"),
    (69, "tftp"),
    (80, "http"),
    (88, "kerberos"),
    (110, "pop3"),
    (111, "rpcbind"),
    (119, "nntp"),
    (123, "ntp"),
    (135, "msrpc"),
    (139, "netbios-ssn"),
    (143, "imap"),
    (161, "snmp"),
    (179, "bgp"),
    (389, "ldap"),
    (443, "https"),
    (445, "microsoft-ds"),
    (465, "smtps"),
    (514, "syslog"),
    (515, "printer"),
    (548, "afp"),
    (554, "rtsp"),
    (587, "submission"),
    (631, "ipp"),
    (636, "ldaps"),
    (853, "dns-over-tls"),
    (873, "rsync"),
    (902, "vmware"),
    (989, "ftps-data"),
    (990, "ftps"),
    (993, "imaps"),
    (995, "pop3s"),
    (1080, "socks"),
    (1194, "openvpn"),
    (1433, "mssql"),
    (1521, "oracle"),
    (1701, "l2tp"),
    (1723, "pptp"),
    (1883, "mqtt"),
    (2049, "nfs"),
    (2082, "cpanel"),
    (2083, "cpanel-ssl"),
    (2086, "whm"),
    (2087, "whm-ssl"),
    (2222, "ssh-alt"),
    (2375, "docker"),
    (2376, "docker-tls"),
    (3000, "http-dev"),
    (3128, "squid"),
    (3306, "mysql"),
    (3389, "rdp"),
    (3478, "stun"),
    (4443, "https-alt"),
    (5000, "upnp/http"),
    (5060, "sip"),
    (5222, "xmpp"),
    (5353, "mdns"),
    (5432, "postgresql"),
    (5601, "kibana"),
    (5672, "amqp"),
    (5900, "vnc"),
    (5984, "couchdb"),
    (5985, "winrm"),
    (5986, "winrm-https"),
    (6379, "redis"),
    (6443, "kubernetes"),
    (7000, "afs"),
    (8000, "http-alt"),
    (8006, "proxmox"),
    (8008, "http-alt"),
    (8080, "http-proxy"),
    (8081, "http-alt"),
    (8088, "http-alt"),
    (8123, "home-assistant"),
    (8291, "winbox"),
    (8443, "https-alt"),
    (8728, "mikrotik-api"),
    (8729, "mikrotik-api-ssl"),
    (8883, "mqtt-tls"),
    (8888, "http-alt"),
    (9000, "http-alt"),
    (9090, "http-alt"),
    (9100, "jetdirect"),
    (9200, "elasticsearch"),
    (9443, "https-alt"),
    (10000, "webmin"),
    (11211, "memcached"),
    (27017, "mongodb"),
    (32400, "plex"),
    (62078, "iphone-sync"),
];

pub fn service_name(port: u16) -> Option<&'static str> {
    SERVICES
        .binary_search_by_key(&port, |(p, _)| *p)
        .ok()
        .map(|i| SERVICES[i].1)
}

pub fn preset(name: &str) -> Option<Vec<u16>> {
    let ports: &[u16] = match name.trim().to_ascii_lowercase().as_str() {
        "web" => &[
            80, 443, 3000, 5000, 8000, 8008, 8080, 8081, 8088, 8443, 8888, 9000, 9090, 9443,
        ],
        "mail" => &[25, 110, 143, 465, 587, 993, 995],
        "database" | "db" => &[1433, 1521, 3306, 5432, 5984, 6379, 9200, 11211, 27017],
        "remote" => &[22, 23, 2222, 3389, 5900, 5985, 5986, 8291],
        "common" => return Some(SERVICES.iter().map(|(p, _)| *p).collect()),
        _ => return None,
    };
    Some(ports.to_vec())
}

/// Ports that expect the client to talk first; for these a small HTTP request
/// is sent to coax a banner out.
pub fn is_http_like(port: u16) -> bool {
    matches!(
        port,
        80 | 443 | 3000 | 5000 | 8000 | 8006 | 8008 | 8080 | 8081 | 8088 | 8123 | 8443 | 8888 | 9000 | 9090 | 9443
    )
}

/// Parses `"22,80,8000-8010"` or a preset name into a sorted, de-duplicated list.
pub fn parse_ports(spec: &str) -> Result<Vec<u16>, String> {
    let spec = spec.trim();
    if spec.is_empty() {
        return Err("no ports given".into());
    }
    if let Some(p) = preset(spec) {
        return Ok(p);
    }
    let mut out = Vec::new();
    for part in spec.split([',', ' ', ';']).map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(p) = preset(part) {
            out.extend(p);
            continue;
        }
        if let Some((a, b)) = part.split_once('-') {
            let a: u16 = a.trim().parse().map_err(|_| format!("invalid port {part}"))?;
            let b: u16 = b.trim().parse().map_err(|_| format!("invalid port {part}"))?;
            if a == 0 || b < a {
                return Err(format!("invalid range {part}"));
            }
            out.extend(a..=b);
        } else {
            let p: u16 = part.parse().map_err(|_| format!("invalid port {part}"))?;
            if p == 0 {
                return Err("port 0 is not valid".into());
            }
            out.push(p);
        }
    }
    out.sort_unstable();
    out.dedup();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn services_are_sorted_for_binary_search() {
        assert!(SERVICES.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!(service_name(443), Some("https"));
        assert_eq!(service_name(1), None);
    }

    #[test]
    fn parse_ranges_and_presets() {
        assert_eq!(
            parse_ports("22, 80,8000-8002,80").unwrap(),
            vec![22, 80, 8000, 8001, 8002]
        );
        assert_eq!(parse_ports("mail").unwrap().len(), 7);
        assert!(parse_ports("web,22").unwrap().contains(&22));
        assert!(parse_ports("10-5").is_err());
        assert!(parse_ports("0").is_err());
        assert!(parse_ports("abc").is_err());
        assert_eq!(parse_ports("1-65535").unwrap().len(), 65535);
    }
}
