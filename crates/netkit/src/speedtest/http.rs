//! HTTP speed test: parallel GETs of a large file and POSTs of random bytes,
//! each stream on its own keep-alive connection. Works with LibreSpeed
//! (`garbage.php`, `empty.php`) or any web server with a large file and an
//! endpoint that accepts and discards POST bodies.

use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use bytes::Bytes;
use http_body_util::BodyExt;
use hyper::body::{Body, Frame, SizeHint};
use hyper::client::conn::http1::SendRequest;
use hyper::header::{
    ACCEPT_ENCODING, CACHE_CONTROL, CONNECTION, CONTENT_TYPE, HOST, HeaderValue, LOCATION, USER_AGENT,
};
use hyper::{Method, Request, Uri};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use super::{
    Direction, Limits, LiveGuard, Measured, Meter, PING_COUNT, PhaseResult, PingResult, Progress, SpeedtestParams,
    SpeedtestSummary, Stop, emit_ping, icmp_ping, payload_slice, ping_result, sample_loop, tcp_ping,
};
use crate::http_client::{self, HttpUrl, Tls};
use crate::util::{self, ms};
use crate::{Ctx, Error, Result};

const USER_AGENT_VALUE: &str = "TabalongNetTools-SpeedTest";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Longest wait for response headers or the next piece of a body.
const IDLE_TIMEOUT: Duration = Duration::from_secs(10);
const DOWNLOAD_WARMUP: Duration = Duration::from_millis(1500);
const UPLOAD_WARMUP: Duration = Duration::from_secs(2);
/// A download smaller than this is not a speed test file.
const MIN_DOWNLOAD: u64 = 256 * 1024;
/// First upload body size: below nginx's default 1m `client_max_body_size`.
const FIRST_BODY: usize = 1_000_000;
/// Bodies grow while requests finish within a second, up to this size.
const MAX_BODY: usize = 32 * 1024 * 1024;
const CHUNK: usize = 64 * 1024;
/// Pause after a failed request so a broken server is not hammered.
const RETRY_PAUSE: Duration = Duration::from_millis(300);
/// Connection failures in a row before a stream gives up.
const MAX_FAILURES: u32 = 3;

/// Request body: `len` random bytes in 64 KiB frames, counted as hyper
/// takes them. An empty body (GET) counts nothing.
struct UploadBody {
    remaining: usize,
    block: usize,
    meter: Option<Arc<Meter>>,
    /// When hyper last took a chunk, for the idle timeout.
    activity: Arc<Mutex<Instant>>,
}

impl UploadBody {
    fn empty() -> Self {
        Self {
            remaining: 0,
            block: 0,
            meter: None,
            activity: Arc::new(Mutex::new(Instant::now())),
        }
    }

    fn random(len: usize, meter: Arc<Meter>) -> Self {
        Self {
            remaining: len,
            block: (super::random_u64() % 16) as usize,
            meter: Some(meter),
            activity: Arc::new(Mutex::new(Instant::now())),
        }
    }
}

impl Body for UploadBody {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
    ) -> Poll<Option<std::result::Result<Frame<Bytes>, Infallible>>> {
        let this = self.get_mut();
        if this.remaining == 0 {
            return Poll::Ready(None);
        }
        // No waker: the connection task is dropped when the phase stops,
        // which the cap triggers.
        if this.meter.as_ref().is_some_and(|m| m.is_capped()) {
            return Poll::Pending;
        }
        *this.activity.lock().unwrap_or_else(|p| p.into_inner()) = Instant::now();
        let n = this.remaining.min(CHUNK);
        this.remaining -= n;
        this.block = this.block.wrapping_add(1);
        if let Some(m) = &this.meter {
            m.add(n);
        }
        Poll::Ready(Some(Ok(Frame::data(payload_slice(this.block, n)))))
    }

    fn is_end_stream(&self) -> bool {
        self.remaining == 0
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact(self.remaining as u64)
    }
}

type Sender = SendRequest<UploadBody>;

/// One URL with its resolved address and TLS settings.
struct Endpoint {
    url: HttpUrl,
    addr: SocketAddr,
    tls: Option<Tls>,
}

