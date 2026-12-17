//! Request shapes and stream parsing for the three supported APIs:
//! OpenAI-compatible Chat Completions, Anthropic Messages and Google Gemini,
//! including tool calls. Pure functions, so they can be tested without a network.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Value, json};

use super::{ChatMessage, Kind, Provider, Role, ToolCall, ToolSpec};

/// Anthropic requires an output limit on every request.
const ANTHROPIC_MAX_TOKENS: u32 = 4096;
const ANTHROPIC_VERSION: &str = "2023-06-01";

/// One parsed piece of a streamed answer.
#[derive(Debug, PartialEq)]
pub enum Piece {
    Text(String),
    /// a complete tool call
    Tool(ToolCall),
    /// the model finished; carries the provider's stop reason
    Stop(Option<String>),
    Error(String),
}

pub struct HttpRequest {
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Value,
}

fn base(p: &Provider) -> &str {
    p.base_url.trim().trim_end_matches('/')
}

fn auth_headers(p: &Provider, key: Option<&str>) -> Vec<(&'static str, String)> {
    let key = key.filter(|k| !k.is_empty());
    match p.kind {
        // Local servers (Ollama, LM Studio, 9Router, OmniRoute) may need no key.
        Kind::Openai => key
            .map(|k| vec![("authorization", format!("Bearer {k}"))])
            .unwrap_or_default(),
        Kind::Anthropic => {
            let mut h = vec![("anthropic-version", ANTHROPIC_VERSION.to_string())];
            if let Some(k) = key {
                h.push(("x-api-key", k.to_string()));
            }
            h
        }
        // Header, not `?key=`: the key must never appear in a URL or an error message.
        Kind::Gemini => key.map(|k| vec![("x-goog-api-key", k.to_string())]).unwrap_or_default(),
    }
}

/// Model list endpoint.
pub fn models_request(p: &Provider, key: Option<&str>) -> HttpRequest {
    let url = match p.kind {
        Kind::Openai => format!("{}/models", base(p)),
        Kind::Anthropic => format!("{}/models?limit=1000", base(p)),
        Kind::Gemini => format!("{}/models?pageSize=1000", base(p)),
    };
    HttpRequest {
        url,
        headers: auth_headers(p, key),
        body: Value::Null,
    }
}

pub fn parse_models(kind: Kind, body: &Value) -> Vec<String> {
    let mut out: Vec<String> = match kind {
        Kind::Openai | Kind::Anthropic => body
            .get("data")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|m| m.get("id")?.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
        Kind::Gemini => body
            .get("models")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter(|m| {
                        m.get("supportedGenerationMethods")
                            .and_then(Value::as_array)
                            .is_none_or(|ms| ms.iter().any(|x| x.as_str() == Some("generateContent")))
                    })
                    .filter_map(|m| m.get("name")?.as_str())
                    .map(|n| n.strip_prefix("models/").unwrap_or(n).to_string())
                    .collect()
            })
            .unwrap_or_default(),
    };
    out.sort();
    out.dedup();
    out
}

/// The conversation from its first user turn: a trimmed history must not
/// start with an assistant turn or a tool result whose call was cut off.
fn from_first_user(messages: &[ChatMessage]) -> impl Iterator<Item = &ChatMessage> {
    messages.iter().skip_while(|m| m.role != Role::User)
}

