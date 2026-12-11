//! Finds active devices on the local subnet with a ping + TCP sweep and mDNS.
//!
//! Items are upserts keyed by `ip`: a host may be emitted again when its
//! hostname, MAC or mDNS services become known.

use std::collections::{BTreeMap, BTreeSet};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use futures::StreamExt;
use futures::stream::FuturesUnordered;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

use crate::icmp::{self, Probe, ReplyKind};
use crate::netinfo::{self, hosts, parse_cidr};
use crate::util::{self, TcpOutcome, ms};
use crate::{CancellationToken, Ctx, Error, Result};

/// Ports that most devices answer on (open or RST), including iOS devices.
/// 3389, 8006 and 8443 catch servers and VMs that drop ping.
const PROBE_PORTS: &[u16] = &[80, 443, 22, 445, 139, 62078, 8080, 554, 53, 3389, 8006, 8443];

const MDNS_TYPES: &[&str] = &[
    "_http._tcp.local.",
    "_https._tcp.local.",
    "_workstation._tcp.local.",
    "_device-info._tcp.local.",
    "_ssh._tcp.local.",
    "_smb._tcp.local.",
    "_afpovertcp._tcp.local.",
    "_ipp._tcp.local.",
    "_printer._tcp.local.",
    "_pdl-datastream._tcp.local.",
    "_airplay._tcp.local.",
    "_raop._tcp.local.",
    "_googlecast._tcp.local.",
    "_spotify-connect._tcp.local.",
    "_hap._tcp.local.",
    "_companion-link._tcp.local.",
    "_homekit._tcp.local.",
];

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LanScanParams {
    /// Empty = detect from the primary interface.
    pub cidr: Option<String>,
    pub timeout_ms: u64,
    pub concurrency: usize,
    pub mdns: bool,
    pub resolve_names: bool,
}