impl Endpoint {
    async fn new(url: HttpUrl, known: Option<(&str, IpAddr)>, insecure: bool, ctx: &Ctx) -> Result<Self> {
        let ip = match known {
            Some((host, ip)) if host == url.host => ip,
            _ => util::resolve_host(&url.host, &ctx.cancel).await?,
        };
        let tls = if url.https {
            Some(Tls::new(&url.host, insecure)?)
        } else {
            None
        };
        Ok(Self {
            addr: SocketAddr::new(ip, url.port),
            url,
            tls,
        })
    }

    async fn connect(&self, stop: &CancellationToken) -> std::result::Result<Sender, String> {
        match tokio::time::timeout(
            CONNECT_TIMEOUT,
            http_client::connect(self.addr, self.tls.as_ref(), stop),
        )
        .await
        {
            Ok(r) => r,
            Err(_) => Err("connection timed out".into()),
        }
    }

    fn request(&self, method: Method, body: UploadBody) -> Request<UploadBody> {
        let upload = method == Method::POST;
        let mut req = Request::new(body);
        *req.method_mut() = method;
        *req.uri_mut() = self.url.path.parse().unwrap_or_else(|_| Uri::from_static("/"));
        let h = req.headers_mut();
        if let Ok(v) = HeaderValue::from_str(&self.url.authority) {
            h.insert(HOST, v);
        }
        h.insert(USER_AGENT, HeaderValue::from_static(USER_AGENT_VALUE));
        h.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
        h.insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
        if upload {
            h.insert(CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
        }
        req
    }
}

/// What came back for one request.
struct Reply {
    status: u16,
    /// Response body bytes.
    bytes: u64,
    keep_alive: bool,
    location: Option<String>,
}

/// Why a request got no complete reply.
enum Failure {
    /// Nothing moved for [`IDLE_TIMEOUT`].
    Idle(&'static str),
    /// The connection broke.
    Connection(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Idle(msg) => f.write_str(msg),
            Failure::Connection(msg) => f.write_str(msg),
        }
    }
}

/// Sends a request and drains the response body. For a 2xx reply its bytes
/// go to `download`'s meter, and the request counts as `ok` once it has
/// delivered [`MIN_DOWNLOAD`], finished or not. Times out after
/// [`IDLE_TIMEOUT`] without progress in either direction.
async fn exchange(
    sender: &mut Sender,
    req: Request<UploadBody>,
    download: Option<&Phase>,
) -> std::result::Result<Reply, Failure> {
    let activity = req.body().activity.clone();
    let send = sender.send_request(req);
    tokio::pin!(send);
    let resp = loop {
        let deadline = *activity.lock().unwrap_or_else(|p| p.into_inner()) + IDLE_TIMEOUT;
        tokio::select! {
            r = &mut send => break r.map_err(|e| Failure::Connection(e.to_string()))?,
            _ = tokio::time::sleep_until(deadline) => {
                if activity.lock().unwrap_or_else(|p| p.into_inner()).elapsed() >= IDLE_TIMEOUT {
                    return Err(Failure::Idle("the server did not answer in time"));
                }
            }
        }
    };
    let status = resp.status().as_u16();
    let keep_alive = !resp
        .headers()
        .get(CONNECTION)
        .is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"close"));
    let location = resp
        .headers()
        .get(LOCATION)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let download = download.filter(|_| (200..300).contains(&status));
    let mut body = resp.into_body();
    let mut bytes = 0u64;
    loop {
        if download.is_some_and(|p| p.meter.is_capped()) {
            // The phase is over; this task is about to be cancelled.
            std::future::pending::<()>().await;
        }
        match tokio::time::timeout(IDLE_TIMEOUT, body.frame()).await {
            Ok(Some(Ok(frame))) => {
                if let Some(data) = frame.data_ref() {
                    let before = bytes;
                    bytes += data.len() as u64;
                    if let Some(p) = download {
                        if before < MIN_DOWNLOAD && bytes >= MIN_DOWNLOAD {
                            p.ok.fetch_add(1, Ordering::Relaxed);
                        }
                        p.meter.add(data.len());
                    }
                }
            }
            Ok(Some(Err(e))) => return Err(Failure::Connection(e.to_string())),
            Ok(None) => break,
            Err(_) => return Err(Failure::Idle("the server stopped sending")),
        }
    }
    Ok(Reply {
        status,
        bytes,
        keep_alive,
        location,
    })
}

