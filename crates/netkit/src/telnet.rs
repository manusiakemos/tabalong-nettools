//! Interactive Telnet / raw TCP session with minimal option negotiation.

use std::collections::HashSet;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;

use crate::util::{self, TcpOutcome};
use crate::{Ctx, Error, Result};

const IAC: u8 = 255;
const DONT: u8 = 254;
const DO: u8 = 253;
const WONT: u8 = 252;
const WILL: u8 = 251;
const SB: u8 = 250;
const SE: u8 = 240;
const OPT_ECHO: u8 = 1;
const OPT_SGA: u8 = 3;
const OPT_TTYPE: u8 = 24;
const OPT_NAWS: u8 = 31;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TelnetParams {
    pub host: String,
    pub port: u16,
    pub timeout_ms: u64,
    pub cols: u16,
    pub rows: u16,
}

impl Default for TelnetParams {
    fn default() -> Self {
        Self {
            host: String::new(),
            port: 23,
            timeout_ms: 5000,
            cols: 80,
            rows: 24,
        }
    }
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TelnetSummary {
    pub ip: String,
    pub port: u16,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Data,
    Iac,
    Opt(u8),
    Sb,
    SbIac,
}

/// Telnet protocol state machine: splits server bytes into terminal data and
/// negotiation replies.
pub struct Parser {
    state: State,
    sb: Vec<u8>,
    answered: HashSet<(u8, u8)>,
    cols: u16,
    rows: u16,
}

impl Parser {
    pub fn new(cols: u16, rows: u16) -> Self {
        Self {
            state: State::Data,
            sb: Vec::new(),
            answered: HashSet::new(),
            cols,
            rows,
        }
    }

    fn reply(&mut self, out: &mut Vec<u8>, verb: u8, opt: u8) {
        if self.answered.insert((verb, opt)) {
            out.extend_from_slice(&[IAC, verb, opt]);
        }
    }

    /// Records a new terminal size; returns the NAWS update to send when the
    /// server asked for window size reports.
    pub fn resize(&mut self, cols: u16, rows: u16) -> Option<Vec<u8>> {
        self.cols = cols.max(20);
        self.rows = rows.max(5);
        if self.answered.contains(&(WILL, OPT_NAWS)) {
            let mut out = Vec::new();
            self.naws(&mut out);
            Some(out)
        } else {
            None
        }
    }

    fn naws(&self, out: &mut Vec<u8>) {
        let [c1, c2] = self.cols.to_be_bytes();
        let [r1, r2] = self.rows.to_be_bytes();
        out.extend_from_slice(&[IAC, SB, OPT_NAWS]);
        for b in [c1, c2, r1, r2] {
            out.push(b);
            if b == IAC {
                out.push(IAC);
            }
        }
        out.extend_from_slice(&[IAC, SE]);
    }

