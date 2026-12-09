use std::net::IpAddr;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::icmp::{self, Probe, ReplyKind};
use crate::util::{self, ms};
use crate::{Ctx, Error, Result};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TracerouteParams {
    pub host: String,
    pub max_hops: u32,
    pub timeout_ms: u64,
    pub probes: u32,
    pub resolve_names: bool,
}

impl Default for TracerouteParams {
    fn default() -> Self {
        Self {
            host: String::new(),
            max_hops: 30,
            timeout_ms: 2000,
            probes: 3,
            resolve_names: true,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hop {
    pub ttl: u32,
    pub ip: Option<String>,
    pub hostname: Option<String>,
    pub rtts_ms: Vec<Option<f64>>,
    pub reached: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TracerouteSummary {
    pub ip: String,
    pub hops: u32,
    pub reached: bool,
}

pub async fn run(p: TracerouteParams, ctx: &Ctx) -> Result<TracerouteSummary> {
    let ip = util::resolve_host(&p.host, &ctx.cancel).await?;
    if !icmp::available(ip) {
        return Err(Error::Other(
            "ICMP sockets are not available on this device, so Trace Route cannot run".into(),
        ));
    }
    let max_hops = p.max_hops.clamp(1, 64);
    let probes = p.probes.clamp(1, 5);
    let timeout = Duration::from_millis(p.timeout_ms.clamp(200, 10_000));
    let ident = icmp::next_ident();
    let mut seq: u16 = 0;
    let mut hops = 0;
    let mut reached = false;

    for ttl in 1..=max_hops {
        if ctx.is_cancelled() {
            break;
        }
        let mut futures = Vec::new();
        for _ in 0..probes {
            seq = seq.wrapping_add(1);
            let probe = Probe {
                ip,
                ttl: Some(ttl),
                size: 32,
                timeout,
                ident,
                seq,
            };
            let cancel = ctx.cancel.clone();
            futures.push(async move { icmp::probe_async(probe, &cancel).await });
        }
        let results = futures::future::join_all(futures).await;
        if ctx.is_cancelled() {
            break;
        }
        let mut hop_ip: Option<IpAddr> = None;
        let mut rtts = Vec::new();
        let mut hop_reached = false;
        for r in results {
            match r {
                Ok(Some(reply)) => {
                    hop_ip.get_or_insert(reply.from);
                    rtts.push(Some(ms(reply.rtt)));
                    if reply.kind == ReplyKind::Echo
                        || (matches!(reply.kind, ReplyKind::Unreachable(_)) && reply.from == ip)
                    {
                        hop_reached = true;
                    }
                }
                Ok(None) => rtts.push(None),
                Err(e) => return Err(Error::Io(e)),
            }
        }
        let hostname = match (hop_ip, p.resolve_names) {
            (Some(h), true) => util::reverse_name(h, Duration::from_millis(1500), &ctx.cancel).await,
            _ => None,
        };
        hops = ttl;
        ctx.item(&Hop {
            ttl,
            ip: hop_ip.map(|i| i.to_string()),
            hostname,
            rtts_ms: rtts,
            reached: hop_reached,
        });
        if hop_reached {
            reached = true;
            break;
        }
    }
    Ok(TracerouteSummary {
        ip: ip.to_string(),
        hops,
        reached,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    use crate::{CancellationToken, TaskEvent};

    fn ctx() -> (Ctx, Arc<Mutex<Vec<TaskEvent>>>) {
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = events.clone();
        (
            Ctx::new(CancellationToken::new(), move |e| sink.lock().unwrap().push(e)),
            events,
        )
    }

    #[test]
    fn params_default_and_camel_case() {
        let p: TracerouteParams = serde_json::from_str(r#"{"host":"example.com"}"#).unwrap();
        assert_eq!(
            (p.max_hops, p.timeout_ms, p.probes, p.resolve_names),
            (30, 2000, 3, true)
        );
        let p: TracerouteParams =
            serde_json::from_str(r#"{"host":"a","maxHops":5,"timeoutMs":300,"probes":1,"resolveNames":false}"#)
                .unwrap();
        assert_eq!(
            (p.max_hops, p.timeout_ms, p.probes, p.resolve_names),
            (5, 300, 1, false)
        );
    }

    #[test]
    fn hop_serializes_camel_case_with_missing_replies() {
        let hop = Hop {
            ttl: 2,
            ip: None,
            hostname: None,
            rtts_ms: vec![None, Some(1.5)],
            reached: false,
        };
        let v = serde_json::to_value(hop).unwrap();
        assert_eq!(v["rttsMs"], serde_json::json!([null, 1.5]));
        assert!(v["ip"].is_null());
    }

    #[tokio::test]
    async fn empty_host_is_rejected() {
        let (ctx, _) = ctx();
        let r = run(TracerouteParams::default(), &ctx).await;
        assert!(matches!(r, Err(Error::InvalidParams(_))));
    }

    /// Loopback is one hop away. Skipped where ICMP sockets are not allowed.
    #[tokio::test]
    async fn loopback_is_reached_in_one_hop() {
        let lo = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);
        if !icmp::available(lo) {
            eprintln!("ICMP not available here, skipping");
            return;
        }
        let (ctx, events) = ctx();
        let p = TracerouteParams {
            host: "127.0.0.1".into(),
            max_hops: 5,
            timeout_ms: 1000,
            probes: 2,
            resolve_names: false,
        };
        let s = run(p, &ctx).await.unwrap();
        assert!(s.reached);
        assert_eq!(s.hops, 1);
        let items = events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| matches!(e, TaskEvent::Item { .. }))
            .count();
        assert_eq!(items, 1);
    }

    #[tokio::test]
    async fn cancelled_before_start_emits_nothing() {
        let (ctx, events) = ctx();
        ctx.cancel.cancel();
        let p = TracerouteParams {
            host: "127.0.0.1".into(),
            ..Default::default()
        };
        // Either the ICMP check fails (no sockets) or the loop exits at once.
        if let Ok(s) = run(p, &ctx).await {
            assert_eq!(s.hops, 0);
            assert!(!s.reached);
        }
        assert!(
            !events
                .lock()
                .unwrap()
                .iter()
                .any(|e| matches!(e, TaskEvent::Item { .. }))
        );
    }
}
