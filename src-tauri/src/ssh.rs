//! SSH glue between the UI, the netkit SSH client, the known-hosts table and
//! the OS keychain. Contract: docs/ipc.md, section "SSH dan SFTP".

use std::collections::HashMap;
use std::str::FromStr;
use std::sync::{Arc, Mutex, MutexGuard};

use netkit::ssh::{BoxFuture, HostKeyInfo, HostKeyVerifier, SftpEntry, SshConn};
use netkit::{CancellationToken, Ctx, TaskEvent};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, Runtime, State};
use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};
use tokio::sync::oneshot;

use crate::AppState;
use crate::db::{self, KnownHost, SshCredential};
use crate::keychain::{self, Secret};

/// The fingerprint a question is about, and where its (accept, remember) goes.
type HostKeyWaiter = (String, oneshot::Sender<(bool, bool)>);

/// SSH-specific runtime state, kept in [`AppState`].
#[derive(Default)]
pub struct SshState {
    /// Live connections by task id, for SFTP.
    conns: Mutex<HashMap<String, Arc<SshConn>>>,
    /// Host key questions waiting for the user, by task id: the fingerprint
    /// asked about and where to send (accept, remember).
    waiters: Mutex<HashMap<String, HostKeyWaiter>>,
    /// Running SFTP transfers by transfer id.
    transfers: Mutex<HashMap<String, CancellationToken>>,
    /// Running AI commands (`ssh_exec`) by exec id.
    execs: Mutex<HashMap<String, CancellationToken>>,
    /// Exec ids cancelled before `ssh_exec` registered them (Stop right at the start).
    early_cancels: Mutex<std::collections::HashSet<String>>,
    /// Whether the OS keychain could be opened.
    pub keychain: bool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl SshState {
    pub fn new(keychain: bool) -> Self {
        Self {
            keychain,
            ..Default::default()
        }
    }

    pub fn register(&self, task_id: &str, conn: Arc<SshConn>) {
        lock(&self.conns).insert(task_id.to_string(), conn);
    }

    /// Called when the task ends.
    pub fn forget(&self, task_id: &str) {
        if let Some(conn) = lock(&self.conns).remove(task_id) {
            conn.closed.cancel();
        }
        lock(&self.waiters).remove(task_id);
    }

    fn conn(&self, task_id: &str) -> Result<Arc<SshConn>, String> {
        lock(&self.conns)
            .get(task_id)
            .cloned()
            .ok_or_else(|| "the SSH session is not connected".to_string())
    }
}

/// History keeps only how the user authenticated, never the secret.
pub fn redact_params(params: &Value) -> Value {
    let mut out = params.clone();
    if let Some(auth) = params.get("auth") {
        let mut kept = json!({ "method": auth.get("method").cloned().unwrap_or(Value::Null) });
        if let Some(id) = auth.get("credentialId") {
            kept["credentialId"] = id.clone();
        }
        out["auth"] = kept;
    }
    out
}

/// The saved credential a task refers to, if it uses one.
pub fn saved_credential(conn: &rusqlite::Connection, params: &Value) -> Result<Option<SshCredential>, String> {
    if params.pointer("/auth/method").and_then(Value::as_str) != Some("saved") {
        return Ok(None);
    }
    let id = params
        .pointer("/auth/credentialId")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .ok_or("choose a saved credential")?;
    db::ssh_credential_get(conn, id).map(Some)
}

/// Turns `auth: { method: "saved", credentialId }` into the stored password or
/// key, and fills in the username from the credential when it was left empty.
/// The caller reads `secret` from the keychain, which can block on an OS
/// prompt, without holding the database lock and off the async workers.
pub fn resolve_params(cred: &SshCredential, secret: Secret, mut params: Value) -> Result<Value, String> {
    params["auth"] = match cred.kind.as_str() {
        "password" => json!({
            "method": "password",
            "password": secret.password.filter(|p| !p.is_empty()).ok_or("the saved password is empty")?,
        }),
        _ => json!({
            "method": "key",
            "privateKey": secret.private_key.filter(|k| !k.is_empty()).ok_or("the saved private key is empty")?,
            "passphrase": secret.passphrase,
        }),
    };
    let username_empty = params
        .get("username")
        .and_then(Value::as_str)
        .is_none_or(|u| u.trim().is_empty());
    if username_empty {
        params["username"] = Value::String(cred.username.clone());
    }
    Ok(params)
}

/// Trusts keys from the known-hosts table and asks the user about the rest.
pub struct Verifier<R: Runtime> {
    pub app: AppHandle<R>,
    pub task_id: String,
    pub ctx: Ctx,
}

impl<R: Runtime> HostKeyVerifier for Verifier<R> {
    fn verify(&self, key: HostKeyInfo) -> BoxFuture<bool> {
        let app = self.app.clone();
        let task_id = self.task_id.clone();
        let ctx = self.ctx.clone();
        Box::pin(async move {
            let state = app.state::<AppState>();
            // Without the known-hosts table a changed key could look new, so refuse.
            let known = match state
                .db()
                .and_then(|conn| db::known_hosts_for(&conn, &key.host, key.port))
            {
                Ok(known) => known,
                Err(e) => {
                    ctx.log(format!("cannot read known hosts ({e}); connection refused"));
                    return false;
                }
            };
            if known
                .iter()
                .any(|(alg, fp)| *alg == key.algorithm && *fp == key.fingerprint)
            {
                return true;
            }
            let changed = !known.is_empty();
            let known_fingerprint = known
                .iter()
                .find(|(alg, _)| *alg == key.algorithm)
                .or(known.first())
                .map(|(_, fp)| fp.clone());

            let (tx, rx) = oneshot::channel();
            lock(&state.ssh.waiters).insert(task_id.clone(), (key.fingerprint.clone(), tx));
            ctx.emit(TaskEvent::HostKey {
                host: key.host.clone(),
                port: key.port,
                algorithm: key.algorithm.clone(),
                fingerprint: key.fingerprint.clone(),
                status: if changed { "changed" } else { "new" }.into(),
                known_fingerprint,
            });
            let answer = tokio::select! {
                r = tokio::time::timeout(netkit::ssh::HOST_KEY_TIMEOUT, rx) => match r {
                    Ok(Ok(answer)) => Some(answer),
                    _ => None,
                },
                _ = ctx.cancel.cancelled() => None,
            };
            lock(&state.ssh.waiters).remove(&task_id);
            let Some((accept, remember)) = answer else {
                ctx.log("host key not confirmed in time");
                return false;
            };
            if accept && remember {
                let saved = state.db().and_then(|conn| {
                    db::known_host_save(
                        &conn,
                        &key.host,
                        key.port,
                        &key.algorithm,
                        &key.fingerprint,
                        &key.openssh,
                        changed,
                    )
                });
                if let Err(e) = saved {
                    ctx.log(format!("host key accepted but not remembered: {e}"));
                }
            }
            accept
        })
    }
}

#[tauri::command]
pub fn ssh_hostkey_reply(
    state: State<'_, AppState>,
    task_id: String,
    fingerprint: String,
    accept: bool,
    remember: bool,
) -> Result<(), String> {
    let mut waiters = lock(&state.ssh.waiters);
    // The answer must be about the key that was shown.
    match waiters.get(&task_id) {
        Some((asked, _)) if *asked == fingerprint => {}
        Some(_) => return Err("this answer is for a different host key".into()),
        None => return Err("no host key question is waiting for this session".into()),
    }
    if let Some((_, tx)) = waiters.remove(&task_id) {
        let _ = tx.send((accept, remember));
    }
    Ok(())
}

#[tauri::command]
pub fn known_hosts_list(state: State<'_, AppState>) -> Result<Vec<KnownHost>, String> {
    db::known_hosts_list(&*state.db()?)
}

#[tauri::command]
pub fn known_host_delete(state: State<'_, AppState>, id: String) -> Result<(), String> {
    db::known_host_delete(&*state.db()?, &id)
}

#[tauri::command]
pub fn keychain_available(state: State<'_, AppState>) -> bool {
    state.ssh.keychain
}

#[tauri::command]
pub fn ssh_credentials_list(state: State<'_, AppState>) -> Result<Vec<SshCredential>, String> {
    db::ssh_credentials_list(&*state.db()?)
}

#[tauri::command]
pub async fn ssh_credential_save(
    state: State<'_, AppState>,
    credential: SshCredential,
    secret: Option<Secret>,
) -> Result<SshCredential, String> {
    if !state.ssh.keychain {
        return Err("the system keychain is not available on this device".into());
    }
    let mut c = credential;
    c.label = c.label.trim().to_string();
    c.username = c.username.trim().to_string();
    if c.label.is_empty() {
        return Err("label is required".into());
    }
    if c.kind != "password" && c.kind != "key" {
        return Err("kind must be password or key".into());
    }
    let existing = if c.id.is_empty() {
        None
    } else {
        db::ssh_credentials_list(&*state.db()?)?
            .into_iter()
            .find(|e| e.id == c.id)
    };
    match &secret {
        Some(s) if c.kind == "password" => {
            if s.password.as_deref().unwrap_or_default().is_empty() {
                return Err("password is required".into());
            }
            c.key_type = None;
            c.key_fingerprint = None;
        }
        Some(s) => {
            let key = s.private_key.as_deref().unwrap_or_default();
            let (key_type, fingerprint) =
                netkit::ssh::inspect_private_key(key, s.passphrase.as_deref()).map_err(|e| e.to_string())?;
            c.key_type = Some(key_type);
            c.key_fingerprint = Some(fingerprint);
        }
        None => {
            // Keep the stored secret: only allowed when it matches the kind.
            let old = existing.as_ref().ok_or("enter the password or private key")?;
            if old.kind != c.kind {
                return Err("enter the new secret when changing the credential type".into());
            }
            c.key_type = old.key_type.clone();
            c.key_fingerprint = old.key_fingerprint.clone();
        }
    }
    if c.id.is_empty() {
        c.id = uuid::Uuid::new_v4().to_string();
        c.created_at = db::now_ms();
    } else if let Some(old) = &existing {
        c.created_at = old.created_at;
    } else {
        return Err("saved credential not found".into());
    }
    if let Some(mut s) = secret {
        // Store only what the kind uses.
        if c.kind == "password" {
            s.private_key = None;
            s.passphrase = None;
        } else {
            s.password = None;
            s.passphrase = s.passphrase.filter(|p| !p.is_empty());
        }
        let id = c.id.clone();
        tauri::async_runtime::spawn_blocking(move || keychain::put(&id, &s))
            .await
            .map_err(|e| e.to_string())??;
    }
    let saved = state.db().and_then(|conn| db::ssh_credential_upsert(&conn, &c));
    if let Err(e) = saved {
        // A new credential must not leave an orphaned secret behind.
        if existing.is_none() {
            let id = c.id.clone();
            let _ = tauri::async_runtime::spawn_blocking(move || keychain::delete(&id)).await;
        }
        return Err(e);
    }
    Ok(c)
}

#[tauri::command]
pub async fn ssh_credential_delete(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let key = id.clone();
    tauri::async_runtime::spawn_blocking(move || keychain::delete(&key))
        .await
        .map_err(|e| e.to_string())??;
    db::ssh_credential_delete(&*state.db()?, &id)
}

/// Bounds for one `ssh_exec` command.
const EXEC_MAX_OUTPUT: usize = 64 * 1024;
const EXEC_DEFAULT_TIMEOUT_MS: u64 = 30_000;
const EXEC_MAX_TIMEOUT_MS: u64 = 300_000;

/// Runs a command on its own channel of a connected `ssh` task (AI
/// assistant). The UI decides whether it needs the user's approval first.
#[tauri::command]
pub async fn ssh_exec(
    state: State<'_, AppState>,
    task_id: String,
    exec_id: String,
    command: String,
    timeout_ms: Option<u64>,
) -> Result<netkit::ssh::ExecOutput, String> {
    let command = command.trim();
    if command.is_empty() || command.len() > 16 * 1024 {
        return Err("the command is empty or too long".into());
    }
    let conn = state.ssh.conn(&task_id)?;
    let timeout = timeout_ms
        .unwrap_or(EXEC_DEFAULT_TIMEOUT_MS)
        .clamp(1_000, EXEC_MAX_TIMEOUT_MS);
    if exec_id.is_empty() || exec_id.len() > 128 {
        return Err("invalid exec id".into());
    }
    let cancel = CancellationToken::new();
    lock(&state.ssh.execs).insert(exec_id.clone(), cancel.clone());
    if lock(&state.ssh.early_cancels).remove(&exec_id) {
        cancel.cancel();
    }
    // removes the entry even if this future is dropped
    let _guard = ExecGuard {
        execs: &state.ssh.execs,
        id: exec_id,
    };
    conn.exec(
        command,
        std::time::Duration::from_millis(timeout),
        EXEC_MAX_OUTPUT,
        &cancel,
    )
    .await
    .map_err(|e| e.to_string())
}

struct ExecGuard<'a> {
    execs: &'a Mutex<HashMap<String, CancellationToken>>,
    id: String,
}

