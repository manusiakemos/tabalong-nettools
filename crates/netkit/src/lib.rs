//! Network diagnostic tools shared by every Tabalong NetTools target.
//!
//! Each tool is an async function that takes its parameters and a [`Ctx`],
//! streams results through the context sink, and returns a summary value.
//! The context carries a [`CancellationToken`]; every tool checks it at least
//! every 200 ms so a stop request finishes in well under a second.

pub mod dns;
pub mod http_client;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod httpbench;
pub mod icmp;
pub mod ipinfo;
pub mod lanscan;
pub mod netinfo;
pub mod ping;
pub mod portscan;
pub mod services;
pub mod speedtest;
pub mod ssh;
pub mod telnet;
pub mod traceroute;
pub mod util;
pub mod whois;
pub mod wifi;

use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::mpsc;
pub use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskStatus {
    Running,
    Ok,
    Cancelled,
    Error,
}

impl TaskStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            TaskStatus::Running => "running",
            TaskStatus::Ok => "ok",
            TaskStatus::Cancelled => "cancelled",
            TaskStatus::Error => "error",
        }
    }
}

/// Events streamed to the UI while a task runs. Serialized with a `type` tag.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum TaskEvent {
    Started {
        task_id: String,
    },
    Item {
        data: Value,
    },
    Progress {
        done: u64,
        total: u64,
        eta_ms: Option<u64>,
    },
    Log {
        message: String,
    },
    Output {
        data: Vec<u8>,
    },
    /// SSH: the host key needs the user's decision (`status` is `new` or `changed`).
    HostKey {
        host: String,
        port: u16,
        algorithm: String,
        fingerprint: String,
        status: String,
        known_fingerprint: Option<String>,
    },
    /// SSH: logged in and the shell is open; SFTP can be used.
    Connected {
        server_version: Option<String>,
    },
    Finished {
        status: TaskStatus,
        summary: Option<Value>,
        error: Option<String>,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid parameters: {0}")]
    InvalidParams(String),
    #[error("cannot resolve host: {0}")]
    Resolve(String),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Other(String),
    #[error("cancelled")]
    Cancelled,
}

pub type Result<T> = std::result::Result<T, Error>;

type Sink = Arc<dyn Fn(TaskEvent) + Send + Sync>;

/// Per-task context: cancellation plus the event sink.
#[derive(Clone)]
pub struct Ctx {
    pub cancel: CancellationToken,
    sink: Sink,
}

impl Ctx {
    pub fn new(cancel: CancellationToken, sink: impl Fn(TaskEvent) + Send + Sync + 'static) -> Self {
        Self {
            cancel,
            sink: Arc::new(sink),
        }
    }

    pub fn emit(&self, event: TaskEvent) {
        (self.sink)(event);
    }

    pub fn item<T: Serialize>(&self, value: &T) {
        if let Ok(data) = serde_json::to_value(value) {
            self.emit(TaskEvent::Item { data });
        }
    }

    pub fn log(&self, message: impl Into<String>) {
        self.emit(TaskEvent::Log {
            message: message.into(),
        });
    }

    pub fn progress(&self, done: u64, total: u64, eta_ms: Option<u64>) {
        self.emit(TaskEvent::Progress { done, total, eta_ms });
    }

    pub fn output(&self, data: Vec<u8>) {
        self.emit(TaskEvent::Output { data });
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolKind {
    Ping,
    Traceroute,
    Dns,
    Portscan,
    Whois,
    Telnet,
    Ssh,
    Lanscan,
    Httpbench,
    Wifi,
    Speedtest,
    Ipinfo,
}

/// HTTP Benchmark is compiled for desktop targets only.
pub const HTTPBENCH_SUPPORTED: bool = cfg!(not(any(target_os = "android", target_os = "ios")));

impl ToolKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ToolKind::Ping => "ping",
            ToolKind::Traceroute => "traceroute",
            ToolKind::Dns => "dns",
            ToolKind::Portscan => "portscan",
            ToolKind::Whois => "whois",
            ToolKind::Telnet => "telnet",
            ToolKind::Ssh => "ssh",
            ToolKind::Lanscan => "lanscan",
            ToolKind::Httpbench => "httpbench",
            ToolKind::Wifi => "wifi",
            ToolKind::Speedtest => "speedtest",
            ToolKind::Ipinfo => "ipinfo",
        }
    }
}

fn params<T: DeserializeOwned>(value: Value) -> Result<T> {
    serde_json::from_value(value).map_err(|e| Error::InvalidParams(e.to_string()))
}

fn summary<T: Serialize>(value: T) -> Result<Value> {
    serde_json::to_value(value).map_err(|e| Error::Other(e.to_string()))
}