/// Anthropic and Gemini: `(role, content blocks)` turns that alternate, with
/// tool results sent as user turns. Neighbouring turns of one role (a failed
/// answer in between, or several tool results) are merged.
fn block_turns(kind: Kind, messages: &[ChatMessage]) -> Vec<(&'static str, Vec<Value>)> {
    let mut out: Vec<(&'static str, Vec<Value>)> = Vec::new();
    for m in from_first_user(messages) {
        let text = m.content.trim();
        let (role, blocks): (&'static str, Vec<Value>) = match (kind, m.role) {
            (Kind::Anthropic, Role::User) => ("user", text_block(kind, text)),
            (Kind::Anthropic, Role::Assistant) => {
                let mut b = text_block(kind, text);
                b.extend(m.tool_calls.iter().map(|c| {
                    let input = if c.arguments.is_object() {
                        c.arguments.clone()
                    } else {
                        json!({})
                    };
                    json!({ "type": "tool_use", "id": c.id, "name": c.name, "input": input })
                }));
                ("assistant", b)
            }
            (Kind::Anthropic, Role::Tool) => (
                "user",
                vec![json!({
                    "type": "tool_result",
                    "tool_use_id": m.tool_call_id.clone().unwrap_or_default(),
                    "content": if text.is_empty() { "(no output)" } else { text },
                })],
            ),
            (_, Role::User) => ("user", text_block(kind, text)),
            (_, Role::Assistant) => {
                let mut b = text_block(kind, text);
                b.extend(m.tool_calls.iter().map(|c| {
                    let mut part = json!({ "functionCall": { "name": c.name, "args": c.arguments } });
                    if !c.id.starts_with(LOCAL_ID) {
                        part["functionCall"]["id"] = Value::String(c.id.clone());
                    }
                    // Gemini 3 rejects a function call sent back without its signature.
                    if let Some(sig) = &c.signature {
                        part["thoughtSignature"] = Value::String(sig.clone());
                    }
                    part
                }));
                ("model", b)
            }
            (_, Role::Tool) => {
                let mut part = json!({
                    "functionResponse": {
                        "name": m.name.clone().unwrap_or_default(),
                        "response": { "output": text },
                    }
                });
                // echo ids Gemini sent itself, never ones made up here
                if let Some(id) = m.tool_call_id.as_deref().filter(|id| !id.starts_with(LOCAL_ID)) {
                    part["functionResponse"]["id"] = Value::String(id.to_string());
                }
                ("user", vec![part])
            }
        };
        if blocks.is_empty() {
            continue;
        }
        match out.last_mut() {
            Some((r, b)) if *r == role => b.extend(blocks),
            _ => out.push((role, blocks)),
        }
    }
    out
}

fn text_block(kind: Kind, text: &str) -> Vec<Value> {
    if text.is_empty() {
        Vec::new()
    } else if kind == Kind::Anthropic {
        vec![json!({ "type": "text", "text": text })]
    } else {
        vec![json!({ "text": text })]
    }
}

/// Chat Completions messages; tool calls and results keep their own roles.
fn openai_messages(system: &str, messages: &[ChatMessage]) -> Vec<Value> {
    let mut msgs = Vec::with_capacity(messages.len() + 1);
    if !system.is_empty() {
        msgs.push(json!({ "role": "system", "content": system }));
    }
    for m in from_first_user(messages) {
        match m.role {
            Role::User => msgs.push(json!({ "role": "user", "content": m.content })),
            Role::Assistant if m.tool_calls.is_empty() => {
                if !m.content.trim().is_empty() {
                    msgs.push(json!({ "role": "assistant", "content": m.content }));
                }
            }
            Role::Assistant => {
                let calls: Vec<Value> = m
                    .tool_calls
                    .iter()
                    .map(|c| {
                        json!({
                            "id": c.id,
                            "type": "function",
                            "function": { "name": c.name, "arguments": c.arguments.to_string() },
                        })
                    })
                    .collect();
                let content = if m.content.trim().is_empty() {
                    Value::Null
                } else {
                    Value::String(m.content.clone())
                };
                msgs.push(json!({ "role": "assistant", "content": content, "tool_calls": calls }));
            }
            Role::Tool => msgs.push(json!({
                "role": "tool",
                "tool_call_id": m.tool_call_id.clone().unwrap_or_default(),
                "content": m.content,
            })),
        }
    }
    msgs
}

/// Streaming chat request, with `tools` the model may call.
pub fn chat_request(
    p: &Provider,
    key: Option<&str>,
    system: &str,
    messages: &[ChatMessage],
    tools: &[ToolSpec],
) -> HttpRequest {
    let model = p.model.trim();
    let mut headers = auth_headers(p, key);
    headers.push(("accept", "text/event-stream".into()));
    let (url, body) = match p.kind {
        Kind::Openai => {
            let mut body = json!({ "model": model, "messages": openai_messages(system, messages), "stream": true });
            if !tools.is_empty() {
                body["tools"] = tools
                    .iter()
                    .map(|t| {
                        json!({
                            "type": "function",
                            "function": { "name": t.name, "description": t.description, "parameters": t.parameters },
                        })
                    })
                    .collect();
            }
            (format!("{}/chat/completions", base(p)), body)
        }
        Kind::Anthropic => {
            let msgs: Vec<Value> = block_turns(Kind::Anthropic, messages)
                .into_iter()
                .map(|(role, content)| json!({ "role": role, "content": content }))
                .collect();
            let mut body = json!({
                "model": model,
                "max_tokens": ANTHROPIC_MAX_TOKENS,
                "messages": msgs,
                "stream": true,
            });
            if !system.is_empty() {
                body["system"] = Value::String(system.to_string());
            }
            if !tools.is_empty() {
                body["tools"] = tools
                    .iter()
                    .map(|t| json!({ "name": t.name, "description": t.description, "input_schema": t.parameters }))
                    .collect();
            }
            (format!("{}/messages", base(p)), body)
        }
        Kind::Gemini => {
            let contents: Vec<Value> = block_turns(Kind::Gemini, messages)
                .into_iter()
                .map(|(role, parts)| json!({ "role": role, "parts": parts }))
                .collect();
            let mut body = json!({ "contents": contents });
            if !system.is_empty() {
                body["systemInstruction"] = json!({ "parts": [{ "text": system }] });
            }
            if !tools.is_empty() {
                let decls: Vec<Value> = tools
                    .iter()
                    .map(|t| json!({ "name": t.name, "description": t.description, "parameters": t.parameters }))
                    .collect();
                body["tools"] = json!([{ "functionDeclarations": decls }]);
            }
            let model = model.strip_prefix("models/").unwrap_or(model);
            (
                format!("{}/models/{model}:streamGenerateContent?alt=sse", base(p)),
                body,
            )
        }
    };
    HttpRequest { url, headers, body }
}

/// Tool call arguments arrive as JSON text; anything unparsable is passed on
/// as `{ "_raw": text }` so the caller can answer with an error.
fn parse_args(raw: &str) -> Value {
    let raw = raw.trim();
    if raw.is_empty() {
        return json!({});
    }
    match serde_json::from_str::<Value>(raw) {
        Ok(v) if v.is_object() => v,
        _ => json!({ "_raw": raw }),
    }
}

/// Arguments that are not an object (Gemini `args: null`, ...) become `{}` / `{ "_raw": ... }`.
fn object_args(v: Option<&Value>) -> Value {
    match v {
        Some(v) if v.is_object() => v.clone(),
        None | Some(Value::Null) => json!({}),
        Some(v) => json!({ "_raw": v.to_string() }),
    }
}

/// Prefix of ids generated here; Gemini only gets back ids it sent itself.
const LOCAL_ID: &str = "nt_";

/// Turns SSE events into answer pieces. Tool call arguments stream in
/// fragments (OpenAI, Anthropic), so calls are assembled here and emitted
/// once complete.
pub struct StreamState {
    kind: Kind,
    /// index -> (id, name, arguments so far)
    calls: BTreeMap<u64, (String, String, String)>,
    /// ids for calls the provider sent without one: random per request, so
    /// they never repeat across rounds of one conversation
    prefix: String,
    seq: usize,
    /// call ids already sent in this answer
    seen: std::collections::HashSet<String>,
}

impl StreamState {
    pub fn new(kind: Kind) -> Self {
        Self {
            kind,
            calls: BTreeMap::new(),
            prefix: format!("{LOCAL_ID}{}_", &uuid::Uuid::new_v4().simple().to_string()[..8]),
            seq: 0,
            seen: Default::default(),
        }
    }

    fn next_id(&mut self) -> String {
        self.seq += 1;
        format!("{}{}", self.prefix, self.seq)
    }

    /// Every call of an answer gets its own id: the UI ties each approval
    /// and result to the id, and providers reject repeated ids. Some proxies
    /// and local servers send empty ids or the same id twice.
    fn unique(&mut self, pieces: Vec<Piece>) -> Vec<Piece> {
        pieces
            .into_iter()
            .map(|p| match p {
                Piece::Tool(mut c) => {
                    if c.id.is_empty() || self.seen.contains(&c.id) {
                        c.id = self.next_id();
                    }
                    self.seen.insert(c.id.clone());
                    Piece::Tool(c)
                }
                p => p,
            })
            .collect()
    }

    /// Calls still being assembled when the stream ends.
    pub fn finish(&mut self) -> Vec<Piece> {
        let pieces = self.take_calls();
        self.unique(pieces)
    }

    pub fn event(&mut self, event: &str, data: &str) -> Vec<Piece> {
        let pieces = self.parse(event, data);
        self.unique(pieces)
    }

    fn take_calls(&mut self) -> Vec<Piece> {
        std::mem::take(&mut self.calls)
            .into_values()
            .map(|(id, name, args)| {
                Piece::Tool(ToolCall {
                    id,
                    name,
                    arguments: parse_args(&args),
                    signature: None,
                })
            })
            .collect()
    }

    fn parse(&mut self, event: &str, data: &str) -> Vec<Piece> {
        let data = data.trim();
        if self.kind == Kind::Openai && data == "[DONE]" {
            let mut out = self.take_calls();
            out.push(Piece::Stop(None));
            return out;
        }
        let Ok(v) = serde_json::from_str::<Value>(data) else {
            return Vec::new();
        };
        if let Some(msg) = error_message(&v) {
            return vec![Piece::Error(msg)];
        }
        match self.kind {
            Kind::Openai => self.openai(&v),
            Kind::Anthropic => self.anthropic(event, &v),
            Kind::Gemini => self.gemini(&v),
        }
    }

    fn openai(&mut self, v: &Value) -> Vec<Piece> {
        let Some(choice) = v.get("choices").and_then(|c| c.get(0)) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Some(t) = choice.pointer("/delta/content").and_then(Value::as_str)
            && !t.is_empty()
        {
            out.push(Piece::Text(t.to_string()));
        }
        let deltas: Vec<Value> = choice
            .pointer("/delta/tool_calls")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for (pos, tc) in deltas.iter().enumerate() {
            let id = tc
                .get("id")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(String::from);
            // Some compatible servers omit `index`: fall back to the position,
            // and a new id at a used index starts a new call.
            let mut index = tc.get("index").and_then(Value::as_u64).unwrap_or(pos as u64);
            if let (Some(id), Some(existing)) = (&id, self.calls.get(&index))
                && !existing.0.starts_with(LOCAL_ID)
                && existing.0 != *id
            {
                index = self.calls.keys().next_back().map_or(0, |k| k + 1);
            }
            if !self.calls.contains_key(&index) {
                let new_id = id.clone().unwrap_or_else(|| self.next_id());
                self.calls.insert(index, (new_id, String::new(), String::new()));
            }
            let entry = self.calls.get_mut(&index).expect("inserted above");
            if let Some(id) = id {
                entry.0 = id;
            }
            // the name comes whole; some servers repeat it in every chunk
            if let Some(n) = tc.pointer("/function/name").and_then(Value::as_str)
                && entry.1.is_empty()
            {
                entry.1 = n.to_string();
            }
            if let Some(a) = tc.pointer("/function/arguments").and_then(Value::as_str) {
                entry.2.push_str(a);
            }
        }
        if let Some(r) = choice.get("finish_reason").and_then(Value::as_str) {
            out.extend(self.take_calls());
            out.push(Piece::Stop(Some(r.to_string())));
        }
        out
    }

    fn anthropic(&mut self, event: &str, v: &Value) -> Vec<Piece> {
        let index = v.get("index").and_then(Value::as_u64).unwrap_or(0);
        match event {
            "content_block_start" => {
                if let Some(b) = v.get("content_block")
                    && b.get("type").and_then(Value::as_str) == Some("tool_use")
                {
                    let id = b.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
                    let name = b.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
                    self.calls.insert(index, (id, name, String::new()));
                }
                Vec::new()
            }
            "content_block_delta" => {
                let delta = v.get("delta");
                match delta.and_then(|d| d.get("type")).and_then(Value::as_str) {
                    Some("input_json_delta") => {
                        if let (Some(e), Some(part)) = (
                            self.calls.get_mut(&index),
                            delta.and_then(|d| d.get("partial_json")).and_then(Value::as_str),
                        ) {
                            e.2.push_str(part);
                        }
                        Vec::new()
                    }
                    _ => delta
                        .and_then(|d| d.get("text"))
                        .and_then(Value::as_str)
                        .filter(|t| !t.is_empty())
                        .map(|t| vec![Piece::Text(t.to_string())])
                        .unwrap_or_default(),
                }
            }
            "content_block_stop" => self
                .calls
                .remove(&index)
                .map(|(id, name, args)| {
                    vec![Piece::Tool(ToolCall {
                        id,
                        name,
                        arguments: parse_args(&args),
                        signature: None,
                    })]
                })
                .unwrap_or_default(),
            "message_delta" => v
                .pointer("/delta/stop_reason")
                .and_then(Value::as_str)
                .map(|r| vec![Piece::Stop(Some(r.to_string()))])
                .unwrap_or_default(),
            "message_stop" => vec![Piece::Stop(None)],
            _ => Vec::new(),
        }
    }

    fn gemini(&mut self, v: &Value) -> Vec<Piece> {
        if let Some(reason) = v.pointer("/promptFeedback/blockReason").and_then(Value::as_str) {
            return vec![Piece::Error(format!(
                "the request was blocked by the provider ({reason})"
            ))];
        }
        let Some(cand) = v.get("candidates").and_then(|c| c.get(0)) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut text = String::new();
        for part in cand
            .pointer("/content/parts")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(fc) = part.get("functionCall") {
                let id = fc
                    .get("id")
                    .and_then(Value::as_str)
                    .map(String::from)
                    .unwrap_or_else(|| self.next_id());
                out.push(Piece::Tool(ToolCall {
                    id,
                    name: fc.get("name").and_then(Value::as_str).unwrap_or_default().to_string(),
                    arguments: object_args(fc.get("args")),
                    signature: part.get("thoughtSignature").and_then(Value::as_str).map(String::from),
                }));
                continue;
            }
            // "thought" parts are the model's hidden reasoning
            if part.get("thought").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            if let Some(t) = part.get("text").and_then(Value::as_str) {
                text.push_str(t);
            }
        }
        if !text.is_empty() {
            out.insert(0, Piece::Text(text));
        }
        if let Some(r) = cand.get("finishReason").and_then(Value::as_str) {
            out.push(Piece::Stop(Some(r.to_string())));
        }
        out
    }
}