impl Drop for ExecGuard<'_> {
    fn drop(&mut self) {
        lock(self.execs).remove(&self.id);
    }
}

/// Bounds for one `server_exec` command. Approved commands such as package
/// upgrades can run for many minutes.
const SERVER_EXEC_DEFAULT_TIMEOUT_MS: u64 = 60_000;
const SERVER_EXEC_MAX_TIMEOUT_MS: u64 = 3_600_000;
/// Connect timeout for `server_exec`, as in the SSH tool.
const SERVER_EXEC_CONNECT_MS: u64 = 10_000;

/// The login the user saw when approving a command: `server_exec` refuses to
/// run when the saved server no longer matches it (another approved call, or
/// an edit in My Server List, changed it in the meantime).
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpectedLogin {
    pub host: String,
    pub port: Option<u16>,
    pub ssh_user: Option<String>,
    pub credential_id: String,
}

fn login_matches(server: &db::Server, expected: &ExpectedLogin) -> bool {
    let user = |u: Option<&str>| u.map(str::trim).filter(|u| !u.is_empty()).map(str::to_owned);
    server.host == expected.host
        && server.port == expected.port
        && user(server.ssh_user.as_deref()) == user(expected.ssh_user.as_deref())
        && server.ssh_credential_id.as_deref() == Some(expected.credential_id.as_str())
}

