use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use tokio_util::sync::CancellationToken;

use crate::{Error, Result};

/// Strips a URL scheme, credentials, path and brackets so users can paste
/// `https://example.com/path` and still get `example.com`.
pub fn clean_host(input: &str) -> String {
    let mut s = input.trim();
    if let Some(idx) = s.find("://") {
        s = &s[idx + 3..];
    }
    if let Some(idx) = s.find(['/', '?', '#']) {
        s = &s[..idx];
    }
    if let Some(idx) = s.rfind('@') {
        s = &s[idx + 1..];
    }
    if let Some(rest) = s.strip_prefix('[')
        && let Some(end) = rest.find(']')
    {
        return rest[..end].to_string();
    }
    // host:port (but not a bare IPv6 address)
    if s.matches(':').count() == 1
        && let Some((host, port)) = s.split_once(':')
        && port.chars().all(|c| c.is_ascii_digit())
    {
        s = host;
    }
    s.trim_end_matches('.').to_string()
}

/// Resolves a host name to all its addresses, without duplicates.
pub async fn resolve_all(host: &str, cancel: &CancellationToken) -> Result<Vec<IpAddr>> {
    let host = clean_host(host);
    if host.is_empty() {
        return Err(Error::InvalidParams("host is empty".into()));
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Ok(vec![ip]);
    }
    let lookup = tokio::select! {
        r = tokio::time::timeout(Duration::from_secs(8), tokio::net::lookup_host((host.as_str(), 0))) => r
            .map_err(|_| Error::Resolve(format!("{host} (timeout)")))?
            .map_err(|e| Error::Resolve(format!("{host}: {e}")))?,
        _ = cancel.cancelled() => return Err(Error::Cancelled),
    };
    let mut ips: Vec<IpAddr> = Vec::new();
    for addr in lookup {
        if !ips.contains(&addr.ip()) {
            ips.push(addr.ip());
        }
    }
    if ips.is_empty() {
        return Err(Error::Resolve(host));
    }
    Ok(ips)
}

/// Resolves a host name to one address, preferring IPv4.
pub async fn resolve_host(host: &str, cancel: &CancellationToken) -> Result<IpAddr> {
    let ips = resolve_all(host, cancel).await?;
    ips.iter()
        .find(|ip| ip.is_ipv4())
        .or_else(|| ips.first())
        .copied()
        .ok_or_else(|| Error::Resolve(clean_host(host)))
}

/// Reverse DNS through the system resolver. Returns `None` when there is no
/// name or the lookup takes longer than `timeout`.
pub async fn reverse_name(ip: IpAddr, timeout: Duration, cancel: &CancellationToken) -> Option<String> {
    let task = tokio::task::spawn_blocking(move || dns_lookup::lookup_addr(&ip).ok());
    let result = tokio::select! {
        r = tokio::time::timeout(timeout, task) => r,
        _ = cancel.cancelled() => return None,
    };
    match result {
        Ok(Ok(Some(name))) if name != ip.to_string() => Some(name.trim_end_matches('.').to_string()),
        _ => None,
    }
}

/// Raises the soft open-file limit (GUI apps on macOS start at 256) so scans
/// with high concurrency do not fail with "too many open files".
pub fn raise_fd_limit() {
    #[cfg(unix)]
    // SAFETY: plain getrlimit/setrlimit calls on a stack struct.
    unsafe {
        let mut lim: libc::rlimit = std::mem::zeroed();
        if libc::getrlimit(libc::RLIMIT_NOFILE, &mut lim) == 0 {
            let want: libc::rlim_t = 4096;
            let target = if lim.rlim_max == libc::RLIM_INFINITY {
                want
            } else {
                want.min(lim.rlim_max)
            };
            if lim.rlim_cur < target {
                lim.rlim_cur = target;
                libc::setrlimit(libc::RLIMIT_NOFILE, &lim);
            }
        }
    }
}

/// True for "too many open files" (EMFILE / WSAEMFILE).
pub fn is_fd_exhausted(e: &std::io::Error) -> bool {
    matches!(e.raw_os_error(), Some(24) | Some(10024))
}

/// Android 17+ blocks LAN traffic until the user grants ACCESS_LOCAL_NETWORK.
/// An mDNS-address datagram is the cheapest way to see whether it is blocked.
#[cfg(target_os = "android")]
pub fn local_network_blocked() -> bool {
    std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| s.send_to(&[0], "224.0.0.251:5353"))
        .is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied)
}

/// Sleeps for `dur` unless cancelled first. Returns `true` when cancelled.
pub async fn sleep_or_cancel(dur: Duration, cancel: &CancellationToken) -> bool {
    tokio::select! {
        _ = tokio::time::sleep(dur) => false,
        _ = cancel.cancelled() => true,
    }
}

/// Milliseconds with two decimals.
pub fn ms(d: Duration) -> f64 {
    (d.as_secs_f64() * 100_000.0).round() / 100.0
}

pub fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

pub enum TcpOutcome {
    /// Connected: the port is open.
    Open(Duration, tokio::net::TcpStream),
    /// The host answered with RST: alive, port closed.
    Refused(Duration),
    /// No answer before the timeout.
    Timeout,
    /// Cancelled by the user.
    Cancelled,
    /// Any other error (unreachable network, etc.).
    Failed(std::io::Error),
}

/// TCP connect with timeout and cancellation; measures the handshake time.
pub async fn tcp_probe(addr: SocketAddr, timeout: Duration, cancel: &CancellationToken) -> TcpOutcome {
    let start = std::time::Instant::now();
    tokio::select! {
        r = tokio::time::timeout(timeout, tokio::net::TcpStream::connect(addr)) => match r {
            Ok(Ok(stream)) => TcpOutcome::Open(start.elapsed(), stream),
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::ConnectionRefused => TcpOutcome::Refused(start.elapsed()),
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::TimedOut => TcpOutcome::Timeout,
            Ok(Err(e)) => TcpOutcome::Failed(e),
            Err(_) => TcpOutcome::Timeout,
        },
        _ = cancel.cancelled() => TcpOutcome::Cancelled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_host_strips_urls() {
        assert_eq!(clean_host("https://example.com/a?b"), "example.com");
        assert_eq!(clean_host("example.com:8080"), "example.com");
        assert_eq!(clean_host(" user@host.local "), "host.local");
        assert_eq!(clean_host("[2001:db8::1]:443"), "2001:db8::1");
        assert_eq!(clean_host("2001:db8::1"), "2001:db8::1");
        assert_eq!(clean_host("example.com."), "example.com");
    }

    #[test]
    fn ms_rounds() {
        assert_eq!(ms(Duration::from_micros(12_345)), 12.35);
    }

    #[tokio::test]
    async fn resolve_ip_literal() {
        let cancel = CancellationToken::new();
        assert_eq!(
            resolve_host("127.0.0.1", &cancel).await.unwrap(),
            IpAddr::from([127, 0, 0, 1])
        );
        assert!(resolve_host("", &cancel).await.is_err());
    }
}
