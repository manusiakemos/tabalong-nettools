//! iperf3 client for TCP tests, speaking the control protocol of esnet's
//! iperf3 (`iperf_client_api.c`, `iperf_api.c`):
//!
//! 1. Control connection: send a 37-byte cookie (36 chars of `a-z2-7` + NUL).
//! 2. The server drives a state machine with one signed byte per state.
//!    `PARAM_EXCHANGE`: send the test parameters as JSON with a 4-byte
//!    big-endian length. `CREATE_STREAMS`: open the data connections, each
//!    starting with the same cookie. `TEST_START`, `TEST_RUNNING`: data flows.
//! 3. The client owns the clock in both directions and sends `TEST_END`.
//! 4. `EXCHANGE_RESULTS`: send our results JSON, read the server's.
//!    `DISPLAY_RESULTS`: answer `IPERF_DONE`.
//!
//! Download is a reverse test (the server sends). Each direction is its own
//! session, because an iperf3 server runs one test at a time.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::task::JoinHandle;
use tokio::time::Instant;
use tokio_util::sync::{CancellationToken, DropGuard};

use super::{
    Direction, Limits, LiveGuard, Measured, Meter, PhaseResult, Progress, SpeedtestParams, SpeedtestSummary, Stop,
    icmp_ping, mbps, payload_slice, ping_result, random_u64, sample_loop,
};
use crate::util::{self, ms};
use crate::{Ctx, Error, Result};

const COOKIE_SIZE: usize = 37;
/// iperf3's default TCP block size.
const BLOCK: usize = 128 * 1024;
const CLIENT_VERSION: &str = "3.17.1";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Longest wait for the next control message outside the data transfer.
const STATE_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_RESULTS_JSON: usize = 1024 * 1024;
/// Gap between the download and upload sessions, so the server can reset.
const SESSION_GAP: Duration = Duration::from_millis(500);

// Control states (iperf_api.h).
const TEST_START: i8 = 1;
const TEST_RUNNING: i8 = 2;
const TEST_END: i8 = 4;
const PARAM_EXCHANGE: i8 = 9;
const CREATE_STREAMS: i8 = 10;
const SERVER_TERMINATE: i8 = 11;
const CLIENT_TERMINATE: i8 = 12;
const EXCHANGE_RESULTS: i8 = 13;
const DISPLAY_RESULTS: i8 = 14;
const IPERF_START: i8 = 15;
const IPERF_DONE: i8 = 16;
const ACCESS_DENIED: i8 = -1;
const SERVER_ERROR: i8 = -2;

#[derive(Debug)]
enum Fail {
    Cancelled,
    Msg(String),
}

impl From<std::io::Error> for Fail {
    fn from(e: std::io::Error) -> Self {
        Fail::Msg(format!("iperf3 connection: {e}"))
    }
}

type Step<T> = std::result::Result<T, Fail>;

fn make_cookie() -> [u8; COOKIE_SIZE] {
    const CHARS: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
    let mut cookie = [0u8; COOKIE_SIZE];
    let mut bits = 0u64;
    for (i, c) in cookie.iter_mut().take(COOKIE_SIZE - 1).enumerate() {
        // 12 characters of 5 bits per random u64.
        if i % 12 == 0 {
            bits = random_u64();
        }
        *c = CHARS[(bits & 31) as usize];
        bits >>= 5;
    }
    cookie
}

/// Stream ids as iperf3 assigns them: 1, 3, 4, 5, ... (kept for compatibility
/// between iperf3 versions). The server rejects results with other ids.
fn stream_ids(n: usize) -> Vec<u64> {
    (0..n as u64).map(|i| if i == 0 { 1 } else { i + 2 }).collect()
}

fn test_params(dir: Direction, limits: &Limits) -> Value {
    let mut p = json!({
        "tcp": true,
        "omit": 0,
        "time": limits.duration.as_secs(),
        "num": 0,
        "blockcount": 0,
        "parallel": limits.streams,
        "len": BLOCK,
        "client_version": CLIENT_VERSION,
    });
    if dir == Direction::Download {
        p["reverse"] = json!(true);
    }
    p
}

fn server_error(i_errno: i32, errno: i32) -> String {
    let what = match i_errno {
        5 | 37 => "the test is longer than this server allows",
        6 => "this server does not allow that many parallel streams",
        7 => "the block size is too large for this server",
        121 => "the server is busy running another test; try again later",
        142 => "the server requires a username and password, which this app does not support",
        _ => "the server reported an error",
    };
    if errno > 0 {
        format!("iperf3: {what} (error {i_errno}, errno {errno})")
    } else {
        format!("iperf3: {what} (error {i_errno})")
    }
}

