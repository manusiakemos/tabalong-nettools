use std::net::SocketAddr;
use std::time::{Duration, Instant};

use futures::StreamExt;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::services::{is_http_like, parse_ports, service_name};
use crate::util::{self, TcpOutcome, ms};
use crate::{Ctx, Error, Result};

/// Above this many ports only open ports are streamed, to keep the UI light.
pub const STREAM_ALL_LIMIT: usize = 1024;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PortScanParams {
    pub host: String,
    pub ports: String,
    pub timeout_ms: u64,
    pub concurrency: usize,
    pub grab_banner: bool,
}

impl Default for PortScanParams {
    fn default() -> Self {
        Self {
            host: String::new(),
            ports: "common".into(),
            timeout_ms: 1500,
            concurrency: 100,
            grab_banner: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PortState {
    Open,
    Closed,
    Filtered,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortResult {
    pub port: u16,
    pub state: PortState,
    pub service: Option<&'static str>,
    pub banner: Option<String>,
    pub rtt_ms: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PortScanSummary {
    pub ip: String,
    pub scanned: usize,
    pub open: usize,
    pub closed: usize,
    pub filtered: usize,
    pub open_ports: Vec<u16>,
    pub elapsed_ms: f64,
}

/// Keeps the first printable line(s) of a banner, at most 200 characters.
pub fn clean_banner(raw: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(raw);
    let mut out = String::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()).take(2) {
        if !out.is_empty() {
            out.push_str(" | ");
        }
        out.extend(line.chars().filter(|c| !c.is_control()));
    }
    let out: String = out.chars().take(200).collect();
    (!out.is_empty()).then_some(out)
}

async fn grab_banner(mut stream: TcpStream, port: u16) -> Option<String> {
    let mut buf = vec![0u8; 512];
    let first = tokio::time::timeout(Duration::from_millis(800), stream.read(&mut buf)).await;
    if let Ok(Ok(n)) = first
        && n > 0
    {
        return clean_banner(&buf[..n]);
    }
    let tls = matches!(port, 443 | 4443 | 8443 | 9443);
    if is_http_like(port) && !tls {
        stream
            .write_all(b"HEAD / HTTP/1.0\r\nUser-Agent: TabalongNetTools\r\n\r\n")
            .await
            .ok()?;
        if let Ok(Ok(n)) = tokio::time::timeout(Duration::from_millis(1200), stream.read(&mut buf)).await
            && n > 0
        {
            let raw = String::from_utf8_lossy(&buf[..n]).to_string();
            let status = raw.lines().next().unwrap_or_default().to_string();
            let server = raw
                .lines()
                .find(|l| l.to_ascii_lowercase().starts_with("server:"))
                .map(|l| l[7..].trim().to_string());
            let joined = match server {
                Some(s) => format!("{status} | Server: {s}"),
                None => status,
            };
            return clean_banner(joined.as_bytes());
        }
    }
    None
}

pub async fn run(p: PortScanParams, ctx: &Ctx) -> Result<PortScanSummary> {
    let ip = util::resolve_host(&p.host, &ctx.cancel).await?;
    let ports = parse_ports(&p.ports).map_err(Error::InvalidParams)?;
    let total = ports.len();
    let timeout = Duration::from_millis(p.timeout_ms.clamp(100, 10_000));
    let concurrency = p.concurrency.clamp(1, 1000);
    let stream_all = total <= STREAM_ALL_LIMIT;
    if !stream_all {
        ctx.log(format!("{total} ports: only open ports are listed"));
    }
    let started = Instant::now();
    let mut summary = PortScanSummary {
        ip: ip.to_string(),
        ..Default::default()
    };
    let cancel = ctx.cancel.clone();
    let grab = p.grab_banner;
    let exhausted = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut results = futures::stream::iter(ports)
        .map(|port| {
            let cancel = cancel.clone();
            let exhausted = exhausted.clone();
            async move {
                let addr = SocketAddr::new(ip, port);
                let outcome = util::tcp_probe(addr, timeout, &cancel).await;
                let (state, rtt, banner) = match outcome {
                    TcpOutcome::Open(rtt, stream) => {
                        let banner = if grab { grab_banner(stream, port).await } else { None };
                        (PortState::Open, Some(ms(rtt)), banner)
                    }
                    TcpOutcome::Refused(rtt) => (PortState::Closed, Some(ms(rtt)), None),
                    TcpOutcome::Failed(e) if util::is_fd_exhausted(&e) => {
                        exhausted.store(true, std::sync::atomic::Ordering::Relaxed);
                        (PortState::Filtered, None, None)
                    }
                    TcpOutcome::Timeout | TcpOutcome::Failed(_) => (PortState::Filtered, None, None),
                    TcpOutcome::Cancelled => return None,
                };
                Some(PortResult {
                    port,
                    state,
                    service: service_name(port),
                    banner,
                    rtt_ms: rtt,
                })
            }
        })
        .buffer_unordered(concurrency);

    let mut done = 0usize;
    let mut last_progress = Instant::now();
    loop {
        let next = tokio::select! {
            r = results.next() => r,
            _ = ctx.cancel.cancelled() => None,
        };
        let Some(result) = next else { break };
        let Some(result) = result else { continue };
        done += 1;
        match result.state {
            PortState::Open => {
                summary.open += 1;
                summary.open_ports.push(result.port);
            }
            PortState::Closed => summary.closed += 1,
            PortState::Filtered => summary.filtered += 1,
        }
        if stream_all || result.state == PortState::Open {
            ctx.item(&result);
        }
        if last_progress.elapsed() >= Duration::from_millis(100) || done == total {
            last_progress = Instant::now();
            let elapsed = started.elapsed().as_millis() as u64;
            let eta = (done > 0).then(|| elapsed * (total - done) as u64 / done as u64);
            ctx.progress(done as u64, total as u64, eta);
        }
    }
    if exhausted.load(std::sync::atomic::Ordering::Relaxed) {
        ctx.log("the system ran out of sockets; some ports may be wrongly shown as filtered, lower the concurrency");
    }
    summary.scanned = done;
    summary.open_ports.sort_unstable();
    summary.elapsed_ms = ms(started.elapsed());
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    use crate::{CancellationToken, TaskEvent};

    #[test]
    fn banner_cleanup() {
        assert_eq!(
            clean_banner(b"SSH-2.0-OpenSSH_9.6\r\n").as_deref(),
            Some("SSH-2.0-OpenSSH_9.6")
        );
        assert_eq!(clean_banner(b"\r\n\x00"), None);
    }

    #[tokio::test]
    async fn scans_open_and_closed_ports_with_banner() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let open = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = listener.accept().await {
                let _ = s.write_all(b"220 hello\r\n").await;
            }
        });
        // A port that was bound and released is almost certainly closed.
        let closed = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = events.clone();
        let ctx = Ctx::new(CancellationToken::new(), move |e| sink.lock().unwrap().push(e));
        let p = PortScanParams {
            host: "127.0.0.1".into(),
            ports: format!("{open},{closed}"),
            timeout_ms: 500,
            concurrency: 4,
            grab_banner: true,
        };
        let s = run(p, &ctx).await.unwrap();
        assert_eq!(s.scanned, 2);
        assert_eq!(s.open_ports, vec![open]);
        let events = events.lock().unwrap();
        let banner = events.iter().find_map(|e| match e {
            TaskEvent::Item { data } if data["port"] == open => data["banner"].as_str().map(String::from),
            _ => None,
        });
        assert_eq!(banner.as_deref(), Some("220 hello"));
    }
}
