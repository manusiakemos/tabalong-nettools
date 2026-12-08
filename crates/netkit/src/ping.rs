use std::net::SocketAddr;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::icmp::{self, Probe, ReplyKind};
use crate::util::{self, TcpOutcome, ms, round2};
use crate::{Ctx, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PingMode {
    #[default]
    Auto,
    Icmp,
    Tcp,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PingParams {
    pub host: String,
    /// 0 = until stopped.
    pub count: u32,
    pub interval_ms: u64,
    pub size: usize,
    pub timeout_ms: u64,
    pub mode: PingMode,
    pub tcp_port: u16,
}

impl Default for PingParams {
    fn default() -> Self {
        Self {
            host: String::new(),
            count: 4,
            interval_ms: 1000,
            size: 56,
            timeout_ms: 2000,
            mode: PingMode::Auto,
            tcp_port: 443,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PingItem {
    pub seq: u32,
    pub ip: String,
    pub method: &'static str,
    pub ok: bool,
    pub rtt_ms: Option<f64>,
    pub ttl: Option<u8>,
    pub bytes: Option<usize>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PingSummary {
    pub ip: String,
    pub method: String,
    pub sent: u32,
    pub received: u32,
    pub loss_pct: f64,
    pub min_ms: Option<f64>,
    pub avg_ms: Option<f64>,
    pub max_ms: Option<f64>,
    pub jitter_ms: Option<f64>,
}

/// Min, average, max and jitter (mean absolute difference of consecutive RTTs).
pub fn stats(rtts: &[f64]) -> (Option<f64>, Option<f64>, Option<f64>, Option<f64>) {
    if rtts.is_empty() {
        return (None, None, None, None);
    }
    let min = rtts.iter().copied().fold(f64::INFINITY, f64::min);
    let max = rtts.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let avg = rtts.iter().sum::<f64>() / rtts.len() as f64;
    let jitter = if rtts.len() > 1 {
        let diffs: f64 = rtts.windows(2).map(|w| (w[1] - w[0]).abs()).sum();
        Some(round2(diffs / (rtts.len() - 1) as f64))
    } else {
        Some(0.0)
    };
    (Some(round2(min)), Some(round2(avg)), Some(round2(max)), jitter)
}

pub async fn run(p: PingParams, ctx: &Ctx) -> Result<PingSummary> {
    let ip = util::resolve_host(&p.host, &ctx.cancel).await?;
    let timeout = Duration::from_millis(p.timeout_ms.clamp(100, 30_000));
    let interval = Duration::from_millis(p.interval_ms.clamp(100, 60_000));
    let size = p.size.clamp(8, 1472);
    let mut use_icmp = match p.mode {
        PingMode::Icmp => true,
        PingMode::Tcp => false,
        PingMode::Auto => icmp::available(ip),
    };
    if p.mode == PingMode::Auto && !use_icmp {
        ctx.log(format!("ICMP not allowed here, using TCP ping on port {}", p.tcp_port));
    }
    let ident = icmp::next_ident();
    let mut summary = PingSummary {
        ip: ip.to_string(),
        ..Default::default()
    };
    let mut rtts = Vec::new();
    let mut seq: u32 = 0;
    while p.count == 0 || seq < p.count {
        if ctx.is_cancelled() {
            break;
        }
        let started = Instant::now();
        let mut item = PingItem {
            seq,
            ip: ip.to_string(),
            method: if use_icmp { "icmp" } else { "tcp" },
            ok: false,
            rtt_ms: None,
            ttl: None,
            bytes: None,
            note: None,
        };
        if use_icmp {
            let probe = Probe {
                ip,
                ttl: None,
                size,
                timeout,
                ident,
                seq: seq as u16,
            };
            match icmp::probe_async(probe, &ctx.cancel).await {
                Ok(Some(r)) => match r.kind {
                    ReplyKind::Echo => {
                        item.ok = true;
                        item.rtt_ms = Some(ms(r.rtt));
                        item.ttl = r.ttl;
                        item.bytes = Some(r.bytes);
                    }
                    ReplyKind::TimeExceeded => item.note = Some(format!("TTL exceeded at {}", r.from)),
                    ReplyKind::Unreachable(code) => {
                        item.note = Some(format!("destination unreachable (code {code}) from {}", r.from))
                    }
                },
                Ok(None) if ctx.is_cancelled() => break,
                Ok(None) => item.note = Some("timeout".into()),
                Err(e) if p.mode == PingMode::Auto && seq == 0 => {
                    ctx.log(format!(
                        "ICMP failed ({e}), switching to TCP ping on port {}",
                        p.tcp_port
                    ));
                    use_icmp = false;
                    continue;
                }
                Err(e) => item.note = Some(e.to_string()),
            }
        } else {
            match util::tcp_probe(SocketAddr::new(ip, p.tcp_port), timeout, &ctx.cancel).await {
                TcpOutcome::Open(rtt, _) => {
                    item.ok = true;
                    item.rtt_ms = Some(ms(rtt));
                }
                TcpOutcome::Refused(rtt) => {
                    item.ok = true;
                    item.rtt_ms = Some(ms(rtt));
                    item.note = Some("port closed (RST), host is up".into());
                }
                TcpOutcome::Timeout => item.note = Some("timeout".into()),
                TcpOutcome::Cancelled => break,
                TcpOutcome::Failed(e) => item.note = Some(e.to_string()),
            }
        }
        summary.sent += 1;
        if let (true, Some(rtt)) = (item.ok, item.rtt_ms) {
            summary.received += 1;
            rtts.push(rtt);
        }
        ctx.item(&item);
        seq += 1;
        if p.count != 0 && seq >= p.count {
            break;
        }
        let wait = interval.saturating_sub(started.elapsed());
        if util::sleep_or_cancel(wait, &ctx.cancel).await {
            break;
        }
    }
    summary.method = if use_icmp { "icmp" } else { "tcp" }.into();
    summary.loss_pct = if summary.sent == 0 {
        0.0
    } else {
        round2(100.0 * f64::from(summary.sent - summary.received) / f64::from(summary.sent))
    };
    (summary.min_ms, summary.avg_ms, summary.max_ms, summary.jitter_ms) = stats(&rtts);
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    use crate::{CancellationToken, TaskEvent};

    #[test]
    fn stats_computes_jitter() {
        let (min, avg, max, jitter) = stats(&[10.0, 20.0, 15.0]);
        assert_eq!(min, Some(10.0));
        assert_eq!(avg, Some(15.0));
        assert_eq!(max, Some(20.0));
        assert_eq!(jitter, Some(7.5));
        assert_eq!(stats(&[]), (None, None, None, None));
    }

    #[tokio::test]
    async fn tcp_ping_localhost_listener() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let _ = listener.accept().await;
            }
        });
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = events.clone();
        let ctx = Ctx::new(CancellationToken::new(), move |e| sink.lock().unwrap().push(e));
        let p = PingParams {
            host: "127.0.0.1".into(),
            count: 2,
            interval_ms: 100,
            mode: PingMode::Tcp,
            tcp_port: port,
            ..Default::default()
        };
        let s = run(p, &ctx).await.unwrap();
        assert_eq!(s.sent, 2);
        assert_eq!(s.received, 2);
        assert_eq!(s.loss_pct, 0.0);
        let items = events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| matches!(e, TaskEvent::Item { .. }))
            .count();
        assert_eq!(items, 2);
    }

    #[tokio::test]
    async fn cancel_stops_continuous_ping_quickly() {
        let cancel = CancellationToken::new();
        let ctx = Ctx::new(cancel.clone(), |_| {});
        let p = PingParams {
            host: "127.0.0.1".into(),
            count: 0,
            mode: PingMode::Tcp,
            tcp_port: 9,
            ..Default::default()
        };
        let c = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            c.cancel();
        });
        let start = Instant::now();
        let _ = run(p, &ctx).await.unwrap();
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}