/// `{"error": {"message": ...}}` (all three) or `{"error": "..."}` (some proxies).
pub fn error_message(v: &Value) -> Option<String> {
    let e = v.get("error")?;
    if let Some(s) = e.as_str() {
        return Some(s.to_string());
    }
    #[derive(Deserialize)]
    struct E {
        message: Option<String>,
        #[serde(rename = "type")]
        kind: Option<String>,
        status: Option<String>,
    }
    let e: E = serde_json::from_value(e.clone()).ok()?;
    e.message.or(e.status).or(e.kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider(kind: Kind, base_url: &str, model: &str) -> Provider {
        Provider {
            id: "p1".into(),
            kind,
            base_url: base_url.into(),
            model: model.into(),
            allow_http: false,
        }
    }

    fn msg(role: Role, content: &str) -> ChatMessage {
        ChatMessage {
            role,
            content: content.into(),
            tool_calls: Vec::new(),
            tool_call_id: None,
            name: None,
        }
    }

    fn msgs() -> Vec<ChatMessage> {
        vec![
            msg(Role::User, "ping 8.8.8.8 lambat"),
            msg(Role::Assistant, "Coba traceroute."),
            msg(Role::User, "sudah"),
        ]
    }

    /// assistant calls run_command, the tool answers
    fn tool_round() -> Vec<ChatMessage> {
        let mut call = msg(Role::Assistant, "Saya cek dulu.");
        call.tool_calls.push(ToolCall {
            id: "c1".into(),
            name: "run_command".into(),
            arguments: json!({ "command": "df -h" }),
            signature: Some("sig".into()),
        });
        let mut result = msg(Role::Tool, "exit 0\n/dev/sda1 50%");
        result.tool_call_id = Some("c1".into());
        result.name = Some("run_command".into());
        vec![msg(Role::User, "disk?"), call, result]
    }

    fn tools() -> Vec<ToolSpec> {
        vec![ToolSpec {
            name: "run_command".into(),
            description: "Run a command".into(),
            parameters: json!({ "type": "object", "properties": { "command": { "type": "string" } } }),
        }]
    }

    fn feed(st: &mut StreamState, events: &[(&str, &str)]) -> Vec<Piece> {
        let mut out: Vec<Piece> = events.iter().flat_map(|(e, d)| st.event(e, d)).collect();
        out.extend(st.finish());
        out
    }

    #[test]
    fn openai_request_and_stream() {
        let p = provider(Kind::Openai, "https://api.openai.com/v1/", "gpt-x");
        let r = chat_request(&p, Some("sk-1"), "sys", &msgs(), &[]);
        assert_eq!(r.url, "https://api.openai.com/v1/chat/completions");
        assert!(r.headers.contains(&("authorization", "Bearer sk-1".into())));
        assert_eq!(r.body["messages"][0]["role"], "system");
        assert_eq!(r.body["messages"][2]["role"], "assistant");
        assert!(r.body.get("tools").is_none());

        let no_key = chat_request(&p, None, "", &msgs(), &[]);
        assert!(no_key.headers.iter().all(|(h, _)| *h != "authorization"));

        let mut st = StreamState::new(Kind::Openai);
        assert_eq!(
            feed(
                &mut st,
                &[
                    ("", r#"{"choices":[{"delta":{"content":"Halo"},"finish_reason":null}]}"#),
                    ("", r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#),
                    ("", "[DONE]"),
                ]
            ),
            vec![
                Piece::Text("Halo".into()),
                Piece::Stop(Some("stop".into())),
                Piece::Stop(None)
            ]
        );
        assert_eq!(
            StreamState::new(Kind::Openai).event("", r#"{"error":{"message":"bad model"}}"#),
            vec![Piece::Error("bad model".into())]
        );
    }

    #[test]
    fn openai_tools() {
        let p = provider(Kind::Openai, "https://x/v1", "m");
        let r = chat_request(&p, None, "", &tool_round(), &tools());
        assert_eq!(r.body["tools"][0]["function"]["name"], "run_command");
        let m = &r.body["messages"];
        assert_eq!(m[1]["tool_calls"][0]["id"], "c1");
        assert_eq!(m[1]["tool_calls"][0]["function"]["arguments"], r#"{"command":"df -h"}"#);
        assert_eq!(m[2]["role"], "tool");
        assert_eq!(m[2]["tool_call_id"], "c1");

        let mut st = StreamState::new(Kind::Openai);
        let out = feed(
            &mut st,
            &[
                (
                    "",
                    r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_a","type":"function","function":{"name":"run_command","arguments":""}}]}}]}"#,
                ),
                (
                    "",
                    r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"command\":"}}]}}]}"#,
                ),
                (
                    "",
                    r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"uptime\"}"}}]}}]}"#,
                ),
                ("", r#"{"choices":[{"delta":{},"finish_reason":"tool_calls"}]}"#),
            ],
        );
        assert_eq!(
            out,
            vec![
                Piece::Tool(ToolCall {
                    id: "call_a".into(),
                    name: "run_command".into(),
                    arguments: json!({ "command": "uptime" }),
                    signature: None
                }),
                Piece::Stop(Some("tool_calls".into())),
            ]
        );
    }

    #[test]
    fn anthropic_request_and_stream() {
        let p = provider(Kind::Anthropic, "https://api.anthropic.com/v1", "claude-x");
        let r = chat_request(&p, Some("ak"), "sys", &msgs(), &[]);
        assert_eq!(r.url, "https://api.anthropic.com/v1/messages");
        assert!(r.headers.contains(&("x-api-key", "ak".into())));
        assert!(r.headers.contains(&("anthropic-version", ANTHROPIC_VERSION.into())));
        assert_eq!(r.body["system"], "sys");
        assert_eq!(r.body["max_tokens"], ANTHROPIC_MAX_TOKENS);
        assert_eq!(r.body["messages"].as_array().unwrap().len(), 3);
        assert_eq!(r.body["messages"][0]["content"][0]["text"], "ping 8.8.8.8 lambat");

        let mut st = StreamState::new(Kind::Anthropic);
        assert_eq!(
            feed(
                &mut st,
                &[
                    (
                        "content_block_delta",
                        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hai"}}"#
                    ),
                    (
                        "message_delta",
                        r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"}}"#
                    ),
                    ("ping", r#"{"type":"ping"}"#),
                ]
            ),
            vec![Piece::Text("Hai".into()), Piece::Stop(Some("end_turn".into()))]
        );
        assert_eq!(
            StreamState::new(Kind::Anthropic).event(
                "error",
                r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#
            ),
            vec![Piece::Error("Overloaded".into())]
        );
    }

    #[test]
    fn anthropic_tools() {
        let p = provider(Kind::Anthropic, "https://a/v1", "m");
        let mut history = tool_round();
        history.push(msg(Role::User, "lanjut"));
        let r = chat_request(&p, Some("k"), "", &history, &tools());
        assert_eq!(r.body["tools"][0]["input_schema"]["type"], "object");
        let m = r.body["messages"].as_array().unwrap();
        assert_eq!(m.len(), 3);
        assert_eq!(m[1]["content"][1]["type"], "tool_use");
        assert_eq!(m[1]["content"][1]["input"]["command"], "df -h");
        // the tool result and the next question share one user turn
        assert_eq!(m[2]["role"], "user");
        assert_eq!(m[2]["content"][0]["type"], "tool_result");
        assert_eq!(m[2]["content"][0]["tool_use_id"], "c1");
        assert_eq!(m[2]["content"][1]["text"], "lanjut");

        let mut st = StreamState::new(Kind::Anthropic);
        let out = feed(
            &mut st,
            &[
                (
                    "content_block_start",
                    r#"{"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"toolu_1","name":"run_command","input":{}}}"#,
                ),
                (
                    "content_block_delta",
                    r#"{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"comm"}}"#,
                ),
                (
                    "content_block_delta",
                    r#"{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"and\":\"ss -tlnp\"}"}}"#,
                ),
                ("content_block_stop", r#"{"type":"content_block_stop","index":1}"#),
                (
                    "message_delta",
                    r#"{"type":"message_delta","delta":{"stop_reason":"tool_use"}}"#,
                ),
            ],
        );
        assert_eq!(
            out,
            vec![
                Piece::Tool(ToolCall {
                    id: "toolu_1".into(),
                    name: "run_command".into(),
                    arguments: json!({ "command": "ss -tlnp" }),
                    signature: None
                }),
                Piece::Stop(Some("tool_use".into())),
            ]
        );
    }

    #[test]
    fn gemini_request_and_stream() {
        let p = provider(
            Kind::Gemini,
            "https://generativelanguage.googleapis.com/v1beta",
            "models/gemini-x",
        );
        let r = chat_request(&p, Some("gk"), "sys", &msgs(), &[]);
        assert_eq!(
            r.url,
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-x:streamGenerateContent?alt=sse"
        );
        assert!(!r.url.contains("gk"));
        assert!(r.headers.contains(&("x-goog-api-key", "gk".into())));
        assert_eq!(r.body["contents"][1]["role"], "model");
        assert_eq!(r.body["systemInstruction"]["parts"][0]["text"], "sys");

        let mut st = StreamState::new(Kind::Gemini);
        assert_eq!(
            st.event(
                "",
                r#"{"candidates":[{"content":{"parts":[{"text":"x","thought":true},{"text":"A"},{"text":"B"}],"role":"model"},"finishReason":"STOP"}]}"#
            ),
            vec![Piece::Text("AB".into()), Piece::Stop(Some("STOP".into()))]
        );
        assert_eq!(
            st.event("", r#"{"promptFeedback":{"blockReason":"SAFETY"}}"#),
            vec![Piece::Error("the request was blocked by the provider (SAFETY)".into())]
        );
    }

    #[test]
    fn gemini_tools() {
        let p = provider(Kind::Gemini, "https://g/v1beta", "gemini-x");
        let r = chat_request(&p, Some("k"), "", &tool_round(), &tools());
        assert_eq!(r.body["tools"][0]["functionDeclarations"][0]["name"], "run_command");
        let c = r.body["contents"].as_array().unwrap();
        assert_eq!(c[1]["parts"][1]["functionCall"]["args"]["command"], "df -h");
        assert_eq!(c[1]["parts"][1]["thoughtSignature"], "sig");
        assert_eq!(c[2]["role"], "user");
        assert_eq!(c[2]["parts"][0]["functionResponse"]["name"], "run_command");

        let mut st = StreamState::new(Kind::Gemini);
        assert_eq!(
            st.event(
                "",
                r#"{"candidates":[{"content":{"parts":[{"functionCall":{"name":"run_command","args":{"command":"uptime"}},"thoughtSignature":"s1"}],"role":"model"},"finishReason":"STOP"}]}"#
            ),
            vec![
                Piece::Tool(ToolCall {
                    id: format!("{}1", st.prefix),
                    name: "run_command".into(),
                    arguments: json!({ "command": "uptime" }),
                    signature: Some("s1".into())
                }),
                Piece::Stop(Some("STOP".into())),
            ]
        );
    }

    #[test]
    fn gemini_ids_and_prefix() {
        let p = provider(Kind::Gemini, "https://g/v1beta", "gemini-x");
        let r = chat_request(&p, Some("k"), "", &tool_round(), &tools());
        let c = r.body["contents"].as_array().unwrap();
        // c1 came from the provider (not made up here): echoed on both sides
        assert_eq!(c[1]["parts"][1]["functionCall"]["id"], "c1");
        assert_eq!(c[2]["parts"][0]["functionResponse"]["id"], "c1");
        let st = StreamState::new(Kind::Gemini);
        assert!(st.prefix.starts_with(LOCAL_ID));
        assert_ne!(StreamState::new(Kind::Gemini).prefix, st.prefix);
    }

    #[test]
    fn openai_calls_without_index_stay_separate() {
        let mut st = StreamState::new(Kind::Openai);
        let out = feed(
            &mut st,
            &[
                (
                    "",
                    r#"{"choices":[{"delta":{"tool_calls":[{"id":"a","function":{"name":"run_command","arguments":"{}"}},{"id":"b","function":{"name":"run_command","arguments":"{}"}}]}}]}"#,
                ),
                (
                    "",
                    r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c","function":{"name":"run_command","arguments":"{}"}}]},"finish_reason":"tool_calls"}]}"#,
                ),
            ],
        );
        let calls: Vec<(String, String)> = out
            .into_iter()
            .filter_map(|p| match p {
                Piece::Tool(c) => Some((c.id, c.name)),
                _ => None,
            })
            .collect();
        let ids: Vec<&str> = calls.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, vec!["a", "b", "c"]);
        assert!(calls.iter().all(|(_, n)| n == "run_command"));
    }

    #[test]
    fn repeated_or_empty_call_ids_are_replaced() {
        let ids = |kind: Kind, events: &[(&str, &str)]| -> Vec<String> {
            let mut st = StreamState::new(kind);
            feed(&mut st, events)
                .into_iter()
                .filter_map(|p| match p {
                    Piece::Tool(c) => Some(c.id),
                    _ => None,
                })
                .collect()
        };
        let openai = ids(
            Kind::Openai,
            &[(
                "",
                r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"x","function":{"name":"a","arguments":"{}"}},{"index":1,"id":"x","function":{"name":"b","arguments":"{}"}}]},"finish_reason":"tool_calls"}]}"#,
            )],
        );
        assert_eq!(openai.len(), 2);
        assert_eq!(openai[0], "x");
        assert!(openai[1].starts_with(LOCAL_ID));
        let gemini = ids(
            Kind::Gemini,
            &[(
                "",
                r#"{"candidates":[{"content":{"parts":[{"functionCall":{"id":"g","name":"a","args":{}}},{"functionCall":{"id":"g","name":"b","args":{}}}]}}]}"#,
            )],
        );
        assert_eq!(gemini[0], "g");
        assert_ne!(gemini[1], "g");
        let anthropic = ids(
            Kind::Anthropic,
            &[
                (
                    "content_block_start",
                    r#"{"index":0,"content_block":{"type":"tool_use","id":"","name":"a"}}"#,
                ),
                ("content_block_stop", r#"{"index":0}"#),
            ],
        );
        assert!(anthropic[0].starts_with(LOCAL_ID));
    }

    #[test]
    fn history_starts_with_user_and_merges_turns() {
        let p = provider(Kind::Anthropic, "https://a/v1", "m");
        let mut orphan = msg(Role::Tool, "old");
        orphan.tool_call_id = Some("gone".into());
        let history = vec![
            msg(Role::Assistant, "old"),
            orphan,
            msg(Role::User, "a"),
            msg(Role::User, "b"),
            msg(Role::Assistant, ""),
            msg(Role::Assistant, "c"),
        ];
        let r = chat_request(&p, Some("k"), "", &history, &[]);
        let m = r.body["messages"].as_array().unwrap();
        assert_eq!(m.len(), 2);
        assert_eq!(m[0]["role"], "user");
        assert_eq!(m[0]["content"].as_array().unwrap().len(), 2);
        assert_eq!(m[1]["content"][0]["text"], "c");
    }

    #[test]
    fn bad_tool_arguments_are_kept_raw() {
        assert_eq!(parse_args("{oops"), json!({ "_raw": "{oops" }));
        assert_eq!(parse_args(""), json!({}));
        assert_eq!(parse_args("null"), json!({ "_raw": "null" }));
        assert_eq!(object_args(Some(&Value::Null)), json!({}));
    }

    #[test]
    fn model_lists() {
        let openai = serde_json::json!({ "data": [{ "id": "b" }, { "id": "a" }] });
        assert_eq!(parse_models(Kind::Openai, &openai), vec!["a", "b"]);
        let gemini = serde_json::json!({ "models": [
            { "name": "models/gemini-a", "supportedGenerationMethods": ["generateContent"] },
            { "name": "models/embed", "supportedGenerationMethods": ["embedContent"] },
        ]});
        assert_eq!(parse_models(Kind::Gemini, &gemini), vec!["gemini-a"]);
        let p = provider(Kind::Gemini, "https://g/v1beta", "");
        assert_eq!(
            models_request(&p, Some("k")).url,
            "https://g/v1beta/models?pageSize=1000"
        );
    }
}
