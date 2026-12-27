//! LLM providers: OpenAI-compatible Chat Completions and the Anthropic
//! Messages API, behind the [`Provider`](crate::Provider) trait, over a
//! [`HttpTransport`] (blocking `ureq` in production, fake in tests).

use serde_json::{Value, json};

use crate::{AgentError, ChatMessage, ChatResponse, Provider, ToolCall, ToolSchema};

/// Blocking JSON POST transport. Implementations must not log the
/// Authorization/API-key headers.
pub trait HttpTransport: Send + Sync {
    fn post_json(
        &self,
        url: &str,
        headers: &[(String, String)],
        body: &Value,
    ) -> Result<Value, String>;
}

/// Production transport via `ureq` (rustls TLS).
pub struct UreqTransport;

impl HttpTransport for UreqTransport {
    fn post_json(
        &self,
        url: &str,
        headers: &[(String, String)],
        body: &Value,
    ) -> Result<Value, String> {
        let mut request = ureq::post(url);
        for (name, value) in headers {
            request = request.header(name.as_str(), value.as_str());
        }
        let mut http = request.send_json(body).map_err(|e| format!("POST {url} failed: {e}"))?;
        let text = http
            .body_mut()
            .read_to_string()
            .map_err(|e| format!("Reading response from {url} failed: {e}"))?;
        serde_json::from_str(&text)
            .map_err(|e| format!("Response from {url} was not JSON: {e}: {text}"))
    }
}

fn arguments_value(raw: &Value) -> Value {
    match raw {
        Value::String(s) => serde_json::from_str(s).unwrap_or_else(|_| json!({})),
        Value::Object(_) => raw.clone(),
        _ => json!({}),
    }
}

// ---------------------------------------------------------------------------
// OpenAI-compatible
// ---------------------------------------------------------------------------

pub struct OpenAiCompatProvider {
    base_url: String,
    api_key: String,
    model: String,
    transport: Box<dyn HttpTransport>,
}

impl OpenAiCompatProvider {
    pub fn new(base_url: impl Into<String>, api_key: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into(),
            api_key: api_key.into(),
            model: model.into(),
            transport: Box::new(UreqTransport),
        }
    }

    pub fn with_transport(
        base_url: impl Into<String>,
        api_key: impl Into<String>,
        model: impl Into<String>,
        transport: Box<dyn HttpTransport>,
    ) -> Self {
        Self {
            base_url: base_url.into(),
            api_key: api_key.into(),
            model: model.into(),
            transport,
        }
    }
}

impl Provider for OpenAiCompatProvider {
    fn name(&self) -> &str {
        "openai-compatible"
    }

    fn chat(
        &mut self,
        system: &str,
        messages: &[ChatMessage],
        tools: &[ToolSchema],
    ) -> Result<ChatResponse, AgentError> {
        let mut wire: Vec<Value> = vec![json!({"role": "system", "content": system})];
        for message in messages {
            if message.role == "tool" {
                wire.push(json!({
                    "role": "tool",
                    "tool_call_id": message.tool_call_id.clone().unwrap_or_default(),
                    "content": message.content,
                }));
            } else if !message.tool_calls.is_empty() {
                let calls: Vec<Value> = message
                    .tool_calls
                    .iter()
                    .map(|call| {
                        json!({
                            "id": call.id,
                            "type": "function",
                            "function": {
                                "name": call.name,
                                "arguments": call.arguments.to_string(),
                            },
                        })
                    })
                    .collect();
                wire.push(json!({
                    "role": "assistant",
                    "content": if message.content.is_empty() { Value::Null } else { Value::String(message.content.clone()) },
                    "tool_calls": calls,
                }));
            } else {
                wire.push(json!({"role": message.role, "content": message.content}));
            }
        }

        let tool_defs: Vec<Value> = tools
            .iter()
            .map(|tool| {
                json!({
                    "type": "function",
                    "function": {
                        "name": tool.name,
                        "description": tool.description,
                        "parameters": tool.parameters,
                    },
                })
            })
            .collect();

        let body = json!({
            "model": self.model,
            "messages": wire,
            "tools": tool_defs,
            "temperature": 0.2,
        });
        let url = format!("{}/chat/completions", self.base_url.trim_end_matches('/'));
        let headers = vec![
            ("Authorization".to_string(), format!("Bearer {}", self.api_key)),
            ("Content-Type".to_string(), "application/json".to_string()),
        ];
        let response = self
            .transport
            .post_json(&url, &headers, &body)
            .map_err(AgentError)?;

        let message = response
            .get("choices")
            .and_then(|c| c.get(0))
            .and_then(|c| c.get("message"))
            .cloned()
            .unwrap_or(Value::Null);
        let text = message.get("content").and_then(|c| c.as_str()).unwrap_or("").to_string();
        let mut tool_calls = Vec::new();
        if let Some(calls) = message.get("tool_calls").and_then(|c| c.as_array()) {
            for call in calls {
                let function = call.get("function").cloned().unwrap_or(Value::Null);
                tool_calls.push(ToolCall {
                    id: call.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    name: function.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    arguments: arguments_value(function.get("arguments").unwrap_or(&Value::Null)),
                });
            }
        }
        Ok(ChatResponse { text, tool_calls })
    }
}

