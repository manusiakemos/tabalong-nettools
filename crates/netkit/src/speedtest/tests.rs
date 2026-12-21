use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::*;
use crate::{CancellationToken, TaskEvent};

fn ctx() -> (Ctx, Arc<Mutex<Vec<TaskEvent>>>) {
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    (
        Ctx::new(CancellationToken::new(), move |e| sink.lock().unwrap().push(e)),
        events,
    )
}

fn items(events: &Mutex<Vec<TaskEvent>>, phase: &str) -> usize {
    events
        .lock()
        .unwrap()
        .iter()
        .filter(|e| matches!(e, TaskEvent::Item { data } if data["phase"] == phase))
        .count()
}

fn logs(events: &Mutex<Vec<TaskEvent>>) -> Vec<String> {
    events
        .lock()
        .unwrap()
        .iter()
        .filter_map(|e| match e {
            TaskEvent::Log { message } => Some(message.clone()),
            _ => None,
        })
        .collect()
}

const BIG: usize = 4 * 1024 * 1024;

/// Keep-alive HTTP/1.1 server: `GET /big` sends 4 MiB, `GET /tiny` 10 bytes,
/// `GET /redirect` a 302, `POST /limited` answers 413 above 1 MB, `POST
/// /strict` always 413; everything else drains the body and answers 200.
async fn http_server() -> u16 {
    util::raise_fd_limit();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((s, _)) = listener.accept().await else {
                tokio::time::sleep(Duration::from_millis(10)).await;
                continue;
            };
            tokio::spawn(serve_http(s));
        }
    });
    port
}

async fn serve_http(mut s: TcpStream) {
    let mut buf = Vec::new();
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        let head_end = loop {
            if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break i + 4;
            }
            match s.read(&mut chunk).await {
                Ok(0) | Err(_) => return,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
            }
        };
        let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
        buf.drain(..head_end);
        let mut lines = head.lines();
        let mut first = lines.next().unwrap_or_default().split_whitespace();
        let method = first.next().unwrap_or_default().to_string();
        let path = first.next().unwrap_or_default().to_string();
        let len: usize = lines
            .filter_map(|l| l.split_once(':'))
            .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
            .and_then(|(_, v)| v.trim().parse().ok())
            .unwrap_or(0);
        if (path == "/limited" && len > 1_000_000) || (path == "/strict" && len > 0) {
            let _ = s
                .write_all(b"HTTP/1.1 413 Payload Too Large\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await;
            // Linger like nginx: closing with unread data resets the
            // connection, and Windows then discards the 413.
            let _ = s.shutdown().await;
            let drain = async { while matches!(s.read(&mut chunk).await, Ok(1..)) {} };
            let _ = tokio::time::timeout(Duration::from_secs(2), drain).await;
            return;
        }
        let mut left = len;
        let take = left.min(buf.len());
        buf.drain(..take);
        left -= take;
        while left > 0 {
            match s.read(&mut chunk).await {
                Ok(0) | Err(_) => return,
                Ok(n) if n > left => {
                    buf.extend_from_slice(&chunk[left..n]);
                    left = 0;
                }
                Ok(n) => left -= n,
            }
        }
        let written = match (method.as_str(), path.as_str()) {
            ("GET", "/big") => {
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {BIG}\r\n\r\n");
                let mut r = s.write_all(head.as_bytes()).await;
                let zeros = vec![0u8; 64 * 1024];
                for _ in 0..BIG / zeros.len() {
                    if r.is_err() {
                        break;
                    }
                    r = s.write_all(&zeros).await;
                }
                r
            }
            ("GET", "/tiny") => {
                s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\n0123456789")
                    .await
            }
            ("GET", "/redirect") => {
                s.write_all(b"HTTP/1.1 302 Found\r\nLocation: /big\r\nContent-Length: 0\r\n\r\n")
                    .await
            }
            _ => s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n").await,
        };
        if written.is_err() {
            return;
        }
    }
}

fn http_params(port: u16, download: &str, upload: &str) -> SpeedtestParams {
    let url = |path: &str| {
        if path.is_empty() {
            String::new()
        } else {
            format!("http://127.0.0.1:{port}{path}")
        }
    };
    SpeedtestParams {
        protocol: Protocol::Http,
        server: "local".into(),
        download_url: url(download),
        upload_url: url(upload),
        ping_url: url("/ping"),
        streams: 2,
        duration_sec: 2,
        ..Default::default()
    }
}

