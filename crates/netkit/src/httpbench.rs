//! HTTP load test in the spirit of wrk: N keep-alive connections send
//! requests back to back for a fixed time, latencies go into an HDR histogram.
//!
//! Desktop only. The hard limits below are enforced here, not just in the UI,
//! so the tool stays a benchmark for one's own servers rather than a flooder.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use bytes::Bytes;
use hdrhistogram::Histogram;
use http_body_util::{BodyExt, Full};
use hyper::client::conn::http1::{self, SendRequest};
use hyper::header::{CONNECTION, HOST, HeaderName, HeaderValue, USER_AGENT};
use hyper::{Method, Request, Uri};
use hyper_util::rt::TokioIo;
use rustls::pki_types::ServerName;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio::time::Instant;
use tokio_rustls::TlsConnector;
use tokio_util::sync::CancellationToken;

use crate::util::{self, ms};
use crate::{Ctx, Error, Result};

pub const MAX_CONNECTIONS: usize = 64;
pub const MAX_DURATION_SEC: u64 = 30;
pub const MAX_BODY_BYTES: usize = 1024 * 1024;
const ALLOWED_METHODS: &[&str] = &["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"];
const USER_AGENT_VALUE: &str = "TabalongNetTools-HttpBench";
/// Pause after a failed connect so a dead server is not hammered.
const RECONNECT_PAUSE: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HttpBenchParams {
    pub url: String,
    pub method: String,
    /// One `Name: value` per line.
    pub headers: String,
    pub body: String,
    pub connections: usize,
    pub duration_sec: u64,
    pub timeout_ms: u64,
    /// Skip TLS certificate checks (self-signed test servers).
    pub insecure: bool,
}

impl Default for HttpBenchParams {
    fn default() -> Self {
        Self {
            url: String::new(),
            method: "GET".into(),
            headers: String::new(),
            body: String::new(),
            connections: 8,
            duration_sec: 10,
            timeout_ms: 5000,
            insecure: false,
        }
    }
}

