mod ai;
mod db;
mod keychain;
mod ssh;
mod wifi;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use netkit::{CancellationToken, Ctx, TaskEvent, TaskStatus, ToolKind};
use rusqlite::Connection;
use serde_json::{Value, json};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};
use tokio::sync::mpsc;

use crate::db::{Server, TaskRow};

/// Upper bounds for what one history entry keeps.
const MAX_ITEMS: usize = 10_000;
const MAX_OUTPUT: usize = 1024 * 1024;

struct Running {
    kind: ToolKind,
    cancel: CancellationToken,
    input: Option<mpsc::Sender<Vec<u8>>>,
    resize: Option<mpsc::Sender<(u16, u16)>>,
}

struct AppState {
    db: Mutex<Connection>,
    tasks: Mutex<HashMap<String, Running>>,
    ssh: ssh::SshState,
    ai: ai::AiState,
}

impl AppState {
    fn db(&self) -> Result<MutexGuard<'_, Connection>, String> {
        self.db.lock().map_err(|_| "database lock poisoned".to_string())
    }

    fn tasks(&self) -> MutexGuard<'_, HashMap<String, Running>> {
        self.tasks.lock().unwrap_or_else(|p| p.into_inner())
    }
}

/// Collects what a task streams so it can be stored in Recent Tasks.
#[derive(Default)]
struct Collector {
    items: Vec<Value>,
    logs: Vec<String>,
    output: Vec<u8>,
    truncated: bool,
}

/// Header names whose values must not be kept in Recent Tasks.
fn is_secret_header(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    matches!(n.as_str(), "authorization" | "proxy-authorization" | "cookie")
        || ["token", "secret", "api-key", "apikey", "password"]
            .iter()
            .any(|w| n.contains(w))
}

/// Drops `user:password@` from a URL.
fn strip_userinfo(url: &str) -> String {
    let (scheme, rest) = url.split_once("://").map_or(("", url), |(s, r)| (s, r));
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    let authority = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
    if scheme.is_empty() {
        format!("{authority}{tail}")
    } else {
        format!("{scheme}://{authority}{tail}")
    }
}

/// HTTP Benchmark params as stored in history: secret headers and URL
/// credentials are removed, so a rerun asks the user to add them again.
fn redact_httpbench(params: &Value) -> Value {
    let mut out = params.clone();
    if let Some(h) = out.get("headers").and_then(Value::as_str) {
        let kept: Vec<&str> = h
            .lines()
            .filter(|l| !l.split_once(':').is_some_and(|(name, _)| is_secret_header(name)))
            .collect();
        out["headers"] = Value::String(kept.join("\n"));
    }
    if let Some(u) = out.get("url").and_then(Value::as_str) {
        out["url"] = Value::String(strip_userinfo(u));
    }
    out
}

/// Speed Test params as stored in history: `user:password@` is removed from
/// every URL. The rest (URLs, host, port) stays so the test can be rerun.
fn redact_speedtest(params: &Value) -> Value {
    let mut out = params.clone();
    for key in ["downloadUrl", "uploadUrl", "pingUrl"] {
        if let Some(u) = out.get(key).and_then(Value::as_str) {
            out[key] = Value::String(strip_userinfo(u));
        }
    }
    out
}

impl Collector {
    fn push(&mut self, kind: ToolKind, event: &TaskEvent) {
        match event {
            TaskEvent::Item { data } => {
                // Monitoring Wi-Fi streams whole snapshots; only the last is kept.
                if kind == ToolKind::Wifi {
                    self.items = vec![data.clone()];
                    return;
                }
                // LAN Scan items are upserts keyed by IP.
                if kind == ToolKind::Lanscan
                    && let Some(existing) = self
                        .items
                        .iter_mut()
                        .find(|i| i.get("ip").is_some() && i.get("ip") == data.get("ip"))
                {
                    *existing = data.clone();
                    return;
                }
                if self.items.len() < MAX_ITEMS {
                    self.items.push(data.clone());
                } else {
                    self.truncated = true;
                }
            }
            TaskEvent::Log { message } => {
                // Long Wi-Fi monitoring repeats the same failure; store it once in a row.
                if kind != ToolKind::Wifi || self.logs.last() != Some(message) {
                    self.logs.push(message.clone());
                }
            }
            TaskEvent::Output { data } => {
                let room = MAX_OUTPUT.saturating_sub(self.output.len());
                self.output.extend_from_slice(&data[..data.len().min(room)]);
                if data.len() > room {
                    self.truncated = true;
                }
            }
            _ => {}
        }
    }
}

