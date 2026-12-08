use std::net::IpAddr;
use std::str::FromStr;
use std::time::{Duration, Instant};

use hickory_resolver::config::{NameServerConfig, ResolverConfig};
use hickory_resolver::net::runtime::TokioRuntimeProvider;
use hickory_resolver::proto::rr::{Name, RecordType};
use hickory_resolver::{Resolver, TokioResolver};
use serde::{Deserialize, Serialize};

use crate::util::{clean_host, ms};
use crate::{Ctx, Error, Result};

pub const SUPPORTED_TYPES: &[&str] = &["A", "AAAA", "CNAME", "MX", "NS", "TXT", "SOA", "PTR"];

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DnsParams {
    pub name: String,
    pub record_types: Vec<String>,
    /// `system`, `cloudflare`, `google`, or a resolver IP address.
    pub resolver: String,
    pub timeout_ms: u64,
}

impl Default for DnsParams {
    fn default() -> Self {
        Self {
            name: String::new(),
            record_types: vec!["A".into(), "AAAA".into()],
            resolver: "system".into(),
            timeout_ms: 5000,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsRecord {
    pub record_type: String,
    pub name: String,
    pub ttl: u32,
    pub value: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsSummary {
    pub resolver: String,
    pub count: usize,
    pub elapsed_ms: f64,
}

fn servers_for(resolver: &str) -> Result<Option<Vec<IpAddr>>> {
    let ips: Vec<IpAddr> = match resolver.trim().to_ascii_lowercase().as_str() {
        "" | "system" => return Ok(None),
        "cloudflare" => vec![IpAddr::from([1, 1, 1, 1]), IpAddr::from([1, 0, 0, 1])],
        "google" => vec![IpAddr::from([8, 8, 8, 8]), IpAddr::from([8, 8, 4, 4])],
        other => vec![
            IpAddr::from_str(other)
                .map_err(|_| Error::InvalidParams(format!("resolver must be an IP address: {other}")))?,
        ],
    };
    Ok(Some(ips))
}

fn build_resolver(resolver: &str, timeout: Duration, ctx: &Ctx) -> Result<(TokioResolver, String)> {
    let servers = servers_for(resolver)?;
    let (mut builder, label) = match servers {
        None => match TokioResolver::builder_tokio() {
            Ok(b) => (b, "system".to_string()),
            Err(e) => {
                ctx.log(format!("system resolver unavailable ({e}), using 1.1.1.1"));
                let config =
                    ResolverConfig::from_name_servers(vec![NameServerConfig::udp_and_tcp(IpAddr::from([1, 1, 1, 1]))]);
                (
                    Resolver::builder_with_config(config, TokioRuntimeProvider::default()),
                    "1.1.1.1".to_string(),
                )
            }
        },
        Some(ips) => {
            let label = ips.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ");
            let config =
                ResolverConfig::from_name_servers(ips.into_iter().map(NameServerConfig::udp_and_tcp).collect());
            (
                Resolver::builder_with_config(config, TokioRuntimeProvider::default()),
                label,
            )
        }
    };
    builder.options_mut().timeout = timeout;
    builder.options_mut().attempts = 1;
    let resolver = builder.build().map_err(|e| Error::Other(e.to_string()))?;
    Ok((resolver, label))
}

/// Turns user input into the query name. PTR on an IP becomes `in-addr.arpa`.
pub fn query_name(input: &str, record_type: RecordType) -> Result<Name> {
    let host = clean_host(input);
    if let Ok(ip) = host.parse::<IpAddr>()
        && record_type == RecordType::PTR
    {
        return Ok(Name::from(ip));
    }
    let mut name = Name::from_str(&host).map_err(|e| Error::InvalidParams(format!("{host}: {e}")))?;
    name.set_fqdn(true);
    Ok(name)
}

pub async fn run(p: DnsParams, ctx: &Ctx) -> Result<DnsSummary> {
    if clean_host(&p.name).is_empty() {
        return Err(Error::InvalidParams("name is empty".into()));
    }
    let mut types = Vec::new();
    for t in &p.record_types {
        let upper = t.trim().to_ascii_uppercase();
        if !SUPPORTED_TYPES.contains(&upper.as_str()) {
            return Err(Error::InvalidParams(format!("unsupported record type {t}")));
        }
        types.push(RecordType::from_str(&upper).map_err(|e| Error::InvalidParams(e.to_string()))?);
    }
    if types.is_empty() {
        types.push(RecordType::A);
    }
    let timeout = Duration::from_millis(p.timeout_ms.clamp(500, 30_000));
    let (resolver, label) = build_resolver(&p.resolver, timeout, ctx)?;
    let started = Instant::now();
    let mut count = 0;
    let mut failures = Vec::new();
    for rt in types {
        if ctx.is_cancelled() {
            break;
        }
        let name = query_name(&p.name, rt)?;
        let lookup = tokio::select! {
            r = resolver.lookup(name, rt) => r,
            _ = ctx.cancel.cancelled() => break,
        };
        match lookup {
            Ok(answer) => {
                for record in answer.answers() {
                    count += 1;
                    ctx.item(&DnsRecord {
                        record_type: record.record_type().to_string(),
                        name: record.name.to_string(),
                        ttl: record.ttl,
                        value: record.data.to_string(),
                    });
                }
            }
            Err(e) if e.is_no_records_found() => ctx.log(format!("no {rt} records")),
            Err(e) => {
                ctx.log(format!("{rt}: {e}"));
                failures.push(e.to_string());
            }
        }
    }
    if count == 0 && !failures.is_empty() && !ctx.is_cancelled() {
        return Err(Error::Other(failures.join("; ")));
    }
    Ok(DnsSummary {
        resolver: label,
        count,
        elapsed_ms: ms(started.elapsed()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ptr_name_from_ip() {
        let n = query_name("8.8.4.4", RecordType::PTR).unwrap();
        assert_eq!(n.to_string(), "4.4.8.8.in-addr.arpa.");
        let n = query_name("https://example.com/x", RecordType::A).unwrap();
        assert_eq!(n.to_string(), "example.com.");
    }

    #[test]
    fn resolver_choices() {
        assert!(servers_for("system").unwrap().is_none());
        assert_eq!(servers_for("google").unwrap().unwrap().len(), 2);
        assert_eq!(
            servers_for("9.9.9.9").unwrap().unwrap(),
            vec![IpAddr::from([9, 9, 9, 9])]
        );
        assert!(servers_for("not-an-ip").is_err());
    }
}