/// One-second (or final partial) window, streamed as an `item`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BenchSample {
    /// Seconds since the start, at the end of the window.
    pub t: f64,
    pub rps: f64,
    pub requests: u64,
    pub errors: u64,
    pub p50_ms: Option<f64>,
    pub p99_ms: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Latency {
    pub avg_ms: f64,
    pub stdev_ms: f64,
    pub max_ms: f64,
    pub p50_ms: f64,
    pub p75_ms: f64,
    pub p90_ms: f64,
    pub p99_ms: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusCount {
    pub code: u16,
    pub count: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorCounts {
    pub connect: u64,
    pub timeout: u64,
    pub read: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HttpBenchSummary {
    pub url: String,
    pub ip: String,
    pub connections: usize,
    pub duration_ms: f64,
    pub requests: u64,
    pub rps: f64,
    /// Response body bytes received.
    pub body_bytes: u64,
    pub bytes_per_sec: f64,
    pub latency: Option<Latency>,
    pub status_codes: Vec<StatusCount>,
    /// Responses outside 2xx and 3xx.
    pub non2xx: u64,
    pub errors: ErrorCounts,
}

/// Validated request template shared by every connection.
#[derive(Debug)]
struct Target {
    https: bool,
    host: String,
    port: u16,
    authority: String,
    path: String,
    method: Method,
    headers: Vec<(HeaderName, HeaderValue)>,
    body: Bytes,
    connections: usize,
    duration: Duration,
    timeout: Duration,
    display_url: String,
}

fn invalid(msg: impl Into<String>) -> Error {
    Error::InvalidParams(msg.into())
}

fn parse_headers(raw: &str) -> Result<Vec<(HeaderName, HeaderValue)>> {
    let mut out = Vec::new();
    for line in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| invalid(format!("header must look like `Name: value`: {line}")))?;
        let name = HeaderName::from_bytes(name.trim().as_bytes())
            .map_err(|_| invalid(format!("invalid header name: {line}")))?;
        let value =
            HeaderValue::from_str(value.trim()).map_err(|_| invalid(format!("invalid header value: {line}")))?;
        out.push((name, value));
    }
    Ok(out)
}

impl Target {
    fn parse(p: &HttpBenchParams) -> Result<Self> {
        if !(1..=MAX_CONNECTIONS).contains(&p.connections) {
            return Err(invalid(format!("connections must be between 1 and {MAX_CONNECTIONS}")));
        }
        if !(1..=MAX_DURATION_SEC).contains(&p.duration_sec) {
            return Err(invalid(format!(
                "duration must be between 1 and {MAX_DURATION_SEC} seconds"
            )));
        }
        if p.body.len() > MAX_BODY_BYTES {
            return Err(invalid("request body is larger than 1 MiB"));
        }
        let raw = p.url.trim();
        if raw.is_empty() {
            return Err(invalid("URL is empty"));
        }
        let with_scheme = if raw.contains("://") {
            raw.to_string()
        } else {
            format!("http://{raw}")
        };
        let uri: Uri = with_scheme
            .parse()
            .map_err(|_| invalid(format!("invalid URL: {raw}")))?;
        let https = match uri.scheme_str() {
            Some("http") => false,
            Some("https") => true,
            _ => return Err(invalid("URL must start with http:// or https://")),
        };
        let host = uri
            .host()
            .filter(|h| !h.is_empty())
            .ok_or_else(|| invalid(format!("URL has no host: {raw}")))?
            .trim_start_matches('[')
            .trim_end_matches(']')
            .to_string();
        let port = uri.port_u16().unwrap_or(if https { 443 } else { 80 });
        let authority = uri
            .authority()
            .map(|a| a.as_str().rsplit('@').next().unwrap_or_default().to_string())
            .unwrap_or_else(|| host.clone());
        let path = uri.path_and_query().map(|pq| pq.as_str()).unwrap_or("/").to_string();
        let path = if path.is_empty() { "/".into() } else { path };
        let method_raw = p.method.trim().to_ascii_uppercase();
        let method = Method::from_bytes(if method_raw.is_empty() {
            b"GET"
        } else {
            method_raw.as_bytes()
        })
        .map_err(|_| invalid(format!("invalid method: {}", p.method)))?;
        if !ALLOWED_METHODS.contains(&method.as_str()) {
            return Err(invalid(format!("method {method} is not supported")));
        }
        // Without user:password@, so credentials never reach results or exports.
        let display_url = format!("{}://{authority}{path}", if https { "https" } else { "http" });
        Ok(Self {
            https,
            host,
            port,
            authority,
            path,
            method,
            headers: parse_headers(&p.headers)?,
            body: Bytes::from(p.body.clone()),
            connections: p.connections,
            duration: Duration::from_secs(p.duration_sec),
            timeout: Duration::from_millis(p.timeout_ms.clamp(100, 30_000)),
            display_url,
        })
    }

    fn request(&self) -> Request<Full<Bytes>> {
        let mut req = Request::new(Full::new(self.body.clone()));
        *req.method_mut() = self.method.clone();
        *req.uri_mut() = self.path.parse().unwrap_or_else(|_| Uri::from_static("/"));
        let h = req.headers_mut();
        for (name, value) in &self.headers {
            h.append(name.clone(), value.clone());
        }
        if !h.contains_key(HOST)
            && let Ok(v) = HeaderValue::from_str(&self.authority)
        {
            h.insert(HOST, v);
        }
        if !h.contains_key(USER_AGENT) {
            h.insert(USER_AGENT, HeaderValue::from_static(USER_AGENT_VALUE));
        }
        req
    }
}

fn histogram() -> Histogram<u64> {
    // 1 µs .. 60 s with 3 significant digits.
    Histogram::new_with_bounds(1, 60_000_000, 3).expect("valid histogram bounds")
}

#[derive(Clone, Copy)]
enum Failure {
    Connect,
    Timeout,
    Read,
}

struct Agg {
    total: Histogram<u64>,
    window: Histogram<u64>,
    requests: u64,
    body_bytes: u64,
    status: BTreeMap<u16, u64>,
    non2xx: u64,
    errors: ErrorCounts,
    window_requests: u64,
    window_errors: u64,
}

impl Agg {
    fn new() -> Self {
        Self {
            total: histogram(),
            window: histogram(),
            requests: 0,
            body_bytes: 0,
            status: BTreeMap::new(),
            non2xx: 0,
            errors: ErrorCounts::default(),
            window_requests: 0,
            window_errors: 0,
        }
    }

    fn ok(&mut self, latency: Duration, status: u16, bytes: u64) {
        let us = (latency.as_micros() as u64).clamp(1, 60_000_000);
        let _ = self.total.record(us);
        let _ = self.window.record(us);
        self.requests += 1;
        self.window_requests += 1;
        self.body_bytes += bytes;
        *self.status.entry(status).or_default() += 1;
        if !(200..400).contains(&status) {
            self.non2xx += 1;
        }
    }

    fn fail(&mut self, kind: Failure) {
        match kind {
            Failure::Connect => self.errors.connect += 1,
            Failure::Timeout => self.errors.timeout += 1,
            Failure::Read => self.errors.read += 1,
        }
        self.errors.total += 1;
        self.window_errors += 1;
    }

    fn take_window(&mut self, t: f64, secs: f64) -> BenchSample {
        let pct = |h: &Histogram<u64>, q: f64| (!h.is_empty()).then(|| h.value_at_quantile(q) as f64 / 1000.0);
        let sample = BenchSample {
            t: (t * 1000.0).round() / 1000.0,
            rps: if secs > 0.0 {
                self.window_requests as f64 / secs
            } else {
                0.0
            },
            requests: self.window_requests,
            errors: self.window_errors,
            p50_ms: pct(&self.window, 0.5),
            p99_ms: pct(&self.window, 0.99),
        };
        self.window.reset();
        self.window_requests = 0;
        self.window_errors = 0;
        sample
    }
}

fn lock(agg: &Mutex<Agg>) -> MutexGuard<'_, Agg> {
    agg.lock().unwrap_or_else(|p| p.into_inner())
}

