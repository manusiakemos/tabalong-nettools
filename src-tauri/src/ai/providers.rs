//! Request shapes and stream parsing for the three supported APIs:
//! OpenAI-compatible Chat Completions, Anthropic Messages and Google Gemini.
//! Pure functions, so they can be tested without a network.

use serde::Deserialize;
use serde_json::{Value, json};

use super::{ChatMessage, Kind, Provider, Role};

/// Anthropic requires an output limit on every request.
const ANTHROPIC_MAX_TOKENS: u32 = 4096;
const ANTHROPIC_VERSION: &str = "2023-06-01";

/// One parsed piece of a streamed answer.
#[derive(Debug, PartialEq)]
pub enum Piece {
    Text(String),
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
        // Local servers (Ollama, LM Studio) need no key.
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

/// Starts with a user turn and alternates roles: Anthropic and Gemini reject
/// anything else. Consecutive turns of one role (a failed answer in between)
/// are joined.
pub fn normalize(messages: &[ChatMessage]) -> Vec<ChatMessage> {
    let mut out: Vec<ChatMessage> = Vec::with_capacity(messages.len());
    for m in messages.iter().skip_while(|m| m.role != Role::User) {
        if m.content.trim().is_empty() {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.role == m.role => {
                last.content.push_str("\n\n");
                last.content.push_str(&m.content);
            }
            _ => out.push(m.clone()),
        }
    }
    out
}

/// Streaming chat request.
pub fn chat_request(p: &Provider, key: Option<&str>, system: &str, messages: &[ChatMessage]) -> HttpRequest {
    let messages = &normalize(messages)[..];
    let model = p.model.trim();
    let mut headers = auth_headers(p, key);
    headers.push(("accept", "text/event-stream".into()));
    let (url, body) = match p.kind {
        Kind::Openai => {
            let mut msgs = Vec::with_capacity(messages.len() + 1);
            if !system.is_empty() {
                msgs.push(json!({ "role": "system", "content": system }));
            }
            msgs.extend(
                messages
                    .iter()
                    .map(|m| json!({ "role": m.role.as_str(), "content": m.content })),
            );
            (
                format!("{}/chat/completions", base(p)),
                json!({ "model": model, "messages": msgs, "stream": true }),
            )
        }
        Kind::Anthropic => {
            let msgs: Vec<Value> = messages
                .iter()
                .map(|m| json!({ "role": m.role.as_str(), "content": m.content }))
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
            (format!("{}/messages", base(p)), body)
        }
        Kind::Gemini => {
            let contents: Vec<Value> = messages
                .iter()
                .map(|m| {
                    let role = if m.role == Role::Assistant { "model" } else { "user" };
                    json!({ "role": role, "parts": [{ "text": m.content }] })
                })
                .collect();
            let mut body = json!({ "contents": contents });
            if !system.is_empty() {
                body["systemInstruction"] = json!({ "parts": [{ "text": system }] });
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

/// Turns one SSE event into answer pieces.
pub fn parse_event(kind: Kind, event: &str, data: &str) -> Vec<Piece> {
    let data = data.trim();
    if kind == Kind::Openai && data == "[DONE]" {
        return vec![Piece::Stop(None)];
    }
    let Ok(v) = serde_json::from_str::<Value>(data) else {
        return Vec::new();
    };
    if let Some(msg) = error_message(&v) {
        return vec![Piece::Error(msg)];
    }
    match kind {
        Kind::Openai => {
            let Some(choice) = v.get("choices").and_then(|c| c.get(0)) else {
                return Vec::new();
            };
            let mut out = Vec::new();
            if let Some(t) = choice.pointer("/delta/content").and_then(Value::as_str)
                && !t.is_empty()
            {
                out.push(Piece::Text(t.to_string()));
            }
            if let Some(r) = choice.get("finish_reason").and_then(Value::as_str) {
                out.push(Piece::Stop(Some(r.to_string())));
            }
            out
        }
        Kind::Anthropic => match event {
            "content_block_delta" => v
                .pointer("/delta/text")
                .and_then(Value::as_str)
                .filter(|t| !t.is_empty())
                .map(|t| vec![Piece::Text(t.to_string())])
                .unwrap_or_default(),
            "message_delta" => v
                .pointer("/delta/stop_reason")
                .and_then(Value::as_str)
                .map(|r| vec![Piece::Stop(Some(r.to_string()))])
                .unwrap_or_default(),
            "message_stop" => vec![Piece::Stop(None)],
            _ => Vec::new(),
        },
        Kind::Gemini => {
            if let Some(reason) = v.pointer("/promptFeedback/blockReason").and_then(Value::as_str) {
                return vec![Piece::Error(format!(
                    "the request was blocked by the provider ({reason})"
                ))];
            }
            let Some(cand) = v.get("candidates").and_then(|c| c.get(0)) else {
                return Vec::new();
            };
            let mut out = Vec::new();
            let text: String = cand
                .pointer("/content/parts")
                .and_then(Value::as_array)
                .map(|parts| {
                    parts
                        .iter()
                        // "thought" parts are the model's hidden reasoning
                        .filter(|p| p.get("thought").and_then(Value::as_bool) != Some(true))
                        .filter_map(|p| p.get("text")?.as_str())
                        .collect()
                })
                .unwrap_or_default();
            if !text.is_empty() {
                out.push(Piece::Text(text));
            }
            if let Some(r) = cand.get("finishReason").and_then(Value::as_str) {
                out.push(Piece::Stop(Some(r.to_string())));
            }
            out
        }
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
        }
    }

    fn msgs() -> Vec<ChatMessage> {
        vec![
            ChatMessage {
                role: Role::User,
                content: "ping 8.8.8.8 lambat".into(),
            },
            ChatMessage {
                role: Role::Assistant,
                content: "Coba traceroute.".into(),
            },
            ChatMessage {
                role: Role::User,
                content: "sudah".into(),
            },
        ]
    }

    #[test]
    fn openai_request_and_stream() {
        let p = provider(Kind::Openai, "https://api.openai.com/v1/", "gpt-x");
        let r = chat_request(&p, Some("sk-1"), "sys", &msgs());
        assert_eq!(r.url, "https://api.openai.com/v1/chat/completions");
        assert!(r.headers.contains(&("authorization", "Bearer sk-1".into())));
        assert_eq!(r.body["messages"][0]["role"], "system");
        assert_eq!(r.body["messages"][2]["role"], "assistant");
        assert_eq!(r.body["stream"], true);

        let no_key = chat_request(&p, None, "", &msgs());
        assert!(no_key.headers.iter().all(|(h, _)| *h != "authorization"));
        assert_eq!(no_key.body["messages"][0]["role"], "user");

        assert_eq!(
            parse_event(
                Kind::Openai,
                "",
                r#"{"choices":[{"delta":{"content":"Halo"},"finish_reason":null}]}"#
            ),
            vec![Piece::Text("Halo".into())]
        );
        assert_eq!(
            parse_event(Kind::Openai, "", r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#),
            vec![Piece::Stop(Some("stop".into()))]
        );
        assert_eq!(parse_event(Kind::Openai, "", "[DONE]"), vec![Piece::Stop(None)]);
        assert_eq!(
            parse_event(Kind::Openai, "", r#"{"error":{"message":"bad model"}}"#),
            vec![Piece::Error("bad model".into())]
        );
    }

    #[test]
    fn anthropic_request_and_stream() {
        let p = provider(Kind::Anthropic, "https://api.anthropic.com/v1", "claude-x");
        let r = chat_request(&p, Some("ak"), "sys", &msgs());
        assert_eq!(r.url, "https://api.anthropic.com/v1/messages");
        assert!(r.headers.contains(&("x-api-key", "ak".into())));
        assert!(r.headers.contains(&("anthropic-version", ANTHROPIC_VERSION.into())));
        assert_eq!(r.body["system"], "sys");
        assert_eq!(r.body["max_tokens"], ANTHROPIC_MAX_TOKENS);
        assert_eq!(r.body["messages"].as_array().unwrap().len(), 3);

        assert_eq!(
            parse_event(
                Kind::Anthropic,
                "content_block_delta",
                r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hai"}}"#
            ),
            vec![Piece::Text("Hai".into())]
        );
        assert_eq!(
            parse_event(
                Kind::Anthropic,
                "message_delta",
                r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"}}"#
            ),
            vec![Piece::Stop(Some("end_turn".into()))]
        );
        assert_eq!(
            parse_event(
                Kind::Anthropic,
                "error",
                r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#
            ),
            vec![Piece::Error("Overloaded".into())]
        );
        assert!(parse_event(Kind::Anthropic, "ping", r#"{"type":"ping"}"#).is_empty());
    }

    #[test]
    fn gemini_request_and_stream() {
        let p = provider(
            Kind::Gemini,
            "https://generativelanguage.googleapis.com/v1beta",
            "models/gemini-x",
        );
        let r = chat_request(&p, Some("gk"), "sys", &msgs());
        assert_eq!(
            r.url,
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-x:streamGenerateContent?alt=sse"
        );
        assert!(!r.url.contains("gk"));
        assert!(r.headers.contains(&("x-goog-api-key", "gk".into())));
        assert_eq!(r.body["contents"][1]["role"], "model");
        assert_eq!(r.body["systemInstruction"]["parts"][0]["text"], "sys");

        assert_eq!(
            parse_event(
                Kind::Gemini,
                "",
                r#"{"candidates":[{"content":{"parts":[{"text":"x","thought":true},{"text":"A"},{"text":"B"}],"role":"model"},"finishReason":"STOP"}]}"#
            ),
            vec![Piece::Text("AB".into()), Piece::Stop(Some("STOP".into()))]
        );
        assert_eq!(
            parse_event(Kind::Gemini, "", r#"{"promptFeedback":{"blockReason":"SAFETY"}}"#),
            vec![Piece::Error("the request was blocked by the provider (SAFETY)".into())]
        );
    }

    #[test]
    fn normalizes_turns() {
        let m = |role, c: &str| ChatMessage {
            role,
            content: c.into(),
        };
        let out = normalize(&[
            m(Role::Assistant, "old"),
            m(Role::User, "a"),
            m(Role::User, "b"),
            m(Role::Assistant, ""),
            m(Role::Assistant, "c"),
        ]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].role, Role::User);
        assert_eq!(out[0].content, "a\n\nb");
        assert_eq!(out[1].content, "c");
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
