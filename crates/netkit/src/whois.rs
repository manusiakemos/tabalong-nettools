use std::net::IpAddr;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::util::clean_host;
use crate::{Ctx, Error, Result};

const IANA: &str = "whois.iana.org";
const MAX_HOPS: usize = 3;
const MAX_RESPONSE: usize = 256 * 1024;

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct WhoisParams {
    pub query: String,
    /// Optional fixed server; empty = start at IANA and follow referrals.
    pub server: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WhoisResponse {
    pub server: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WhoisSummary {
    pub registrar: Option<String>,
    pub created: Option<String>,
    pub updated: Option<String>,
    pub expires: Option<String>,
    pub name_servers: Vec<String>,
    pub servers: Vec<String>,
}

async fn query_server(server: &str, query: &str, ctx: &Ctx) -> Result<String> {
    let connect = TcpStream::connect((server, 43));
    let mut stream = tokio::select! {
        r = tokio::time::timeout(Duration::from_secs(10), connect) => r
            .map_err(|_| Error::Other(format!("{server}: connection timeout")))?
            .map_err(|e| Error::Other(format!("{server}: {e}")))?,
        _ = ctx.cancel.cancelled() => return Err(Error::Cancelled),
    };
    // whois.verisign-grs.com needs "=" to return a single exact match.
    let line = if server.eq_ignore_ascii_case("whois.verisign-grs.com") {
        format!("={query}\r\n")
    } else {
        format!("{query}\r\n")
    };
    stream.write_all(line.as_bytes()).await?;
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let read = tokio::select! {
            r = tokio::time::timeout(Duration::from_secs(15), stream.read(&mut buf)) => r
                .map_err(|_| Error::Other(format!("{server}: read timeout")))?,
            _ = ctx.cancel.cancelled() => return Err(Error::Cancelled),
        };
        let n = read?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
        if out.len() > MAX_RESPONSE {
            break;
        }
    }
    Ok(String::from_utf8_lossy(&out).replace("\r\n", "\n"))
}

fn value_after<'a>(line: &'a str, keys: &[&str]) -> Option<&'a str> {
    let (k, v) = line.split_once(':')?;
    let k = k.trim().to_ascii_lowercase();
    keys.iter()
        .any(|want| k == *want)
        .then(|| v.trim())
        .filter(|v| !v.is_empty())
}

/// Finds the next whois server named in a response, if any.
pub fn referral(text: &str, current: &str) -> Option<String> {
    for line in text.lines() {
        if let Some(v) = value_after(line, &["refer", "whois", "registrar whois server", "referralserver"]) {
            let host = v
                .trim_start_matches("whois://")
                .trim_start_matches("rwhois://")
                .split([':', '/'])
                .next()
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            if !host.is_empty() && host.contains('.') && !host.eq_ignore_ascii_case(current) {
                return Some(host);
            }
        }
    }
    None
}

/// Merges the useful fields out of every response; later (more specific) wins.
pub fn summarize(responses: &[WhoisResponse]) -> WhoisSummary {
    let mut s = WhoisSummary {
        servers: responses.iter().map(|r| r.server.clone()).collect(),
        ..Default::default()
    };
    for r in responses {
        let mut ns = Vec::new();
        for line in r.text.lines() {
            if let Some(v) = value_after(line, &["registrar", "sponsoring registrar", "registrar name"]) {
                s.registrar = Some(v.to_string());
            }
            if let Some(v) = value_after(line, &["creation date", "created", "registered", "registered on"]) {
                s.created = Some(v.to_string());
            }
            if let Some(v) = value_after(line, &["updated date", "last updated", "changed", "last-modified"]) {
                s.updated = Some(v.to_string());
            }
            if let Some(v) = value_after(
                line,
                &[
                    "registry expiry date",
                    "registrar registration expiration date",
                    "expiration date",
                    "expires",
                    "expiry date",
                    "paid-till",
                ],
            ) {
                s.expires = Some(v.to_string());
            }
            if let Some(v) = value_after(line, &["name server", "nserver", "nameserver"]) {
                let host = v
                    .split_whitespace()
                    .next()
                    .unwrap_or(v)
                    .trim_end_matches('.')
                    .to_ascii_lowercase();
                if !ns.contains(&host) {
                    ns.push(host);
                }
            }
        }
        if !ns.is_empty() {
            s.name_servers = ns;
        }
    }
    s
}

pub async fn run(p: WhoisParams, ctx: &Ctx) -> Result<WhoisSummary> {
    let query = clean_host(&p.query);
    if query.is_empty() {
        return Err(Error::InvalidParams("query is empty".into()));
    }
    let is_ip = query.parse::<IpAddr>().is_ok();
    let mut server = if p.server.trim().is_empty() {
        IANA.to_string()
    } else {
        p.server.trim().to_string()
    };
    let mut responses: Vec<WhoisResponse> = Vec::new();
    for _ in 0..MAX_HOPS {
        if ctx.is_cancelled() {
            break;
        }
        let text = match query_server(&server, &query, ctx).await {
            Ok(t) => t,
            Err(Error::Cancelled) => break,
            Err(e) if !responses.is_empty() => {
                ctx.log(e.to_string());
                break;
            }
            Err(e) => return Err(e),
        };
        let response = WhoisResponse {
            server: server.clone(),
            text,
        };
        ctx.item(&response);
        let next = referral(&response.text, &server);
        responses.push(response);
        match next {
            Some(n) if !responses.iter().any(|r| r.server == n) => server = n,
            _ => break,
        }
    }
    if is_ip && responses.len() == 1 {
        ctx.log("no regional registry referral found");
    }
    Ok(summarize(&responses))
}

#[cfg(test)]
mod tests {
    use super::*;

    const IANA_COM: &str = "domain:       COM\nrefer:        whois.verisign-grs.com\n";
    const VERISIGN: &str = "   Domain Name: EXAMPLE.COM\n   Registrar WHOIS Server: whois.example-registrar.com\n   Registrar: Example Registrar, Inc.\n   Creation Date: 1995-08-14T04:00:00Z\n   Registry Expiry Date: 2027-08-13T04:00:00Z\n   Name Server: A.IANA-SERVERS.NET\n   Name Server: B.IANA-SERVERS.NET\n";

    #[test]
    fn follows_referrals() {
        assert_eq!(referral(IANA_COM, IANA).as_deref(), Some("whois.verisign-grs.com"));
        assert_eq!(
            referral(VERISIGN, "whois.verisign-grs.com").as_deref(),
            Some("whois.example-registrar.com")
        );
        assert_eq!(referral("no referral here", IANA), None);
    }

    #[test]
    fn summary_fields() {
        let s = summarize(&[
            WhoisResponse {
                server: IANA.into(),
                text: IANA_COM.into(),
            },
            WhoisResponse {
                server: "whois.verisign-grs.com".into(),
                text: VERISIGN.into(),
            },
        ]);
        assert_eq!(s.registrar.as_deref(), Some("Example Registrar, Inc."));
        assert_eq!(s.expires.as_deref(), Some("2027-08-13T04:00:00Z"));
        assert_eq!(s.created.as_deref(), Some("1995-08-14T04:00:00Z"));
        assert_eq!(s.name_servers, vec!["a.iana-servers.net", "b.iana-servers.net"]);
        assert_eq!(s.servers.len(), 2);
    }
}
