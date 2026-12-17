//! Bring-your-own-key AI: the app talks straight to the provider the user
//! configured, with the user's own API key. There is no NetTools server.
//!
//! Requests run here, not in the webview, so the API key never reaches
//! JavaScript, the CSP stays closed, and local servers over plain HTTP
//! (Ollama, LM Studio) work on Android and iOS too. Keys live in the OS
//! keychain (or in memory for this run when there is none).

mod providers;
mod sse;

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use netkit::CancellationToken;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::State;
use tauri::ipc::Channel;

use crate::{AppState, keychain};
use providers::{HttpRequest, Piece};

/// Limits for what one request may send and receive.
const MAX_MESSAGES: usize = 400;
const MAX_TOOLS: usize = 8;
const MAX_INPUT_CHARS: usize = 400_000;
const MAX_OUTPUT_CHARS: usize = 400_000;
const MAX_ERROR_BODY: usize = 64 * 1024;
const MAX_MODELS_BODY: usize = 4 * 1024 * 1024;
const MAX_KEY_LEN: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// OpenAI Chat Completions and compatible servers (OpenRouter, Groq, DeepSeek, Ollama, LM Studio, ...)
    Openai,
    Anthropic,
    Gemini,
}

/// A provider profile. Stored by the UI in settings; only the key is kept here.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Provider {
    pub id: String,
    pub kind: Kind,
    pub base_url: String,
    #[serde(default)]
    pub model: String,
    /// The user allowed plain HTTP to a host that is not a known local
    /// address (an internal network on public ranges, e.g. 30.0.0.0/8).
    #[serde(default)]
    pub allow_http: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
    /// the result of a tool call, answering `tool_call_id`
    Tool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub role: Role,
    #[serde(default)]
    pub content: String,
    /// assistant: tools the model asked to call
    #[serde(default)]
    pub tool_calls: Vec<ToolCall>,
    /// tool: the call this result answers
    #[serde(default)]
    pub tool_call_id: Option<String>,
    /// tool: the tool name (Gemini matches results by name)
    #[serde(default)]
    pub name: Option<String>,
}

/// A tool call requested by the model. The app runs it (or not) and sends
/// the result back as a `tool` message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: Value,
    /// Gemini thought signature, sent back with the call as received
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
}

/// A tool the model may call; `parameters` is a JSON Schema object.
#[derive(Debug, Clone, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

/// A key and the origin it was entered for. A key is only ever sent to that
/// origin, so a changed base URL (or a caller passing another one) cannot
/// redirect it somewhere else.
#[derive(Clone, Serialize, Deserialize)]
struct StoredKey {
    key: String,
    origin: String,
}

impl std::fmt::Debug for StoredKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "StoredKey({})", self.origin)
    }
}

