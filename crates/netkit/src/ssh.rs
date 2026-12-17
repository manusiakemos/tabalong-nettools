//! Interactive SSH shell plus SFTP on the same connection.
//!
//! Host key trust is decided outside this crate: [`run`] calls a
//! [`HostKeyVerifier`] (the app checks its known-hosts table and asks the
//! user). Saved credentials are also resolved by the caller, so this module
//! only ever sees a password or a private key for the duration of one session.

use std::future::Future;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use russh::client::{self, Handle};
use russh::keys::{HashAlg, PrivateKeyWithHashAlg, PublicKeyOrCertificate, decode_secret_key};
use russh::{ChannelMsg, Disconnect};
use russh_sftp::client::SftpSession;
use russh_sftp::protocol::{FileType, OpenFlags};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{OnceCell, mpsc};
use tokio_util::sync::CancellationToken;

use crate::util::{self, TcpOutcome};
use crate::{Ctx, Error, Result};

/// How long the user has to answer a host key question.
pub const HOST_KEY_TIMEOUT: Duration = Duration::from_secs(120);
/// [`exec_once`]: time for the banner, key exchange and authentication,
/// on top of the TCP connect timeout and the host key question.
const LOGIN_SLACK: Duration = Duration::from_secs(30);
const TRANSFER_CHUNK: usize = 64 * 1024;
const PROGRESS_EVERY: Duration = Duration::from_millis(100);

#[derive(Clone, Deserialize)]
#[serde(tag = "method", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SshAuth {
    Password {
        password: String,
    },
    Key {
        private_key: String,
        passphrase: Option<String>,
    },
}

impl SshAuth {
    pub fn method(&self) -> &'static str {
        match self {
            SshAuth::Password { .. } => "password",
            SshAuth::Key { .. } => "key",
        }
    }
}

impl std::fmt::Debug for SshAuth {
    // Never print secrets, not even in debug logs.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SshAuth::{}", self.method())
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshParams {
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    pub username: String,
    pub auth: SshAuth,
    #[serde(default = "default_timeout")]
    pub timeout_ms: u64,
    #[serde(default = "default_cols")]
    pub cols: u16,
    #[serde(default = "default_rows")]
    pub rows: u16,
    #[serde(default = "default_keepalive")]
    pub keepalive_sec: u64,
}

fn default_port() -> u16 {
    22
}
fn default_timeout() -> u64 {
    10_000
}
fn default_cols() -> u16 {
    80
}
fn default_rows() -> u16 {
    24
}
fn default_keepalive() -> u64 {
    30
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SshSummary {
    pub ip: String,
    pub port: u16,
    pub username: String,
    pub auth_method: String,
    pub host_key_fingerprint: String,
    pub server_version: Option<String>,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub duration_ms: u64,
}

/// The server's host key as shown to the user.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HostKeyInfo {
    pub host: String,
    pub port: u16,
    pub algorithm: String,
    /// `SHA256:...`, the format `ssh-keygen -l` prints.
    pub fingerprint: String,
    /// The key in OpenSSH `authorized_keys` form, for storing in known hosts.
    #[serde(skip)]
    pub openssh: String,
}

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Decides whether a host key is trusted. Returns `false` to abort the connection.
pub trait HostKeyVerifier: Send + Sync {
    fn verify(&self, key: HostKeyInfo) -> BoxFuture<bool>;
}

/// Window size updates from the terminal.
pub type ResizeRx = mpsc::Receiver<(u16, u16)>;

/// Describes a host key; certificates are identified by their signed key.
pub fn host_key_info(host: &str, port: u16, key: &PublicKeyOrCertificate) -> HostKeyInfo {
    let (algorithm, fingerprint, openssh) = match key {
        PublicKeyOrCertificate::PublicKey { key, .. } => (
            key.algorithm().as_str().to_string(),
            key.fingerprint(HashAlg::Sha256).to_string(),
            key.to_openssh().unwrap_or_default(),
        ),
        PublicKeyOrCertificate::Certificate(cert) => (
            cert.algorithm().as_str().to_string(),
            cert.public_key().fingerprint(HashAlg::Sha256).to_string(),
            cert.to_openssh().unwrap_or_default(),
        ),
    };
    HostKeyInfo {
        host: host.to_string(),
        port,
        algorithm,
        fingerprint,
        openssh,
    }
}

struct Client {
    host: String,
    port: u16,
    verifier: Arc<dyn HostKeyVerifier>,
    accepted: Arc<Mutex<Option<String>>>,
}

impl client::Handler for Client {
    type Error = russh::Error;