#[test]
fn enforces_limits() {
    let mut p = SpeedtestParams {
        streams: 0,
        ..Default::default()
    };
    assert!(matches!(Limits::parse(&p), Err(Error::InvalidParams(_))));
    p.streams = MAX_STREAMS + 1;
    assert!(Limits::parse(&p).is_err());
    p.streams = MAX_STREAMS;
    p.duration_sec = MAX_DURATION_SEC + 1;
    assert!(Limits::parse(&p).is_err());
    p.duration_sec = 0;
    assert!(Limits::parse(&p).is_err());
    p.duration_sec = MAX_DURATION_SEC;
    p.max_mb = MAX_CAP_MB + 1;
    assert!(Limits::parse(&p).is_err());
    p.max_mb = 5;
    let l = Limits::parse(&p).unwrap();
    assert_eq!(l.cap, Some(5_000_000));
    p.ping = false;
    p.download = false;
    p.upload = false;
    assert!(Limits::parse(&p).is_err());
}

#[test]
fn payload_slices_stay_in_bounds() {
    for i in [0, 1, 7, 15, 16, 1000] {
        assert_eq!(payload_slice(i, 64 * 1024).len(), 64 * 1024);
        assert_eq!(payload_slice(i, 128 * 1024).len(), 128 * 1024);
    }
    assert_eq!(payload_slice(3, 10 * 1024 * 1024).len(), PAYLOAD_LEN);
    assert_ne!(random_u64(), random_u64());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn http_measures_ping_download_and_upload() {
    let port = http_server().await;
    let (ctx, events) = ctx();
    let s = run(http_params(port, "/big", "/up"), &ctx).await.unwrap();
    let ping = s.ping.unwrap();
    assert_eq!(ping.method, "http");
    assert_eq!((ping.sent, ping.received), (PING_COUNT, PING_COUNT));
    let dl = s.download.unwrap();
    assert!(dl.mbps.unwrap() > 0.0, "{dl:?}");
    assert!(dl.error.is_none(), "{dl:?}");
    let ul = s.upload.unwrap();
    assert!(ul.mbps.unwrap() > 0.0, "{ul:?}");
    assert!(ul.error.is_none(), "{ul:?}");
    assert_eq!(s.bytes_total, dl.bytes + ul.bytes);
    assert_eq!(s.ip, "127.0.0.1");
    assert_eq!(items(&events, "ping"), PING_COUNT as usize);
    assert!(items(&events, "download") >= 4);
    assert!(items(&events, "upload") >= 4);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn http_rejects_tiny_files_and_redirects() {
    let port = http_server().await;
    let (ctx, _) = ctx();
    let mut p = http_params(port, "/tiny", "");
    p.ping = false;
    let err = run(p, &ctx).await.unwrap_err().to_string();
    assert!(err.contains("only 10 bytes"), "{err}");

    let mut p = http_params(port, "/redirect", "");
    p.ping = false;
    let err = run(p, &ctx).await.unwrap_err().to_string();
    assert!(err.contains("redirects to /big"), "{err}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn http_upload_shrinks_bodies_after_413() {
    let port = http_server().await;
    let (ctx, events) = ctx();
    let mut p = http_params(port, "", "/limited");
    p.ping = false;
    p.download = false;
    let s = run(p, &ctx).await.unwrap();
    let ul = s.upload.unwrap();
    assert!(ul.mbps.is_some() && ul.error.is_none(), "{ul:?}");
    assert!(
        logs(&events).iter().any(|l| l.contains("refused")),
        "{:?}",
        logs(&events)
    );

    let mut p = http_params(port, "", "/strict");
    p.ping = false;
    p.download = false;
    let err = run(p, &ctx).await.unwrap_err().to_string();
    assert!(err.contains("413"), "{err}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn http_skips_upload_without_url_and_stops_at_cap() {
    let port = http_server().await;
    let (ctx, events) = ctx();
    let mut p = http_params(port, "/big", "");
    p.ping = false;
    p.duration_sec = 10;
    p.max_mb = 1;
    let s = run(p, &ctx).await.unwrap();
    assert!(s.upload.is_none());
    let dl = s.download.unwrap();
    assert!(dl.bytes >= 1_000_000, "{dl:?}");
    // Only chunks already in flight may exceed the cap.
    assert!(dl.bytes < 1_000_000 + 2 * 1024 * 1024, "{dl:?}");
    assert!(dl.duration_ms < 5000.0, "{dl:?}");
    assert!(logs(&events).iter().any(|l| l.contains("upload test is skipped")));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn http_stops_quickly_when_cancelled() {
    let port = http_server().await;
    let (ctx, _) = ctx();
    let cancel = ctx.cancel.clone();
    let mut p = http_params(port, "/big", "/up");
    p.ping = false;
    p.duration_sec = MAX_DURATION_SEC;
    let started = std::time::Instant::now();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        cancel.cancel();
    });
    let s = run(p, &ctx).await.unwrap();
    assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
    assert!(s.upload.is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn http_ping_stops_quickly_when_the_server_is_silent() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((s, _)) = listener.accept().await {
            held.push(s);
        }
    });
    let (ctx, _) = ctx();
    let cancel = ctx.cancel.clone();
    let mut p = http_params(port, "", "");
    p.download = false;
    p.upload = false;
    let started = std::time::Instant::now();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        cancel.cancel();
    });
    run(p, &ctx).await.unwrap();
    assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
}