/// `https://api.openai.com` (scheme, host and port) of a base URL.
fn origin_of(base_url: &str) -> Result<String, String> {
    let url = reqwest::Url::parse(base_url.trim()).map_err(|_| "the base URL is not a valid URL".to_string())?;
    Ok(url.origin().ascii_serialization())
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum AiEvent {
    Delta {
        text: String,
    },
    /// a complete tool call; sent before `done`
    ToolCall {
        call: ToolCall,
    },
    Done {
        stop_reason: Option<String>,
    },
    Error {
        message: String,
    },
}

pub struct AiState {
    keychain: bool,
    /// keys for this run only, when there is no keychain
    memory_keys: Mutex<HashMap<String, StoredKey>>,
    running: Arc<Mutex<HashMap<String, CancellationToken>>>,
    client: Result<reqwest::Client, String>,
}

impl AiState {
    pub fn new(keychain: bool) -> Self {
        Self {
            keychain,
            memory_keys: Mutex::default(),
            running: Arc::default(),
            client: build_client(),
        }
    }

    fn running(&self) -> MutexGuard<'_, HashMap<String, CancellationToken>> {
        self.running.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn memory(&self) -> MutexGuard<'_, HashMap<String, StoredKey>> {
        self.memory_keys.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn client(&self) -> Result<reqwest::Client, String> {
        self.client.clone()
    }
}

/// rustls with the bundled Mozilla roots and the ring provider, the same TLS
/// stack as the rest of the app; no platform verifier setup is needed on Android.
fn build_client() -> Result<reqwest::Client, String> {
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    // ring, as in netkit: no cmake/NASM for Android, iOS and Windows builds.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut tls = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("TLS setup failed: {e}"))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    tls.alpn_protocols = vec![b"http/1.1".to_vec()];
    reqwest::Client::builder()
        .tls_backend_preconfigured(tls)
        .connect_timeout(Duration::from_secs(15))
        // between two reads: models can think for a while before the first token
        .read_timeout(Duration::from_secs(120))
        .redirect(reqwest::redirect::Policy::none())
        // straight to the provider: no system proxy sees the key or local traffic
        .no_proxy()
        .user_agent(concat!("TabalongNetTools/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("HTTP client setup failed: {e}"))
}

/// HTTPS everywhere; plain HTTP only to this device or the local network,
/// so a key is never sent in clear text over the internet, unless the user
/// allowed HTTP for this provider (`allow_http`).
pub fn validate_base_url(raw: &str, allow_http: bool) -> Result<(), String> {
    let url = reqwest::Url::parse(raw.trim()).map_err(|_| "the base URL is not a valid URL".to_string())?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err("the base URL must not contain a user name or password".into());
    }
    let host = url.host_str().unwrap_or_default();
    if host.is_empty() {
        return Err("the base URL has no host".into());
    }
    match url.scheme() {
        "https" => Ok(()),
        // Host names are resolved and checked again before each request (`check_plain_http`).
        "http" => match host_ip(host) {
            Some(ip) if !allow_http && !is_local_ip(ip) => Err(PLAIN_HTTP_ERR.into()),
            _ => Ok(()),
        },
        _ => Err("the base URL must start with https://".into()),
    }
}

/// The UI recognizes this error by its start (PLAIN_HTTP_REFUSED in app/src/stores/ai.ts).
const PLAIN_HTTP_ERR: &str =
    "use https, or http only for a server on this device or the local network (or tick \"Allow http to this address\")";

fn host_ip(host: &str) -> Option<IpAddr> {
    host.trim_start_matches('[').trim_end_matches(']').parse().ok()
}

fn is_local_name(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    h == "localhost" || h.ends_with(".localhost")
}

fn is_local_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_loopback() || ip.is_private() || ip.is_link_local() || is_cgnat(ip.octets()),
        IpAddr::V6(ip) => match ip.to_ipv4_mapped() {
            Some(v4) => is_local_ip(IpAddr::V4(v4)),
            None => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
        },
    }
}

/// Plain HTTP carries the key in clear text: allowed only when the host
/// resolves to this device or the local network (Ollama on `gpu.local`, ...),
/// or when the user allowed HTTP for this provider.
async fn check_plain_http(base_url: &str, allow_http: bool) -> Result<(), String> {
    let url = reqwest::Url::parse(base_url.trim()).map_err(|_| "the base URL is not a valid URL".to_string())?;
    if url.scheme() != "http" || allow_http {
        return Ok(());
    }
    let host = url.host_str().unwrap_or_default().to_string();
    if is_local_name(&host) {
        return Ok(());
    }
    if let Some(ip) = host_ip(&host) {
        return if is_local_ip(ip) {
            Ok(())
        } else {
            Err(PLAIN_HTTP_ERR.into())
        };
    }
    let port = url.port_or_known_default().unwrap_or(80);
    let addrs: Vec<_> = tokio::net::lookup_host((host.as_str(), port))
        .await
        .map_err(|_| format!("could not resolve {host}"))?
        .collect();
    if addrs.is_empty() || addrs.iter().any(|a| !is_local_ip(a.ip())) {
        return Err(PLAIN_HTTP_ERR.into());
    }
    Ok(())
}

/// 100.64.0.0/10, used by Tailscale and other overlay networks.
fn is_cgnat(o: [u8; 4]) -> bool {
    o[0] == 100 && (64..128).contains(&o[1])
}

/// Never let the key leak into a message shown in the UI.
fn redact(msg: impl Into<String>, key: Option<&str>) -> String {
    let msg = msg.into();
    match key {
        Some(k) if k.len() >= 4 => msg.replace(k, "***"),
        _ => msg,
    }
}

fn validate_provider(p: &Provider) -> Result<(), String> {
    if p.id.trim().is_empty() || p.id.len() > 128 {
        return Err("invalid provider id".into());
    }
    validate_base_url(&p.base_url, p.allow_http)
}

async fn read_stored(state: &AppState, provider_id: &str) -> Result<Option<StoredKey>, String> {
    if let Some(k) = state.ai.memory().get(provider_id).cloned() {
        return Ok(Some(k));
    }
    if !state.ai.keychain {
        return Ok(None);
    }
    let id = provider_id.to_string();
    let raw = tauri::async_runtime::spawn_blocking(move || keychain::ai_get(&id))
        .await
        .map_err(|e| e.to_string())??;
    // An unreadable entry is treated as missing: the user enters the key again.
    Ok(raw.and_then(|r| serde_json::from_str::<StoredKey>(&r).ok()))
}

