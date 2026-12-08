//! Unprivileged ICMP echo.
//!
//! * macOS, iOS, Linux, Android: `SOCK_DGRAM` + `IPPROTO_ICMP` sockets, which do
//!   not need root. On Linux/Android ICMP errors (TTL exceeded) arrive through
//!   the `IP_RECVERR` error queue; Apple platforms deliver them on the socket.
//! * Windows: `IcmpSendEcho` from iphlpapi (IPv4 only), which needs no admin.
//!
//! Every function here is blocking; use [`probe_async`] from async code.

use std::io;
use std::net::IpAddr;
use std::time::Duration;

use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Copy)]
pub struct Probe {
    pub ip: IpAddr,
    pub ttl: Option<u32>,
    pub size: usize,
    pub timeout: Duration,
    pub ident: u16,
    pub seq: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyKind {
    Echo,
    TimeExceeded,
    Unreachable(u8),
}

#[derive(Debug, Clone, Copy)]
pub struct Reply {
    pub from: IpAddr,
    pub rtt: Duration,
    pub kind: ReplyKind,
    pub ttl: Option<u8>,
    pub bytes: usize,
}

const MAGIC: &[u8; 4] = b"TNTK";

/// Sends one probe and waits for its reply. `Ok(None)` means timeout or cancel.
pub async fn probe_async(probe: Probe, cancel: &CancellationToken) -> io::Result<Option<Reply>> {
    let inner_cancel = cancel.clone();
    let task = tokio::task::spawn_blocking(move || imp::probe(&probe, &inner_cancel));
    tokio::select! {
        r = task => r.map_err(io::Error::other)?,
        _ = cancel.cancelled() => Ok(None),
    }
}

/// Whether unprivileged ICMP sockets can be opened for this address family.
pub fn available(ip: IpAddr) -> bool {
    imp::available(ip)
}

pub fn next_ident() -> u16 {
    use std::sync::atomic::{AtomicU16, Ordering};
    static NEXT: AtomicU16 = AtomicU16::new(0);
    let base = (std::process::id() as u16).wrapping_mul(31);
    base.wrapping_add(NEXT.fetch_add(1, Ordering::Relaxed))
}

fn payload(size: usize) -> Vec<u8> {
    let mut p = Vec::with_capacity(size.max(MAGIC.len()));
    p.extend_from_slice(MAGIC);
    let mut i = 0u8;
    while p.len() < size {
        p.push(i);
        i = i.wrapping_add(1);
    }
    p
}

fn checksum(data: &[u8]) -> u16 {
    let mut sum = 0u32;
    let (pairs, rest) = data.as_chunks::<2>();
    for pair in pairs {
        sum += u32::from(u16::from_be_bytes(*pair));
    }
    if let [b] = rest {
        sum += u32::from(*b) << 8;
    }
    while sum >> 16 != 0 {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    !(sum as u16)
}

/// Builds an echo request. `v6` selects ICMPv6 type 128 (kernel fills checksum).
pub fn build_echo(v6: bool, ident: u16, seq: u16, size: usize) -> Vec<u8> {
    let mut pkt = vec![if v6 { 128 } else { 8 }, 0, 0, 0];
    pkt.extend_from_slice(&ident.to_be_bytes());
    pkt.extend_from_slice(&seq.to_be_bytes());
    pkt.extend_from_slice(&payload(size));
    if !v6 {
        let c = checksum(&pkt);
        pkt[2..4].copy_from_slice(&c.to_be_bytes());
    }
    pkt
}

/// Parses a received datagram (with or without IPv4 header) and decides whether
/// it answers `probe`. Returns the reply kind and the IP TTL when known.
pub fn parse_reply(buf: &[u8], probe: &Probe, check_ident: bool) -> Option<(ReplyKind, Option<u8>)> {
    let v6 = probe.ip.is_ipv6();
    let (icmp, ttl) = if !v6 && buf.len() >= 20 && buf[0] >> 4 == 4 {
        let ihl = usize::from(buf[0] & 0x0f) * 4;
        if buf.len() < ihl + 8 {
            return None;
        }
        (&buf[ihl..], Some(buf[8]))
    } else {
        (buf, None)
    };
    if icmp.len() < 8 {
        return None;
    }
    let matches_echo = |echo: &[u8]| -> bool {
        if echo.len() < 8 {
            return false;
        }
        let ident = u16::from_be_bytes([echo[4], echo[5]]);
        let seq = u16::from_be_bytes([echo[6], echo[7]]);
        seq == probe.seq && (!check_ident || ident == probe.ident)
    };
    let (echo_reply, time_exceeded, unreachable) = if v6 { (129, 3, 1) } else { (0, 11, 3) };
    let ty = icmp[0];
    if ty == echo_reply {
        let magic_ok = icmp.len() < 12 || &icmp[8..12] == MAGIC;
        return (matches_echo(icmp) && magic_ok).then_some((ReplyKind::Echo, ttl));
    }
    if ty == time_exceeded || ty == unreachable {
        let inner = &icmp[8..];
        let inner_icmp = if v6 {
            inner.get(40..)?
        } else {
            let ihl = usize::from(*inner.first()? & 0x0f) * 4;
            inner.get(ihl..)?
        };
        let request_type = if v6 { 128 } else { 8 };
        if inner_icmp.first() != Some(&request_type) || !matches_echo(inner_icmp) {
            return None;
        }
        let kind = if ty == time_exceeded {
            ReplyKind::TimeExceeded
        } else {
            ReplyKind::Unreachable(icmp[1])
        };
        return Some((kind, ttl));
    }
    None
}

#[cfg(unix)]
mod imp {
    use std::io;
    use std::mem::MaybeUninit;
    use std::net::{IpAddr, SocketAddr};
    use std::time::{Duration, Instant};

    use socket2::{Domain, Protocol, SockAddr, Socket, Type};
    use tokio_util::sync::CancellationToken;

    use super::{Probe, Reply, build_echo, parse_reply};

    const LINUX_LIKE: bool = cfg!(any(target_os = "linux", target_os = "android"));

    fn open(ip: IpAddr) -> io::Result<Socket> {
        let (domain, proto) = if ip.is_ipv4() {
            (Domain::IPV4, Protocol::ICMPV4)
        } else {
            (Domain::IPV6, Protocol::ICMPV6)
        };
        Socket::new(domain, Type::DGRAM, Some(proto))
    }

    pub fn available(ip: IpAddr) -> bool {
        open(ip).is_ok()
    }

    pub fn probe(p: &Probe, cancel: &CancellationToken) -> io::Result<Option<Reply>> {
        let sock = open(p.ip)?;
        if let Some(ttl) = p.ttl {
            if p.ip.is_ipv4() {
                sock.set_ttl_v4(ttl)?;
            } else {
                sock.set_unicast_hops_v6(ttl)?;
            }
            #[cfg(any(target_os = "linux", target_os = "android"))]
            linux::enable_recverr(&sock, p.ip.is_ipv6())?;
        }
        let pkt = build_echo(p.ip.is_ipv6(), p.ident, p.seq, p.size);
        let dest = SockAddr::from(SocketAddr::new(p.ip, 0));
        let start = Instant::now();
        sock.send_to(&pkt, &dest)?;
        let deadline = start + p.timeout;
        let mut buf = [MaybeUninit::<u8>::uninit(); 2048];
        loop {
            if cancel.is_cancelled() {
                return Ok(None);
            }
            let now = Instant::now();
            if now >= deadline {
                return Ok(None);
            }
            let wait = (deadline - now).min(Duration::from_millis(200));
            sock.set_read_timeout(Some(wait.max(Duration::from_millis(1))))?;
            match sock.recv_from(&mut buf) {
                Ok((n, from)) => {
                    // SAFETY: recv_from initialised the first `n` bytes.
                    let data: &[u8] = unsafe { std::slice::from_raw_parts(buf.as_ptr().cast(), n) };
                    if let Some((kind, ttl)) = parse_reply(data, p, !LINUX_LIKE) {
                        let from_ip = from.as_socket().map(|s| s.ip()).unwrap_or(p.ip);
                        return Ok(Some(Reply {
                            from: from_ip,
                            rtt: start.elapsed(),
                            kind,
                            ttl,
                            bytes: n,
                        }));
                    }
                }
                Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {}
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => {
                    #[cfg(any(target_os = "linux", target_os = "android"))]
                    if p.ttl.is_some() {
                        if let Some((from, kind)) = linux::read_errqueue(&sock, p) {
                            return Ok(Some(Reply {
                                from,
                                rtt: start.elapsed(),
                                kind,
                                ttl: None,
                                bytes: 0,
                            }));
                        }
                        continue;
                    }
                    return Err(e);
                }
            }
            #[cfg(any(target_os = "linux", target_os = "android"))]
            if p.ttl.is_some()
                && let Some((from, kind)) = linux::read_errqueue(&sock, p)
            {
                return Ok(Some(Reply {
                    from,
                    rtt: start.elapsed(),
                    kind,
                    ttl: None,
                    bytes: 0,
                }));
            }
        }
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    mod linux {
        use std::io;
        use std::mem::{size_of, zeroed};
        use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
        use std::os::fd::AsRawFd;

        use socket2::Socket;

        use super::super::{Probe, ReplyKind};

        const IP_RECVERR: libc::c_int = 11;
        const IPV6_RECVERR: libc::c_int = 25;
        const SO_EE_ORIGIN_ICMP: u8 = 2;
        const SO_EE_ORIGIN_ICMP6: u8 = 3;

        #[repr(C)]
        struct SockExtendedErr {
            ee_errno: u32,
            ee_origin: u8,
            ee_type: u8,
            ee_code: u8,
            ee_pad: u8,
            ee_info: u32,
            ee_data: u32,
        }

        pub fn enable_recverr(sock: &Socket, v6: bool) -> io::Result<()> {
            let on: libc::c_int = 1;
            let (level, name) = if v6 {
                (libc::IPPROTO_IPV6, IPV6_RECVERR)
            } else {
                (libc::IPPROTO_IP, IP_RECVERR)
            };
            // SAFETY: valid fd and a c_int option value.
            let r = unsafe {
                libc::setsockopt(
                    sock.as_raw_fd(),
                    level,
                    name,
                    (&on as *const libc::c_int).cast(),
                    size_of::<libc::c_int>() as libc::socklen_t,
                )
            };
            if r == 0 {
                Ok(())
            } else {
                Err(io::Error::last_os_error())
            }
        }

        /// Reads one queued ICMP error and returns the offending router address.
        pub fn read_errqueue(sock: &Socket, p: &Probe) -> Option<(IpAddr, ReplyKind)> {
            let mut data = [0u8; 1024];
            // u64 backing keeps the cmsghdr pointers properly aligned.
            let mut control = [0u64; 128];
            // SAFETY: plain-old-data structs, fully initialised below.
            unsafe {
                let mut iov = libc::iovec {
                    iov_base: data.as_mut_ptr().cast(),
                    iov_len: data.len(),
                };
                let mut msg: libc::msghdr = zeroed();
                msg.msg_iov = &mut iov;
                msg.msg_iovlen = 1;
                msg.msg_control = control.as_mut_ptr().cast();
                msg.msg_controllen = std::mem::size_of_val(&control) as _;
                let n = libc::recvmsg(sock.as_raw_fd(), &mut msg, libc::MSG_ERRQUEUE | libc::MSG_DONTWAIT);
                if n < 0 {
                    return None;
                }
                if msg.msg_flags & libc::MSG_CTRUNC != 0 {
                    return None;
                }
                let n = n as usize;
                // The payload is our own echo request; check the sequence number.
                if n >= 8 {
                    let seq = u16::from_be_bytes([data[6], data[7]]);
                    if seq != p.seq {
                        return None;
                    }
                }
                let mut cmsg = libc::CMSG_FIRSTHDR(&msg);
                while !cmsg.is_null() {
                    let c = &*cmsg;
                    let is_v4 = c.cmsg_level == libc::IPPROTO_IP && c.cmsg_type == IP_RECVERR;
                    let is_v6 = c.cmsg_level == libc::IPPROTO_IPV6 && c.cmsg_type == IPV6_RECVERR;
                    let offender = if is_v6 {
                        size_of::<libc::sockaddr_in6>()
                    } else {
                        size_of::<libc::sockaddr_in>()
                    };
                    let needed = (size_of::<SockExtendedErr>() + offender) as u32;
                    if (is_v4 || is_v6) && (c.cmsg_len as usize) < libc::CMSG_LEN(needed) as usize {
                        return None;
                    }
                    if is_v4 || is_v6 {
                        let ee_ptr = libc::CMSG_DATA(cmsg) as *const SockExtendedErr;
                        let ee = std::ptr::read_unaligned(ee_ptr);
                        if ee.ee_origin != SO_EE_ORIGIN_ICMP && ee.ee_origin != SO_EE_ORIGIN_ICMP6 {
                            return None;
                        }
                        let off = ee_ptr.add(1) as *const libc::sockaddr;
                        let family = std::ptr::read_unaligned(off).sa_family as libc::c_int;
                        let from = if family == libc::AF_INET {
                            let sin = std::ptr::read_unaligned(off as *const libc::sockaddr_in);
                            IpAddr::V4(Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr)))
                        } else if family == libc::AF_INET6 {
                            let sin6 = std::ptr::read_unaligned(off as *const libc::sockaddr_in6);
                            IpAddr::V6(Ipv6Addr::from(sin6.sin6_addr.s6_addr))
                        } else {
                            return None;
                        };
                        let exceeded = if ee.ee_origin == SO_EE_ORIGIN_ICMP6 { 3 } else { 11 };
                        let kind = if ee.ee_type == exceeded {
                            ReplyKind::TimeExceeded
                        } else {
                            ReplyKind::Unreachable(ee.ee_code)
                        };
                        return Some((from, kind));
                    }
                    cmsg = libc::CMSG_NXTHDR(&msg, cmsg);
                }
            }
            None
        }
    }
}

#[cfg(windows)]
mod imp {
    use std::io;
    use std::net::{IpAddr, Ipv4Addr};
    use std::time::Duration;