/// Turns a non-2xx status into a message, or `None` for success.
fn status_error(r: &Reply, dir: Direction) -> Option<String> {
    match r.status {
        200..=299 => None,
        300..=399 => Some(match &r.location {
            Some(to) => format!("HTTP {}: redirects to {to}; use that URL instead", r.status),
            None => format!("HTTP {}: redirects are not followed", r.status),
        }),
        413 if dir == Direction::Upload => Some(
            "HTTP 413: the server rejects 1 MB request bodies (raise client_max_body_size or LimitRequestBody)".into(),
        ),
        s => Some(format!("HTTP {s}")),
    }
}

/// State of one direction shared by its streams.
struct Phase {
    ep: Endpoint,
    dir: Direction,
    meter: Arc<Meter>,
    /// First error that stopped a stream.
    error: Mutex<Option<String>>,
    /// Upload: requests answered with 2xx. Download: 2xx replies that
    /// delivered at least [`MIN_DOWNLOAD`].
    ok: AtomicU64,
    /// Upload: largest body the server is known to accept.
    body_limit: AtomicUsize,
    body_note: AtomicBool,
}

impl Phase {
    fn fail(&self, msg: String) {
        let mut e = self.error.lock().unwrap_or_else(|p| p.into_inner());
        e.get_or_insert(msg);
    }
}

/// One stream: requests back to back on a keep-alive connection, reconnecting
/// when the server closes it. Returns when a request fails for good.
async fn stream(phase: &Phase, ctx: &Ctx, stop: &CancellationToken) {
    let mut failures = 0u32;
    let mut size = FIRST_BODY;
    while !stop.is_cancelled() {
        let mut sender = match phase.ep.connect(stop).await {
            Ok(s) => s,
            Err(e) => {
                failures += 1;
                if failures >= MAX_FAILURES {
                    phase.fail(format!("cannot connect: {e}"));
                    return;
                }
                if util::sleep_or_cancel(RETRY_PAUSE, stop).await {
                    return;
                }
                continue;
            }
        };
        loop {
            if sender.ready().await.is_err() {
                break;
            }
            let started = Instant::now();
            let req = match phase.dir {
                Direction::Download => phase.ep.request(Method::GET, UploadBody::empty()),
                Direction::Upload => {
                    size = size.min(phase.body_limit.load(Ordering::Relaxed));
                    phase
                        .ep
                        .request(Method::POST, UploadBody::random(size, phase.meter.clone()))
                }
            };
            let download = (phase.dir == Direction::Download).then_some(phase);
            let reply = exchange(&mut sender, req, download).await;
            if stop.is_cancelled() {
                return;
            }
            let reply = match reply {
                Ok(r) => r,
                // Servers often answer an oversized body by closing the
                // connection before hyper sees a 413: retry with a smaller body.
                Err(e) if phase.dir == Direction::Upload && size > FIRST_BODY => {
                    shrink_body(phase, ctx, size, &e.to_string());
                    break;
                }
                Err(e) => {
                    failures += 1;
                    if failures >= MAX_FAILURES {
                        phase.fail(match e {
                            Failure::Connection(e) if phase.dir == Direction::Upload => format!(
                                "the server closed the connection during upload; it may limit request body size (raise client_max_body_size or LimitRequestBody) ({e})"
                            ),
                            e => e.to_string(),
                        });
                        return;
                    }
                    break;
                }
            };
            if reply.status == 413 && phase.dir == Direction::Upload && size > FIRST_BODY {
                shrink_body(phase, ctx, size, "HTTP 413");
                if !reply.keep_alive {
                    break;
                }
                continue;
            }
            if let Some(e) = status_error(&reply, phase.dir) {
                phase.fail(e);
                return;
            }
            if phase.dir == Direction::Download && reply.bytes < MIN_DOWNLOAD {
                phase.fail(format!(
                    "the download URL returned only {} bytes; point it at a large file (for example LibreSpeed's garbage.php)",
                    reply.bytes
                ));
                return;
            }
            failures = 0;
            // Downloads are counted while the body arrives.
            if phase.dir == Direction::Upload {
                phase.ok.fetch_add(1, Ordering::Relaxed);
            }
            // Bigger bodies keep fast links busy between request round trips.
            if phase.dir == Direction::Upload && started.elapsed() < Duration::from_secs(1) {
                size = (size * 2).min(phase.body_limit.load(Ordering::Relaxed));
            }
            if !reply.keep_alive {
                break;
            }
        }
        if failures > 0 && util::sleep_or_cancel(RETRY_PAUSE, stop).await {
            return;
        }
    }
}