/// The key for this provider, only if it was saved for the same origin.
async fn read_key(state: &AppState, provider_id: &str, base_url: &str) -> Result<Option<String>, String> {
    let origin = origin_of(base_url)?;
    Ok(read_stored(state, provider_id)
        .await?
        .filter(|k| k.origin == origin)
        .map(|k| k.key))
}

async fn require_key(state: &AppState, p: &Provider) -> Result<Option<String>, String> {
    if let Some(stored) = read_stored(state, &p.id).await?
        && stored.origin != origin_of(&p.base_url)?
    {
        return Err("the base URL changed since the API key was saved; enter the key again in Settings > AI".into());
    }
    let key = read_key(state, &p.id, &p.base_url).await?;
    if key.is_none() && p.kind != Kind::Openai {
        return Err("no API key is saved for this provider; add it in Settings > AI".into());
    }
    Ok(key)
}

fn build(client: &reqwest::Client, req: &HttpRequest, post: bool) -> reqwest::RequestBuilder {
    let mut rb = if post {
        client
            .post(&req.url)
            .header("content-type", "application/json")
            .body(req.body.to_string())
    } else {
        client.get(&req.url)
    };
    for (name, value) in &req.headers {
        rb = rb.header(*name, value);
    }
    rb
}

/// Reads at most `limit` bytes of a body.
async fn read_capped(mut resp: reqwest::Response, limit: usize) -> Result<Vec<u8>, reqwest::Error> {
    let mut out = Vec::new();
    while let Some(chunk) = resp.chunk().await? {
        let room = limit.saturating_sub(out.len());
        out.extend_from_slice(&chunk[..chunk.len().min(room)]);
        if out.len() >= limit {
            break;
        }
    }
    Ok(out)
}

/// "HTTP 401: invalid x-api-key" from an error response.
async fn http_error(resp: reqwest::Response) -> String {
    let status = resp.status();
    let body = read_capped(resp, MAX_ERROR_BODY).await.unwrap_or_default();
    let detail = serde_json::from_slice::<Value>(&body)
        .ok()
        .and_then(|v| providers::error_message(&v))
        .unwrap_or_else(|| String::from_utf8_lossy(&body).chars().take(300).collect());
    let detail = detail.trim();
    if detail.is_empty() {
        format!("HTTP {status}")
    } else {
        format!("HTTP {}: {detail}", status.as_u16())
    }
}

fn request_error(e: &reqwest::Error) -> String {
    if e.is_timeout() {
        "the AI server did not answer in time".into()
    } else if e.is_connect() {
        "could not connect to the AI server; check the base URL and the network".into()
    } else {
        let mut s = e.to_string();
        if let Some(u) = e.url() {
            s = s.replace(&format!(" ({u})"), "");
        }
        s
    }
}

// ---------- commands ----------

/// Saves (or, with an empty key, removes) the API key of a provider.
#[tauri::command]
pub async fn ai_key_set(
    state: State<'_, AppState>,
    provider_id: String,
    key: String,
    base_url: String,
    allow_http: Option<bool>,
) -> Result<(), String> {
    let key = key.trim().to_string();
    if provider_id.trim().is_empty() {
        return Err("invalid provider id".into());
    }
    if key.len() > MAX_KEY_LEN || key.chars().any(char::is_control) {
        return Err("the API key looks invalid".into());
    }
    if key.is_empty() {
        return ai_key_delete(state, provider_id).await;
    }
    validate_base_url(&base_url, allow_http.unwrap_or(false))?;
    let stored = StoredKey {
        key,
        origin: origin_of(&base_url)?,
    };
    if !state.ai.keychain {
        state.ai.memory().insert(provider_id, stored);
        return Ok(());
    }
    let id = provider_id.clone();
    let json = serde_json::to_string(&stored).map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || keychain::ai_put(&id, &json))
        .await
        .map_err(|e| e.to_string())??;
    state.ai.memory().remove(&provider_id);
    Ok(())
}

#[tauri::command]
pub async fn ai_key_delete(state: State<'_, AppState>, provider_id: String) -> Result<(), String> {
    state.ai.memory().remove(&provider_id);
    if !state.ai.keychain {
        return Ok(());
    }
    tauri::async_runtime::spawn_blocking(move || keychain::ai_delete(&provider_id))
        .await
        .map_err(|e| e.to_string())?
}

