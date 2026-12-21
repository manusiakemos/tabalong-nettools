//! Speed test against a server the user controls: plain HTTP (a large file
//! for download, an endpoint that discards POST bodies for upload, such as
//! LibreSpeed's `garbage.php` and `empty.php`) or an iperf3 server (TCP).
//!
//! The order is ping, download, upload. A phase that fails does not stop the
//! others; the task only fails when nothing at all could be measured. The
//! hard limits below are enforced here, not just in the UI.

mod http;
mod iperf3;

use std::future::Future;
use std::hash::{BuildHasher, Hasher};
use std::net::{IpAddr, SocketAddr};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use bytes::Bytes;
use serde::{Deserialize, Serialize};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::icmp::{self, Probe, ReplyKind};
use crate::util::{self, TcpOutcome, ms, round2};
use crate::{Ctx, Error, Result};

pub const MAX_STREAMS: usize = 16;
pub const MAX_DURATION_SEC: u64 = 30;
/// Highest data cap a user can set per direction (100 GB).
const MAX_CAP_MB: u64 = 100_000;
const PING_COUNT: u32 = 10;
const SAMPLE_EVERY: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    #[default]
    Http,
    Iperf3,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SpeedtestParams {
    pub protocol: Protocol,
    /// Profile label, only shown in results.
    pub server: String,
    /// HTTP: GET target (a large file).
    pub download_url: String,
    /// HTTP: POST target that discards the body; empty skips the upload.
    pub upload_url: String,
    /// HTTP: small GET for ping; empty pings the download host (ICMP, else TCP).
    pub ping_url: String,
    /// HTTP: skip TLS certificate checks.
    pub insecure: bool,
    /// iperf3 server.
    pub host: String,
    pub port: u16,
    pub ping: bool,
    pub download: bool,
    pub upload: bool,
    pub streams: usize,
    /// Per direction.
    pub duration_sec: u64,
    /// Data cap per direction in MB (10^6 bytes); 0 = none.
    pub max_mb: u64,
}

