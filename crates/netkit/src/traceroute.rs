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
