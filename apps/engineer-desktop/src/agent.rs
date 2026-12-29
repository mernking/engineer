//! Desktop-side driver for the internal AI agent (M21):
//!  - `spawn_agent`: starts the agent worker thread (providers live in
//!    `engineer-agent`) for a user prompt.
//!  - `agent_execute_tool`: runs one tool request on the main thread
//!    against `AppState` + scene resources and returns the JSON result.
//!  - `poll_agent_events`: drains worker events into the transcript.
//!
//! Domain principle (principle 7): tools that need a physics domain
//! return a structured `disabled` result when that domain is toggled
//! off in Settings > Physics; the executor tools also gate on it.

use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Receiver;
use std::sync::Arc;

use engineer_agent::providers::{AnthropicProvider, OpenAiCompatProvider};
use engineer_agent::tools::{tool_tier, tool_tier_tag};
use engineer_agent::{AgentEvent, ToolRequest};
use serde_json::Value;

use crate::agent_tools::run_tool;
use crate::app::{AppState, BuildJob, RunState};
use engineer_scene::JointValues;

/// UI-visible agent state (persisted in AppState). Channels live in
/// `AgentChannels`, not here, so AppState stays Clone/Debug/Sync.
#[derive(Clone, Debug, Default)]
pub struct AgentSession {
    pub transcript: Vec<(String, String)>,
    pub running: bool,
    pub stop: Option<Arc<AtomicBool>>,
    /// Tool call awaiting human approval (Ask/Auto tiers), if any.
    pub pending: Option<PendingTool>,
}

/// A tool call parked until the user approves or denies it.
pub struct PendingTool {
    pub request: ToolRequest,
    /// Human-readable one-liner shown in the panel ("robot.set_joint …").
    pub label: String,
}

impl std::fmt::Debug for PendingTool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PendingTool")
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

impl Clone for PendingTool {
    fn clone(&self) -> Self {
        // `ToolRequest` is not Clone (it owns a reply channel sender);
        // pending tools are never cloned in practice — this satisfies
        // `AgentSession: Clone` without duplicating the channel.
        PendingTool {
            request: ToolRequest {
                call: self.request.call.clone(),
                reply: self.request.reply.clone(),
            },
            label: self.label.clone(),
        }
    }
}

pub fn append_transcript(session: &mut AgentSession, kind: &str, text: impl Into<String>) {
    session.transcript.push((kind.to_string(), text.into()));
}

/// Permission mode string -> whether a tool tier needs confirmation.
pub fn permission_requires_confirmation(mode: &str, tier: engineer_agent::tools::ToolTier) -> bool {
    match mode {
        "full" => false,
        "auto" => tool_tier_tag(tier) == "exec",
        _ => tool_tier_tag(tier) != "read",
    }
}

/// Spawn the agent worker for one user prompt.
#[allow(clippy::too_many_arguments)]
pub fn spawn_agent(
    provider_kind: &str,
    base_url: &str,
    model: &str,
    api_key: &str,
    prompt: String,
    tool_tx: std::sync::mpsc::Sender<ToolRequest>,
    event_tx: std::sync::mpsc::Sender<AgentEvent>,
    stop: Arc<AtomicBool>,
) -> Result<Arc<AtomicBool>, String> {
    if api_key.trim().is_empty() {
        return Err(
            "No API key: set ENGINEER_AI_API_KEY or enter a key in Preferences > Assistant."
                .to_string(),
        );
    }
    let provider: Box<dyn engineer_agent::Provider> = match provider_kind {
        "anthropic" => {
            let base = if base_url.trim().is_empty() {
                engineer_agent::DEFAULT_ANTHROPIC_BASE.to_string()
            } else {
                base_url.to_string()
            };
            Box::new(AnthropicProvider::new(base, api_key, model))
        }
        _ => {
            let base = if base_url.trim().is_empty() {
                engineer_agent::DEFAULT_OPENAI_BASE.to_string()
            } else {
                base_url.to_string()
            };
            Box::new(OpenAiCompatProvider::new(base, api_key, model))
        }
    };
    let tools = engineer_agent::tools::builtin_tool_schemas();
    let system = engineer_agent::SYSTEM_PROMPT.to_string();
    let stop_thread = Arc::clone(&stop);
    std::thread::spawn(move || {
        engineer_agent::run_loop(
            provider,
            tools,
            &system,
            prompt,
            tool_tx,
            event_tx,
            stop_thread,
        );
    });
    Ok(stop)
}

/// Run one tool request on the UI thread and return its JSON result.
#[allow(clippy::too_many_arguments)]
pub(crate) fn agent_execute_tool(
    request: ToolRequest,
    app: &mut AppState,
    values: &mut JointValues,
    scene_robots: &mut engineer_scene::SceneRobots,
    selection: &mut engineer_scene::SceneSelection,
    run_state: &mut RunState,
    build_job: &mut BuildJob,
) -> Value {
    let ToolRequest { call, reply } = request;
    let mut transcript = std::mem::take(&mut app.agent_session.transcript);
    let result = run_tool(
        call,
        app,
        values,
        scene_robots,
        selection,
        run_state,
        build_job,
        &mut transcript,
    );
    app.agent_session.transcript.extend(transcript);
    let _ = reply.send(result.clone());
    result
}

