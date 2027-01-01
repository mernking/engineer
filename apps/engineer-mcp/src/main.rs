//! Engineer MCP server (M22): stdio JSON-RPC 2.0 exposing the same tool
//! registry as the desktop agent and CLI, executed headlessly.
//!
//! Protocol (newline-delimited JSON-RPC):
//!   -> {"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}
//!   -> {"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}
//!   -> {"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"scene.get_state","arguments":{}}}
//!   -> {"jsonrpc":"2.0","method":"notifications/initialized","params":{}}  (no reply)
//!
//! Permission tiers are enforced per call: reads always run; writes ask
//! under `--permission ask`; exec asks under ask+auto. Denied calls
//! return a structured `needs_confirmation` result (never a hang).
//! Session state (project + joint values) lives in memory for the
//! server's lifetime; `project.open`/`project.save` move it to disk.

use std::io::{BufRead, Write};
use std::path::PathBuf;

use engineer_agent::headless::{HeadlessSession, execute_headless};
use engineer_agent::tools::{builtin_tool_schemas, tool_tier, tool_tier_tag};
use engineer_core::Project;
use serde_json::{Value, json};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let permission = args
        .windows(2)
        .find(|w| w[0] == "--permission")
        .map(|w| w[1].clone())
        .unwrap_or_else(|| "ask".to_string());
    let project_path = args
        .windows(2)
        .find(|w| w[0] == "--project")
        .map(|w| PathBuf::from(&w[1]));

    let mut session = match &project_path {
        Some(path) if path.exists() => {
            match std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str::<Project>(&t).ok()) {
                Some(project) => {
                    let mut s = HeadlessSession::new(project);
                    s.project_path = Some(path.clone());
                    if let Some(parent) = path.parent() {
                        s.programs_root = parent.join("programs");
                    }
                    s.sdk_root = sibling_sdk_dir();
                    s
                }
                None => HeadlessSession::new(Project::new_empty("mcp")),
            }
        }
        _ => {
            let mut s = HeadlessSession::new(Project::new_empty("mcp"));
            s.sdk_root = sibling_sdk_dir();
            s
        }
    };

    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(request) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Some(response) = handle(&mut session, &request, &permission) else {
            continue; // notification: no reply
        };
        let _ = writeln!(stdout, "{}", serde_json::to_string(&response).unwrap_or_default());
        let _ = stdout.flush();
    }
}

fn sibling_sdk_dir() -> PathBuf {
    let mut dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    loop {
        let cand = dir.join("sdk");
        if cand.is_dir() {
            return cand;
        }
        if !dir.pop() {
            return PathBuf::from("sdk");
        }
    }
}

fn handle(session: &mut HeadlessSession, request: &Value, permission: &str) -> Option<Value> {
    let id = request.get("id").cloned();
    let method = request.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let params = request.get("params").cloned().unwrap_or_else(|| json!({}));

    let result: Result<Value, String> = match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2024-11-05",
            "serverInfo": { "name": "engineer-mcp", "version": "0.1.0" },
            "capabilities": { "tools": {} },
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({
            "tools": builtin_tool_schemas().iter().map(|s| json!({
                "name": s.name,
                "description": s.description,
                "inputSchema": s.parameters,
                "annotations": { "tier": tool_tier_tag(tool_tier(&s.name)) },
            })).collect::<Vec<_>>(),
        })),
        "tools/call" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or_default().to_string();
            let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let tier = tool_tier(&name);
            let needs_confirm = match permission {
                "full" => false,
                "auto" => tool_tier_tag(tier) == "exec",
                _ => tool_tier_tag(tier) != "read",
            };
            if needs_confirm {
                Ok(json!({
                    "content": [{ "type": "text", "text": serde_json::to_string(&json!({
                        "ok": false,
                        "needs_confirmation": true,
                        "error": format!("tool '{name}' needs confirmation (permission: {permission}); re-run with --permission full/auto to allow"),
                    })).unwrap_or_default() }],
                    "isError": true,
                }))
            } else {
                let result = execute_headless(session, &name, &arguments);
                let is_error = result.get("ok").and_then(|v| v.as_bool()) != Some(true);
                Ok(json!({
                    "content": [{ "type": "text", "text": serde_json::to_string(&result).unwrap_or_default() }],
                    "isError": is_error,
                }))
            }
        }
        other if other.starts_with("notifications/") => return None,
        other => Err(format!("method not found: {other}")),
    };

    let response = match (id, result) {
        (None, _) => return None,
        (Some(id), Ok(result)) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        (Some(id), Err(error)) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32601, "message": error },
        }),
    };
    Some(response)
}

#[cfg(test)]
mod tests {
    #[test]
    fn mcp_binary_builds() {
        // Smoke: the crate compiles and links (behavior covered by the
        // headless executor tests in engineer-agent).
        assert!(true);
    }
}
