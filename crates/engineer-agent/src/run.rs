//! Worker-thread agent loop: alternates model turns with tool calls
//! dispatched to the main thread over channels.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use serde_json::{Value, json};

use crate::{ChatMessage, Provider, ToolCall, ToolSchema};

/// A tool call handed to the main thread; reply on `reply` with the
/// JSON result value (structured errors included, never panics).
pub struct ToolRequest {
    pub call: ToolCall,
    pub reply: Sender<Value>,
}

/// Progress events streamed to the UI transcript.
#[derive(Clone, Debug, PartialEq)]
pub enum AgentEvent {
    AssistantText(String),
    ToolCallStarted(String),
    ToolCallFinished(String),
    Done { cancelled: bool },
    Error(String),
}

const MAX_TURNS: usize = 12;

/// Run one user prompt to completion (or Stop). Blocks the calling
/// (worker) thread; the main thread services `tool_tx` requests and
/// renders `event_tx` events.
pub fn run_loop(
    mut provider: Box<dyn Provider>,
    tools: Vec<ToolSchema>,
    system: &str,
    user_text: String,
    tool_tx: Sender<ToolRequest>,
    event_tx: Sender<AgentEvent>,
    stop: Arc<AtomicBool>,
) {
    let mut history: Vec<ChatMessage> = vec![ChatMessage::user(user_text)];

    for _turn in 0..MAX_TURNS {
        if stop.load(Ordering::SeqCst) {
            let _ = event_tx.send(AgentEvent::Done { cancelled: true });
            return;
        }
        let response = match provider.chat(system, &history, &tools) {
            Ok(r) => r,
            Err(e) => {
                let _ = event_tx.send(AgentEvent::Error(e.to_string()));
                let _ = event_tx.send(AgentEvent::Done { cancelled: false });
                return;
            }
        };

        if !response.text.trim().is_empty() {
            let _ = event_tx.send(AgentEvent::AssistantText(response.text.clone()));
        }
        history.push(ChatMessage {
            role: "assistant".to_string(),
            content: response.text.clone(),
            tool_call_id: None,
            tool_calls: response.tool_calls.clone(),
        });
        if response.tool_calls.is_empty() {
            let _ = event_tx.send(AgentEvent::Done { cancelled: false });
            return;
        }

        for call in &response.tool_calls {
            if stop.load(Ordering::SeqCst) {
                let _ = event_tx.send(AgentEvent::Done { cancelled: true });
                return;
            }
            let _ = event_tx.send(AgentEvent::ToolCallStarted(format!(
                "{} {}",
                call.name,
                truncate(&call.arguments.to_string(), 120)
            )));
            let (reply_tx, reply_rx) = std::sync::mpsc::channel::<Value>();
            let result = if tool_tx
                .send(ToolRequest {
                    call: call.clone(),
                    reply: reply_tx,
                })
                .is_err()
            {
                json!({"ok": false, "error": "tool dispatch closed"})
            } else {
                // Wait for the main thread, staying responsive to Stop.
                loop {
                    match reply_rx.recv_timeout(Duration::from_millis(200)) {
                        Ok(value) => break value,
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                            if stop.load(Ordering::SeqCst) {
                                break json!({"ok": false, "error": "cancelled"});
                            }
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                            break json!({"ok": false, "error": "tool dispatch closed"});
                        }
                    }
                }
            };
            history.push(ChatMessage::tool_result(call.id.clone(), result.to_string()));
            let _ = event_tx.send(AgentEvent::ToolCallFinished(call.name.clone()));
            if stop.load(Ordering::SeqCst) {
                let _ = event_tx.send(AgentEvent::Done { cancelled: true });
                return;
            }
        }
    }

    let _ = event_tx.send(AgentEvent::Error("agent stopped after too many tool turns".to_string()));
    let _ = event_tx.send(AgentEvent::Done { cancelled: false });
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max).collect::<String>())
    }
}

/// Receiver alias used by the desktop dispatcher.
pub type ToolRequestReceiver = Receiver<ToolRequest>;
/// Event receiver used by the desktop UI poller.
pub type AgentEventReceiver = Receiver<AgentEvent>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AgentError, ChatResponse};

    struct ScriptedProvider {
        responses: Vec<ChatResponse>,
        index: usize,
    }

    impl Provider for ScriptedProvider {
        fn name(&self) -> &str {
            "scripted"
        }
        fn chat(
            &mut self,
            _system: &str,
            _messages: &[ChatMessage],
            _tools: &[ToolSchema],
        ) -> Result<ChatResponse, AgentError> {
            let response = self
                .responses
                .get(self.index)
                .cloned()
                .unwrap_or_default();
            self.index += 1;
            Ok(response)
        }
    }

    #[test]
    fn loop_dispatches_tool_calls_and_finishes() {
        let provider = ScriptedProvider {
            responses: vec![
                ChatResponse {
                    text: "Listing robots.".to_string(),
                    tool_calls: vec![ToolCall {
                        id: "c1".to_string(),
                        name: "scene.list_robots".to_string(),
                        arguments: json!({}),
                    }],
                },
                ChatResponse {
                    text: "Done: one robot.".to_string(),
                    tool_calls: Vec::new(),
                },
            ],
            index: 0,
        };
        let (tool_tx, tool_rx) = std::sync::mpsc::channel::<ToolRequest>();
        let (event_tx, event_rx) = std::sync::mpsc::channel::<AgentEvent>();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            run_loop(
                Box::new(provider),
                crate::builtin_tool_schemas(),
                "sys",
                "list robots".to_string(),
                tool_tx,
                event_tx,
                stop_thread,
            );
        });

        // Act as the main-thread dispatcher.
        let request = tool_rx.recv().expect("tool request");
        assert_eq!(request.call.name, "scene.list_robots");
        request
            .reply
            .send(json!({"ok": true, "robots": ["sample_arm"]}))
            .expect("reply");

        let mut events = Vec::new();
        while let Ok(event) = event_rx.recv_timeout(Duration::from_secs(5)) {
            let done = matches!(event, AgentEvent::Done { .. });
            events.push(event);
            if done {
                break;
            }
        }
        handle.join().expect("agent thread");
        assert!(
            events.iter().any(|e| matches!(e, AgentEvent::AssistantText(t) if t.contains("Done"))),
            "{events:?}"
        );
        assert!(
            events.iter().any(|e| matches!(e, AgentEvent::ToolCallStarted(s) if s.contains("scene.list_robots"))),
            "{events:?}"
        );
        assert!(matches!(events.last(), Some(AgentEvent::Done { cancelled: false })));
    }
}