#[tokio::test]
async fn http_rejects_credentials_in_urls() {
    let url = "http://user:secret@127.0.0.1/file";
    for key in 0..3 {
        let mut p = http_params(80, "/big", "/up");
        match key {
            0 => p.download_url = url.into(),
            1 => p.upload_url = url.into(),
            _ => p.ping_url = url.into(),
        }
        let (ctx, _) = ctx();
        let err = run(p, &ctx).await.unwrap_err();
        assert!(matches!(err, Error::InvalidParams(_)), "{err}");
        let err = err.to_string();
        assert!(
            err.contains("user name or password") && !err.contains("secret"),
            "{err}"
        );
    }
}

#[derive(Clone, Copy)]
enum Fake {
    Normal,
    Busy,
    TooManyStreams,
}

/// iperf3 server double following the state machine of iperf_server_api.c.
/// It checks the cookie on every data connection and the stream ids in the
/// client's results, and answers like a Linux server (with retransmits).
async fn fake_iperf3(mode: Fake) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((ctrl, _)) = listener.accept().await else { return };
            if fake_session(ctrl, &listener, mode).await.is_err() {
                continue;
            }
        }
    });
    port
}

async fn read_json_frame(s: &mut TcpStream) -> std::io::Result<serde_json::Value> {
    let mut len = [0u8; 4];
    s.read_exact(&mut len).await?;
    let mut buf = vec![0u8; u32::from_be_bytes(len) as usize];
    s.read_exact(&mut buf).await?;
    Ok(serde_json::from_slice(&buf).unwrap())
}

async fn write_json_frame(s: &mut TcpStream, v: &serde_json::Value) -> std::io::Result<()> {
    let text = v.to_string();
    s.write_all(&(text.len() as u32).to_be_bytes()).await?;
    s.write_all(text.as_bytes()).await
}

async fn fake_session(mut ctrl: TcpStream, listener: &TcpListener, mode: Fake) -> std::io::Result<()> {
    match mode {
        Fake::Busy => return ctrl.write_all(&[0xff]).await,
        Fake::TooManyStreams => {
            let mut cookie = [0u8; 37];
            ctrl.read_exact(&mut cookie).await?;
            let mut msg = vec![0xfe];
            msg.extend_from_slice(&6i32.to_be_bytes());
            msg.extend_from_slice(&0i32.to_be_bytes());
            return ctrl.write_all(&msg).await;
        }
        Fake::Normal => {}
    }
    let mut cookie = [0u8; 37];
    ctrl.read_exact(&mut cookie).await?;
    assert_eq!(cookie[36], 0);
    assert!(
        cookie[..36]
            .iter()
            .all(|c| b"abcdefghijklmnopqrstuvwxyz234567".contains(c))
    );
    ctrl.write_all(&[9]).await?;
    let params = read_json_frame(&mut ctrl).await?;
    assert_eq!(params["tcp"], true);
    let parallel = params["parallel"].as_u64().unwrap() as usize;
    let reverse = params["reverse"] == true;
    ctrl.write_all(&[10]).await?;
    let mut data = Vec::new();
    for _ in 0..parallel {
        let (mut s, _) = listener.accept().await?;
        let mut c = [0u8; 37];
        s.read_exact(&mut c).await?;
        assert_eq!(c, cookie, "data stream cookie");
        data.push(s);
    }
    ctrl.write_all(&[1]).await?;
    ctrl.write_all(&[2]).await?;
    let stop = Arc::new(AtomicBool::new(false));
    let received = Arc::new(AtomicU64::new(0));
    let tasks: Vec<_> = data
        .into_iter()
        .map(|mut s| {
            let stop = stop.clone();
            let received = received.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 64 * 1024];
                while !stop.load(Ordering::Relaxed) {
                    let r = if reverse {
                        s.write_all(&buf).await.map(|_| 0)
                    } else {
                        s.read(&mut buf).await
                    };
                    match r {
                        Ok(n) if reverse || n > 0 => {
                            received.fetch_add(n as u64, Ordering::Relaxed);
                        }
                        _ => return,
                    }
                }
            })
        })
        .collect();
    let mut state = [0u8; 1];
    ctrl.read_exact(&mut state).await?;
    assert_eq!(state[0], 4, "TEST_END");
    stop.store(true, Ordering::Relaxed);
    for t in tasks {
        t.abort();
    }
    ctrl.write_all(&[13]).await?;
    let ours = read_json_frame(&mut ctrl).await?;
    let ids: Vec<u64> = ours["streams"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_u64().unwrap())
        .collect();
    let expected: Vec<u64> = (0..parallel as u64).map(|i| if i == 0 { 1 } else { i + 2 }).collect();
    assert_eq!(ids, expected, "stream ids");
    let bytes = received.load(Ordering::Relaxed).max(1) / parallel as u64;
    let streams: Vec<serde_json::Value> = expected
        .iter()
        .map(|id| {
            json_stream(
                *id,
                if reverse { 1_000_000 } else { bytes },
                if reverse { 5 } else { -1 },
            )
        })
        .collect();
    write_json_frame(
        &mut ctrl,
        &serde_json::json!({
            "cpu_util_total": 1.0,
            "cpu_util_user": 0.5,
            "cpu_util_system": 0.5,
            "sender_has_retransmits": if reverse { 1 } else { -1 },
            "streams": streams,
        }),
    )
    .await?;
    ctrl.write_all(&[14]).await?;
    ctrl.read_exact(&mut state).await?;
    assert_eq!(state[0], 16, "IPERF_DONE");
    Ok(())
}