    /// Returns `(terminal_data, replies_to_send)`.
    pub fn feed(&mut self, input: &[u8]) -> (Vec<u8>, Vec<u8>) {
        let mut data = Vec::with_capacity(input.len());
        let mut replies = Vec::new();
        for &b in input {
            self.state = match self.state {
                State::Data if b == IAC => State::Iac,
                State::Data => {
                    data.push(b);
                    State::Data
                }
                State::Iac => match b {
                    IAC => {
                        data.push(IAC);
                        State::Data
                    }
                    WILL | WONT | DO | DONT => State::Opt(b),
                    SB => {
                        self.sb.clear();
                        State::Sb
                    }
                    _ => State::Data,
                },
                State::Opt(verb) => {
                    match verb {
                        WILL => {
                            let answer = if matches!(b, OPT_ECHO | OPT_SGA) { DO } else { DONT };
                            self.reply(&mut replies, answer, b);
                        }
                        DO => match b {
                            OPT_SGA | OPT_TTYPE => self.reply(&mut replies, WILL, b),
                            OPT_NAWS => {
                                if self.answered.insert((WILL, OPT_NAWS)) {
                                    replies.extend_from_slice(&[IAC, WILL, OPT_NAWS]);
                                    self.naws(&mut replies);
                                }
                            }
                            _ => self.reply(&mut replies, WONT, b),
                        },
                        _ => {}
                    }
                    State::Data
                }
                State::Sb if b == IAC => State::SbIac,
                State::Sb => {
                    if self.sb.len() < 256 {
                        self.sb.push(b);
                    }
                    State::Sb
                }
                State::SbIac if b == SE => {
                    if self.sb.first() == Some(&OPT_TTYPE) && self.sb.get(1) == Some(&1) {
                        replies.extend_from_slice(&[IAC, SB, OPT_TTYPE, 0]);
                        replies.extend_from_slice(b"XTERM");
                        replies.extend_from_slice(&[IAC, SE]);
                    }
                    State::Data
                }
                State::SbIac => {
                    if b == IAC && self.sb.len() < 256 {
                        self.sb.push(IAC);
                    }
                    State::Sb
                }
            };
        }
        (data, replies)
    }
}

/// Escapes IAC and turns a bare CR (Enter in xterm) into CR LF.
pub fn encode_input(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len() + 2);
    for (i, &b) in input.iter().enumerate() {
        match b {
            IAC => out.extend_from_slice(&[IAC, IAC]),
            b'\r' if input.get(i + 1) != Some(&b'\n') => out.extend_from_slice(b"\r\n"),
            _ => out.push(b),
        }
    }
    out
}

/// Writes with a timeout so a peer that stops reading cannot block cancel.
async fn write_bounded(writer: &mut tokio::net::tcp::OwnedWriteHalf, data: &[u8], ctx: &Ctx) -> Result<bool> {
    tokio::select! {
        r = tokio::time::timeout(Duration::from_secs(10), writer.write_all(data)) => match r {
            Ok(Ok(())) => Ok(true),
            Ok(Err(e)) => Err(Error::Io(e)),
            Err(_) => Err(Error::Other("remote host stopped reading (write timeout)".into())),
        },
        _ = ctx.cancel.cancelled() => Ok(false),
    }
}

