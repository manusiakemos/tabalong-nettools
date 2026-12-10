//! End-to-end test against a real SSH server. Skipped unless configured:
//!
//! ```sh
//! NETKIT_SSH_TEST="127.0.0.1:47222:<user>:<private key path>:<expected host fingerprint>" \
//!   cargo test -p netkit --test ssh_live -- --ignored --nocapture
//! ```
//!
//! The server needs a shell and the `sftp` subsystem for that user.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use netkit::ssh::{BoxFuture, HostKeyInfo, HostKeyVerifier, SshConn, SshParams};
use netkit::{CancellationToken, Ctx, TaskEvent};
use serde_json::json;
use tokio::sync::mpsc;

struct Recorder {
    seen: Arc<Mutex<Vec<HostKeyInfo>>>,
    accept: bool,
}

impl HostKeyVerifier for Recorder {
    fn verify(&self, key: HostKeyInfo) -> BoxFuture<bool> {
        self.seen.lock().unwrap().push(key);
        let accept = self.accept;
        Box::pin(async move { accept })
    }
}

fn config() -> Option<(String, u16, String, String, String)> {
    let raw = std::env::var("NETKIT_SSH_TEST").ok()?;
    let parts: Vec<&str> = raw.splitn(5, ':').collect();
    Some((
        parts[0].into(),
        parts[1].parse().ok()?,
        parts[2].into(),
        std::fs::read_to_string(parts[3]).ok()?,
        parts[4].into(),
    ))
}

fn params(host: &str, port: u16, user: &str, key: &str) -> SshParams {
    serde_json::from_value(json!({
        "host": host, "port": port, "username": user,
        "auth": { "method": "key", "privateKey": key },
        "cols": 100, "rows": 30, "keepaliveSec": 0
    }))
    .unwrap()
}

#[tokio::test]
#[ignore = "needs NETKIT_SSH_TEST"]
async fn rejected_host_key_aborts() {
    let Some((host, port, user, key, _)) = config() else {
        return;
    };
    let ctx = Ctx::new(CancellationToken::new(), |_| {});
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (_tx, rx) = mpsc::channel(1);
    let (_rtx, rrx) = mpsc::channel(1);
    let err = netkit::ssh::run(
        params(&host, port, &user, &key),
        &ctx,
        rx,
        rrx,
        Arc::new(Recorder {
            seen: seen.clone(),
            accept: false,
        }),
        |_| panic!("must not connect"),
    )
    .await
    .unwrap_err();
    println!("rejected: {err}");
    assert!(err.to_string().contains("host key"), "{err}");
    assert_eq!(seen.lock().unwrap().len(), 1);
}

#[tokio::test]
#[ignore = "needs NETKIT_SSH_TEST"]
async fn shell_and_sftp_round_trip() {
    let Some((host, port, user, key, fingerprint)) = config() else {
        return;
    };
    let output = Arc::new(Mutex::new(Vec::<u8>::new()));
    let connected = Arc::new(Mutex::new(false));
    let (out, conn_flag) = (output.clone(), connected.clone());
    let cancel = CancellationToken::new();
    let ctx = Ctx::new(cancel.clone(), move |e| match e {
        TaskEvent::Output { data } => out.lock().unwrap().extend(data),
        TaskEvent::Connected { .. } => *conn_flag.lock().unwrap() = true,
        _ => {}
    });
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (tx, rx) = mpsc::channel(8);
    let (rtx, rrx) = mpsc::channel(8);
    let (conn_tx, mut conn_rx) = mpsc::unbounded_channel::<Arc<SshConn>>();
    let verifier = Arc::new(Recorder {
        seen: seen.clone(),
        accept: true,
    });
    let session = tokio::spawn({
        let p = params(&host, port, &user, &key);
        async move { netkit::ssh::run(p, &ctx, rx, rrx, verifier, move |c| drop(conn_tx.send(c))).await }
    });

    let conn = tokio::time::timeout(Duration::from_secs(10), conn_rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(*connected.lock().unwrap());
    assert_eq!(seen.lock().unwrap()[0].fingerprint, fingerprint);

    // Shell: run a command and see its output; resize must not break the session.
    rtx.send((120, 40)).await.unwrap();
    tx.send(b"stty size; echo netkit-$((40+2))\r".to_vec()).await.unwrap();
    let mut ok = false;
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let text = String::from_utf8_lossy(&output.lock().unwrap()).to_string();
        if text.contains("netkit-42") && text.contains("40 120") {
            ok = true;
            break;
        }
    }
    let text = String::from_utf8_lossy(&output.lock().unwrap()).to_string();
    assert!(ok, "shell output: {text}");

    // SFTP on the same connection.
    let home = conn.home().await.unwrap();
    let dir = netkit::ssh::join_path(&home, &format!("netkit-sftp-{}", std::process::id()));
    conn.mkdir(&dir).await.unwrap();
    let payload: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    let remote = netkit::ssh::join_path(&dir, "data.bin");
    let progress = Arc::new(Mutex::new(Vec::new()));
    let p2 = progress.clone();
    let sent = conn
        .upload(
            &mut &payload[..],
            payload.len() as u64,
            &remote,
            &CancellationToken::new(),
            move |d, t| p2.lock().unwrap().push((d, t)),
        )
        .await
        .unwrap();
    assert_eq!(sent, payload.len() as u64);
    assert_eq!(*progress.lock().unwrap().last().unwrap(), (sent, sent));

    let listed = conn.list(&dir).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, "data.bin");
    assert_eq!(listed[0].size, payload.len() as u64);
    assert_eq!(listed[0].kind, "file");

    let local = std::env::temp_dir().join(format!("netkit-download-{}.bin", std::process::id()));
    let target = local.clone();
    conn.download(
        &remote,
        move || Ok(tokio::fs::File::from_std(std::fs::File::create(&target)?)),
        &CancellationToken::new(),
        |_, _| {},
    )
    .await
    .unwrap();
    assert_eq!(std::fs::read(&local).unwrap(), payload);
    let _ = std::fs::remove_file(&local);

    // A missing remote file fails before the local writer is ever opened.
    let opened = Arc::new(Mutex::new(false));
    let flag = opened.clone();
    let missing = netkit::ssh::join_path(&dir, "missing.bin");
    let err = conn
        .download(
            &missing,
            move || {
                *flag.lock().unwrap() = true;
                Ok(Vec::<u8>::new())
            },
            &CancellationToken::new(),
            |_, _| {},
        )
        .await;
    assert!(err.is_err());
    assert!(
        !*opened.lock().unwrap(),
        "local file must not be opened for a missing remote file"
    );

    let renamed = netkit::ssh::join_path(&dir, "renamed.bin");
    conn.rename(&remote, &renamed).await.unwrap();
    assert!(
        conn.remove(&dir, true).await.is_err(),
        "non-empty dir must not be removed"
    );
    conn.remove(&renamed, false).await.unwrap();
    conn.remove(&dir, true).await.unwrap();
    assert!(!conn.list(&home).await.unwrap().iter().any(|e| e.path == dir));

    // Cancelling the task ends the shell and SFTP with it.
    cancel.cancel();
    let summary = tokio::time::timeout(Duration::from_secs(3), session)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    println!("summary: {summary:?}");
    assert_eq!(summary.auth_method, "key");
    assert_eq!(summary.host_key_fingerprint, fingerprint);
    assert!(summary.bytes_in > 0 && summary.bytes_out > 0);
    assert!(conn.list(&home).await.is_err(), "SFTP must stop when the session ends");
}
