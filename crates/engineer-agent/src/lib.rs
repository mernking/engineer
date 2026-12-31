//! Internal AI agent for Engineer (M21): LLM providers behind one
//! trait, a worker-thread tool-calling loop, and the shared tool
//! registry schemas (also used by the MCP server in M22).
//!
//! The agent never touches app state directly: tool calls are sent to
//! the main thread over a channel ([`ToolRequest`]) and results come
//! back over the reply channel. The desktop enforces permission tiers
//! (Ask/Auto/Full) before executing, and tools touching a disabled
//! physics domain return a structured "disabled" result.

pub mod headless;
pub mod providers;
pub mod run;
pub mod tools;

pub use headless::{HeadlessSession, execute_headless, link_pose};

pub use providers::{AnthropicProvider, HttpTransport, OpenAiCompatProvider, UreqTransport};
pub use run::{AgentEvent, ToolRequest, run_loop};
pub use tools::{ToolSchema, ToolTier, builtin_tool_schemas, tool_tier};

use std::fmt;

pub const DEFAULT_OPENAI_BASE: &str = "https://api.openai.com/v1";
pub const DEFAULT_OPENAI_MODEL: &str = "gpt-4o-mini";
pub const DEFAULT_ANTHROPIC_BASE: &str = "https://api.anthropic.com";
pub const DEFAULT_ANTHROPIC_MODEL: &str = "claude-sonnet-4-5";

/// One function/tool invocation requested by the model.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: serde_json::Value,
}

/// One message in the conversation history. `role` is
/// "user" | "assistant" | "tool"; tool results carry `tool_call_id`,
/// assistant tool requests carry `tool_calls`.
#[derive(Clone, Debug, PartialEq)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
    pub tool_call_id: Option<String>,
    pub tool_calls: Vec<ToolCall>,
}

impl ChatMessage {
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user".to_string(),
            content: content.into(),
            tool_call_id: None,
            tool_calls: Vec::new(),
        }
    }

    pub fn tool_result(tool_call_id: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            role: "tool".to_string(),
            content: content.into(),
            tool_call_id: Some(tool_call_id.into()),
            tool_calls: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ChatResponse {
    pub text: String,
    pub tool_calls: Vec<ToolCall>,
}

#[derive(Debug)]
pub struct AgentError(pub String);

impl fmt::Display for AgentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for AgentError {}

/// An LLM backend. Implementations are used on the agent worker thread
/// only; the UI never blocks on them.
pub trait Provider: Send {
    fn name(&self) -> &str;
    fn chat(
        &mut self,
        system: &str,
        messages: &[ChatMessage],
        tools: &[ToolSchema],
    ) -> Result<ChatResponse, AgentError>;
}

/// Resolve the API key: `ENGINEER_AI_API_KEY` env var wins, else the
/// Preferences field. Never logged by this crate.
pub fn resolve_api_key(prefs_key: &str) -> Option<String> {
    if let Ok(env_key) = std::env::var("ENGINEER_AI_API_KEY") {
        if !env_key.trim().is_empty() {
            return Some(env_key);
        }
    }
    if prefs_key.trim().is_empty() {
        None
    } else {
        Some(prefs_key.to_string())
    }
}

/// System prompt for the in-app agent.
pub const SYSTEM_PROMPT: &str = "You are the internal assistant of Engineer, a robotics simulation studio. \
You operate the user's scene through tools: list robots and joints, move joints and motors \
(position/velocity/torque modes are uniform for every movable joint), add timeline keyframes, \
solve IK, read/write/compile/run controller programs (C++, C, Python, Rust over one protocol), \
and read the console. Be concise and factual. Prefer reading state before writing. \
If a tool returns a structured 'disabled' error, relay that the domain is turned off in \
Settings > Physics instead of retrying. Ask for clarification only when a required argument \
is genuinely ambiguous; otherwise act and report what changed.";