#[derive(Debug)]
struct NoVerify(Arc<rustls::crypto::CryptoProvider>);

impl rustls::client::danger::ServerCertVerifier for NoVerify {
    fn verify_server_cert(
        &self,
        _end_entity: &rustls::pki_types::CertificateDer<'_>,
        _intermediates: &[rustls::pki_types::CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: rustls::pki_types::UnixTime,
    ) -> std::result::Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> std::result::Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> std::result::Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

fn tls_connector(insecure: bool) -> Result<TlsConnector> {
    // ring keeps the build free of cmake/NASM on every desktop target; the
    // missing post-quantum key exchange does not matter for a load test.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let builder = rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .map_err(|e| Error::Other(e.to_string()))?;
    let mut config = if insecure {
        builder
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(NoVerify(provider)))
            .with_no_client_auth()
    } else {
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        builder.with_root_certificates(roots).with_no_client_auth()
    };
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(TlsConnector::from(Arc::new(config)))
}

type Sender = SendRequest<Full<Bytes>>;

async fn handshake<S>(stream: S, stop: &CancellationToken) -> Option<Sender>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (sender, conn) = http1::handshake(TokioIo::new(stream)).await.ok()?;
    let stop = stop.clone();
    tokio::spawn(async move {
        tokio::select! {
            _ = conn => {}
            _ = stop.cancelled() => {}
        }
    });
    Some(sender)
}

struct Tls {
    connector: TlsConnector,
    name: ServerName<'static>,
}

async fn connect(addr: SocketAddr, tls: Option<&Tls>, stop: &CancellationToken) -> Option<Sender> {
    let tcp = TcpStream::connect(addr).await.ok()?;
    let _ = tcp.set_nodelay(true);
    match tls {
        Some(tls) => {
            let stream = tls.connector.connect(tls.name.clone(), tcp).await.ok()?;
            handshake(stream, stop).await
        }
        None => handshake(tcp, stop).await,
    }
}

/// Sends one request and drains the body. Returns status, body bytes and
/// whether the connection may be reused.
async fn exchange(
    sender: &mut Sender,
    req: Request<Full<Bytes>>,
) -> std::result::Result<(u16, u64, bool), hyper::Error> {
    let resp = sender.send_request(req).await?;
    let status = resp.status().as_u16();
    let keep_alive = !resp
        .headers()
        .get(CONNECTION)
        .is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"close"));
    let mut body = resp.into_body();
    let mut bytes = 0u64;
    while let Some(frame) = body.frame().await {
        if let Some(data) = frame?.data_ref() {
            bytes += data.len() as u64;
        }
    }
    Ok((status, bytes, keep_alive))
}

/// One connection slot. Runs until `stop` fires or `deadline` passes, so it
/// can never outlive the run even if the caller is dropped.
async fn worker(
    t: Arc<Target>,
    addr: SocketAddr,
    tls: Option<Arc<Tls>>,
    agg: Arc<Mutex<Agg>>,
    stop: CancellationToken,
    deadline: Instant,
) {
    tokio::select! {
        _ = stop.cancelled() => {}
        _ = tokio::time::sleep_until(deadline) => {}
        _ = connection_loop(&t, addr, tls.as_deref(), &agg, &stop) => {}
    }
}