impl Default for SpeedtestParams {
    fn default() -> Self {
        Self {
            protocol: Protocol::Http,
            server: String::new(),
            download_url: String::new(),
            upload_url: String::new(),
            ping_url: String::new(),
            insecure: false,
            host: String::new(),
            port: 5201,
            ping: true,
            download: true,
            upload: true,
            streams: 4,
            duration_sec: 10,
            max_mb: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Download,
    Upload,
}

/// One ping probe, streamed as an `item`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PingSample {
    pub phase: &'static str,
    pub seq: u32,
    pub rtt_ms: Option<f64>,
}

/// Throughput over the last 250 ms, streamed as an `item`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RateSample {
    pub phase: Direction,
    /// Seconds since the phase started.
    pub t: f64,
    pub mbps: f64,
    /// Bytes moved in this phase so far.
    pub bytes: u64,
    /// The sample falls in the ramp-up that the result leaves out.
    pub warmup: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PingResult {
    /// `http`, `icmp` or `tcp`.
    pub method: String,
    pub sent: u32,
    pub received: u32,
    pub min_ms: Option<f64>,
    pub avg_ms: Option<f64>,
    pub max_ms: Option<f64>,
    pub jitter_ms: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhaseResult {
    /// `None` when nothing could be measured.
    pub mbps: Option<f64>,
    /// Bytes moved in this direction, ramp-up included.
    pub bytes: u64,
    pub duration_ms: f64,
    pub streams: usize,
    /// iperf3: TCP retransmits reported by the sending side.
    pub retransmits: Option<u64>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeedtestSummary {
    pub protocol: Protocol,
    pub server: String,
    /// Host the test talked to, without credentials.
    pub host: String,
    pub ip: String,
    pub ping: Option<PingResult>,
    pub download: Option<PhaseResult>,
    pub upload: Option<PhaseResult>,
    /// Download plus upload bytes.
    pub bytes_total: u64,
}

impl SpeedtestSummary {
    fn new(p: &SpeedtestParams, host: String, ip: IpAddr) -> Self {
        Self {
            protocol: p.protocol,
            server: p.server.trim().to_string(),
            host,
            ip: ip.to_string(),
            ping: None,
            download: None,
            upload: None,
            bytes_total: 0,
        }
    }

    /// The summary, or an error when no enabled phase measured anything.
    fn finish(mut self, ctx: &Ctx) -> Result<Self> {
        self.bytes_total = [&self.download, &self.upload]
            .into_iter()
            .flatten()
            .map(|r| r.bytes)
            .sum();
        let ping_ok = self.ping.as_ref().is_some_and(|p| p.received > 0);
        let rate_ok = [&self.download, &self.upload]
            .into_iter()
            .flatten()
            .any(|r| r.mbps.is_some());
        if ping_ok || rate_ok || ctx.is_cancelled() {
            return Ok(self);
        }
        let errors: Vec<String> = [("download", &self.download), ("upload", &self.upload)]
            .into_iter()
            .filter_map(|(name, r)| r.as_ref()?.error.as_ref().map(|e| format!("{name}: {e}")))
            .collect();
        Err(Error::Other(if errors.is_empty() {
            "the server did not answer".into()
        } else {
            errors.join("; ")
        }))
    }
}

/// Validated limits shared by both protocols.
#[derive(Debug, Clone, Copy)]
struct Limits {
    streams: usize,
    duration: Duration,
    /// Bytes per direction.
    cap: Option<u64>,
}

impl Limits {
    fn parse(p: &SpeedtestParams) -> Result<Self> {
        if !(1..=MAX_STREAMS).contains(&p.streams) {
            return Err(Error::InvalidParams(format!(
                "streams must be between 1 and {MAX_STREAMS}"
            )));
        }
        if !(1..=MAX_DURATION_SEC).contains(&p.duration_sec) {
            return Err(Error::InvalidParams(format!(
                "duration must be between 1 and {MAX_DURATION_SEC} seconds"
            )));
        }
        if p.max_mb > MAX_CAP_MB {
            return Err(Error::InvalidParams(format!(
                "data cap must be at most {MAX_CAP_MB} MB"
            )));
        }
        if !(p.ping || p.download || p.upload) {
            return Err(Error::InvalidParams("choose ping, download or upload".into()));
        }
        Ok(Self {
            streams: p.streams,
            duration: Duration::from_secs(p.duration_sec),
            cap: (p.max_mb > 0).then(|| p.max_mb * 1_000_000),
        })
    }
}

pub async fn run(p: SpeedtestParams, ctx: &Ctx) -> Result<SpeedtestSummary> {
    let limits = Limits::parse(&p)?;
    match p.protocol {
        Protocol::Http => http::run(&p, limits, ctx).await,
        Protocol::Iperf3 => iperf3::run(&p, limits, ctx).await,
    }
}

/// Progress across the download and upload phases, in milliseconds.
#[derive(Debug, Clone, Copy)]
struct Progress {
    offset: u64,
    total: u64,
}

impl Progress {
    fn new(limits: &Limits, download: bool, upload: bool) -> Self {
        let phases = u64::from(download) + u64::from(upload);
        Self {
            offset: 0,
            total: phases * limits.duration.as_millis() as u64,
        }
    }

    fn advance(&mut self, limits: &Limits) {
        self.offset += limits.duration.as_millis() as u64;
    }
}

/// Byte counters of one direction, shared by its streams.
struct Meter {
    bytes: AtomicU64,
    /// Streams still running.
    live: AtomicUsize,
    /// Data cap in bytes.
    cap: Option<u64>,
    /// Fired once the total reaches the cap.
    capped: CancellationToken,
}

impl Meter {
    fn new(streams: usize, cap: Option<u64>) -> Self {
        Self {
            bytes: AtomicU64::new(0),
            live: AtomicUsize::new(streams),
            cap,
            capped: CancellationToken::new(),
        }
    }

    fn add(&self, n: usize) {
        let total = self.bytes.fetch_add(n as u64, Ordering::Relaxed) + n as u64;
        if self.cap.is_some_and(|c| total >= c) {
            self.capped.cancel();
        }
    }

    /// Streams must not read or write any more once this is true.
    fn is_capped(&self) -> bool {
        self.capped.is_cancelled()
    }

    fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }
}

/// Marks a stream as finished when dropped.
struct LiveGuard<'a>(&'a Meter);

impl Drop for LiveGuard<'_> {
    fn drop(&mut self) {
        self.0.live.fetch_sub(1, Ordering::Relaxed);
    }
}

