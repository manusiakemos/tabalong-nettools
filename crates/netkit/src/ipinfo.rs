//! My IP and IP location: the public addresses of this device, or where an
//! address or host name is located. Answers come from api.country.is, the
//! service the country flags already use. Only public addresses are ever sent.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;

use bytes::Bytes;
use futures::StreamExt;
use futures::stream::{self, FuturesUnordered};
use http_body_util::{BodyExt, Empty, Limited};
use hyper::Request;
use hyper::header::{ACCEPT, HOST, USER_AGENT};
use serde::{Deserialize, Serialize};

use crate::http_client::{self, HttpUrl, Tls};
use crate::{Ctx, Error, Result, netinfo, util};

const SERVICE: &str = "https://api.country.is/";
const FIELDS: &str = "fields=city,subdivision,location,asn";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const REVERSE_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_BODY: usize = 64 * 1024;
/// Addresses looked up for one host name.
const MAX_IPS: usize = 8;
/// The service allows 10 requests per second per client.
const PARALLEL: usize = 4;

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct IpinfoParams {
    /// Address or host name; empty = the public addresses of this device.
    pub query: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct IpinfoItem {
    pub ip: String,
    /// 4 or 6
    pub version: u8,
    /// `false` when the service has no data for this address.
    pub found: bool,
    /// ISO 3166-1 alpha-2
    pub country: Option<String>,
    /// ISO 3166-2 code without the country part, e.g. `KS`
    pub region: Option<String>,
    pub city: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub accuracy_km: Option<f64>,
    pub time_zone: Option<String>,
    pub asn: Option<u32>,
    pub org: Option<String>,
    pub hostname: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalAddress {
    pub name: String,
    pub ip: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IpinfoSummary {
    /// `true` for the addresses of this device.
    pub own: bool,
    /// The host name that was resolved, if the query was one.
    pub host: Option<String>,
    /// LAN addresses of this device (own lookup only); never sent.
    pub local: Vec<LocalAddress>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Reply {
    ip: Option<String>,
    country: Option<String>,
    subdivision: Option<String>,
    city: Option<String>,
    location: Option<Location>,
    asn: Option<Asn>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Location {
    latitude: Option<f64>,
    longitude: Option<f64>,
    accuracy_radius: Option<f64>,
    time_zone: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Asn {
    number: Option<u32>,
    organization: Option<String>,
}

/// Same rules as `isPublicIp` in `app/src/lib/geo.ts`.
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => is_public_v4(ip),
        IpAddr::V6(ip) => is_public_v6(ip),
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(a == 0
        || a >= 224 // multicast, reserved, broadcast
        || ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_documentation()
        || (a == 100 && (64..128).contains(&b)) // CGNAT
        || (a, b, c) == (192, 0, 0) // IETF protocol assignments
        || (a == 198 && (b == 18 || b == 19))) // benchmarking
}

/// Only global unicast 2000::/3 without its special-purpose blocks.
fn is_public_v6(ip: Ipv6Addr) -> bool {
    let [a, b, ..] = ip.segments();
    a & 0xe000 == 0x2000
        && !(a == 0x2001 && b < 0x0200) // IANA special purpose, incl. Teredo
        && !(a == 0x2001 && b == 0x0db8) // documentation
        && a != 0x2002 // 6to4
        && !(a == 0x3fff && b < 0x1000) // documentation
}

/// Text from the network: one line, no control characters, bounded length.
fn clean_text(v: Option<String>) -> Option<String> {
    let s: String = v?.chars().filter(|c| !c.is_control()).take(120).collect();
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

/// Whoever runs the reverse zone picks the name, so only accept host name characters.
fn clean_hostname(v: Option<String>) -> Option<String> {
    v.filter(|s| {
        s.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    })
}

fn build_item(ip: IpAddr, reply: Option<Reply>, hostname: Option<String>) -> IpinfoItem {
    let reply = reply.unwrap_or_default();
    let country = reply
        .country
        .map(|c| c.to_ascii_uppercase())
        .filter(|c| c.len() == 2 && c.bytes().all(|b| b.is_ascii_uppercase()));
    let region = clean_text(reply.subdivision);
    let city = clean_text(reply.city);
    // Without a region or city the coordinates and time zone are just the
    // middle of the country, which would look like a real position.
    let location = reply
        .location
        .filter(|_| region.is_some() || city.is_some())
        .unwrap_or_default();
    let asn = reply.asn.unwrap_or_default();
    IpinfoItem {
        ip: ip.to_string(),
        version: if ip.is_ipv4() { 4 } else { 6 },
        found: country.is_some() || asn.number.is_some(),
        country,
        region,
        city,
        latitude: location.latitude,
        longitude: location.longitude,
        accuracy_km: location.accuracy_radius,
        time_zone: clean_text(location.time_zone),
        asn: asn.number,
        org: clean_text(asn.organization),
        hostname: clean_hostname(hostname),
    }
}

/// `Ok(None)` when the service does not know the address.
fn read_reply(status: u16, body: &[u8]) -> Result<Option<Reply>> {
    match status {
        200 => serde_json::from_slice(body)
            .map(Some)
            .map_err(|e| Error::Other(format!("unexpected answer from the location service: {e}"))),
        404 => Ok(None),
        429 => Err(Error::Other(
            "rate-limited: too many requests to the location service".into(),
        )),
        s => Err(Error::Other(format!("the location service answered HTTP {s}"))),
    }
}

/// `ip=` line of Cloudflare's `/cdn-cgi/trace`.
fn trace_ip(body: &[u8]) -> Option<IpAddr> {
    std::str::from_utf8(body)
        .ok()?
        .lines()
        .find_map(|l| l.strip_prefix("ip="))?
        .trim()
        .parse()
        .ok()
}

enum Failure {
    /// No connection over this address family.
    Connect(String),
    /// Connected, but without a usable answer.
    Answer(Error),
}

impl From<Error> for Failure {
    fn from(e: Error) -> Self {
        Failure::Answer(e)
    }
}

impl From<Failure> for Error {
    fn from(f: Failure) -> Self {
        match f {
            Failure::Connect(msg) => Error::Other(msg),
            Failure::Answer(e) => e,
        }
    }
}

/// Reverse DNS name. Unit tests do not query the system resolver.
async fn reverse_name(ip: IpAddr, ctx: &Ctx) -> Option<String> {
    if cfg!(test) {
        return None;
    }
    util::reverse_name(ip, REVERSE_TIMEOUT, &ctx.cancel).await
}

struct Service {
    url: HttpUrl,
    tls: Option<Tls>,
    /// One address per family, IPv4 first.
    addrs: Vec<SocketAddr>,
}

impl Service {
    async fn new(base: &str, ctx: &Ctx) -> Result<Self> {
        let url = http_client::parse_url(base)?;
        let tls = url.https.then(|| Tls::new(&url.host, false)).transpose()?;
        let ips = util::resolve_all(&url.host, &ctx.cancel).await?;
        let v4 = ips.iter().find(|ip| ip.is_ipv4());
        let v6 = ips.iter().find(|ip| ip.is_ipv6());
        let addrs = [v4, v6]
            .into_iter()
            .flatten()
            .map(|ip| SocketAddr::new(*ip, url.port))
            .collect();
        Ok(Self { url, tls, addrs })
    }

    async fn get(&self, addr: SocketAddr, path: &str, ctx: &Ctx) -> std::result::Result<(u16, Bytes), Failure> {
        let host = &self.url.host;
        let connect = http_client::connect::<Empty<Bytes>>(addr, self.tls.as_ref(), &ctx.cancel);
        let mut sender = match tokio::time::timeout(CONNECT_TIMEOUT, connect).await {
            Ok(r) => r.map_err(|e| Failure::Connect(format!("{host}: {e}")))?,
            Err(_) => return Err(Failure::Connect(format!("{host}: connection timed out"))),
        };
        let exchange = async {
            let req = Request::get(path)
                .header(HOST, &self.url.authority)
                .header(USER_AGENT, "TabalongNetTools")
                .header(ACCEPT, "application/json")
                .body(Empty::new())
                .map_err(|e| e.to_string())?;
            let resp = sender.send_request(req).await.map_err(|e| e.to_string())?;
            let status = resp.status().as_u16();
            let body = Limited::new(resp.into_body(), MAX_BODY)
                .collect()
                .await
                .map_err(|e| e.to_string())?
                .to_bytes();
            Ok::<_, String>((status, body))
        };
        match tokio::time::timeout(REQUEST_TIMEOUT, exchange).await {
            Ok(r) => r.map_err(|e| Failure::Answer(Error::Other(format!("{host}: {e}")))),
            Err(_) => Err(Failure::Answer(Error::Other(format!("{host}: no answer in time")))),
        }
    }

    /// The address this device has when it connects to `addr`.
    async fn own(&self, addr: SocketAddr, ctx: &Ctx) -> std::result::Result<IpinfoItem, Failure> {
        let (status, body) = self.get(addr, &format!("/?{FIELDS}"), ctx).await?;
        let reply = read_reply(status, &body)?;
        let ip = match reply.as_ref().and_then(|r| r.ip.as_deref()) {
            Some(ip) => ip.parse().ok(),
            // No location data for this address. The service runs behind
            // Cloudflare, whose trace page on the same host still tells the IP.
            None => trace_ip(&self.get(addr, "/cdn-cgi/trace", ctx).await?.1),
        };
        let ip = ip.ok_or_else(|| Error::Other("the location service did not report an address".into()))?;
        let hostname = reverse_name(ip, ctx).await;
        Ok(build_item(ip, reply, hostname))
    }

    async fn locate(&self, ip: IpAddr, ctx: &Ctx) -> Result<IpinfoItem> {
        let path = format!("/{ip}?{FIELDS}");
        let request = async {
            let mut last = Err(Failure::Connect(format!("cannot resolve host: {}", self.url.host)));
            for addr in &self.addrs {
                last = self.get(*addr, &path, ctx).await;
                if last.is_ok() {
                    break;
                }
            }
            last
        };
        let (answer, hostname) = futures::future::join(request, reverse_name(ip, ctx)).await;
        let (status, body) = answer?;
        Ok(build_item(ip, read_reply(status, &body)?, hostname))
    }
}

/// Asks once over IPv4 and once over IPv6. A family without a connection is
/// usually just missing on this network, so that is an error only when no
/// family answers. Other failures are logged.
async fn own_addresses(service: &Service, ctx: &Ctx) -> Result<()> {
    let mut lookups: FuturesUnordered<_> = service
        .addrs
        .iter()
        .map(|addr| async move { (addr, service.own(*addr, ctx).await) })
        .collect();
    let mut seen: Vec<String> = Vec::new();
    let mut failed = Vec::new();
    while let Some((addr, result)) = lookups.next().await {
        match result {
            // NAT64 can lead both requests to the same address.
            Ok(item) if seen.contains(&item.ip) => {}
            Ok(item) => {
                ctx.item(&item);
                seen.push(item.ip);
            }
            Err(f) => failed.push((if addr.is_ipv4() { 4 } else { 6 }, f)),
        }
    }
    if seen.is_empty() {
        // An answer from the service says more than a missing route.
        failed.sort_by_key(|(_, f)| matches!(f, Failure::Connect(_)));
        return match failed.into_iter().next() {
            Some((_, f)) => Err(f.into()),
            None => Err(Error::Resolve(service.url.host.clone())),
        };
    }
    for (version, f) in failed {
        if let Failure::Answer(e) = f {
            ctx.log(format!("IPv{version}: {e}"));
        }
    }
    Ok(())
}

async fn locate_all(service: &Service, ips: Vec<IpAddr>, ctx: &Ctx) -> Result<()> {
    let total = ips.len();
    let mut lookups = stream::iter(ips)
        .map(|ip| async move { (ip, service.locate(ip, ctx).await) })
        .buffered(PARALLEL);
    let mut failed = Vec::new();
    while let Some((ip, result)) = lookups.next().await {
        match result {
            Ok(item) => ctx.item(&item),
            Err(e) => failed.push((ip, e)),
        }
    }
    if failed.len() == total
        && let Some((_, e)) = failed.pop()
    {
        return Err(e);
    }
    for (ip, e) in failed {
        ctx.log(format!("{ip}: {e}"));
    }
    Ok(())
}

/// Public addresses behind the query; nothing has been sent to the service yet.
async fn public_addresses(host: &str, ctx: &Ctx) -> Result<Vec<IpAddr>> {
    let mut ips: Vec<IpAddr> = Vec::new();
    for ip in util::resolve_all(host, &ctx.cancel).await? {
        let ip = ip.to_canonical();
        if is_public(ip) && !ips.contains(&ip) {
            ips.push(ip);
        }
    }
    if ips.is_empty() {
        return Err(Error::Other(format!(
            "not-public: {host} is a private or reserved address, which has no location"
        )));
    }
    if ips.len() > MAX_IPS {
        ctx.log(format!("{host} has {} public addresses; showing {MAX_IPS}.", ips.len()));
        ips.truncate(MAX_IPS);
    }
    Ok(ips)
}

async fn run_with(base: &str, p: IpinfoParams, ctx: &Ctx) -> Result<IpinfoSummary> {
    let work = async {
        if p.query.trim().is_empty() {
            let service = Service::new(base, ctx).await?;
            own_addresses(&service, ctx).await?;
            let local = netinfo::interfaces()
                .into_iter()
                .map(|i| LocalAddress { name: i.name, ip: i.ip })
                .collect();
            return Ok(IpinfoSummary {
                own: true,
                host: None,
                local,
            });
        }
        let host = util::clean_host(&p.query);
        let ips = public_addresses(&host, ctx).await?;
        let service = Service::new(base, ctx).await?;
        locate_all(&service, ips, ctx).await?;
        Ok(IpinfoSummary {
            own: false,
            host: host.parse::<IpAddr>().is_err().then_some(host),
            local: Vec::new(),
        })
    };
    // Cancelling also closes the connection, which makes a pending request fail.
    // That error must not replace `Cancelled`.
    tokio::select! {
        biased;
        _ = ctx.cancel.cancelled() => Err(Error::Cancelled),
        r = work => if ctx.is_cancelled() { Err(Error::Cancelled) } else { r },
    }
}

pub async fn run(p: IpinfoParams, ctx: &Ctx) -> Result<IpinfoSummary> {
    run_with(SERVICE, p, ctx).await
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use serde_json::Value;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;
    use crate::{CancellationToken, TaskEvent};

    const KARAWANG: &str = r#"{"ip":"118.97.10.1","country":"ID","city":"Karawang","subdivision":"JB","location":{"latitude":-6.3,"longitude":107.3,"accuracy_radius":20,"time_zone":"Asia/Jakarta"},"asn":{"number":7713,"organization":"PT Telekomunikasi Indonesia"}}"#;
    const COUNTRY_ONLY: &str = r#"{"ip":"36.66.10.1","country":"ID","city":null,"subdivision":null,"location":{"latitude":-6.175,"longitude":106.8286,"accuracy_radius":1000,"time_zone":"Asia/Jakarta"},"asn":{"number":7713,"organization":"PT Telekomunikasi Indonesia"}}"#;

    fn ctx() -> (Ctx, Arc<Mutex<Vec<TaskEvent>>>) {
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = events.clone();
        (
            Ctx::new(CancellationToken::new(), move |e| sink.lock().unwrap().push(e)),
            events,
        )
    }

    fn items(events: &Mutex<Vec<TaskEvent>>) -> Vec<Value> {
        events
            .lock()
            .unwrap()
            .iter()
            .filter_map(|e| match e {
                TaskEvent::Item { data } => Some(data.clone()),
                _ => None,
            })
            .collect()
    }

    /// Answers each path with a fixed status and body, and records the paths.
    /// Unknown paths get no answer at all.
    async fn server(routes: &'static [(&'static str, u16, &'static str)]) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/", listener.local_addr().unwrap());
        let paths = Arc::new(Mutex::new(Vec::new()));
        let seen = paths.clone();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = listener.accept().await {
                let seen = seen.clone();
                tokio::spawn(async move {
                    let mut req = Vec::new();
                    let mut buf = [0u8; 1024];
                    while !req.windows(4).any(|w| w == b"\r\n\r\n") {
                        match s.read(&mut buf).await {
                            Ok(n) if n > 0 => req.extend_from_slice(&buf[..n]),
                            _ => return,
                        }
                    }
                    let req = String::from_utf8_lossy(&req).into_owned();
                    let target = req.split(' ').nth(1).unwrap_or_default().to_string();
                    let path = target.split('?').next().unwrap_or_default().to_string();
                    seen.lock().unwrap().push(target);
                    let Some((_, status, body)) = routes.iter().find(|(p, ..)| *p == path) else {
                        std::future::pending::<()>().await;
                        return;
                    };
                    let reply = format!(
                        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = s.write_all(reply.as_bytes()).await;
                });
            }
        });
        (base, paths)
    }

    fn query(q: &str) -> IpinfoParams {
        IpinfoParams { query: q.into() }
    }

    #[test]
    fn public_address_rules() {
        for ip in [
            "8.8.8.8",
            "36.66.10.1",
            "100.128.0.1",
            "172.32.0.1",
            "2001:4860:4860::8888",
        ] {
            assert!(is_public(ip.parse().unwrap()), "{ip}");
        }
        for ip in [
            "0.0.0.0",
            "10.1.2.3",
            "100.64.0.1",
            "100.127.255.255",
            "127.0.0.1",
            "169.254.1.1",
            "172.16.0.1",
            "192.0.0.1",
            "192.0.2.1",
            "192.168.1.1",
            "198.18.0.1",
            "198.51.100.1",
            "203.0.113.1",
            "224.0.0.251",
            "255.255.255.255",
            "::1",
            "fe80::1",
            "fd00::1",
            "ff02::fb",
            "64:ff9b::808:808",
            "2001::1",
            "2001:db8::1",
            "2002:808:808::1",
            "3fff::1",
        ] {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn item_keeps_the_position_only_with_a_region_or_city() {
        let ip = "118.97.10.1".parse().unwrap();
        let item = build_item(ip, read_reply(200, KARAWANG.as_bytes()).unwrap(), None);
        assert_eq!(
            (item.region.as_deref(), item.city.as_deref()),
            (Some("JB"), Some("Karawang"))
        );
        assert_eq!((item.latitude, item.accuracy_km), (Some(-6.3), Some(20.0)));
        assert_eq!(item.time_zone.as_deref(), Some("Asia/Jakarta"));

        let item = build_item(ip, read_reply(200, COUNTRY_ONLY.as_bytes()).unwrap(), None);
        assert!(item.found);
        assert_eq!(item.country.as_deref(), Some("ID"));
        assert_eq!(item.asn, Some(7713));
        assert_eq!(
            (item.latitude, item.longitude, item.accuracy_km, item.time_zone),
            (None, None, None, None)
        );
    }

    #[test]
    fn replies_by_status() {
        assert!(read_reply(404, b"{}").unwrap().is_none());
        assert!(
            read_reply(429, b"")
                .unwrap_err()
                .to_string()
                .starts_with("rate-limited:")
        );
        assert!(read_reply(500, b"").unwrap_err().to_string().contains("HTTP 500"));
        assert!(read_reply(200, b"<html>").is_err());
        let unknown = build_item("1.1.1.1".parse().unwrap(), None, None);
        assert!(!unknown.found);
    }

    #[test]
    fn network_text_is_cleaned() {
        assert_eq!(
            clean_text(Some(" PT\u{1b}[31m X\n ".into())).as_deref(),
            Some("PT[31m X")
        );
        assert_eq!(clean_text(Some("  ".into())), None);
        assert_eq!(clean_hostname(Some("dns.google".into())).as_deref(), Some("dns.google"));
        assert_eq!(clean_hostname(Some("=cmd|x".into())), None);
        assert_eq!(clean_hostname(Some("-a.example".into())), None);
    }

    #[tokio::test]
    async fn own_address() {
        let (base, paths) = server(&[("/", 200, KARAWANG)]).await;
        let (ctx, events) = ctx();
        let s = run_with(&base, query(" "), &ctx).await.unwrap();
        assert!(s.own);
        let items = items(&events);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["ip"], "118.97.10.1");
        assert_eq!(items[0]["version"], 4);
        assert_eq!(items[0]["timeZone"], "Asia/Jakarta");
        assert_eq!(*paths.lock().unwrap(), [format!("/?{FIELDS}")]);
    }

    #[tokio::test]
    async fn own_address_without_location_data() {
        let (base, _) = server(&[
            ("/", 404, "{}"),
            ("/cdn-cgi/trace", 200, "fl=1\nip=2606:54c0::1\nloc=ID\n"),
        ])
        .await;
        let (ctx, events) = ctx();
        run_with(&base, query(""), &ctx).await.unwrap();
        let items = items(&events);
        assert_eq!(items[0]["ip"], "2606:54c0::1");
        assert_eq!(items[0]["version"], 6);
        assert_eq!(items[0]["found"], false);
    }

    #[tokio::test]
    async fn locates_an_address() {
        let (base, _) = server(&[("/118.97.10.1", 200, KARAWANG)]).await;
        let (ctx, events) = ctx();
        let s = run_with(&base, query("118.97.10.1"), &ctx).await.unwrap();
        assert!(!s.own && s.host.is_none() && s.local.is_empty());
        assert_eq!(items(&events)[0]["city"], "Karawang");
    }

    #[tokio::test]
    async fn private_addresses_are_never_sent() {
        let (base, paths) = server(&[]).await;
        let (ctx, _) = ctx();
        for q in ["192.168.1.1", "http://10.0.0.1/", "::ffff:127.0.0.1", "localhost"] {
            let e = run_with(&base, query(q), &ctx).await.unwrap_err();
            assert!(e.to_string().starts_with("not-public:"), "{q}: {e}");
        }
        assert!(paths.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn rate_limit_is_reported() {
        let (base, _) = server(&[("/8.8.8.8", 429, "")]).await;
        let (ctx, _) = ctx();
        let e = run_with(&base, query("8.8.8.8"), &ctx).await.unwrap_err();
        assert!(e.to_string().starts_with("rate-limited:"));
    }

    #[tokio::test]
    async fn cancel_stops_a_silent_server() {
        let (base, _) = server(&[]).await;
        let (ctx, _) = ctx();
        let cancel = ctx.cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            cancel.cancel();
        });
        let r = tokio::time::timeout(Duration::from_secs(1), run_with(&base, query(""), &ctx)).await;
        assert!(matches!(r, Ok(Err(Error::Cancelled))));
    }
}