async fn connect(addr: SocketAddr, cancel: &CancellationToken) -> Step<(TcpStream, f64)> {
    let started = Instant::now();
    tokio::select! {
        r = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(addr)) => match r {
            Ok(Ok(s)) => Ok((s, ms(started.elapsed()))),
            Ok(Err(e)) => Err(Fail::Msg(format!("cannot connect to {addr}: {e}"))),
            Err(_) => Err(Fail::Msg(format!("cannot connect to {addr}: timed out"))),
        },
        _ = cancel.cancelled() => Err(Fail::Cancelled),
    }
}

const CLOSED: &str = "the iperf3 server closed the connection";
/// A busy `iperf3 -s` answers without reading our cookie and closes, so the
/// connection is often reset before the answer can be read (always on Windows).
const REFUSED: &str =
    "the iperf3 server refused the test; it may be busy running another test (iperf3 serves one test at a time)";

/// `closed` is the message when the connection is closed or reset.
async fn read_exact_or_cancel(
    ctrl: &mut TcpStream,
    buf: &mut [u8],
    cancel: &CancellationToken,
    closed: &str,
) -> Step<()> {
    use std::io::ErrorKind::{ConnectionAborted, ConnectionReset, UnexpectedEof};
    tokio::select! {
        r = tokio::time::timeout(STATE_TIMEOUT, ctrl.read_exact(buf)) => match r {
            Ok(Ok(_)) => Ok(()),
            Ok(Err(e)) if matches!(e.kind(), UnexpectedEof | ConnectionReset | ConnectionAborted) => {
                Err(Fail::Msg(closed.into()))
            }
            Ok(Err(e)) => Err(e.into()),
            Err(_) => Err(Fail::Msg("the iperf3 server stopped answering".into())),
        },
        _ = cancel.cancelled() => Err(Fail::Cancelled),
    }
}

async fn read_state(ctrl: &mut TcpStream, cancel: &CancellationToken, closed: &str) -> Step<i8> {
    let mut b = [0u8; 1];
    read_exact_or_cancel(ctrl, &mut b, cancel, closed).await?;
    Ok(b[0] as i8)
}

async fn write_json(ctrl: &mut TcpStream, v: &Value) -> Step<()> {
    let text = v.to_string();
    let mut buf = (text.len() as u32).to_be_bytes().to_vec();
    buf.extend_from_slice(text.as_bytes());
    ctrl.write_all(&buf).await?;
    Ok(())
}

async fn read_json(ctrl: &mut TcpStream, cancel: &CancellationToken) -> Step<Value> {
    let mut len = [0u8; 4];
    read_exact_or_cancel(ctrl, &mut len[..1], cancel, CLOSED).await?;
    // Any sane length starts with a zero byte; a server that gives up sends a
    // state here instead.
    let state = len[0] as i8;
    if matches!(state, SERVER_ERROR | ACCESS_DENIED | SERVER_TERMINATE) {
        return Err(Fail::Msg(state_error(ctrl, state).await));
    }
    read_exact_or_cancel(ctrl, &mut len[1..], cancel, CLOSED).await?;
    let len = u32::from_be_bytes(len) as usize;
    if len == 0 || len > MAX_RESULTS_JSON {
        return Err(Fail::Msg("the iperf3 server sent invalid results".into()));
    }
    let mut buf = vec![0u8; len];
    read_exact_or_cancel(ctrl, &mut buf, cancel, CLOSED).await?;
    serde_json::from_slice(&buf).map_err(|_| Fail::Msg("the iperf3 server sent invalid results".into()))
}

/// Message for a state that ends the test.
async fn state_error(ctrl: &mut TcpStream, state: i8) -> String {
    match state {
        SERVER_TERMINATE => "the iperf3 server ended the test".into(),
        ACCESS_DENIED => "the iperf3 server is busy running another test; try again later".into(),
        SERVER_ERROR => {
            let mut b = [0u8; 8];
            match tokio::time::timeout(Duration::from_secs(5), ctrl.read_exact(&mut b)).await {
                Ok(Ok(_)) => server_error(
                    i32::from_be_bytes([b[0], b[1], b[2], b[3]]),
                    i32::from_be_bytes([b[4], b[5], b[6], b[7]]),
                ),
                _ => "iperf3: the server reported an error".into(),
            }
        }
        other => format!("unexpected message from the iperf3 server (state {other})"),
    }
}