/// Whether a key is saved for this provider and base URL origin.
#[tauri::command]
pub async fn ai_key_has(state: State<'_, AppState>, provider_id: String, base_url: String) -> Result<bool, String> {
    Ok(read_key(&state, &provider_id, &base_url).await?.is_some())
}

/// Lists the models the key can use; doubles as the connection test.
#[tauri::command]
pub async fn ai_models(state: State<'_, AppState>, provider: Provider) -> Result<Vec<String>, String> {
    validate_provider(&provider)?;
    check_plain_http(&provider.base_url, provider.allow_http).await?;
    let key = require_key(&state, &provider).await?;
    let client = state.ai.client()?;
    let req = providers::models_request(&provider, key.as_deref());
    let k = key.as_deref();
    let resp = build(&client, &req, false)
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| redact(request_error(&e), k))?;
    if !resp.status().is_success() {
        return Err(redact(http_error(resp).await, k));
    }
    let body = read_capped(resp, MAX_MODELS_BODY)
        .await
        .map_err(|e| redact(request_error(&e), k))?;
    let v: Value =
        serde_json::from_slice(&body).map_err(|_| "the AI server sent an unexpected model list".to_string())?;
    Ok(providers::parse_models(provider.kind, &v))
}

/// Starts a streamed answer; returns a request id for `ai_cancel`.
#[tauri::command]
pub async fn ai_chat(
    state: State<'_, AppState>,
    provider: Provider,
    system: String,
    messages: Vec<ChatMessage>,
    tools: Option<Vec<ToolSpec>>,
    on_event: Channel<AiEvent>,
) -> Result<String, String> {
    let tools = tools.unwrap_or_default();
    if tools.len() > MAX_TOOLS
        || tools
            .iter()
            .any(|t| t.name.is_empty() || t.name.len() > 64 || !t.parameters.is_object())
    {
        return Err("invalid tool definitions".into());
    }
    validate_provider(&provider)?;
    if provider.model.trim().is_empty() {
        return Err("choose a model for this provider in Settings > AI".into());
    }
    if messages.is_empty() || messages.len() > MAX_MESSAGES {
        return Err("the conversation is empty or too long; start a new chat".into());
    }
    let size = system.len()
        + messages
            .iter()
            .map(|m| {
                m.content.len()
                    + m.tool_calls
                        .iter()
                        .map(|c| c.arguments.to_string().len() + c.signature.as_ref().map_or(0, String::len))
                        .sum::<usize>()
            })
            .sum::<usize>();
    if size > MAX_INPUT_CHARS {
        return Err("the conversation is too long; start a new chat".into());
    }
    check_plain_http(&provider.base_url, provider.allow_http).await?;
    let key = require_key(&state, &provider).await?;
    let client = state.ai.client()?;
    let req = providers::chat_request(&provider, key.as_deref(), &system, &messages, &tools);

    let id = uuid::Uuid::new_v4().to_string();
    let cancel = CancellationToken::new();
    state.ai.running().insert(id.clone(), cancel.clone());
    let kind = provider.kind;
    let running = state.ai.running.clone();
    let request_id = id.clone();
    tauri::async_runtime::spawn(async move {
        let event = tokio::select! {
            r = stream(&client, &req, kind, &on_event) => match r {
                Ok(stop_reason) => AiEvent::Done { stop_reason },
                Err(message) => AiEvent::Error { message: redact(message, key.as_deref()) },
            },
            _ = cancel.cancelled() => AiEvent::Done { stop_reason: Some("cancelled".into()) },
        };
        let _ = on_event.send(event);
        running.lock().unwrap_or_else(|p| p.into_inner()).remove(&id);
    });
    Ok(request_id)
}

#[tauri::command]
pub fn ai_cancel(state: State<'_, AppState>, request_id: String) {
    if let Some(c) = state.ai.running().remove(&request_id) {
        c.cancel();
    }
}

