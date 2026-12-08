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

/// Resolves a host name to one address, preferring IPv4.
pub async fn resolve_host(host: &str) -> Result<IpAddr> {
    let host = clean_host(host);
    if host.is_empty() {
        return Err(Error::InvalidParams("host is empty".into()));
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Ok(ip);
    }
    let lookup = tokio::time::timeout(Duration::from_secs(8), tokio::net::lookup_host((host.as_str(), 0)))
        .await
        .map_err(|_| Error::Resolve(format!("{host} (timeout)")))?
        .map_err(|e| Error::Resolve(format!("{host}: {e}")))?;
    let addrs: Vec<SocketAddr> = lookup.collect();
    addrs
        .iter()
        .find(|a| a.is_ipv4())
        .or_else(|| addrs.first())
        .map(|a| a.ip())
        .ok_or_else(|| Error::Resolve(host.clone()))
}

/// Reverse DNS through the system resolver. Returns `None` when there is no
/// name or the lookup takes longer than `timeout`.
pub async fn reverse_name(ip: IpAddr, timeout: Duration) -> Option<String> {
    let task = tokio::task::spawn_blocking(move || dns_lookup::lookup_addr(&ip).ok());
    match tokio::time::timeout(timeout, task).await {
        Ok(Ok(Some(name))) if name != ip.to_string() => Some(name.trim_end_matches('.').to_string()),
        _ => None,
    }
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
        assert_eq!(resolve_host("127.0.0.1").await.unwrap(), IpAddr::from([127, 0, 0, 1]));
        assert!(resolve_host("").await.is_err());
    }
}