/// Channels and hooks of an interactive session (Telnet and SSH).
pub struct Interactive {
    /// Bytes typed in the terminal.
    pub input: mpsc::Receiver<Vec<u8>>,
    /// Terminal size changes (columns, rows).
    pub resize: mpsc::Receiver<(u16, u16)>,
    /// Required for SSH: host key trust and a hook that receives the live connection.
    pub ssh: Option<SshHooks>,
}

pub struct SshHooks {
    pub verifier: std::sync::Arc<dyn ssh::HostKeyVerifier>,
    pub on_connected: Box<dyn FnOnce(std::sync::Arc<ssh::SshConn>) + Send>,
}

/// Runs one tool. `interactive` is only used by Telnet and SSH.
pub async fn run_tool(kind: ToolKind, raw: Value, ctx: &Ctx, interactive: Option<Interactive>) -> Result<Value> {
    #[cfg(target_os = "android")]
    if !matches!(
        kind,
        ToolKind::Dns | ToolKind::Whois | ToolKind::Wifi | ToolKind::Ipinfo
    ) && util::local_network_blocked()
    {
        ctx.log(
            "Android is blocking local network access. To reach devices on your Wi-Fi/LAN, \
             allow the Nearby devices permission for this app in system Settings.",
        );
    }
    match kind {
        ToolKind::Ping => summary(ping::run(params(raw)?, ctx).await?),
        ToolKind::Traceroute => summary(traceroute::run(params(raw)?, ctx).await?),
        ToolKind::Dns => summary(dns::run(params(raw)?, ctx).await?),
        ToolKind::Portscan => summary(portscan::run(params(raw)?, ctx).await?),
        ToolKind::Whois => summary(whois::run(params(raw)?, ctx).await?),
        ToolKind::Telnet => {
            let io = interactive.ok_or_else(|| Error::Other("telnet needs an input channel".into()))?;
            summary(telnet::run(params(raw)?, ctx, io.input, io.resize).await?)
        }
        ToolKind::Ssh => {
            let io = interactive.ok_or_else(|| Error::Other("ssh needs an input channel".into()))?;
            let hooks = io
                .ssh
                .ok_or_else(|| Error::Other("ssh needs a host key verifier".into()))?;
            summary(
                ssh::run(
                    params(raw)?,
                    ctx,
                    io.input,
                    io.resize,
                    hooks.verifier,
                    hooks.on_connected,
                )
                .await?,
            )
        }
        ToolKind::Lanscan => summary(lanscan::run(params(raw)?, ctx).await?),
        ToolKind::Wifi => summary(wifi::run(params(raw)?, ctx).await?),
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        ToolKind::Httpbench => summary(httpbench::run(params(raw)?, ctx).await?),
        #[cfg(any(target_os = "android", target_os = "ios"))]
        ToolKind::Httpbench => {
            let _ = raw;
            Err(Error::Other("HTTP Benchmark is only available on desktop".into()))
        }
        ToolKind::Speedtest => summary(speedtest::run(params(raw)?, ctx).await?),
        ToolKind::Ipinfo => summary(ipinfo::run(params(raw)?, ctx).await?),
    }
}

/// Runs a tool and turns its outcome into the final event.
pub async fn run_to_finish(kind: ToolKind, raw: Value, ctx: &Ctx, interactive: Option<Interactive>) -> TaskEvent {
    match run_tool(kind, raw, ctx, interactive).await {
        Ok(summary) => TaskEvent::Finished {
            status: if ctx.is_cancelled() {
                TaskStatus::Cancelled
            } else {
                TaskStatus::Ok
            },
            summary: Some(summary),
            error: None,
        },
        Err(Error::Cancelled) => TaskEvent::Finished {
            status: TaskStatus::Cancelled,
            summary: None,
            error: None,
        },
        Err(e) => TaskEvent::Finished {
            status: if ctx.is_cancelled() {
                TaskStatus::Cancelled
            } else {
                TaskStatus::Error
            },
            summary: None,
            error: Some(e.to_string()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_serialization_uses_type_tag_and_camel_case() {
        let ev = TaskEvent::Progress {
            done: 1,
            total: 2,
            eta_ms: Some(5),
        };
        let v = serde_json::to_value(ev).unwrap();
        assert_eq!(v["type"], "progress");
        assert_eq!(v["etaMs"], 5);

        let ev = TaskEvent::Finished {
            status: TaskStatus::Cancelled,
            summary: None,
            error: None,
        };
        let v = serde_json::to_value(ev).unwrap();
        assert_eq!(v["type"], "finished");
        assert_eq!(v["status"], "cancelled");
    }

    #[test]
    fn tool_kind_round_trip() {
        let k: ToolKind = serde_json::from_str("\"portscan\"").unwrap();
        assert_eq!(k, ToolKind::Portscan);
        assert_eq!(k.as_str(), "portscan");
    }
}