/// Pauses before the next connect attempt; returns false when stopping.
async fn pause(stop: &CancellationToken) -> bool {
    tokio::select! {
        _ = stop.cancelled() => false,
        _ = tokio::time::sleep(RECONNECT_PAUSE) => true,
    }
}

async fn connection_loop(t: &Target, addr: SocketAddr, tls: Option<&Tls>, agg: &Mutex<Agg>, stop: &CancellationToken) {
    while !stop.is_cancelled() {
        let connected = tokio::time::timeout(t.timeout, connect(addr, tls, stop)).await;
        // Stopping also tears down the connection tasks, so anything that
        // finishes after the stop signal is an artefact of shutdown.
        if stop.is_cancelled() {
            return;
        }
        let mut sender = match connected {
            Ok(Some(s)) => s,
            other => {
                lock(agg).fail(if other.is_err() {
                    Failure::Timeout
                } else {
                    Failure::Connect
                });
                if !pause(stop).await {
                    return;
                }
                continue;
            }
        };
        let mut served = 0u64;
        loop {
            // A connection the server closed after a response is not an error.
            if sender.ready().await.is_err() {
                if served == 0 && !stop.is_cancelled() {
                    lock(agg).fail(Failure::Read);
                }
                break;
            }
            let started = Instant::now();
            let result = tokio::time::timeout(t.timeout, exchange(&mut sender, t.request())).await;
            if stop.is_cancelled() {
                return;
            }
            match result {
                Ok(Ok((status, bytes, keep_alive))) => {
                    served += 1;
                    lock(agg).ok(started.elapsed(), status, bytes);
                    if !keep_alive {
                        break;
                    }
                }
                Ok(Err(_)) => {
                    lock(agg).fail(Failure::Read);
                    break;
                }
                Err(_) => {
                    lock(agg).fail(Failure::Timeout);
                    break;
                }
            }
        }
        // A connection that produced no response (reset, refused TLS, timeout)
        // must not turn into a reconnect storm: back off like a failed connect.
        if served == 0 && !pause(stop).await {
            return;
        }
    }
}