fn shrink_body(phase: &Phase, ctx: &Ctx, size: usize, why: &str) {
    let smaller = (size / 2).max(FIRST_BODY);
    phase.body_limit.fetch_min(smaller, Ordering::Relaxed);
    if !phase.body_note.swap(true, Ordering::Relaxed) {
        ctx.log(format!(
            "Upload: the server refused a {} MB request body ({why}); using smaller bodies",
            size / 1_000_000
        ));
    }
}

async fn transfer(ep: Endpoint, dir: Direction, limits: &Limits, ctx: &Ctx, progress: Progress) -> PhaseResult {
    let phase = Arc::new(Phase {
        ep,
        dir,
        meter: Arc::new(Meter::new(limits.streams, limits.cap)),
        error: Mutex::new(None),
        ok: AtomicU64::new(0),
        body_limit: AtomicUsize::new(MAX_BODY),
        body_note: AtomicBool::new(false),
    });
    let stop = ctx.cancel.child_token();
    // Streams stop when this function returns, whatever the reason.
    let _stop_on_drop = stop.clone().drop_guard();
    let handles: Vec<_> = (0..limits.streams)
        .map(|_| {
            let phase = phase.clone();
            let ctx = ctx.clone();
            let stop = stop.clone();
            tokio::spawn(async move {
                let _live = LiveGuard(&phase.meter);
                tokio::select! {
                    _ = stop.cancelled() => {}
                    _ = stream(&phase, &ctx, &stop) => {}
                }
            })
        })
        .collect();
    let warmup = match dir {
        Direction::Download => DOWNLOAD_WARMUP,
        Direction::Upload => UPLOAD_WARMUP,
    }
    .min(limits.duration / 4);
    let (measured, _): (Measured, Stop<()>) =
        sample_loop(ctx, dir, &phase.meter, limits, warmup, progress, std::future::pending()).await;
    stop.cancel();
    for h in handles {
        let _ = h.await;
    }
    let error = phase.error.lock().unwrap_or_else(|p| p.into_inner()).clone();
    // Bytes move before a request turns out to be useless (upload bytes are
    // counted as they are handed to the connection, a tiny file still
    // arrives), so a phase where no request worked must not show a rate.
    let refused = error.is_some() && phase.ok.load(Ordering::Relaxed) == 0;
    PhaseResult {
        mbps: if refused { None } else { measured.mbps },
        bytes: measured.bytes,
        duration_ms: ms(measured.elapsed),
        streams: limits.streams,
        retransmits: None,
        error,
    }
}

/// Ping over HTTP: one warm-up request, then timed GETs on one connection.
async fn http_ping(ep: &Endpoint, ctx: &Ctx) -> std::result::Result<PingResult, String> {
    let stop = ctx.cancel.child_token();
    let _stop_on_drop = stop.clone().drop_guard();
    let mut sender: Option<Sender> = None;
    let mut rtts = Vec::new();
    let mut sent = 0;
    let mut warned = false;
    for seq in 0..=PING_COUNT {
        if ctx.is_cancelled() {
            break;
        }
        let ready = match sender.as_mut() {
            Some(s) => s.ready().await.is_ok(),
            None => false,
        };
        if !ready {
            let connected = tokio::select! {
                biased;
                _ = ctx.cancel.cancelled() => break,
                r = ep.connect(&stop) => r,
            };
            match connected {
                Ok(s) => sender = Some(s),
                Err(e) if seq == 0 => return Err(format!("cannot connect: {e}")),
                Err(_) => {
                    sent += 1;
                    emit_ping(ctx, seq - 1, None);
                    continue;
                }
            }
        }
        let Some(s) = sender.as_mut() else { continue };
        let started = Instant::now();
        let reply = tokio::select! {
            biased;
            _ = ctx.cancel.cancelled() => break,
            r = exchange(s, ep.request(Method::GET, UploadBody::empty()), None) => r,
        };
        let rtt = ms(started.elapsed());
        let rtt = match reply {
            Ok(r) => {
                if !(200..300).contains(&r.status) && !warned {
                    warned = true;
                    ctx.log(format!("Ping URL answered HTTP {}", r.status));
                }
                if !r.keep_alive {
                    sender = None;
                }
                Some(rtt)
            }
            Err(e) if seq == 0 => return Err(e.to_string()),
            Err(_) => {
                sender = None;
                None
            }
        };
        // The first request opens the connection and warms caches.
        if seq > 0 {
            sent += 1;
            rtts.extend(rtt);
            emit_ping(ctx, seq - 1, rtt);
        }
    }
    Ok(ping_result("http", sent, &rtts))
}