impl Default for LanScanParams {
    fn default() -> Self {
        Self {
            cidr: None,
            timeout_ms: 800,
            concurrency: 50,
            mdns: true,
            resolve_names: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LanHost {
    pub ip: String,
    pub hostname: Option<String>,
    pub mac: Option<String>,
    pub rtt_ms: Option<f64>,
    pub sources: Vec<String>,
    pub services: Vec<String>,
    pub is_self: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanScanSummary {
    pub subnet: String,
    pub scanned: usize,
    pub found: usize,
    pub elapsed_ms: f64,
}

struct MdnsHit {
    ip: Ipv4Addr,
    host: String,
    service: String,
}

fn pretty_service(ty: &str) -> String {
    ty.trim_end_matches(".local.")
        .trim_end_matches("._tcp")
        .trim_end_matches("._udp")
        .trim_start_matches('_')
        .to_string()
}

fn start_mdns(cancel: CancellationToken, duration: Duration, tx: mpsc::UnboundedSender<MdnsHit>) -> Result<()> {
    let daemon = mdns_sd::ServiceDaemon::new().map_err(|e| Error::Other(format!("mDNS: {e}")))?;
    let mut receivers = Vec::new();
    for ty in MDNS_TYPES {
        if let Ok(rx) = daemon.browse(ty) {
            receivers.push(rx);
        }
    }
    std::thread::spawn(move || {
        let deadline = Instant::now() + duration;
        while Instant::now() < deadline && !cancel.is_cancelled() {
            let mut idle = true;
            for rx in &receivers {
                while let Ok(event) = rx.try_recv() {
                    idle = false;
                    if let mdns_sd::ServiceEvent::ServiceResolved(info) = event {
                        for addr in &info.addresses {
                            if let IpAddr::V4(ip) = addr.to_ip_addr() {
                                let _ = tx.send(MdnsHit {
                                    ip,
                                    host: info.host.trim_end_matches('.').to_string(),
                                    service: pretty_service(&info.ty_domain),
                                });
                            }
                        }
                    }
                }
            }
            if idle {
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        if let Ok(done) = daemon.shutdown() {
            let _ = done.recv_timeout(Duration::from_secs(1));
        }
    });
    Ok(())
}

enum Probed {
    /// The address answered: round-trip time and the probe that saw it.
    Up(Duration, &'static str),
    /// Only TCP answered: round-trip time and the ports that answered, as a
    /// bit mask over the probed ports.
    TcpUp(Duration, u32),
    /// A TCP port answered, but another port was reported "host unreachable"
    /// and ping got no reply. Either a device on the path (proxy, firewall)
    /// answers for every address, or the host rejects ports with ICMP
    /// "host prohibited" (firewalld) and drops ping. `run` tells them apart
    /// by how many addresses look like this.
    Suspect(Duration, u32),
    Silent,
    /// A local error stopped a probe, so silence proves nothing.
    Unknown,
}

/// True when a probe failed on this machine rather than at the target: out of
/// sockets, EPERM (firewall or OS block) or Windows' WSAEACCES. Not EACCES,
/// which macOS and iOS return for a broadcast address.
fn is_local_error(e: &std::io::Error) -> bool {
    util::is_fd_exhausted(e) || matches!(e.raw_os_error(), Some(1) | Some(10013))
}

async fn probe_host(
    ip: Ipv4Addr,
    ports: &[u16],
    timeout: Duration,
    use_icmp: bool,
    cancel: CancellationToken,
) -> Probed {
    let blocked = AtomicBool::new(false);
    let blocked = &blocked;
    let icmp_fut = {
        let cancel = cancel.clone();
        async move {
            if !use_icmp {
                return None;
            }
            let probe = Probe {
                ip: IpAddr::V4(ip),
                ttl: None,
                size: 16,
                timeout,
                ident: icmp::next_ident(),
                seq: 1,
            };
            match icmp::probe_async(probe, &cancel).await {
                Ok(Some(r)) if r.kind == ReplyKind::Echo => Some((r.rtt, "icmp")),
                Err(e) if is_local_error(&e) => {
                    blocked.store(true, Ordering::Relaxed);
                    None
                }
                _ => None,
            }
        }
    };
    // Every port is awaited (each is bounded by `timeout`): a "host
    // unreachable" on one port is what exposes a fake answer on another.
    let tcp_fut = async move {
        let mut probes: FuturesUnordered<_> = ports
            .iter()
            .enumerate()
            .map(|(i, &port)| {
                let cancel = cancel.clone();
                async move {
                    let outcome = util::tcp_probe(SocketAddr::new(IpAddr::V4(ip), port), timeout, &cancel).await;
                    (i, outcome)
                }
            })
            .collect();
        let mut rtt: Option<Duration> = None;
        let mut mask = 0u32;
        let mut unreachable = false;
        while let Some((i, outcome)) = probes.next().await {
            match outcome {
                TcpOutcome::Open(r, _) | TcpOutcome::Refused(r) => {
                    rtt = Some(rtt.map_or(r, |old| old.min(r)));
                    mask |= 1 << i;
                }
                TcpOutcome::Failed(e) if e.kind() == std::io::ErrorKind::HostUnreachable => unreachable = true,
                TcpOutcome::Failed(e) if is_local_error(&e) => blocked.store(true, Ordering::Relaxed),
                _ => {}
            }
        }
        (rtt, mask, unreachable)
    };
    tokio::pin!(icmp_fut, tcp_fut);
    let mut icmp_done = false;
    let (rtt, mask, unreachable) = tokio::select! {
        a = &mut icmp_fut => {
            if let Some((rtt, source)) = a {
                return Probed::Up(rtt, source);
            }
            icmp_done = true;
            tcp_fut.await
        }
        b = &mut tcp_fut => b,
    };
    if let Some(rtt) = rtt
        && !unreachable
    {
        return Probed::TcpUp(rtt, mask);
    }
    if !icmp_done && let Some((rtt, source)) = icmp_fut.await {
        return Probed::Up(rtt, source);
    }
    match rtt {
        Some(rtt) => Probed::Suspect(rtt, mask),
        None if blocked.load(Ordering::Relaxed) => Probed::Unknown,
        None => Probed::Silent,
    }
}

/// Suspect answers on a large share of the subnet come from a device on the
/// path, not from hosts. A few are kept: they are more likely real hosts
/// behind firewalld, and listing a used address as free causes an IP conflict.
fn looks_intercepted(suspects: usize, scanned: usize) -> bool {
    suspects >= 8 && suspects * 4 >= scanned
}

/// Ports the path answers on by itself: those that answered on at least half
/// of the suspect addresses. Routers rate-limit "host unreachable", so many
/// fake answers carry no such hint; matching the ports catches them too.
fn faked_ports(suspect_masks: &[u32]) -> u32 {
    (0..32)
        .filter(|bit| suspect_masks.iter().filter(|m| *m & (1 << bit) != 0).count() * 2 >= suspect_masks.len())
        .fold(0, |acc, bit| acc | 1 << bit)
}

fn push_unique(list: &mut Vec<String>, value: &str) -> bool {
    if list.iter().any(|v| v == value) {
        false
    } else {
        list.push(value.to_string());
        true
    }
}

pub async fn run(p: LanScanParams, ctx: &Ctx) -> Result<LanScanSummary> {
    let own: Vec<(Ipv4Addr, u8)> = netinfo::interfaces()
        .iter()
        .filter_map(|i| Some((i.ip.parse().ok()?, i.prefix)))
        .collect();
    let (net, prefix) = match p.cidr.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(c) => {
            let (net, prefix) = parse_cidr(c).map_err(Error::InvalidParams)?;
            if prefix < 20 {
                return Err(Error::InvalidParams("subnet too large, use /20 or smaller".into()));
            }
            (net, prefix)
        }
        None => {
            let (ip, prefix) = *own
                .first()
                .ok_or_else(|| Error::Other("no IPv4 network found; connect to Wi-Fi or LAN first".into()))?;
            if prefix < 24 {
                ctx.log(format!("network is /{prefix}; scanning the /24 around {ip}"));
                (netinfo::network_of(ip, 24), 24)
            } else {
                (netinfo::network_of(ip, prefix), prefix)
            }
        }
    };
    let subnet = format!("{net}/{prefix}");
    let targets = hosts(net, prefix);
    let total = targets.len();
    let timeout = Duration::from_millis(p.timeout_ms.clamp(100, 5000));
    // Each host uses one ICMP socket plus one TCP socket per probe port, so
    // the host concurrency is capped to keep the total under ~650 sockets.
    let concurrency = p.concurrency.clamp(1, 50);
    let use_icmp = icmp::available(IpAddr::V4(net));
    if !use_icmp {
        ctx.log("ICMP not available; using TCP probes only");
    }
    let started = Instant::now();
    let mut found: BTreeMap<Ipv4Addr, LanHost> = BTreeMap::new();

    let (mdns_tx, mut mdns_rx) = mpsc::unbounded_channel();
    if p.mdns {
        let window = Duration::from_secs(4).max(timeout * (total as u32 / concurrency as u32 + 1));
        if let Err(e) = start_mdns(ctx.cancel.clone(), window, mdns_tx) {
            ctx.log(format!("{e}; continuing without mDNS"));
        }
    } else {
        drop(mdns_tx);
    }

    let resolve = p.resolve_names;
    let cancel = ctx.cancel.clone();
    let own_ips: BTreeSet<Ipv4Addr> = own.iter().map(|(ip, _)| *ip).collect();
    let mut sweep = futures::stream::iter(targets)
        .map(|ip| {
            let cancel = cancel.clone();
            let is_self = own_ips.contains(&ip);
            async move {
                let hit = if is_self {
                    Probed::Up(Duration::ZERO, "self")
                } else {
                    probe_host(ip, PROBE_PORTS, timeout, use_icmp, cancel.clone()).await
                };
                let hostname = match (&hit, resolve) {
                    (Probed::Up(..) | Probed::TcpUp(..) | Probed::Suspect(..), true) => {
                        util::reverse_name(IpAddr::V4(ip), Duration::from_millis(1200), &cancel).await
                    }
                    _ => None,
                };
                (ip, hit, hostname, is_self)
            }
        })
        .buffer_unordered(concurrency);

    let mut done = 0usize;
    let mut unprobed = 0usize;
    // TCP-only answers wait for the end of the sweep: only then is it known
    // whether a device on the path answers for every address.
    let mut tcp_only: Vec<(Ipv4Addr, Duration, u32, Option<String>)> = Vec::new();
    let mut suspects: Vec<(Ipv4Addr, Duration, u32, Option<String>)> = Vec::new();
    let mut sweep_done = false;
    let mut mdns_open = p.mdns;
    let mut last_progress = Instant::now();
    while !(sweep_done && !mdns_open) {
        tokio::select! {
            next = sweep.next(), if !sweep_done => match next {
                // Probes aborted by a cancel report "no answer". Counting them
                // would make a stopped scan look complete, and its unprobed
                // addresses look free.
                Some(_) if ctx.is_cancelled() => break,
                Some((ip, hit, hostname, is_self)) => {
                    done += 1;
                    if matches!(hit, Probed::Unknown) {
                        unprobed += 1;
                    }
                    match hit {
                        Probed::TcpUp(rtt, mask) => tcp_only.push((ip, rtt, mask, hostname.clone())),
                        Probed::Suspect(rtt, mask) => suspects.push((ip, rtt, mask, hostname.clone())),
                        _ => {}
                    }
                    if let Probed::Up(rtt, source) = hit {
                        let host = found.entry(ip).or_insert_with(|| LanHost { ip: ip.to_string(), ..Default::default() });
                        host.rtt_ms = Some(ms(rtt));
                        host.is_self = is_self;
                        push_unique(&mut host.sources, source);
                        if host.hostname.is_none() {
                            host.hostname = hostname;
                        }
                        ctx.item(&*host);
                    }
                    if last_progress.elapsed() >= Duration::from_millis(150) || done == total {
                        last_progress = Instant::now();
                        let elapsed = started.elapsed().as_millis() as u64;
                        let eta = (done > 0).then(|| elapsed * (total - done) as u64 / done as u64);
                        ctx.progress(done as u64, total as u64, eta);
                    }
                }
                None => sweep_done = true,
            },
            hit = mdns_rx.recv(), if mdns_open => match hit {
                Some(hit) => {
                    let in_subnet = netinfo::network_of(hit.ip, prefix) == net;
                    if in_subnet {
                        let host = found.entry(hit.ip).or_insert_with(|| LanHost { ip: hit.ip.to_string(), ..Default::default() });
                        let mut changed = push_unique(&mut host.sources, "mdns");
                        changed |= push_unique(&mut host.services, &hit.service);
                        if host.hostname.is_none() && !hit.host.is_empty() {
                            host.hostname = Some(hit.host);
                            changed = true;
                        }
                        if changed {
                            ctx.item(&*host);
                        }
                    }
                }
                None => mdns_open = false,
            },
            _ = ctx.cancel.cancelled() => break,
        }
    }

    let intercepted = looks_intercepted(suspects.len(), done);
    let faked = if intercepted {
        faked_ports(&suspects.iter().map(|s| s.2).collect::<Vec<_>>())
    } else {
        0
    };
    let mut dropped = 0usize;
    let kept_suspects = if intercepted {
        dropped += suspects.len();
        Vec::new()
    } else {
        suspects
    };
    for (ip, rtt, mask, hostname) in tcp_only.into_iter().chain(kept_suspects) {
        if mask & !faked == 0 {
            dropped += 1;
            continue;
        }
        let host = found.entry(ip).or_insert_with(|| LanHost {
            ip: ip.to_string(),
            ..Default::default()
        });
        host.rtt_ms = Some(ms(rtt));
        push_unique(&mut host.sources, "tcp");
        if host.hostname.is_none() {
            host.hostname = hostname;
        }
        ctx.item(&*host);
    }
    if intercepted {
        let ports: Vec<String> = PROBE_PORTS
            .iter()
            .enumerate()
            .filter(|(i, _)| faked & (1 << i) != 0)
            .map(|(_, p)| p.to_string())
            .collect();
        ctx.log(format!(
            "A device on the network path (proxy or firewall) answers TCP port(s) {} for addresses that do not exist. \
             {dropped} address(es) that answered only that way are not counted as active. \
             Scan from inside that network (for example over VPN) for reliable results.",
            ports.join(", ")
        ));
    }

    if !ctx.is_cancelled() && netinfo::ARP_SUPPORTED {
        let arp = tokio::task::spawn_blocking(netinfo::arp_table)
            .await
            .unwrap_or_default();
        for (ip, host) in found.iter_mut() {
            if host.mac.is_none()
                && let Some(mac) = arp.get(ip)
            {
                host.mac = Some(mac.clone());
                ctx.item(&*host);
            }
        }
    }

    if unprobed > 0 {
        ctx.log(format!(
            "{unprobed} address(es) could not be checked (out of sockets or blocked by the system)"
        ));
    }

    Ok(LanScanSummary {
        subnet,
        scanned: done - unprobed,
        found: found.len(),
        elapsed_ms: ms(started.elapsed()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_names() {
        assert_eq!(pretty_service("_googlecast._tcp.local."), "googlecast");
        assert_eq!(pretty_service("_ipp._tcp.local."), "ipp");
    }

    #[test]
    fn interception_needs_a_widespread_pattern() {
        assert!(looks_intercepted(230, 254));
        assert!(looks_intercepted(8, 30));
        // One or a few firewalld hosts that drop ping stay active.
        assert!(!looks_intercepted(3, 254));
        assert!(!looks_intercepted(7, 10));
        assert!(!looks_intercepted(40, 254));
    }

    #[test]
    fn faked_ports_are_the_common_ones() {
        // ports 0 and 2 answer everywhere, port 5 on one odd host
        let masks = [0b101, 0b101, 0b100101, 0b101];
        assert_eq!(faked_ports(&masks), 0b101);
    }

    #[test]
    fn local_errors_are_not_silence() {
        let os = std::io::Error::from_raw_os_error;
        assert!(is_local_error(&os(24))); // too many open files
        assert!(is_local_error(&os(1))); // EPERM
        assert!(!is_local_error(&os(13))); // EACCES: broadcast address
    }

    #[tokio::test]
    async fn cancelled_scan_does_not_count_aborted_probes() {
        let cancel = CancellationToken::new();
        cancel.cancel();
        let ctx = Ctx::new(cancel, |_| {});
        let params = LanScanParams {
            cidr: Some("127.0.0.0/30".into()),
            mdns: false,
            resolve_names: false,
            ..Default::default()
        };
        let summary = run(params, &ctx).await.unwrap();
        assert_eq!(summary.scanned, 0);
    }

    #[tokio::test]
    async fn probe_detects_listening_localhost() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let _ = listener.accept().await;
            }
        });
        let ports = [port];
        let hit = probe_host(
            Ipv4Addr::LOCALHOST,
            &ports,
            Duration::from_millis(500),
            false,
            CancellationToken::new(),
        )
        .await;
        assert!(matches!(hit, Probed::TcpUp(_, 1)));
    }
}