    use tokio_util::sync::CancellationToken;
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        ICMP_ECHO_REPLY, IP_OPTION_INFORMATION, IP_SUCCESS, IP_TTL_EXPIRED_TRANSIT, IcmpCloseHandle, IcmpCreateFile,
        IcmpSendEcho,
    };

    use super::{Probe, Reply, ReplyKind, payload};

    const INVALID: isize = -1;

    pub fn available(ip: IpAddr) -> bool {
        ip.is_ipv4()
    }

    pub fn probe(p: &Probe, _cancel: &CancellationToken) -> io::Result<Option<Reply>> {
        let IpAddr::V4(v4) = p.ip else {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "ICMPv6 is not supported on Windows",
            ));
        };
        let data = payload(p.size);
        let mut reply = vec![0u8; std::mem::size_of::<ICMP_ECHO_REPLY>() + data.len() + 8 + 64];
        // SAFETY: Win32 handle lifecycle with buffers sized per the API docs.
        unsafe {
            let handle = IcmpCreateFile();
            if handle as isize == INVALID || handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            let opts = IP_OPTION_INFORMATION {
                Ttl: p.ttl.unwrap_or(128).min(255) as u8,
                Tos: 0,
                Flags: 0,
                OptionsSize: 0,
                OptionsData: std::ptr::null_mut(),
            };
            let start = std::time::Instant::now();
            let count = IcmpSendEcho(
                handle,
                u32::from_ne_bytes(v4.octets()),
                data.as_ptr().cast(),
                data.len() as u16,
                &opts,
                reply.as_mut_ptr().cast(),
                reply.len() as u32,
                p.timeout.as_millis().clamp(1, u32::MAX as u128) as u32,
            );
            let elapsed = start.elapsed();
            IcmpCloseHandle(handle);
            if count == 0 {
                return Ok(None);
            }
            let r = std::ptr::read_unaligned(reply.as_ptr() as *const ICMP_ECHO_REPLY);
            let from = IpAddr::V4(Ipv4Addr::from(r.Address.to_ne_bytes()));
            let kind = match r.Status {
                IP_SUCCESS => ReplyKind::Echo,
                IP_TTL_EXPIRED_TRANSIT => ReplyKind::TimeExceeded,
                11002..=11005 => ReplyKind::Unreachable((r.Status - 11002) as u8),
                _ => return Ok(None),
            };
            let rtt = if r.RoundTripTime > 0 {
                Duration::from_millis(u64::from(r.RoundTripTime))
            } else {
                elapsed
            };
            Ok(Some(Reply {
                from,
                rtt,
                kind,
                ttl: Some(r.Options.Ttl),
                bytes: usize::from(r.DataSize),
            }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe() -> Probe {
        Probe {
            ip: IpAddr::from([10, 0, 0, 1]),
            ttl: None,
            size: 16,
            timeout: Duration::from_secs(1),
            ident: 0x1234,
            seq: 7,
        }
    }

    #[test]
    fn echo_has_valid_checksum() {
        let pkt = build_echo(false, 0x1234, 7, 16);
        assert_eq!(pkt[0], 8);
        assert_eq!(checksum(&pkt), 0);
        assert_eq!(&pkt[8..12], MAGIC);
    }

    #[test]
    fn parses_reply_without_ip_header() {
        let mut pkt = build_echo(false, 0x1234, 7, 16);
        pkt[0] = 0;
        assert_eq!(parse_reply(&pkt, &probe(), true), Some((ReplyKind::Echo, None)));
        let mut other = pkt.clone();
        other[7] = 8;
        assert_eq!(parse_reply(&other, &probe(), true), None);
    }

    #[test]
    fn parses_reply_with_ip_header_and_time_exceeded() {
        let mut echo = build_echo(false, 0x1234, 7, 16);
        echo[0] = 0;
        let mut ip = vec![0x45, 0, 0, 0, 0, 0, 0, 0, 57, 1, 0, 0, 10, 0, 0, 1, 10, 0, 0, 2];
        let mut with_header = ip.clone();
        with_header.extend_from_slice(&echo);
        assert_eq!(
            parse_reply(&with_header, &probe(), true),
            Some((ReplyKind::Echo, Some(57)))
        );

        // Time exceeded: outer IP + ICMP(11) + inner IP + original echo request.
        let request = build_echo(false, 0x1234, 7, 16);
        let mut icmp = vec![11, 0, 0, 0, 0, 0, 0, 0];
        icmp.extend_from_slice(&ip);
        icmp.extend_from_slice(&request[..8]);
        ip.extend_from_slice(&icmp);
        assert_eq!(
            parse_reply(&ip, &probe(), true),
            Some((ReplyKind::TimeExceeded, Some(57)))
        );
    }
}