fn optional_url(raw: &str) -> Result<Option<HttpUrl>> {
    let trimmed = raw.trim();
    let rest = trimmed.split_once("://").map_or(trimmed, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if trimmed.is_empty() {
        Ok(None)
    } else if authority.contains('@') {
        // Checked before parsing, so no error message can echo them.
        Err(Error::InvalidParams(
            "URLs must not contain a user name or password; Speed Test does not send authentication".into(),
        ))
    } else {
        http_client::parse_url(raw).map(Some)
    }
}

pub(super) async fn run(p: &SpeedtestParams, limits: Limits, ctx: &Ctx) -> Result<SpeedtestSummary> {
    let download_url = optional_url(&p.download_url)?;
    let upload_url = optional_url(&p.upload_url)?;
    let ping_url = optional_url(&p.ping_url)?;
    if p.download && download_url.is_none() {
        return Err(Error::InvalidParams("download URL is empty".into()));
    }
    let upload = p.upload && upload_url.is_some();
    if p.upload && !upload {
        ctx.log("This server has no upload URL, so the upload test is skipped");
    }
    if !(p.ping || p.download || upload) {
        return Err(Error::InvalidParams(
            "nothing to test: add an upload URL or choose ping or download".into(),
        ));
    }
    let primary = download_url
        .as_ref()
        .or(upload_url.as_ref())
        .or(ping_url.as_ref())
        .ok_or_else(|| Error::InvalidParams("download URL is empty".into()))?
        .clone();
    let ip = util::resolve_host(&primary.host, &ctx.cancel).await?;
    if primary.https && p.insecure {
        ctx.log("TLS certificate verification is off");
    }
    let known = Some((primary.host.as_str(), ip));
    let mut summary = SpeedtestSummary::new(p, primary.host.clone(), ip);
    let mut progress = Progress::new(&limits, p.download, upload);

    if p.ping && !ctx.is_cancelled() {
        summary.ping = match ping_url {
            Some(url) => match Endpoint::new(url, known, p.insecure, ctx).await {
                Ok(ep) => match http_ping(&ep, ctx).await {
                    Ok(r) => Some(r),
                    Err(e) => {
                        ctx.log(format!("Ping: {e}"));
                        Some(ping_result("http", 0, &[]))
                    }
                },
                Err(e) => {
                    ctx.log(format!("Ping: {e}"));
                    Some(ping_result("http", 0, &[]))
                }
            },
            None => match icmp_ping(ip, ctx).await {
                Some(r) => Some(r),
                None => {
                    ctx.log(format!(
                        "ICMP is not available here; timing TCP connections to port {}",
                        primary.port
                    ));
                    Some(tcp_ping(SocketAddr::new(ip, primary.port), ctx).await)
                }
            },
        };
    }

    for (dir, url) in [(Direction::Download, download_url), (Direction::Upload, upload_url)] {
        let enabled = match dir {
            Direction::Download => p.download,
            Direction::Upload => upload,
        };
        let Some(url) = url.filter(|_| enabled) else { continue };
        if ctx.is_cancelled() {
            break;
        }
        let result = match Endpoint::new(url, known, p.insecure, ctx).await {
            Ok(ep) => transfer(ep, dir, &limits, ctx, progress).await,
            Err(e) => PhaseResult {
                streams: limits.streams,
                error: Some(e.to_string()),
                ..Default::default()
            },
        };
        progress.advance(&limits);
        match dir {
            Direction::Download => summary.download = Some(result),
            Direction::Upload => summary.upload = Some(result),
        }
    }
    summary.finish(ctx)
}