async fn send_data(mut s: TcpStream, meter: &Meter, count: &AtomicU64, seed: usize) {
    let mut i = seed;
    loop {
        if meter.is_capped() {
            // Keep the socket open until the caller ends the data phase.
            std::future::pending::<()>().await;
        }
        let block = payload_slice(i, BLOCK);
        i = i.wrapping_add(1);
        if s.write_all(&block).await.is_err() {
            return;
        }
        meter.add(BLOCK);
        count.fetch_add(BLOCK as u64, Ordering::Relaxed);
    }
}

async fn receive_data(mut s: TcpStream, meter: &Meter, count: &AtomicU64, ended: &CancellationToken) {
    let mut buf = vec![0u8; BLOCK];
    loop {
        if meter.is_capped() {
            // Read no more until TEST_END is due; then drain, so a server
            // blocked on sending can still read it.
            ended.cancelled().await;
        }
        match s.read(&mut buf).await {
            Ok(0) | Err(_) => return,
            Ok(n) => {
                meter.add(n);
                count.fetch_add(n as u64, Ordering::Relaxed);
            }
        }
    }
}

/// A test whose data phase is over; receivers keep draining until dropped.
struct Ran {
    dir: Direction,
    measured: Measured,
    /// Bytes per stream when the measurement ended, in stream id order.
    stream_bytes: Vec<u64>,
    meter: Arc<Meter>,
    handles: Vec<JoinHandle<()>>,
    /// Stops the stream tasks when the session ends, also on error.
    _drain: DropGuard,
    server_bytes: Option<u64>,
    server_secs: Option<f64>,
    retransmits: Option<u64>,
}

impl Ran {
    fn our_results(&self) -> Value {
        let secs = self.measured.elapsed.as_secs_f64();
        let streams: Vec<Value> = stream_ids(self.stream_bytes.len())
            .into_iter()
            .zip(&self.stream_bytes)
            .map(|(id, bytes)| {
                json!({
                    "id": id,
                    "bytes": bytes,
                    "retransmits": -1,
                    "jitter": 0,
                    "errors": 0,
                    "omitted_errors": 0,
                    "packets": 0,
                    "omitted_packets": 0,
                    "start_time": 0,
                    "end_time": secs,
                })
            })
            .collect();
        json!({
            "cpu_util_total": 0,
            "cpu_util_user": 0,
            "cpu_util_system": 0,
            // We do not read TCP retransmits; -1 also marks us as receiver.
            "sender_has_retransmits": if self.dir == Direction::Upload { 0 } else { -1 },
            "streams": streams,
        })
    }

    fn apply_server(&mut self, v: &Value) {
        let Some(streams) = v.get("streams").and_then(Value::as_array) else {
            return;
        };
        self.server_bytes = Some(streams.iter().filter_map(|s| s.get("bytes")?.as_u64()).sum());
        self.server_secs = streams
            .iter()
            .filter_map(|s| Some(s.get("end_time")?.as_f64()? - s.get("start_time")?.as_f64()?))
            .reduce(f64::max);
        if v.get("sender_has_retransmits").and_then(Value::as_i64) == Some(1) {
            self.retransmits = Some(
                streams
                    .iter()
                    .filter_map(|s| s.get("retransmits")?.as_i64())
                    .filter(|r| *r >= 0)
                    .map(|r| r as u64)
                    .sum(),
            );
        }
    }

    async fn finish(self, streams: usize) -> PhaseResult {
        let Ran {
            dir,
            measured,
            meter,
            handles,
            _drain,
            server_bytes,
            server_secs,
            retransmits,
            ..
        } = self;
        drop(_drain);
        for h in handles {
            let _ = h.await;
        }
        // Like iperf3's "receiver" line: upload uses what the server received.
        let rate = match (dir, server_bytes, server_secs) {
            (Direction::Upload, Some(b), Some(s)) if b > 0 && s > 0.0 => Some(mbps(b, s)),
            _ => measured.mbps,
        };
        PhaseResult {
            mbps: rate,
            bytes: meter.bytes(),
            duration_ms: ms(measured.elapsed),
            streams,
            retransmits,
            error: None,
        }
    }
}