// ---------------------------------------------------------------------------
// Anthropic Messages API
// ---------------------------------------------------------------------------

pub struct AnthropicProvider {
    base_url: String,
    api_key: String,
    model: String,
    max_tokens: u32,
    transport: Box<dyn HttpTransport>,
}

impl AnthropicProvider {
    pub fn new(base_url: impl Into<String>, api_key: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into(),
            api_key: api_key.into(),
            model: model.into(),
            max_tokens: 1024,
            transport: Box::new(UreqTransport),
        }
    }

    pub fn with_transport(
        base_url: impl Into<String>,
        api_key: impl Into<String>,
        model: impl Into<String>,
        transport: Box<dyn HttpTransport>,
    ) -> Self {
        Self {
            base_url: base_url.into(),
            api_key: api_key.into(),
            model: model.into(),
            max_tokens: 1024,
            transport,
        }
    }
}

impl Provider for AnthropicProvider {
    fn name(&self) -> &str {
        "anthropic"
    }

    fn chat(
        &mut self,
        system: &str,
        messages: &[ChatMessage],
        tools: &[ToolSchema],
    ) -> Result<ChatResponse, AgentError> {
        // Convert history: consecutive tool results collapse into one
        // user message of tool_result blocks (Anthropic requirement).
        let mut wire: Vec<Value> = Vec::new();
        let mut pending_results: Vec<Value> = Vec::new();
        let flush_results = |wire: &mut Vec<Value>, pending: &mut Vec<Value>| {
            if !pending.is_empty() {
                wire.push(json!({"role": "user", "content": std::mem::take(pending)}));
            }
        };
        for message in messages {
            if message.role == "tool" {
                pending_results.push(json!({
                    "type": "tool_result",
                    "tool_use_id": message.tool_call_id.clone().unwrap_or_default(),
                    "content": message.content,
                }));
                continue;
            }
            flush_results(&mut wire, &mut pending_results);
            if !message.tool_calls.is_empty() {
                let mut blocks: Vec<Value> = Vec::new();
                if !message.content.is_empty() {
                    blocks.push(json!({"type": "text", "text": message.content}));
                }
                for call in &message.tool_calls {
                    blocks.push(json!({
                        "type": "tool_use",
                        "id": call.id,
                        "name": call.name,
                        "input": call.arguments,
                    }));
                }
                wire.push(json!({"role": "assistant", "content": blocks}));
            } else {
                wire.push(json!({"role": message.role, "content": message.content}));
            }
        }
        flush_results(&mut wire, &mut pending_results);

        let tool_defs: Vec<Value> = tools
            .iter()
            .map(|tool| {
                json!({
                    "name": tool.name,
                    "description": tool.description,
                    "input_schema": tool.parameters,
                })
            })
            .collect();

        let body = json!({
            "model": self.model,
            "max_tokens": self.max_tokens,
            "system": system,
            "messages": wire,
            "tools": tool_defs,
        });
        let url = format!("{}/v1/messages", self.base_url.trim_end_matches('/'));
        let headers = vec![
            ("x-api-key".to_string(), self.api_key.clone()),
            ("anthropic-version".to_string(), "2023-06-01".to_string()),
            ("Content-Type".to_string(), "application/json".to_string()),
        ];
        let response = self
            .transport
            .post_json(&url, &headers, &body)
            .map_err(AgentError)?;

        let mut text = String::new();
        let mut tool_calls = Vec::new();
        if let Some(blocks) = response.get("content").and_then(|c| c.as_array()) {
            for block in blocks {
                match block.get("type").and_then(|t| t.as_str()) {
                    Some("text") => {
                        if let Some(t) = block.get("text").and_then(|t| t.as_str()) {
                            if !text.is_empty() {
                                text.push('\n');
                            }
                            text.push_str(t);
                        }
                    }
                    Some("tool_use") => tool_calls.push(ToolCall {
                        id: block.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        name: block.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        arguments: block.get("input").cloned().unwrap_or_else(|| json!({})),
                    }),
                    _ => {}
                }
            }
        }
        Ok(ChatResponse { text, tool_calls })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::builtin_tool_schemas;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct RecordingTransport {
        requests: Arc<Mutex<Vec<(String, Vec<(String, String)>, Value)>>>,
        response: Arc<Mutex<Value>>,
    }

    impl RecordingTransport {
        fn respond_with(&self, value: Value) {
            *self.response.lock().unwrap() = value;
        }
        fn last(&self) -> (String, Vec<(String, String)>, Value) {
            self.requests.lock().unwrap().last().cloned().expect("a request")
        }
    }

    impl HttpTransport for RecordingTransport {
        fn post_json(
            &self,
            url: &str,
            headers: &[(String, String)],
            body: &Value,
        ) -> Result<Value, String> {
            self.requests.lock().unwrap().push((url.to_string(), headers.to_vec(), body.clone()));
            Ok(self.response.lock().unwrap().clone())
        }
    }

    #[test]
    fn openai_provider_parses_tool_calls_and_builds_request() {
        let transport = RecordingTransport::default();
        transport.respond_with(json!({
            "choices": [{"message": {"content": null, "tool_calls": [
                {"id": "call_1", "type": "function", "function": {
                    "name": "robot.set_joint",
                    "arguments": "{\"robot\":\"sample_arm\",\"joint\":\"shoulder_yaw\",\"value\":0.5}"
                }}
            ]}}]
        }));
        let mut provider = OpenAiCompatProvider::with_transport(
            "https://example.test/v1",
            "test-key",
            "test-model",
            Box::new(transport.clone()),
        );
        let response = provider
            .chat("sys", &[ChatMessage::user("move it")], &builtin_tool_schemas())
            .expect("chat ok");
        assert_eq!(response.tool_calls.len(), 1);
        assert_eq!(response.tool_calls[0].name, "robot.set_joint");
        assert_eq!(response.tool_calls[0].arguments["value"], 0.5);

        let (url, headers, body) = transport.last();
        assert_eq!(url, "https://example.test/v1/chat/completions");
        assert!(headers.iter().any(|(k, v)| k == "Authorization" && v == "Bearer test-key"));
        assert_eq!(body["model"], "test-model");
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][1]["content"], "move it");
        assert!(body["tools"].as_array().unwrap().iter().any(|t| t["function"]["name"] == "program.run"));
    }

    #[test]
    fn anthropic_provider_parses_blocks_and_groups_tool_results() {
        let transport = RecordingTransport::default();
        transport.respond_with(json!({
            "content": [
                {"type": "text", "text": "Working on it."},
                {"type": "tool_use", "id": "toolu_1", "name": "scene.list_robots", "input": {}}
            ]
        }));
        let mut provider = AnthropicProvider::with_transport(
            "https://example.test",
            "test-key",
            "test-model",
            Box::new(transport.clone()),
        );
        let history = vec![
            ChatMessage::user("list robots"),
            ChatMessage {
                role: "assistant".to_string(),
                content: String::new(),
                tool_call_id: None,
                tool_calls: vec![ToolCall {
                    id: "toolu_0".to_string(),
                    name: "scene.list_robots".to_string(),
                    arguments: json!({}),
                }],
            },
            ChatMessage::tool_result("toolu_0", "{\"robots\":[]}"),
        ];
        let response = provider
            .chat("sys", &history, &builtin_tool_schemas())
            .expect("chat ok");
        assert_eq!(response.text, "Working on it.");
        assert_eq!(response.tool_calls.len(), 1);
        assert_eq!(response.tool_calls[0].name, "scene.list_robots");

        let (url, headers, body) = transport.last();
        assert_eq!(url, "https://example.test/v1/messages");
        assert!(headers.iter().any(|(k, v)| k == "anthropic-version" && v == "2023-06-01"));
        assert_eq!(body["system"], "sys");
        // Assistant tool_use round-trips, tool result grouped as user block.
        let messages = body["messages"].as_array().unwrap();
        assert_eq!(messages[1]["content"][0]["type"], "tool_use");
        assert_eq!(messages[2]["role"], "user");
        assert_eq!(messages[2]["content"][0]["type"], "tool_result");
        assert_eq!(messages[2]["content"][0]["tool_use_id"], "toolu_0");
    }
}