pub async fn run(p: HttpBenchParams, ctx: &Ctx) -> Result<HttpBenchSummary> {
    let target = Arc::new(Target::parse(&p)?);
    let ip = util::resolve_host(&target.host, &ctx.cancel).await?;
    let addr = SocketAddr::new(ip, target.port);
    let tls = if target.https {
        let name = ServerName::try_from(target.host.clone())
            .map_err(|_| invalid(format!("invalid TLS host name: {}", target.host)))?;
        if p.insecure {
            ctx.log("TLS certificate verification is off");
        }
        Some(Arc::new(Tls {
            connector: tls_connector(p.insecure)?,
            name,
        }))
    } else {
        None
    };

    let agg = Arc::new(Mutex::new(Agg::new()));
    let stop = ctx.cancel.child_token();
    // Workers stop when this function returns or is dropped, whatever the reason.
    let _stop_on_drop = stop.clone().drop_guard();
    let started = Instant::now();
    let worker_deadline = started + target.duration;
    let handles: Vec<_> = (0..target.connections)
        .map(|_| {
            tokio::spawn(worker(
                target.clone(),
                addr,
                tls.clone(),
                agg.clone(),
                stop.clone(),
                worker_deadline,
            ))
        })
        .collect();

    let total_ms = target.duration.as_millis() as u64;
    let deadline = tokio::time::sleep(target.duration);
    tokio::pin!(deadline);
    let mut tick = tokio::time::interval_at(started + Duration::from_secs(1), Duration::from_secs(1));
    let mut last_window = started;
    loop {
        tokio::select! {
            _ = &mut deadline => break,
            _ = ctx.cancel.cancelled() => break,
            _ = tick.tick() => {
                let now = Instant::now();
                let sample = lock(&agg).take_window(
                    now.duration_since(started).as_secs_f64(),
                    now.duration_since(last_window).as_secs_f64(),
                );
                last_window = now;
                ctx.item(&sample);
                let elapsed = (now.duration_since(started).as_millis() as u64).min(total_ms);
                ctx.progress(elapsed, total_ms, Some(total_ms - elapsed));
            }
        }
    }
    let elapsed = started.elapsed();
    stop.cancel();
    for h in handles {
        let _ = h.await;
    }

    let mut a = lock(&agg);
    let tail = elapsed.saturating_sub(last_window.duration_since(started));
    if a.window_requests + a.window_errors > 0 && tail >= Duration::from_millis(100) {
        let sample = a.take_window(elapsed.as_secs_f64(), tail.as_secs_f64());
        ctx.item(&sample);
    }
    if !ctx.is_cancelled() {
        ctx.progress(total_ms, total_ms, Some(0));
    }
    let secs = elapsed.as_secs_f64().max(0.001);
    let h = &a.total;
    let latency = (!h.is_empty()).then(|| Latency {
        avg_ms: h.mean() / 1000.0,
        stdev_ms: h.stdev() / 1000.0,
        max_ms: h.max() as f64 / 1000.0,
        p50_ms: h.value_at_quantile(0.5) as f64 / 1000.0,
        p75_ms: h.value_at_quantile(0.75) as f64 / 1000.0,
        p90_ms: h.value_at_quantile(0.9) as f64 / 1000.0,
        p99_ms: h.value_at_quantile(0.99) as f64 / 1000.0,
    });
    Ok(HttpBenchSummary {
        url: target.display_url.clone(),
        ip: ip.to_string(),
        connections: target.connections,
        duration_ms: ms(elapsed),
        requests: a.requests,
        rps: a.requests as f64 / secs,
        body_bytes: a.body_bytes,
        bytes_per_sec: a.body_bytes as f64 / secs,
        latency,
        status_codes: a
            .status
            .iter()
            .map(|(&code, &count)| StatusCount { code, count })
            .collect(),
        non2xx: a.non2xx,
        errors: std::mem::take(&mut a.errors),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TaskEvent;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn params(url: &str) -> HttpBenchParams {
        HttpBenchParams {
            url: url.into(),
            ..Default::default()
        }
    }

    #[test]
    fn enforces_hard_limits() {
        let mut p = params("http://127.0.0.1/");
        p.connections = MAX_CONNECTIONS + 1;
        assert!(matches!(Target::parse(&p), Err(Error::InvalidParams(_))));
        p.connections = 0;
        assert!(Target::parse(&p).is_err());
        p.connections = MAX_CONNECTIONS;
        p.duration_sec = MAX_DURATION_SEC + 1;
        assert!(Target::parse(&p).is_err());
        p.duration_sec = 0;
        assert!(Target::parse(&p).is_err());
        p.duration_sec = MAX_DURATION_SEC;
        assert!(Target::parse(&p).is_ok());
        p.body = "x".repeat(MAX_BODY_BYTES + 1);
        assert!(Target::parse(&p).is_err());
    }

    #[test]
    fn parses_urls() {
        let t = Target::parse(&params("example.com")).unwrap();
        assert!(!t.https);
        assert_eq!((t.host.as_str(), t.port, t.path.as_str()), ("example.com", 80, "/"));

        let t = Target::parse(&params("https://user@example.com:8443/api?q=1")).unwrap();
        assert!(t.https);
        assert_eq!(t.port, 8443);
        assert_eq!(t.authority, "example.com:8443");
        assert_eq!(t.path, "/api?q=1");

        let t = Target::parse(&params("https://[::1]/")).unwrap();
        assert_eq!((t.host.as_str(), t.port), ("::1", 443));

        assert_eq!(
            Target::parse(&params("https://user:pw@example.com/x"))
                .unwrap()
                .display_url,
            "https://example.com/x"
        );
        assert!(Target::parse(&params("ftp://example.com")).is_err());
        assert!(Target::parse(&params("")).is_err());
    }

    #[test]
    fn parses_headers_and_method() {
        let mut p = params("http://a/");
        p.method = "post".into();
        p.headers = "Content-Type: application/json\n\nX-Token:  abc ".into();
        p.body = "{}".into();
        let t = Target::parse(&p).unwrap();
        assert_eq!(t.method, Method::POST);
        let req = t.request();
        assert_eq!(req.headers()["content-type"], "application/json");
        assert_eq!(req.headers()["x-token"], "abc");
        assert_eq!(req.headers()[HOST], "a");
        assert_eq!(req.headers()[USER_AGENT], USER_AGENT_VALUE);

        p.method = "CONNECT".into();
        assert!(Target::parse(&p).is_err());
        p.method = "POST".into();
        p.headers = "no colon here".into();
        assert!(Target::parse(&p).is_err());
    }

    /// Minimal keep-alive HTTP/1.1 server answering every request with `ok`.
    async fn serve() -> u16 {
        // Other tests run in parallel and may briefly exhaust file descriptors.
        util::raise_fd_limit();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                // Keep accepting after a transient error (e.g. EMFILE) instead of
                // dropping the listener and resetting queued connections.
                let Ok((mut s, _)) = listener.accept().await else {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                    continue;
                };
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut chunk = [0u8; 1024];
                    loop {
                        let Ok(n) = s.read(&mut chunk).await else { return };
                        if n == 0 {
                            return;
                        }
                        buf.extend_from_slice(&chunk[..n]);
                        while let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            buf.drain(..end + 4);
                            if s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
                                .await
                                .is_err()
                            {
                                return;
                            }
                        }
                    }
                });
            }
        });
        port
    }

    fn ctx() -> (Ctx, Arc<Mutex<Vec<TaskEvent>>>) {
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = events.clone();
        (
            Ctx::new(CancellationToken::new(), move |e| sink.lock().unwrap().push(e)),
            events,
        )
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn benchmarks_a_local_server() {
        let port = serve().await;
        let (ctx, events) = ctx();
        let mut p = params(&format!("http://127.0.0.1:{port}/"));
        p.connections = 4;
        p.duration_sec = 2;
        let s = run(p, &ctx).await.unwrap();
        assert!(s.requests > 10, "requests: {}", s.requests);
        assert_eq!(s.errors.total, 0, "{:?}", s.errors);
        assert_eq!(s.non2xx, 0);
        assert_eq!(s.status_codes.len(), 1);
        assert_eq!(s.status_codes[0].code, 200);
        assert_eq!(s.status_codes[0].count, s.requests);
        assert_eq!(s.body_bytes, s.requests * 2);
        let lat = s.latency.unwrap();
        assert!(lat.p50_ms <= lat.p99_ms && lat.p99_ms <= lat.max_ms + 0.001);
        let samples = events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| matches!(e, TaskEvent::Item { .. }))
            .count();
        assert!(samples >= 2, "samples: {samples}");
    }

    /// A server that accepts and immediately closes must not cause a
    /// reconnect storm: each slot backs off between attempts.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn backs_off_when_connections_produce_nothing() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let accepted = Arc::new(AtomicUsize::new(0));
        let counter = accepted.clone();
        tokio::spawn(async move {
            loop {
                if let Ok((s, _)) = listener.accept().await {
                    counter.fetch_add(1, Ordering::Relaxed);
                    drop(s);
                }
            }
        });
        let (ctx, _) = ctx();
        let mut p = params(&format!("http://127.0.0.1:{port}/"));
        p.connections = 4;
        p.duration_sec = 1;
        let s = run(p, &ctx).await.unwrap();
        let n = accepted.load(Ordering::Relaxed);
        // 4 slots x (1 s / 200 ms pause + 1) = 24 at most, plus slack.
        assert!(n <= 32, "{n} connections in 1 s");
        assert_eq!(s.requests, 0);
        assert!(s.errors.read > 0, "{:?}", s.errors);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn counts_connect_errors() {
        let closed = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        let (ctx, _) = ctx();
        let mut p = params(&format!("http://127.0.0.1:{closed}/"));
        p.connections = 2;
        p.duration_sec = 1;
        // Windows retries SYN to a closed local port for ~2 s before refusing,
        // so a short timeout makes the failure land inside the 1 s run there too.
        p.timeout_ms = 200;
        let s = run(p, &ctx).await.unwrap();
        assert_eq!(s.requests, 0);
        assert!(s.errors.connect + s.errors.timeout > 0, "{:?}", s.errors);
        assert_eq!(s.errors.read, 0);
        assert!(s.latency.is_none());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn stops_quickly_when_cancelled() {
        let port = serve().await;
        let (ctx, _) = ctx();
        let cancel = ctx.cancel.clone();
        let mut p = params(&format!("http://127.0.0.1:{port}/"));
        p.connections = 4;
        p.duration_sec = MAX_DURATION_SEC;
        let started = std::time::Instant::now();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            cancel.cancel();
        });
        let s = run(p, &ctx).await.unwrap();
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(s.duration_ms < 2000.0);
    }
}