/// Runs the data phase until the duration or cap is reached, then sends
/// `TEST_END`.
async fn run_streams(
    ctrl: &mut TcpStream,
    data: Vec<TcpStream>,
    dir: Direction,
    limits: &Limits,
    ctx: &Ctx,
    progress: Progress,
) -> Step<Ran> {
    let meter = Arc::new(Meter::new(data.len(), limits.cap));
    let counts: Vec<Arc<AtomicU64>> = data.iter().map(|_| Arc::new(AtomicU64::new(0))).collect();
    let senders_stop = ctx.cancel.child_token();
    let drain = ctx.cancel.child_token();
    let handles = data
        .into_iter()
        .zip(counts.iter().cloned())
        .enumerate()
        .map(|(i, (s, count))| {
            let meter = meter.clone();
            let ended = senders_stop.clone();
            let stop = match dir {
                Direction::Upload => senders_stop.clone(),
                Direction::Download => drain.clone(),
            };
            tokio::spawn(async move {
                let _live = LiveGuard(&meter);
                tokio::select! {
                    _ = stop.cancelled() => {}
                    _ = async {
                        match dir {
                            Direction::Upload => send_data(s, &meter, &count, i * 3).await,
                            Direction::Download => receive_data(s, &meter, &count, &ended).await,
                        }
                    } => {}
                }
            })
        })
        .collect();
    let drain = drain.drop_guard();
    // A control message during the transfer means the server gave up.
    let mut probe = [0u8; 1];
    let (measured, stop) = sample_loop(
        ctx,
        dir,
        &meter,
        limits,
        Duration::ZERO,
        progress,
        ctrl.read(&mut probe),
    )
    .await;
    senders_stop.cancel();
    if ctx.is_cancelled() {
        return Err(Fail::Cancelled);
    }
    if let Stop::Interrupted(r) = stop {
        return Err(Fail::Msg(match r {
            Ok(1..) => state_error(ctrl, probe[0] as i8).await,
            _ => "the iperf3 server closed the connection during the test".into(),
        }));
    }
    let stream_bytes = counts.iter().map(|c| c.load(Ordering::Relaxed)).collect();
    ctrl.write_all(&[TEST_END as u8]).await?;
    Ok(Ran {
        dir,
        measured,
        stream_bytes,
        meter,
        handles,
        _drain: drain,
        server_bytes: None,
        server_secs: None,
        retransmits: None,
    })
}

/// Follows the server's states from the cookie to `IPERF_DONE`.
#[allow(clippy::too_many_arguments)]
async fn drive(
    ctrl: &mut TcpStream,
    cookie: &[u8; COOKIE_SIZE],
    addr: SocketAddr,
    dir: Direction,
    limits: &Limits,
    ctx: &Ctx,
    progress: Progress,
    rtts: &mut Vec<f64>,
) -> Step<Ran> {
    let mut data = Vec::new();
    let mut ran: Option<Ran> = None;
    let mut state = read_state(ctrl, &ctx.cancel, REFUSED).await?;
    loop {
        match state {
            PARAM_EXCHANGE => write_json(ctrl, &test_params(dir, limits)).await?,
            CREATE_STREAMS => {
                for _ in 0..limits.streams {
                    let (mut s, rtt) = connect(addr, &ctx.cancel).await?;
                    rtts.push(rtt);
                    s.write_all(cookie).await?;
                    data.push(s);
                }
            }
            TEST_START | IPERF_START => {}
            TEST_RUNNING => {
                if ran.is_none() {
                    let streams = std::mem::take(&mut data);
                    ran = Some(run_streams(ctrl, streams, dir, limits, ctx, progress).await?);
                }
            }
            EXCHANGE_RESULTS => {
                let r = ran
                    .as_mut()
                    .ok_or_else(|| Fail::Msg("the iperf3 server skipped the test".into()))?;
                write_json(ctrl, &r.our_results()).await?;
                let server = read_json(ctrl, &ctx.cancel).await?;
                r.apply_server(&server);
            }
            DISPLAY_RESULTS => {
                ctrl.write_all(&[IPERF_DONE as u8]).await?;
                break;
            }
            IPERF_DONE => break,
            other => return Err(Fail::Msg(state_error(ctrl, other).await)),
        }
        state = read_state(ctrl, &ctx.cancel, CLOSED).await?;
    }
    ran.ok_or_else(|| Fail::Msg("the iperf3 server ended before the test ran".into()))
}