/// SSH login of a saved server: its credential, the user (the server's own,
/// else the credential's) and the port (the server's, else 22).
fn server_login(server: &db::Server, cred: &SshCredential) -> Value {
    let username = server
        .ssh_user
        .as_deref()
        .map(str::trim)
        .filter(|u| !u.is_empty())
        .unwrap_or(&cred.username);
    json!({
        "host": server.host,
        "port": server.port.unwrap_or(22),
        "username": username,
        "auth": { "method": "saved", "credentialId": cred.id },
        "timeoutMs": SERVER_EXEC_CONNECT_MS,
        "keepaliveSec": 30,
    })
}

/// Logs in to a saved server with its saved credential, runs one command on
/// a channel without a PTY and disconnects (AI DevOps assistant). The UI
/// decides whether the command needs the user's approval first. Host keys
/// follow the SSH tool's rules: an unknown or changed key arrives as a
/// `hostKey` event on `on_event` and is answered with `ssh_hostkey_reply`,
/// using `exec_id` as the task id. `ssh_exec_cancel(exec_id)` stops it.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn server_exec(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: String,
    exec_id: String,
    command: String,
    expected: ExpectedLogin,
    timeout_ms: Option<u64>,
    on_event: Channel<TaskEvent>,
) -> Result<netkit::ssh::ExecOutput, String> {
    let command = command.trim().to_string();
    if command.is_empty() || command.len() > 16 * 1024 {
        return Err("the command is empty or too long".into());
    }
    if exec_id.is_empty() || exec_id.len() > 128 {
        return Err("invalid exec id".into());
    }
    let timeout = timeout_ms
        .unwrap_or(SERVER_EXEC_DEFAULT_TIMEOUT_MS)
        .clamp(1_000, SERVER_EXEC_MAX_TIMEOUT_MS);
    let (server, cred) = {
        let conn = state.db()?;
        let server = db::server_get(&conn, &server_id)?;
        if !login_matches(&server, &expected) {
            return Err(
                "the SSH login of this server (host, port, user or credential) changed after the command was approved; not run"
                    .into(),
            );
        }
        let cred_id = server
            .ssh_credential_id
            .clone()
            .filter(|c| !c.is_empty())
            .ok_or("this server has no saved SSH credential; choose one in My Server List")?;
        let cred = db::ssh_credential_get(&conn, &cred_id)?;
        (server, cred)
    };

    let cancel = CancellationToken::new();
    lock(&state.ssh.execs).insert(exec_id.clone(), cancel.clone());
    if lock(&state.ssh.early_cancels).remove(&exec_id) {
        cancel.cancel();
    }
    // removes the entry even if this future is dropped
    let _guard = ExecGuard {
        execs: &state.ssh.execs,
        id: exec_id.clone(),
    };
    let started = std::time::Instant::now();
    let cancelled = || netkit::ssh::ExecOutput {
        cancelled: true,
        duration_ms: started.elapsed().as_millis() as u64,
        ..Default::default()
    };

    // The keychain can block on an OS prompt: off the async workers, and a
    // Stop while it waits returns right away.
    let id = cred.id.clone();
    let secret = tokio::select! {
        r = tauri::async_runtime::spawn_blocking(move || keychain::get(&id)) => r.map_err(|e| e.to_string())??,
        _ = cancel.cancelled() => return Ok(cancelled()),
    };
    let params = resolve_params(&cred, secret, server_login(&server, &cred))?;
    let params: netkit::ssh::SshParams =
        serde_json::from_value(params).map_err(|e| format!("invalid SSH parameters: {e}"))?;

    let ctx = Ctx::new(cancel, move |event| {
        // host key questions and connection logs; nothing else is sent here
        let _ = on_event.send(event);
    });
    let verifier = Arc::new(Verifier {
        app,
        task_id: exec_id.clone(),
        ctx: ctx.clone(),
    });
    let result = netkit::ssh::exec_once(
        params,
        &ctx,
        verifier,
        &command,
        std::time::Duration::from_millis(timeout),
        EXEC_MAX_OUTPUT,
    )
    .await;
    // a login given up while the host key question was open leaves it behind
    lock(&state.ssh.waiters).remove(&exec_id);
    match result {
        Ok(out) => Ok(out),
        Err(netkit::Error::Cancelled) => Ok(cancelled()),
        Err(e) => Err(e.to_string()),
    }
}