async fn stream(
    client: &reqwest::Client,
    req: &HttpRequest,
    kind: Kind,
    on_event: &Channel<AiEvent>,
) -> Result<Option<String>, String> {
    let mut resp = build(client, req, true).send().await.map_err(|e| request_error(&e))?;
    if !resp.status().is_success() {
        return Err(http_error(resp).await);
    }
    let is_sse = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.to_ascii_lowercase().starts_with("text/event-stream"));
    if !is_sse {
        // e.g. a base URL that points at a web page, or a server that ignores `stream`
        let body = read_capped(resp, MAX_ERROR_BODY).await.unwrap_or_default();
        let detail = serde_json::from_slice::<Value>(&body)
            .ok()
            .and_then(|v| providers::error_message(&v))
            .unwrap_or_else(|| "check the base URL and the API type".into());
        return Err(format!("the AI server did not send a streamed answer: {detail}"));
    }
    let mut decoder = sse::SseDecoder::default();
    let mut state = providers::StreamState::new(kind);
    let mut stop: Option<String> = None;
    let mut written = 0usize;
    // Ok(true) = the window is gone, stop reading
    let mut handle = |pieces: Vec<Piece>, stop: &mut Option<String>| -> Result<bool, String> {
        for piece in pieces {
            let event = match piece {
                Piece::Text(text) => {
                    written += text.len();
                    if written > MAX_OUTPUT_CHARS {
                        return Err("the answer is too long and was cut off".into());
                    }
                    AiEvent::Delta { text }
                }
                Piece::Tool(call) => AiEvent::ToolCall { call },
                Piece::Stop(reason) => {
                    if reason.is_some() {
                        *stop = reason;
                    }
                    continue;
                }
                Piece::Error(message) => return Err(message),
            };
            if on_event.send(event).is_err() {
                return Ok(true);
            }
        }
        Ok(false)
    };
    while let Some(chunk) = resp.chunk().await.map_err(|e| request_error(&e))? {
        for ev in decoder.feed(&chunk)? {
            if handle(state.event(&ev.event, &ev.data), &mut stop)? {
                return Ok(stop);
            }
        }
    }
    for ev in decoder.finish() {
        if handle(state.event(&ev.event, &ev.data), &mut stop)? {
            return Ok(stop);
        }
    }
    handle(state.finish(), &mut stop)?;
    Ok(stop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_url_rules() {
        let v = |u: &str| validate_base_url(u, false);
        assert!(v("https://api.openai.com/v1").is_ok());
        assert!(v("http://localhost:11434/v1").is_ok());
        assert!(v("http://127.0.0.1:1234/v1").is_ok());
        assert!(v("http://192.168.1.20:11434/v1").is_ok());
        assert!(v("http://[::1]:11434/v1").is_ok());
        assert!(v("http://100.101.1.2:11434/v1").is_ok());
        assert!(v("http://gpu.local:11434/v1").is_ok());
        assert!(v("http://[::ffff:8.8.8.8]/v1").is_err());
        assert!(v("http://8.8.8.8/v1").is_err());
        assert!(v("http://30.10.10.113:20128/v1").is_err());
        assert!(v("ftp://x/v1").is_err());
        assert!(v("https://user:pw@api.example.com").is_err());
        assert!(v("not a url").is_err());
    }

    #[test]
    fn plain_http_error_keeps_the_prefix_the_ui_matches() {
        assert!(PLAIN_HTTP_ERR.starts_with("use https, or http only"));
    }

    #[test]
    fn allow_http_only_relaxes_the_scheme_rule() {
        assert!(validate_base_url("http://30.10.10.113:20128/v1", true).is_ok());
        assert!(validate_base_url("ftp://30.10.10.113/v1", true).is_err());
        assert!(validate_base_url("http://user:pw@30.10.10.113/v1", true).is_err());
        assert!(validate_base_url("http://[2001:db8::1]/v1", true).is_ok());
    }

    #[tokio::test]
    async fn plain_http_needs_a_local_address() {
        assert!(check_plain_http("https://api.example.com/v1", false).await.is_ok());
        assert!(check_plain_http("http://localhost:11434/v1", false).await.is_ok());
        assert!(check_plain_http("http://10.0.0.5:11434/v1", false).await.is_ok());
        assert!(check_plain_http("http://8.8.8.8/v1", false).await.is_err());
        assert!(check_plain_http("http://30.10.10.113:20128/v1", true).await.is_ok());
        // allowed host names are not resolved (no DNS in this test)
        assert!(check_plain_http("http://nonexistent.invalid/v1", true).await.is_ok());
    }

    #[test]
    fn key_origin() {
        assert_eq!(
            origin_of("https://api.openai.com/v1/").unwrap(),
            "https://api.openai.com"
        );
        assert_eq!(origin_of("http://10.0.0.5:11434/v1").unwrap(), "http://10.0.0.5:11434");
        assert_ne!(
            origin_of("https://evil.example/v1").unwrap(),
            origin_of("https://api.openai.com/v1").unwrap()
        );
    }

    #[test]
    fn redacts_key() {
        assert_eq!(redact("bad key sk-abcdef here", Some("sk-abcdef")), "bad key *** here");
        assert_eq!(redact("short", Some("ab")), "short");
        assert_eq!(redact("none", None), "none");
    }
}