/// One iperf3 test in one direction.
async fn session(
    addr: SocketAddr,
    dir: Direction,
    limits: &Limits,
    ctx: &Ctx,
    progress: Progress,
    rtts: &mut Vec<f64>,
) -> Step<PhaseResult> {
    let (mut ctrl, rtt) = connect(addr, &ctx.cancel).await?;
    rtts.push(rtt);
    let _ = ctrl.set_nodelay(true);
    let cookie = make_cookie();
    // A failed write means the server already closed; reading its answer
    // gives the better message.
    let _ = ctrl.write_all(&cookie).await;
    match drive(&mut ctrl, &cookie, addr, dir, limits, ctx, progress, rtts).await {
        Ok(ran) => Ok(ran.finish(limits.streams).await),
        Err(Fail::Cancelled) => {
            // Let the server clean up, as iperf3 does on Ctrl-C.
            let _ = tokio::time::timeout(Duration::from_secs(1), ctrl.write_all(&[CLIENT_TERMINATE as u8])).await;
            Err(Fail::Cancelled)
        }
        Err(e) => Err(e),
    }
}

pub(super) async fn run(p: &SpeedtestParams, limits: Limits, ctx: &Ctx) -> Result<SpeedtestSummary> {
    let host = util::clean_host(&p.host);
    if host.is_empty() {
        return Err(Error::InvalidParams("iperf3 server host is empty".into()));
    }
    if p.port == 0 {
        return Err(Error::InvalidParams("iperf3 server port is empty".into()));
    }
    let ip = util::resolve_host(&host, &ctx.cancel).await?;
    let addr = SocketAddr::new(ip, p.port);
    let mut summary = SpeedtestSummary::new(p, host, ip);
    let mut progress = Progress::new(&limits, p.download, p.upload);
    let transfers = p.download || p.upload;

    // ICMP when possible; otherwise (or when ICMP gets no answer) the TCP
    // connect time of the iperf3 connections, so no extra connection hits
    // the server.
    let mut tcp_fallback = false;
    if p.ping {
        let icmp = icmp_ping(ip, ctx).await;
        if !icmp.as_ref().is_some_and(|r| r.received > 0) && !ctx.is_cancelled() {
            if !transfers && icmp.is_none() {
                return Err(Error::Other(
                    "ICMP is not available on this device; include download or upload to measure ping over the iperf3 connections".into(),
                ));
            }
            if transfers {
                tcp_fallback = true;
                ctx.log("No ICMP answer; ping uses the TCP connect time of the iperf3 connections");
            }
        }
        summary.ping = icmp;
    }

    let mut rtts = Vec::new();
    let mut first = true;
    for dir in [Direction::Download, Direction::Upload] {
        let enabled = match dir {
            Direction::Download => p.download,
            Direction::Upload => p.upload,
        };
        if !enabled || ctx.is_cancelled() {
            continue;
        }
        if !first && util::sleep_or_cancel(SESSION_GAP, &ctx.cancel).await {
            break;
        }
        first = false;
        let result = match session(addr, dir, &limits, ctx, progress, &mut rtts).await {
            Ok(r) => r,
            Err(Fail::Cancelled) => break,
            Err(Fail::Msg(e)) => PhaseResult {
                streams: limits.streams,
                error: Some(e),
                ..Default::default()
            },
        };
        progress.advance(&limits);
        match dir {
            Direction::Download => summary.download = Some(result),
            Direction::Upload => summary.upload = Some(result),
        }
    }
    if tcp_fallback && !rtts.is_empty() {
        summary.ping = Some(ping_result("tcp", rtts.len() as u32, &rtts));
    }
    summary.finish(ctx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookie_matches_iperf3_format() {
        let a = make_cookie();
        assert_eq!(a[COOKIE_SIZE - 1], 0);
        assert!(
            a[..COOKIE_SIZE - 1]
                .iter()
                .all(|c| b"abcdefghijklmnopqrstuvwxyz234567".contains(c))
        );
        assert_ne!(a, make_cookie());
    }

    #[test]
    fn stream_ids_skip_two() {
        assert_eq!(stream_ids(1), vec![1]);
        assert_eq!(stream_ids(4), vec![1, 3, 4, 5]);
    }

    #[test]
    fn params_mark_download_as_reverse() {
        let limits = Limits {
            streams: 4,
            duration: Duration::from_secs(10),
            cap: None,
        };
        let down = test_params(Direction::Download, &limits);
        assert_eq!(down["reverse"], true);
        assert_eq!(down["parallel"], 4);
        assert_eq!(down["time"], 10);
        assert_eq!(down["len"], BLOCK);
        assert!(test_params(Direction::Upload, &limits).get("reverse").is_none());
    }

    #[test]
    fn server_errors_are_readable() {
        assert!(server_error(121, 0).contains("busy"));
        assert!(server_error(999, 2).contains("error 999, errno 2"));
    }
}