fn json_stream(id: u64, bytes: u64, retransmits: i64) -> serde_json::Value {
    serde_json::json!({
        "id": id, "bytes": bytes, "retransmits": retransmits, "jitter": 0, "errors": 0,
        "omitted_errors": 0, "packets": 0, "omitted_packets": 0, "start_time": 0, "end_time": 1.0,
    })
}

fn iperf_params(port: u16) -> SpeedtestParams {
    SpeedtestParams {
        protocol: Protocol::Iperf3,
        host: "127.0.0.1".into(),
        port,
        streams: 3,
        duration_sec: 1,
        ..Default::default()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn iperf3_runs_download_and_upload() {
    let port = fake_iperf3(Fake::Normal).await;
    let (ctx, events) = ctx();
    let s = run(iperf_params(port), &ctx).await.unwrap();
    let dl = s.download.unwrap();
    assert!(dl.error.is_none(), "{dl:?}");
    assert!(dl.mbps.unwrap() > 0.0);
    // 3 streams x 5 retransmits reported by the (sending) server.
    assert_eq!(dl.retransmits, Some(15));
    let ul = s.upload.unwrap();
    assert!(ul.error.is_none(), "{ul:?}");
    assert!(ul.mbps.unwrap() > 0.0);
    assert_eq!(ul.retransmits, None);
    // ICMP where the platform allows it, else the TCP connect times.
    let ping = s.ping.unwrap();
    assert!(ping.received > 0, "{ping:?}");
    assert!(items(&events, "download") >= 2);
    assert!(items(&events, "upload") >= 2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn iperf3_reports_busy_and_server_errors() {
    let (ctx, _) = ctx();
    let mut p = iperf_params(fake_iperf3(Fake::Busy).await);
    p.ping = false;
    p.upload = false;
    let err = run(p, &ctx).await.unwrap_err().to_string();
    assert!(err.contains("busy"), "{err}");

    let mut p = iperf_params(fake_iperf3(Fake::TooManyStreams).await);
    p.ping = false;
    p.upload = false;
    let err = run(p, &ctx).await.unwrap_err().to_string();
    assert!(err.contains("parallel streams"), "{err}");
}

/// Against a real server: `iperf3 -s` on this machine, then
/// `cargo test -p netkit -- --ignored real_iperf3`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs `iperf3 -s` on 127.0.0.1:5201"]
async fn real_iperf3_server() {
    let (ctx, _) = ctx();
    let mut p = iperf_params(5201);
    p.duration_sec = 2;
    let s = run(p, &ctx).await.unwrap();
    let dl = s.download.unwrap();
    let ul = s.upload.unwrap();
    assert!(dl.error.is_none() && ul.error.is_none(), "{dl:?} {ul:?}");
    assert!(dl.mbps.unwrap() > 0.0 && ul.mbps.unwrap() > 0.0);
}