/// Drain worker events into the session transcript.
pub fn poll_agent_events(
    session: &mut AgentSession,
    event_rx: &mut Option<std::sync::Mutex<Receiver<AgentEvent>>>,
    permission: &str,
) -> usize {
    let _ = permission;
    let Some(rx_mutex) = event_rx.as_mut() else {
        return 0;
    };
    let Ok(rx) = rx_mutex.lock() else {
        return 0;
    };
    let mut handled = 0;
    while let Ok(event) = rx.try_recv() {
        handled += 1;
        match event {
            AgentEvent::AssistantText(text) => {
                if !text.trim().is_empty() {
                    append_transcript(session, "assistant", text);
                }
            }
            AgentEvent::ToolCallStarted(text) => {
                append_transcript(session, "tool", format!("→ {text}"));
            }
            AgentEvent::ToolCallFinished(name) => {
                append_transcript(session, "tool", format!("✱ finished: {name}"));
            }
            AgentEvent::Error(message) => {
                append_transcript(session, "error", message);
            }
            AgentEvent::Done { cancelled } => {
                session.running = false;
                session.stop = None;
                append_transcript(
                    session,
                    "system",
                    if cancelled { "Agent stopped." } else { "Agent finished." },
                );
            }
        }
    }
    handled
}

/// Structured result for a tool whose domain is turned off (principle 7).
pub fn disabled_domain_result(domain: &str, hint: &str) -> Value {
    serde_json::json!({
        "ok": false,
        "disabled": true,
        "error": format!("disabled: the '{domain}' domain is turned off in Settings > Physics ({hint})"),
    })
}

/// Start an agent run for one user prompt (called from the UI system).
pub(crate) fn start_agent_run(
    app: &mut AppState,
    run_state: &mut RunState,
    prompt: String,
) {
    if app.agent_session.running {
        append_transcript(&mut app.agent_session, "system", "Agent already running — press Stop first.");
        return;
    }
    let prefs = &app.ui_prefs.assistant;
    let Some(api_key) = engineer_agent::resolve_api_key(&prefs.api_key) else {
        append_transcript(
            &mut app.agent_session,
            "error",
            "No API key: set ENGINEER_AI_API_KEY or add one in Preferences > Assistant.",
        );
        return;
    };
    let provider_kind = prefs.provider.clone();
    let base_url = prefs.base_url.clone();
    let model = if prefs.model.trim().is_empty() {
        if provider_kind == "anthropic" {
            engineer_agent::DEFAULT_ANTHROPIC_MODEL.to_string()
        } else {
            engineer_agent::DEFAULT_OPENAI_MODEL.to_string()
        }
    } else {
        prefs.model.clone()
    };
    append_transcript(&mut app.agent_session, "user", prompt.clone());

    let (tool_tx, tool_rx) = std::sync::mpsc::channel::<ToolRequest>();
    let (event_tx, event_rx) = std::sync::mpsc::channel::<AgentEvent>();
    let stop = Arc::new(AtomicBool::new(false));
    run_state.agent_tool_rx = Some(std::sync::Mutex::new(tool_rx));
    run_state.agent_event_rx = Some(std::sync::Mutex::new(event_rx));
    match spawn_agent(&provider_kind, &base_url, &model, &api_key, prompt, tool_tx, event_tx, Arc::clone(&stop)) {
        Ok(_) => {
            app.agent_session.stop = Some(stop);
            app.agent_session.running = true;
        }
        Err(e) => {
            append_transcript(&mut app.agent_session, "error", e);
            run_state.agent_tool_rx = None;
            run_state.agent_event_rx = None;
        }
    }
}

/// Permission-aware tool execution: Ask mode blocks write/exec tiers
/// with a structured result; everything else runs.
#[allow(clippy::too_many_arguments)]
pub(crate) fn prompt_or_execute_tool(
    request: ToolRequest,
    app: &mut AppState,
    values: &mut JointValues,
    scene_robots: &mut engineer_scene::SceneRobots,
    selection: &mut engineer_scene::SceneSelection,
    run_state: &mut RunState,
    build_job: &mut BuildJob,
    permission: &str,
) -> Value {
    let tier = tool_tier(&request.call.name);
    if permission_requires_confirmation(permission, tier) {
        let name = request.call.name.clone();
        if app.agent_session.pending.is_some() {
            // One approval at a time: refuse additional gated calls so
            // the worker moves on and the human sees a single prompt.
            let result = serde_json::json!({
                "ok": false,
                "needs_confirmation": true,
                "error": format!("tool '{}' needs confirmation, and another approval is already pending", name),
            });
            append_transcript(&mut app.agent_session, "tool", format!("→ needs confirmation: {name} (queued behind pending approval)"));
            let _ = request.reply.send(result.clone());
            return result;
        }
        let label = format!("{} {}", name, truncate(&request.call.arguments.to_string()));
        append_transcript(&mut app.agent_session, "tool", format!("⏸ awaiting approval: {label}"));
        app.agent_session.pending = Some(PendingTool { request, label });
        return serde_json::json!({ "ok": true, "pending": true });
    }
    agent_execute_tool(request, app, values, scene_robots, selection, run_state, build_job)
}

fn truncate(s: &str) -> String {
    const MAX: usize = 90;
    if s.chars().count() <= MAX {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(MAX).collect::<String>())
    }
}

/// Resolve the pending tool call from the panel's Approve/Deny buttons.
#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_pending_tool(
    app: &mut AppState,
    values: &mut JointValues,
    scene_robots: &mut engineer_scene::SceneRobots,
    selection: &mut engineer_scene::SceneSelection,
    run_state: &mut RunState,
    build_job: &mut BuildJob,
    approve: bool,
) {
    let Some(pending) = app.agent_session.pending.take() else {
        return;
    };
    if approve {
        append_transcript(&mut app.agent_session, "tool", format!("✓ approved: {}", pending.label));
        let _ = agent_execute_tool(pending.request, app, values, scene_robots, selection, run_state, build_job);
    } else {
        append_transcript(&mut app.agent_session, "tool", format!("✗ denied: {}", pending.label));
        let _ = pending.request.reply.send(serde_json::json!({
            "ok": false,
            "denied": true,
            "error": "user denied this tool call",
        }));
    }
}