#[derive(Debug, Clone, Copy)]
struct Measured {
    /// Bytes moved in the phase, ramp-up included.
    bytes: u64,
    elapsed: Duration,
    /// Rate over the counted window (after the ramp-up when it fits).
    mbps: Option<f64>,
}

fn mbps(bytes: u64, secs: f64) -> f64 {
    if secs <= 0.0 {
        0.0
    } else {
        round2(bytes as f64 * 8.0 / secs / 1_000_000.0)
    }
}

/// How a sampling loop ended.
enum Stop<T> {
    /// Duration or data cap reached, every stream ended, or cancelled.
    Done,
    /// `interrupt` resolved first.
    Interrupted(T),
}

/// Emits a [`RateSample`] every 250 ms until the duration passes, the cap is
/// reached, every stream has ended, the task is cancelled or `interrupt`
/// resolves. Bytes counted during `warmup` are left out of the result when
/// at least one second of measurement remains after it.
async fn sample_loop<T>(
    ctx: &Ctx,
    dir: Direction,
    meter: &Meter,
    limits: &Limits,
    warmup: Duration,
    progress: Progress,
    interrupt: impl Future<Output = T>,
) -> (Measured, Stop<T>) {
    let started = Instant::now();
    let deadline = started + limits.duration;
    let mut tick = tokio::time::interval_at(started + SAMPLE_EVERY, SAMPLE_EVERY);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut last = (started, 0u64);
    let mut mark: Option<(Instant, u64)> = warmup.is_zero().then_some((started, 0));
    let total_ms = limits.duration.as_millis() as u64;
    tokio::pin!(interrupt);
    let stop = loop {
        tokio::select! {
            _ = ctx.cancel.cancelled() => break Stop::Done,
            _ = tokio::time::sleep_until(deadline) => break Stop::Done,
            _ = meter.capped.cancelled() => break Stop::Done,
            v = &mut interrupt => break Stop::Interrupted(v),
            _ = tick.tick() => {
                let now = Instant::now();
                let bytes = meter.bytes();
                let since = now.duration_since(started);
                // By the start of the window: the one straddling the boundary
                // is still warm-up.
                let in_warmup = last.0.duration_since(started) < warmup;
                ctx.item(&RateSample {
                    phase: dir,
                    t: (since.as_secs_f64() * 1000.0).round() / 1000.0,
                    mbps: mbps(bytes - last.1, now.duration_since(last.0).as_secs_f64()),
                    bytes,
                    warmup: in_warmup,
                });
                if mark.is_none() && since >= warmup {
                    mark = Some((now, bytes));
                }
                last = (now, bytes);
                let done = (since.as_millis() as u64).min(total_ms);
                let overall = progress.offset + done;
                ctx.progress(overall, progress.total, Some(progress.total.saturating_sub(overall)));
                if meter.live.load(Ordering::Relaxed) == 0 {
                    break Stop::Done;
                }
            }
        }
    };
    let end = Instant::now();
    let bytes = meter.bytes();
    let elapsed = end.duration_since(started);
    let (counted, secs) = match mark {
        Some((at, before)) if end.duration_since(at) >= Duration::from_secs(1) => {
            (bytes - before, end.duration_since(at).as_secs_f64())
        }
        _ => (bytes, elapsed.as_secs_f64()),
    };
    let measured = Measured {
        bytes,
        elapsed,
        mbps: (bytes > 0).then(|| mbps(counted, secs)),
    };
    (measured, stop)
}

/// Process-wide random-ish numbers without a dependency: `RandomState` is
/// seeded from the OS, and a counter makes every call different.
fn random_u64() -> u64 {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
    h.finish()
}