#[tauri::command]
async fn task_start(
    app: AppHandle,
    state: State<'_, AppState>,
    kind: ToolKind,
    target: String,
    params: Value,
    on_event: Channel<TaskEvent>,
) -> Result<String, String> {
    // One benchmark at a time per app, so the per-run limits stay the real limits.
    if kind == ToolKind::Httpbench && state.tasks().values().any(|t| t.kind == ToolKind::Httpbench) {
        return Err("an HTTP Benchmark is already running".into());
    }
    // Two speed tests at once would share the link and halve each other.
    if kind == ToolKind::Speedtest && state.tasks().values().any(|t| t.kind == ToolKind::Speedtest) {
        return Err("a Speed Test is already running".into());
    }
    let id = uuid::Uuid::new_v4().to_string();
    let started_at = db::now_ms();
    let (stored_target, stored_params) = match kind {
        ToolKind::Httpbench => (strip_userinfo(target.trim()), redact_httpbench(&params)),
        // The Speed Test target is a profile label or a host, not a URL.
        ToolKind::Speedtest => (target.trim().to_string(), redact_speedtest(&params)),
        ToolKind::Ssh => (target.trim().to_string(), ssh::redact_params(&params)),
        _ => (target.trim().to_string(), params.clone()),
    };
    // Saved SSH credentials are read from the keychain only now, and only the
    // running task ever holds the secret.
    let saved = if kind == ToolKind::Ssh {
        ssh::saved_credential(&*state.db()?, &params)?
    } else {
        None
    };
    let params = match saved {
        Some(cred) => {
            let id = cred.id.clone();
            let secret = tauri::async_runtime::spawn_blocking(move || keychain::get(&id))
                .await
                .map_err(|e| e.to_string())??;
            ssh::resolve_params(&cred, secret, params)?
        }
        None => params,
    };
    db::task_insert(
        &*state.db()?,
        &id,
        kind.as_str(),
        &stored_target,
        &stored_params,
        started_at,
    )?;

    let cancel = CancellationToken::new();
    let interactive_kind = matches!(kind, ToolKind::Telnet | ToolKind::Ssh);
    let (input_tx, resize_tx, io) = if interactive_kind {
        let (tx, rx) = mpsc::channel(256);
        let (rtx, rrx) = mpsc::channel(8);
        (
            Some(tx),
            Some(rtx),
            Some(netkit::Interactive {
                input: rx,
                resize: rrx,
                ssh: None,
            }),
        )
    } else {
        (None, None, None)
    };
    state.tasks().insert(
        id.clone(),
        Running {
            kind,
            cancel: cancel.clone(),
            input: input_tx,
            resize: resize_tx,
        },
    );

    let collector = Arc::new(Mutex::new(Collector::default()));
    let sink_collector = collector.clone();
    let channel = on_event.clone();
    let ctx = Ctx::new(cancel, move |event| {
        if let Ok(mut c) = sink_collector.lock() {
            c.push(kind, &event);
        }
        let _ = channel.send(event);
    });
    let _ = on_event.send(TaskEvent::Started { task_id: id.clone() });
    let io = io.map(|mut io| {
        if kind == ToolKind::Ssh {
            let hook_app = app.clone();
            let hook_id = id.clone();
            io.ssh = Some(netkit::SshHooks {
                verifier: Arc::new(ssh::Verifier {
                    app: app.clone(),
                    task_id: id.clone(),
                    ctx: ctx.clone(),
                }),
                on_connected: Box::new(move |conn| hook_app.state::<AppState>().ssh.register(&hook_id, conn)),
            });
        }
        io
    });

    #[cfg(target_os = "macos")]
    if kind == ToolKind::Wifi {
        wifi::request_location(&app);
    }

    let task_id = id.clone();
    tauri::async_runtime::spawn(async move {
        let clock = Instant::now();
        // Run the tool in its own task so a panic still produces a final event
        // and the registry entry and history row are always cleaned up.
        let tool_ctx = ctx.clone();
        let tool = tauri::async_runtime::spawn(async move { netkit::run_to_finish(kind, params, &tool_ctx, io).await });
        let finished = match tool.await {
            Ok(event) => event,
            Err(e) => TaskEvent::Finished {
                status: TaskStatus::Error,
                summary: None,
                error: Some(format!("internal error: {e}")),
            },
        };
        let duration = clock.elapsed().as_millis() as i64;
        let state = app.state::<AppState>();
        state.tasks().remove(&task_id);
        state.ssh.forget(&task_id);
        if let TaskEvent::Finished { status, summary, error } = &finished {
            let c = collector
                .lock()
                .map(|mut c| std::mem::take(&mut *c))
                .unwrap_or_default();
            let mut result = json!({
                "items": c.items,
                "summary": summary,
                "error": error,
                "logs": c.logs,
                "truncated": c.truncated,
            });
            // SSH output can show anything printed in a shell (tokens, .env
            // files), so only the Telnet transcript is kept in history.
            if kind == ToolKind::Telnet {
                result["output"] = Value::String(String::from_utf8_lossy(&c.output).into_owned());
            }
            if let Ok(conn) = state.db() {
                let _ = db::task_finish(&conn, &task_id, status.as_str(), duration, &result);
                let _ = db::apply_retention(&conn);
            }
        }
        let _ = on_event.send(finished);
    });
    Ok(id)
}