#[tauri::command]
pub fn ssh_exec_cancel(state: State<'_, AppState>, exec_id: String) {
    match lock(&state.ssh.execs).remove(&exec_id) {
        Some(c) => c.cancel(),
        None => {
            let mut early = lock(&state.ssh.early_cancels);
            // bounded: ids of commands that already finished are never removed otherwise
            if early.len() > 256 {
                early.clear();
            }
            early.insert(exec_id);
        }
    }
}

#[tauri::command]
pub async fn sftp_home(state: State<'_, AppState>, task_id: String) -> Result<String, String> {
    let conn = state.ssh.conn(&task_id)?;
    conn.home().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn sftp_list(state: State<'_, AppState>, task_id: String, path: String) -> Result<Vec<SftpEntry>, String> {
    let conn = state.ssh.conn(&task_id)?;
    conn.list(&path).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn sftp_mkdir(state: State<'_, AppState>, task_id: String, path: String) -> Result<(), String> {
    let conn = state.ssh.conn(&task_id)?;
    conn.mkdir(&path).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn sftp_rename(state: State<'_, AppState>, task_id: String, from: String, to: String) -> Result<(), String> {
    let conn = state.ssh.conn(&task_id)?;
    conn.rename(&from, &to).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn sftp_remove(
    state: State<'_, AppState>,
    task_id: String,
    path: String,
    is_dir: bool,
) -> Result<(), String> {
    let conn = state.ssh.conn(&task_id)?;
    conn.remove(&path, is_dir).await.map_err(|e| e.to_string())
}

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Transfer {
    Progress {
        transfer_id: String,
        done: u64,
        total: u64,
    },
    Finished {
        transfer_id: String,
        status: &'static str,
        error: Option<String>,
    },
}

/// Opens a local file from a dialog path, which can be a content or file URL on mobile.
fn open_local<R: Runtime>(app: &AppHandle<R>, path: &str, write: bool) -> Result<tokio::fs::File, String> {
    let mut opts = OpenOptions::new();
    if write {
        opts.write(true).create(true).truncate(true);
    } else {
        opts.read(true);
    }
    // Parsing is infallible: anything that is not a URL is a plain path.
    let Ok(file_path) = FilePath::from_str(path);
    let file = app.fs().open(file_path, opts).map_err(|e| format!("{path}: {e}"))?;
    Ok(tokio::fs::File::from_std(file))
}

type Progress = Box<dyn FnMut(u64, u64) + Send>;
type TransferFuture = std::pin::Pin<Box<dyn std::future::Future<Output = netkit::Result<u64>> + Send>>;

fn start_transfer<R: Runtime>(
    app: AppHandle<R>,
    on_progress: Channel<Transfer>,
    work: impl FnOnce(CancellationToken, Progress) -> TransferFuture + Send + 'static,
) -> String {
    let transfer_id = uuid::Uuid::new_v4().to_string();
    let cancel = CancellationToken::new();
    lock(&app.state::<AppState>().ssh.transfers).insert(transfer_id.clone(), cancel.clone());
    let id = transfer_id.clone();
    tauri::async_runtime::spawn(async move {
        let channel = on_progress.clone();
        let progress_id = id.clone();
        let progress: Progress = Box::new(move |done: u64, total: u64| {
            let _ = channel.send(Transfer::Progress {
                transfer_id: progress_id.clone(),
                done,
                total,
            });
        });
        let result = work(cancel, progress).await;
        lock(&app.state::<AppState>().ssh.transfers).remove(&id);
        let (status, error) = match result {
            Ok(_) => ("ok", None),
            Err(netkit::Error::Cancelled) => ("cancelled", None),
            Err(e) => ("error", Some(e.to_string())),
        };
        let _ = on_progress.send(Transfer::Finished {
            transfer_id: id,
            status,
            error,
        });
    });
    transfer_id
}

#[tauri::command]
pub async fn sftp_download<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    task_id: String,
    remote_path: String,
    local_path: String,
    on_progress: Channel<Transfer>,
) -> Result<String, String> {
    let conn = state.ssh.conn(&task_id)?;
    let opener = app.clone();
    Ok(start_transfer(app, on_progress, move |cancel, progress| {
        Box::pin(async move {
            let opened = std::sync::atomic::AtomicBool::new(false);
            let result = conn
                .download(
                    &remote_path,
                    || {
                        opened.store(true, std::sync::atomic::Ordering::Relaxed);
                        open_local(&opener, &local_path, true).map_err(netkit::Error::Other)
                    },
                    &cancel,
                    progress,
                )
                .await;
            if result.is_err() && opened.load(std::sync::atomic::Ordering::Relaxed) {
                remove_partial(&local_path);
            }
            result
        })
    }))
}

/// Removes a partly written download. Content URIs (Android/iOS documents)
/// cannot be unlinked from here; the error shown to the user covers them.
fn remove_partial(path: &str) {
    if let Ok(FilePath::Path(p)) = FilePath::from_str(path) {
        let _ = std::fs::remove_file(p);
    }
}

#[tauri::command]
pub async fn sftp_upload<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    task_id: String,
    local_path: String,
    remote_path: String,
    on_progress: Channel<Transfer>,
) -> Result<String, String> {
    let conn = state.ssh.conn(&task_id)?;
    let mut file = open_local(&app, &local_path, false)?;
    let total = file.metadata().await.map(|m| m.len()).unwrap_or(0);
    Ok(start_transfer(app, on_progress, move |cancel, progress| {
        Box::pin(async move { conn.upload(&mut file, total, &remote_path, &cancel, progress).await })
    }))
}

#[tauri::command]
pub fn sftp_cancel(state: State<'_, AppState>, transfer_id: String) -> Result<(), String> {
    if let Some(t) = lock(&state.ssh.transfers).get(&transfer_id) {
        t.cancel();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_never_keeps_secrets() {
        let p = json!({
            "host": "h", "username": "u",
            "auth": { "method": "key", "privateKey": "-----BEGIN", "passphrase": "x", "password": "y" }
        });
        let r = redact_params(&p);
        assert_eq!(r["auth"], json!({ "method": "key" }));
        assert_eq!(r["host"], "h");
        let p = json!({ "auth": { "method": "saved", "credentialId": "c1" } });
        assert_eq!(
            redact_params(&p)["auth"],
            json!({ "method": "saved", "credentialId": "c1" })
        );
        assert!(!redact_params(&p).to_string().contains("BEGIN"));
    }

    #[test]
    fn server_login_defaults() {
        let cred = SshCredential {
            id: "c1".into(),
            username: "admin".into(),
            kind: "key".into(),
            ..Default::default()
        };
        let mut server = db::Server {
            host: "pve1.lan".into(),
            ssh_credential_id: Some("c1".into()),
            ..Default::default()
        };
        let p = server_login(&server, &cred);
        assert_eq!(p["username"], "admin");
        assert_eq!(p["port"], 22);
        assert_eq!(p["auth"], json!({ "method": "saved", "credentialId": "c1" }));
        server.ssh_user = Some(" root ".into());
        server.port = Some(2222);
        let p = server_login(&server, &cred);
        assert_eq!(p["username"], "root");
        assert_eq!(p["port"], 2222);
        server.ssh_user = Some("  ".into());
        assert_eq!(server_login(&server, &cred)["username"], "admin");
    }

    #[test]
    fn login_must_match_what_was_approved() {
        let server = db::Server {
            host: "pve1.lan".into(),
            port: Some(22),
            ssh_user: Some("root".into()),
            ssh_credential_id: Some("c1".into()),
            ..Default::default()
        };
        let expected = ExpectedLogin {
            host: "pve1.lan".into(),
            port: Some(22),
            ssh_user: Some(" root ".into()),
            credential_id: "c1".into(),
        };
        assert!(login_matches(&server, &expected));
        let changed = |f: fn(&mut db::Server)| {
            let mut s = server.clone();
            f(&mut s);
            login_matches(&s, &expected)
        };
        assert!(!changed(|s| s.host = "evil.example".into()));
        assert!(!changed(|s| s.port = Some(2222)));
        assert!(!changed(|s| s.ssh_user = None));
        assert!(!changed(|s| s.ssh_credential_id = Some("c2".into())));
        assert!(!changed(|s| s.ssh_credential_id = None));
    }
}