const PAYLOAD_LEN: usize = 1024 * 1024;

/// 1 MiB of incompressible bytes, sliced for upload bodies and iperf3 blocks.
fn payload() -> &'static Bytes {
    static PAYLOAD: OnceLock<Bytes> = OnceLock::new();
    PAYLOAD.get_or_init(|| {
        // xorshift64*: fast and plenty random for filler data.
        let mut x = random_u64() | 1;
        let mut buf = Vec::with_capacity(PAYLOAD_LEN);
        while buf.len() < PAYLOAD_LEN {
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            buf.extend_from_slice(&x.wrapping_mul(0x2545_f491_4f6c_dd1d).to_le_bytes());
        }
        Bytes::from(buf)
    })
}

/// A slice of the payload of `len` bytes (at most 1 MiB), starting at block `i`.
fn payload_slice(i: usize, len: usize) -> Bytes {
    let len = len.min(PAYLOAD_LEN);
    let blocks = (PAYLOAD_LEN / len.max(1)).max(1);
    let start = (i % blocks) * len;
    payload().slice(start..start + len)
}

fn ping_result(method: &str, sent: u32, rtts: &[f64]) -> PingResult {
    let (min_ms, avg_ms, max_ms, jitter_ms) = crate::ping::stats(rtts);
    PingResult {
        method: method.into(),
        sent,
        received: rtts.len() as u32,
        min_ms,
        avg_ms,
        max_ms,
        jitter_ms,
    }
}

fn emit_ping(ctx: &Ctx, seq: u32, rtt_ms: Option<f64>) {
    ctx.item(&PingSample {
        phase: "ping",
        seq,
        rtt_ms,
    });
}

/// ICMP echo to `ip`. `None` when ICMP cannot be used here.
async fn icmp_ping(ip: IpAddr, ctx: &Ctx) -> Option<PingResult> {
    if !icmp::available(ip) {
        return None;
    }
    let ident = icmp::next_ident();
    let mut rtts = Vec::new();
    let mut sent = 0;
    for seq in 0..PING_COUNT {
        if ctx.is_cancelled() {
            break;
        }
        let started = Instant::now();
        let probe = Probe {
            ip,
            ttl: None,
            size: 56,
            timeout: Duration::from_secs(2),
            ident,
            seq: seq as u16,
        };
        let rtt = match icmp::probe_async(probe, &ctx.cancel).await {
            Ok(Some(r)) if r.kind == ReplyKind::Echo => Some(ms(r.rtt)),
            Ok(_) if ctx.is_cancelled() => break,
            Ok(_) => None,
            // ICMP sockets exist but sending fails (e.g. blocked): use TCP.
            Err(_) if seq == 0 => return None,
            Err(_) => None,
        };
        sent += 1;
        rtts.extend(rtt);
        emit_ping(ctx, seq, rtt);
        let wait = Duration::from_millis(200).saturating_sub(started.elapsed());
        if util::sleep_or_cancel(wait, &ctx.cancel).await {
            break;
        }
    }
    Some(ping_result("icmp", sent, &rtts))
}

/// TCP handshake time to `addr` (a refused connection still answers).
async fn tcp_ping(addr: SocketAddr, ctx: &Ctx) -> PingResult {
    let mut rtts = Vec::new();
    let mut sent = 0;
    for seq in 0..PING_COUNT {
        let started = Instant::now();
        let rtt = match util::tcp_probe(addr, Duration::from_secs(2), &ctx.cancel).await {
            TcpOutcome::Open(rtt, _) | TcpOutcome::Refused(rtt) => Some(ms(rtt)),
            TcpOutcome::Cancelled => break,
            TcpOutcome::Timeout | TcpOutcome::Failed(_) => None,
        };
        sent += 1;
        rtts.extend(rtt);
        emit_ping(ctx, seq, rtt);
        let wait = Duration::from_millis(200).saturating_sub(started.elapsed());
        if util::sleep_or_cancel(wait, &ctx.cancel).await {
            break;
        }
    }
    ping_result("tcp", sent, &rtts)
}

#[cfg(test)]
mod tests;