    async fn check_server_key(&mut self, key: &PublicKeyOrCertificate) -> std::result::Result<bool, Self::Error> {
        let info = host_key_info(&self.host, self.port, key);
        let fingerprint = info.fingerprint.clone();
        let ok = self.verifier.verify(info).await;
        if ok {
            *self.accepted.lock().unwrap_or_else(|p| p.into_inner()) = Some(fingerprint);
        }
        Ok(ok)
    }
}

/// Algorithm name and SHA-256 fingerprint of a private key, after checking it
/// can be decrypted with `passphrase`. Used when a key is saved.
pub fn inspect_private_key(private_key: &str, passphrase: Option<&str>) -> Result<(String, String)> {
    let key = decode_key(private_key, passphrase)?;
    Ok((
        key.algorithm().as_str().to_string(),
        key.public_key().fingerprint(HashAlg::Sha256).to_string(),
    ))
}

fn decode_key(private_key: &str, passphrase: Option<&str>) -> Result<russh::keys::PrivateKey> {
    let passphrase = passphrase.filter(|p| !p.is_empty());
    decode_secret_key(private_key.trim(), passphrase).map_err(|e| {
        let msg = e.to_string();
        if passphrase.is_none() && msg.to_ascii_lowercase().contains("encrypt") {
            Error::InvalidParams("the private key is encrypted; enter its passphrase".into())
        } else {
            Error::InvalidParams(format!("cannot read the private key: {msg}"))
        }
    })
}

/// A live SSH connection that SFTP operations run on.
pub struct SshConn {
    handle: Handle<Client>,
    sftp: OnceCell<Arc<SftpSession>>,
    /// Cancelled when the shell ends, so SFTP work stops with it.
    pub closed: CancellationToken,
}

async fn sftp_err<T>(r: std::result::Result<T, russh_sftp::client::error::Error>) -> Result<T> {
    r.map_err(|e| Error::Other(e.to_string()))
}

impl SshConn {
    async fn session(&self) -> Result<Arc<SftpSession>> {
        if self.closed.is_cancelled() {
            return Err(Error::Other("the SSH session has ended".into()));
        }
        self.sftp
            .get_or_try_init(|| async {
                let channel = self
                    .handle
                    .channel_open_session()
                    .await
                    .map_err(|e| Error::Other(format!("SFTP: {e}")))?;
                channel
                    .request_subsystem(true, "sftp")
                    .await
                    .map_err(|e| Error::Other(format!("SFTP: {e}")))?;
                let session = SftpSession::new(channel.into_stream())
                    .await
                    .map_err(|e| Error::Other(format!("the server does not offer SFTP: {e}")))?;
                Ok(Arc::new(session))
            })
            .await
            .cloned()
    }

    pub async fn home(&self) -> Result<String> {
        let s = self.session().await?;
        sftp_err(s.canonicalize(".").await).await
    }