#[tauri::command]
fn task_cancel(state: State<'_, AppState>, task_id: String) -> Result<(), String> {
    if let Some(task) = state.tasks().get(&task_id) {
        task.cancel.cancel();
    }
    Ok(())
}

#[tauri::command]
async fn task_input(state: State<'_, AppState>, task_id: String, data: Vec<u8>) -> Result<(), String> {
    let sender = state
        .tasks()
        .get(&task_id)
        .and_then(|t| t.input.clone())
        .ok_or_else(|| "session is not running".to_string())?;
    sender.send(data).await.map_err(|_| "session closed".to_string())
}

#[tauri::command]
async fn task_resize(state: State<'_, AppState>, task_id: String, cols: u16, rows: u16) -> Result<(), String> {
    let sender = state.tasks().get(&task_id).and_then(|t| t.resize.clone());
    if let Some(sender) = sender {
        // A full queue only drops an intermediate size; the next resize catches up.
        let _ = sender.try_send((cols, rows));
    }
    Ok(())
}

#[tauri::command]
async fn net_info() -> Result<netkit::netinfo::NetInfo, String> {
    tauri::async_runtime::spawn_blocking(netkit::netinfo::info)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn servers_list(state: State<'_, AppState>) -> Result<Vec<Server>, String> {
    db::servers_list(&*state.db()?)
}

#[tauri::command]
fn server_save(state: State<'_, AppState>, server: Server) -> Result<Server, String> {
    db::server_save(&*state.db()?, server)
}

#[tauri::command]
fn server_delete(state: State<'_, AppState>, id: String) -> Result<(), String> {
    db::server_delete(&*state.db()?, &id)
}

#[tauri::command]
fn servers_reorder(state: State<'_, AppState>, ids: Vec<String>) -> Result<(), String> {
    db::servers_reorder(&mut *state.db()?, &ids)
}

#[tauri::command]
fn servers_import(state: State<'_, AppState>, servers: Vec<Server>) -> Result<usize, String> {
    db::servers_import(&mut *state.db()?, servers)
}

#[tauri::command]
fn tasks_list(state: State<'_, AppState>, limit: Option<i64>, kind: Option<String>) -> Result<Vec<TaskRow>, String> {
    db::tasks_list(
        &*state.db()?,
        limit.unwrap_or(200),
        kind.as_deref().filter(|k| !k.is_empty()),
    )
}

#[tauri::command]
fn task_get(state: State<'_, AppState>, id: String) -> Result<TaskRow, String> {
    db::task_get(&*state.db()?, &id)
}

#[tauri::command]
fn task_delete(state: State<'_, AppState>, id: String) -> Result<(), String> {
    db::task_delete(&*state.db()?, &id)
}

#[tauri::command]
fn tasks_clear(state: State<'_, AppState>) -> Result<(), String> {
    db::tasks_clear(&*state.db()?)
}

#[tauri::command]
fn settings_get(state: State<'_, AppState>) -> Result<HashMap<String, String>, String> {
    db::settings_get(&*state.db()?)
}

#[tauri::command]
fn setting_set(state: State<'_, AppState>, key: String, value: String) -> Result<(), String> {
    let conn = state.db()?;
    db::setting_set(&conn, &key, &value)?;
    if key.starts_with("retention") {
        db::apply_retention(&conn)?;
    }
    Ok(())
}

/// WKWebView shrinks the layout viewport by the safe-area insets by default
/// (`contentInsetAdjustmentBehavior = .automatic`), which leaves an empty band
/// at the bottom even with `viewport-fit=cover`. The UI handles safe areas
/// itself through `env(safe-area-inset-*)`, so turn the adjustment off.
#[cfg(target_os = "ios")]
fn disable_ios_inset_adjustment(app: &tauri::App) {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;

    const UI_SCROLL_VIEW_CONTENT_INSET_ADJUSTMENT_NEVER: isize = 2;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.with_webview(|webview| {
            // SAFETY: `inner()` is the WKWebView on iOS; `scrollView` and
            // `setContentInsetAdjustmentBehavior:` are standard UIKit selectors,
            // and Tauri runs this closure on the main thread.
            unsafe {
                let wk = webview.inner() as *mut AnyObject;
                if wk.is_null() {
                    return;
                }
                let scroll: *mut AnyObject = msg_send![wk, scrollView];
                if !scroll.is_null() {
                    let _: () = msg_send![scroll, setContentInsetAdjustmentBehavior: UI_SCROLL_VIEW_CONTENT_INSET_ADJUSTMENT_NEVER];
                }
            }
        });
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(target_os = "android")]
    let builder = builder.plugin(wifi::init());
    builder
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(|app| {
            #[cfg(desktop)]
            {
                app.handle().plugin(tauri_plugin_updater::Builder::new().build())?;
                app.handle().plugin(tauri_plugin_process::init())?;
            }
            netkit::util::raise_fd_limit();
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let conn = db::open(&dir.join("nettools.db"))?;
            let _ = db::apply_retention(&conn);
            #[cfg(target_os = "ios")]
            disable_ios_inset_adjustment(app);
            let keychain = keychain::init();
            app.manage(AppState {
                db: Mutex::new(conn),
                tasks: Mutex::new(HashMap::new()),
                ssh: ssh::SshState::new(keychain),
                ai: ai::AiState::new(keychain),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            task_start,
            task_cancel,
            task_input,
            task_resize,
            net_info,
            servers_list,
            server_save,
            server_delete,
            servers_reorder,
            servers_import,
            tasks_list,
            task_get,
            task_delete,
            tasks_clear,
            settings_get,
            setting_set,
            ssh::ssh_hostkey_reply,
            ssh::known_hosts_list,
            ssh::known_host_delete,
            ssh::keychain_available,
            ssh::ssh_credentials_list,
            ssh::ssh_credential_save,
            ssh::ssh_credential_delete,
            ssh::sftp_home,
            ssh::sftp_list,
            ssh::sftp_mkdir,
            ssh::sftp_rename,
            ssh::sftp_remove,
            ssh::sftp_download,
            ssh::sftp_upload,
            ssh::sftp_cancel,
            ssh::ssh_exec,
            ssh::ssh_exec_cancel,
            ssh::server_exec,
            ai::ai_key_set,
            ai::ai_key_delete,
            ai::ai_key_has,
            ai::ai_models,
            ai::ai_chat,
            ai::ai_cancel,
            wifi::wifi_open_settings,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Tabalong NetTools");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn httpbench_history_drops_secrets() {
        let params = json!({
            "url": "https://admin:pw@example.com:8443/api?x=1",
            "headers": "Authorization: Bearer abc\nContent-Type: application/json\nX-Api-Key: k\ncookie: s=1\nAccept: */*",
            "connections": 8,
        });
        let r = redact_httpbench(&params);
        assert_eq!(r["url"], "https://example.com:8443/api?x=1");
        assert_eq!(r["headers"], "Content-Type: application/json\nAccept: */*");
        assert_eq!(r["connections"], 8);
        assert_eq!(strip_userinfo("example.com/a@b"), "example.com/a@b");
        assert_eq!(strip_userinfo("u@example.com"), "example.com");
    }

    #[test]
    fn speedtest_history_drops_url_credentials() {
        let params = json!({
            "protocol": "http",
            "downloadUrl": "https://u:p@speed.example.com/backend/garbage.php?ckSize=100",
            "uploadUrl": "https://speed.example.com/backend/empty.php",
            "pingUrl": "",
            "streams": 4,
        });
        let r = redact_speedtest(&params);
        assert_eq!(
            r["downloadUrl"],
            "https://speed.example.com/backend/garbage.php?ckSize=100"
        );
        assert_eq!(r["uploadUrl"], "https://speed.example.com/backend/empty.php");
        assert_eq!(r["pingUrl"], "");
        assert_eq!(r["streams"], 4);
    }
}