pub async fn run(
    p: TelnetParams,
    ctx: &Ctx,
    mut input: mpsc::Receiver<Vec<u8>>,
    mut resize: mpsc::Receiver<(u16, u16)>,
) -> Result<TelnetSummary> {
    let ip = util::resolve_host(&p.host, &ctx.cancel).await?;
    if p.port == 0 {
        return Err(Error::InvalidParams("port must be 1-65535".into()));
    }
    let addr = SocketAddr::new(ip, p.port);
    let timeout = Duration::from_millis(p.timeout_ms.clamp(500, 30_000));
    let stream = match util::tcp_probe(addr, timeout, &ctx.cancel).await {
        TcpOutcome::Open(_, s) => s,
        TcpOutcome::Refused(_) => return Err(Error::Other(format!("connection refused by {addr}"))),
        TcpOutcome::Timeout => return Err(Error::Other(format!("connection to {addr} timed out"))),
        TcpOutcome::Cancelled => return Err(Error::Cancelled),
        TcpOutcome::Failed(e) => return Err(Error::Other(format!("{addr}: {e}"))),
    };
    ctx.log(format!("connected to {addr}"));
    let started = Instant::now();
    let (mut reader, mut writer) = stream.into_split();
    let mut parser = Parser::new(p.cols.max(20), p.rows.max(5));
    let mut summary = TelnetSummary {
        ip: ip.to_string(),
        port: p.port,
        ..Default::default()
    };
    let mut buf = vec![0u8; 8192];
    loop {
        tokio::select! {
            r = reader.read(&mut buf) => {
                let n = r?;
                if n == 0 {
                    ctx.log("connection closed by remote host");
                    break;
                }
                summary.bytes_in += n as u64;
                let (data, replies) = parser.feed(&buf[..n]);
                if !replies.is_empty() && !write_bounded(&mut writer, &replies, ctx).await? {
                    break;
                }
                if !data.is_empty() {
                    ctx.output(data);
                }
            }
            Some((cols, rows)) = resize.recv() => {
                if let Some(update) = parser.resize(cols, rows)
                    && !write_bounded(&mut writer, &update, ctx).await? {
                        break;
                    }
            }
            msg = input.recv() => {
                let Some(bytes) = msg else { break };
                let encoded = encode_input(&bytes);
                if !write_bounded(&mut writer, &encoded, ctx).await? {
                    break;
                }
                summary.bytes_out += encoded.len() as u64;
            }
            _ = ctx.cancel.cancelled() => break,
        }
    }
    let _ = tokio::time::timeout(Duration::from_millis(500), writer.shutdown()).await;
    summary.duration_ms = started.elapsed().as_millis() as u64;
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negotiation_replies() {
        let mut p = Parser::new(80, 24);
        let (data, replies) = p.feed(&[b'h', IAC, WILL, OPT_ECHO, IAC, DO, 99, b'i', IAC, IAC]);
        assert_eq!(data, vec![b'h', b'i', IAC]);
        assert_eq!(replies, vec![IAC, DO, OPT_ECHO, IAC, WONT, 99]);
        // Same request again is not answered twice (no negotiation loops).
        let (_, replies) = p.feed(&[IAC, WILL, OPT_ECHO]);
        assert!(replies.is_empty());
    }

    #[test]
    fn resize_sends_naws_only_after_negotiation() {
        let mut p = Parser::new(80, 24);
        assert_eq!(p.resize(100, 40), None);
        p.feed(&[IAC, DO, OPT_NAWS]);
        assert_eq!(
            p.resize(120, 50).unwrap(),
            vec![IAC, SB, OPT_NAWS, 0, 120, 0, 50, IAC, SE]
        );
    }

    #[test]
    fn naws_and_terminal_type() {
        let mut p = Parser::new(100, 30);
        let (_, replies) = p.feed(&[IAC, DO, OPT_NAWS]);
        assert_eq!(
            replies,
            vec![IAC, WILL, OPT_NAWS, IAC, SB, OPT_NAWS, 0, 100, 0, 30, IAC, SE]
        );
        let (_, replies) = p.feed(&[IAC, SB, OPT_TTYPE, 1, IAC, SE]);
        assert_eq!(&replies[..4], &[IAC, SB, OPT_TTYPE, 0]);
        assert!(replies.windows(5).any(|w| w == b"XTERM"));
    }

    #[test]
    fn input_encoding() {
        assert_eq!(encode_input(b"ls\r"), b"ls\r\n");
        assert_eq!(encode_input(b"a\r\n"), b"a\r\n");
        assert_eq!(encode_input(&[IAC]), vec![IAC, IAC]);
    }

    #[tokio::test]
    async fn echo_session_and_cancel() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            s.write_all(b"welcome\r\n").await.unwrap();
            let mut buf = [0u8; 64];
            let n = s.read(&mut buf).await.unwrap();
            s.write_all(&buf[..n]).await.unwrap();
            tokio::time::sleep(Duration::from_secs(5)).await;
        });
        let out = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = out.clone();
        let cancel = crate::CancellationToken::new();
        let ctx = Ctx::new(cancel.clone(), move |e| {
            if let crate::TaskEvent::Output { data } = e {
                sink.lock().unwrap().extend(data);
            }
        });
        let (tx, rx) = mpsc::channel(8);
        let p = TelnetParams {
            host: "127.0.0.1".into(),
            port,
            ..Default::default()
        };
        let (_resize_tx, resize_rx) = mpsc::channel(4);
        let handle = tokio::spawn(async move { run(p, &ctx, rx, resize_rx).await });
        tokio::time::sleep(Duration::from_millis(200)).await;
        tx.send(b"ping\r".to_vec()).await.unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        cancel.cancel();
        let summary = tokio::time::timeout(Duration::from_secs(1), handle)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(summary.bytes_out, 6);
        let text = String::from_utf8(out.lock().unwrap().clone()).unwrap();
        assert!(text.contains("welcome"));
        assert!(text.contains("ping\r\n"));
    }
}