    pub async fn list(&self, path: &str) -> Result<Vec<SftpEntry>> {
        let s = self.session().await?;
        let mut entries: Vec<SftpEntry> = sftp_err(s.read_dir(path).await)
            .await?
            .filter_map(|e| {
                let name = e.file_name();
                if name == "." || name == ".." {
                    return None;
                }
                let meta = e.metadata();
                Some(SftpEntry {
                    path: join_path(path, &name),
                    kind: match e.file_type() {
                        FileType::Dir => "dir",
                        FileType::File => "file",
                        FileType::Symlink => "symlink",
                        _ => "other",
                    },
                    size: meta.size.unwrap_or(0),
                    modified: meta.mtime.map(|t| u64::from(t) * 1000),
                    permissions: meta.permissions.map(permission_string).unwrap_or_default(),
                    name,
                })
            })
            .collect();
        entries.sort_by(|a, b| {
            (a.kind != "dir")
                .cmp(&(b.kind != "dir"))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        Ok(entries)
    }

    pub async fn mkdir(&self, path: &str) -> Result<()> {
        let s = self.session().await?;
        sftp_err(s.create_dir(path).await).await
    }

    pub async fn rename(&self, from: &str, to: &str) -> Result<()> {
        let s = self.session().await?;
        sftp_err(s.rename(from, to).await).await
    }

    pub async fn remove(&self, path: &str, is_dir: bool) -> Result<()> {
        let s = self.session().await?;
        if is_dir {
            sftp_err(s.remove_dir(path).await).await
        } else {
            sftp_err(s.remove_file(path).await).await
        }
    }

    /// Copies a remote file into the writer that `open_out` returns. The
    /// remote file is opened first, so a missing or unreadable remote file
    /// never touches the local one. Returns bytes copied.
    pub async fn download<W: AsyncWrite + Unpin>(
        &self,
        remote: &str,
        open_out: impl FnOnce() -> Result<W>,
        cancel: &CancellationToken,
        progress: impl FnMut(u64, u64),
    ) -> Result<u64> {
        let s = self.session().await?;
        let total = sftp_err(s.metadata(remote).await).await?.size.unwrap_or(0);
        let mut file = sftp_err(s.open(remote).await).await?;
        let mut out = open_out()?;
        let done = copy(&mut file, &mut out, total, cancel, &self.closed, progress).await?;
        out.flush().await?;
        Ok(done)
    }

    /// Copies `input` (`total` bytes) to a new or truncated remote file.
    pub async fn upload<R: AsyncRead + Unpin>(
        &self,
        input: &mut R,
        total: u64,
        remote: &str,
        cancel: &CancellationToken,
        progress: impl FnMut(u64, u64),
    ) -> Result<u64> {
        let s = self.session().await?;
        let mut file = sftp_err(
            s.open_with_flags(remote, OpenFlags::CREATE | OpenFlags::TRUNCATE | OpenFlags::WRITE)
                .await,
        )
        .await?;
        let done = copy(input, &mut file, total, cancel, &self.closed, progress).await?;
        file.shutdown().await?;
        Ok(done)
    }

    /// Runs one command on its own channel (no PTY), next to the interactive
    /// shell. Used by the AI assistant: output is collected up to `max_output`
    /// bytes per stream, and the channel is closed after `timeout`, on cancel,
    /// or when the session ends.
    pub async fn exec(
        &self,
        command: &str,
        timeout: Duration,
        max_output: usize,
        cancel: &CancellationToken,
    ) -> Result<ExecOutput> {
        if self.closed.is_cancelled() {
            return Err(Error::Other("the SSH session has ended".into()));
        }
        let started = Instant::now();
        let deadline = tokio::time::sleep(timeout);
        tokio::pin!(deadline);
        let mut out = ExecOutput::default();

        // Opening the channel and the exec request are bounded too: a server
        // that never answers must not hang the call.
        let open = async {
            let channel = self.handle.channel_open_session().await?;
            channel.exec(true, command).await?;
            // Nothing is ever typed here: a program that reads stdin (a
            // dpkg config prompt, `cat` without a file) gets end of input
            // instead of waiting until the timeout.
            channel.eof().await?;
            Ok::<_, russh::Error>(channel)
        };
        let mut channel = tokio::select! {
            r = open => r.map_err(|e| Error::Other(format!("exec: {e}")))?,
            _ = &mut deadline => {
                out.timed_out = true;
                out.duration_ms = started.elapsed().as_millis() as u64;
                return Ok(out);
            }
            _ = cancel.cancelled() => {
                out.cancelled = true;
                out.duration_ms = started.elapsed().as_millis() as u64;
                return Ok(out);
            }
            _ = self.closed.cancelled() => return Err(Error::Other("the SSH session has ended".into())),
        };

        // bytes first, decoded once at the end, so UTF-8 split across packets stays intact
        let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
        let mut stopped = false;
        loop {
            tokio::select! {
                msg = channel.wait() => match msg {
                    Some(ChannelMsg::Data { data }) => push_capped(&mut stdout, &data, max_output, &mut out.truncated),
                    Some(ChannelMsg::ExtendedData { data, .. }) => {
                        push_capped(&mut stderr, &data, max_output, &mut out.truncated)
                    }
                    Some(ChannelMsg::ExitStatus { exit_status }) => out.exit_code = Some(exit_status),
                    Some(ChannelMsg::ExitSignal { signal_name, .. }) => out.signal = Some(format!("{signal_name:?}")),
                    // the server refused the exec request (e.g. network gear without a shell)
                    Some(ChannelMsg::Failure) => {
                        let _ = channel.close().await;
                        return Err(Error::Other("the server refused to run commands on a separate channel".into()));
                    }
                    Some(ChannelMsg::Close) | None => break,
                    Some(_) => {}
                },
                _ = &mut deadline => {
                    out.timed_out = true;
                    stopped = true;
                    break;
                }
                _ = cancel.cancelled() => {
                    out.cancelled = true;
                    stopped = true;
                    break;
                }
                _ = self.closed.cancelled() => return Err(Error::Other("the SSH session has ended".into())),
            }
        }
        if stopped {
            // Without a PTY, closing the channel alone does not stop the
            // process; servers that honour signal requests kill it now.
            let _ = channel.signal(russh::Sig::KILL).await;
        }
        let _ = channel.close().await;
        out.stdout = String::from_utf8_lossy(&stdout).into_owned();
        out.stderr = String::from_utf8_lossy(&stderr).into_owned();
        out.duration_ms = started.elapsed().as_millis() as u64;
        Ok(out)
    }
}

/// Result of [`SshConn::exec`]. Output is decoded as UTF-8 (lossy).
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecOutput {
    pub stdout: String,
    pub stderr: String,
    /// `None` when the command was killed by a signal, timed out, or was cancelled
    pub exit_code: Option<u32>,
    pub signal: Option<String>,
    pub timed_out: bool,
    pub cancelled: bool,
    /// some output was dropped because it exceeded the limit
    pub truncated: bool,
    pub duration_ms: u64,
}

fn push_capped(buf: &mut Vec<u8>, data: &[u8], max: usize, truncated: &mut bool) {
    let room = max.saturating_sub(buf.len());
    if data.len() > room {
        *truncated = true;
    }
    buf.extend_from_slice(&data[..data.len().min(room)]);
}

async fn copy<R, W>(
    input: &mut R,
    out: &mut W,
    total: u64,
    cancel: &CancellationToken,
    closed: &CancellationToken,
    mut progress: impl FnMut(u64, u64),
) -> Result<u64>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut buf = vec![0u8; TRANSFER_CHUNK];
    let mut done = 0u64;
    let mut last = Instant::now();
    progress(0, total);
    loop {
        let n = tokio::select! {
            r = input.read(&mut buf) => r?,
            _ = cancel.cancelled() => return Err(Error::Cancelled),
            _ = closed.cancelled() => return Err(Error::Other("the SSH session has ended".into())),
        };
        if n == 0 {
            break;
        }
        tokio::select! {
            r = out.write_all(&buf[..n]) => r?,
            _ = cancel.cancelled() => return Err(Error::Cancelled),
            _ = closed.cancelled() => return Err(Error::Other("the SSH session has ended".into())),
        }
        done += n as u64;
        if last.elapsed() >= PROGRESS_EVERY {
            last = Instant::now();
            progress(done, total.max(done));
        }
    }
    progress(done, total.max(done));
    Ok(done)
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SftpEntry {
    pub name: String,
    pub path: String,
    pub kind: &'static str,
    pub size: u64,
    pub modified: Option<u64>,
    pub permissions: String,
}

/// `rwxr-xr-x` from a Unix mode.
pub fn permission_string(mode: u32) -> String {
    let bits = [
        (0o400, 'r'),
        (0o200, 'w'),
        (0o100, 'x'),
        (0o040, 'r'),
        (0o020, 'w'),
        (0o010, 'x'),
        (0o004, 'r'),
        (0o002, 'w'),
        (0o001, 'x'),
    ];
    bits.iter().map(|&(b, c)| if mode & b != 0 { c } else { '-' }).collect()
}

/// Joins a remote directory and a name with `/` (SFTP paths are always `/`-separated).
pub fn join_path(dir: &str, name: &str) -> String {
    if dir.is_empty() || dir == "." {
        name.to_string()
    } else if dir.ends_with('/') {
        format!("{dir}{name}")
    } else {
        format!("{dir}/{name}")
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// A logged-in session, before any channel is opened.
struct Session {
    handle: Handle<Client>,
    ip: IpAddr,
    username: String,
    /// SHA-256 fingerprint of the accepted host key
    fingerprint: String,
}

/// Connects, verifies the host key and authenticates.
async fn connect(p: &SshParams, ctx: &Ctx, verifier: Arc<dyn HostKeyVerifier>) -> Result<Session> {
    let username = p.username.trim().to_string();
    if username.is_empty() {
        return Err(Error::InvalidParams("username is required".into()));
    }
    if p.port == 0 {
        return Err(Error::InvalidParams("port must be 1-65535".into()));
    }
    let host = util::clean_host(&p.host);
    let ip = util::resolve_host(&p.host, &ctx.cancel).await?;
    let addr = SocketAddr::new(ip, p.port);
    let timeout = Duration::from_millis(p.timeout_ms.clamp(1000, 60_000));
    let stream = match util::tcp_probe(addr, timeout, &ctx.cancel).await {
        TcpOutcome::Open(_, s) => s,
        TcpOutcome::Refused(_) => return Err(Error::Other(format!("connection refused by {addr}"))),
        TcpOutcome::Timeout => return Err(Error::Other(format!("connection to {addr} timed out"))),
        TcpOutcome::Cancelled => return Err(Error::Cancelled),
        TcpOutcome::Failed(e) => return Err(Error::Other(format!("{addr}: {e}"))),
    };
    let _ = stream.set_nodelay(true);
    ctx.log(format!("connected to {addr}"));

    let config = Arc::new(client::Config {
        inactivity_timeout: None,
        keepalive_interval: (p.keepalive_sec > 0).then(|| Duration::from_secs(p.keepalive_sec.clamp(5, 600))),
        keepalive_max: 3,
        ..Default::default()
    });
    let accepted = Arc::new(Mutex::new(None));
    let handler = Client {
        host: host.clone(),
        port: p.port,
        verifier,
        accepted: accepted.clone(),
    };
    // The host key question can take as long as the user needs (bounded by the
    // verifier), so only cancellation stops this step.
    let mut handle = tokio::select! {
        r = client::connect_stream(config, stream, handler) => r.map_err(|e| {
            if accepted.lock().map(|a| a.is_none()).unwrap_or(true) {
                Error::Other(format!("host key not accepted ({e})"))
            } else {
                Error::Other(e.to_string())
            }
        })?,
        _ = ctx.cancel.cancelled() => return Err(Error::Cancelled),
    };

    let auth = tokio::select! {
        r = authenticate(&mut handle, &username, &p.auth) => r?,
        _ = ctx.cancel.cancelled() => return Err(Error::Cancelled),
    };
    if !auth.success() {
        let allowed = match auth {
            russh::client::AuthResult::Failure { remaining_methods, .. } => remaining_methods
                .iter()
                .map(<&str>::from)
                .collect::<Vec<_>>()
                .join(", "),
            _ => String::new(),
        };
        let _ = handle.disconnect(Disconnect::ByApplication, "", "en").await;
        return Err(Error::Other(if allowed.is_empty() {
            "authentication failed".into()
        } else {
            format!("authentication failed (the server accepts: {allowed})")
        }));
    }
    let fingerprint = accepted
        .lock()
        .map(|a| a.clone().unwrap_or_default())
        .unwrap_or_default();
    Ok(Session {
        handle,
        ip,
        username,
        fingerprint,
    })
}

/// Connects, authenticates and runs an interactive shell until the server
/// closes it, `input` closes, or the task is cancelled. `on_connected` gets the
/// connection once the shell is open so SFTP can be used alongside it.
pub async fn run(
    p: SshParams,
    ctx: &Ctx,
    mut input: mpsc::Receiver<Vec<u8>>,
    mut resize: ResizeRx,
    verifier: Arc<dyn HostKeyVerifier>,
    on_connected: impl FnOnce(Arc<SshConn>),
) -> Result<SshSummary> {
    let Session {
        handle,
        ip,
        username,
        fingerprint,
    } = connect(&p, ctx, verifier).await?;
    let mut channel = handle
        .channel_open_session()
        .await
        .map_err(|e| Error::Other(e.to_string()))?;
    channel
        .request_pty(
            false,
            "xterm-256color",
            u32::from(p.cols.max(20)),
            u32::from(p.rows.max(5)),
            0,
            0,
            &[],
        )
        .await
        .map_err(|e| Error::Other(e.to_string()))?;
    channel
        .request_shell(false)
        .await
        .map_err(|e| Error::Other(e.to_string()))?;

    let conn = Arc::new(SshConn {
        handle,
        sftp: OnceCell::new(),
        closed: ctx.cancel.child_token(),
    });
    let started = Instant::now();
    let started_ms = now_ms();
    let mut summary = SshSummary {
        ip: ip.to_string(),
        port: p.port,
        username,
        auth_method: p.auth.method().into(),
        host_key_fingerprint: fingerprint,
        server_version: None,
        ..Default::default()
    };
    ctx.emit(crate::TaskEvent::Connected { server_version: None });
    on_connected(conn.clone());

    let outcome: Result<()> = loop {
        tokio::select! {
            msg = channel.wait() => match msg {
                Some(ChannelMsg::Data { data }) | Some(ChannelMsg::ExtendedData { data, .. }) => {
                    summary.bytes_in += data.len() as u64;
                    ctx.output(data.to_vec());
                }
                Some(ChannelMsg::ExitStatus { exit_status }) => {
                    ctx.log(format!("remote shell exited with status {exit_status}"));
                }
                Some(ChannelMsg::Eof) | Some(ChannelMsg::Close) | None => {
                    ctx.log("connection closed by remote host");
                    break Ok(());
                }
                Some(_) => {}
            },
            bytes = input.recv() => match bytes {
                Some(bytes) => {
                    summary.bytes_out += bytes.len() as u64;
                    if let Err(e) = channel.data(&bytes[..]).await {
                        break Err(Error::Other(e.to_string()));
                    }
                }
                None => break Ok(()),
            },
            Some((cols, rows)) = resize.recv() => {
                let _ = channel.window_change(u32::from(cols.max(20)), u32::from(rows.max(5)), 0, 0).await;
            }
            _ = ctx.cancel.cancelled() => break Ok(()),
        }
    };

    conn.closed.cancel();
    let _ = tokio::time::timeout(Duration::from_millis(500), channel.close()).await;
    let _ = tokio::time::timeout(
        Duration::from_millis(500),
        conn.handle.disconnect(Disconnect::ByApplication, "", "en"),
    )
    .await;
    summary.duration_ms = started.elapsed().as_millis() as u64;
    let _ = started_ms;
    outcome.map(|()| summary)
}

/// Connects, runs one command without a PTY (as [`SshConn::exec`]) and
/// disconnects. Used by the AI DevOps assistant for saved servers that have
/// no open terminal. `timeout` covers the command only. Logging in (TCP,
/// SSH banner, key exchange, the host key question and authentication) has
/// its own deadline, so a host that accepts TCP and then stays silent cannot
/// hold a caller forever. Everything stops on `ctx.cancel` (as
/// [`Error::Cancelled`]).
pub async fn exec_once(
    p: SshParams,
    ctx: &Ctx,
    verifier: Arc<dyn HostKeyVerifier>,
    command: &str,
    timeout: Duration,
    max_output: usize,
) -> Result<ExecOutput> {
    let login = Duration::from_millis(p.timeout_ms.clamp(1000, 60_000)) + HOST_KEY_TIMEOUT + LOGIN_SLACK;
    let session = tokio::time::timeout(login, connect(&p, ctx, verifier))
        .await
        .map_err(|_| Error::Other("the server did not finish the SSH login in time".into()))??;
    let conn = SshConn {
        handle: session.handle,
        sftp: OnceCell::new(),
        // Not tied to `ctx.cancel`: a Stop must come back as `cancelled`
        // output from `exec`, not as "the session has ended".
        closed: CancellationToken::new(),
    };
    let out = conn.exec(command, timeout, max_output, &ctx.cancel).await;
    conn.closed.cancel();
    let _ = tokio::time::timeout(
        Duration::from_millis(500),
        conn.handle.disconnect(Disconnect::ByApplication, "", "en"),
    )
    .await;
    out
}

async fn authenticate(
    handle: &mut Handle<Client>,
    username: &str,
    auth: &SshAuth,
) -> Result<russh::client::AuthResult> {
    let map = |e: russh::Error| Error::Other(format!("authentication: {e}"));
    match auth {
        SshAuth::Password { password } => handle
            .authenticate_password(username, password.clone())
            .await
            .map_err(map),
        SshAuth::Key {
            private_key,
            passphrase,
        } => {
            let key = decode_key(private_key, passphrase.as_deref())?;
            let hash = handle.best_supported_rsa_hash().await.map_err(map)?.flatten();
            handle
                .authenticate_publickey(username, PrivateKeyWithHashAlg::new(Arc::new(key), hash))
                .await
                .map_err(map)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permissions_and_paths() {
        assert_eq!(permission_string(0o755), "rwxr-xr-x");
        assert_eq!(permission_string(0o100644), "rw-r--r--");
        assert_eq!(join_path("/home/a", "b"), "/home/a/b");
        assert_eq!(join_path("/", "etc"), "/etc");
        assert_eq!(join_path(".", "x"), "x");
    }

    #[test]
    fn auth_parses_and_hides_secrets() {
        let a: SshAuth =
            serde_json::from_value(serde_json::json!({"method": "password", "password": "hunter2"})).unwrap();
        assert_eq!(format!("{a:?}"), "SshAuth::password");
        let p: SshParams = serde_json::from_value(serde_json::json!({
            "host": "h", "username": "u",
            "auth": {"method": "key", "privateKey": "x", "passphrase": null}
        }))
        .unwrap();
        assert_eq!(p.port, 22);
        assert_eq!(p.auth.method(), "key");
    }

    #[test]
    fn inspects_keys() {
        use russh::keys::ssh_key::LineEnding;
        // Fresh throwaway keys, so no private key is kept in the repository.
        let key = russh::keys::PrivateKey::random(
            &mut getrandom::rand_core::UnwrapErr(getrandom::SysRng),
            russh::keys::Algorithm::Ed25519,
        )
        .unwrap();
        let plain = key.to_openssh(LineEnding::LF).unwrap();
        let encrypted = key
            .encrypt(&mut getrandom::rand_core::UnwrapErr(getrandom::SysRng), "rahasia")
            .unwrap()
            .to_openssh(LineEnding::LF)
            .unwrap();
        let expected = key.public_key().fingerprint(HashAlg::Sha256).to_string();

        let (alg, fp) = inspect_private_key(&plain, None).unwrap();
        assert_eq!(alg, "ssh-ed25519");
        assert_eq!(fp, expected);
        assert_eq!(inspect_private_key(&encrypted, Some("rahasia")).unwrap().1, expected);
        assert!(inspect_private_key(&encrypted, Some("salah")).is_err());
        let missing = inspect_private_key(&encrypted, None).unwrap_err().to_string();
        assert!(missing.contains("passphrase"), "{missing}");
        assert!(inspect_private_key("not a key", None).is_err());
    }
}
