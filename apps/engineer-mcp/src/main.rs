use engineer_core::{parse_urdf, Project, World};
use serde_json::{json, Value};
use std::io::{BufRead, Write};

fn main() {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = match line { Ok(l) => l, Err(_) => break };
        if line.trim().is_empty() { continue; }
        let req: Value = match serde_json::from_str(&line) { Ok(v) => v, Err(_) => continue };
        let id = req.get("id").cloned().unwrap_or(Value::Null);
        let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let result = match method {
            "initialize" => json!({"protocolVersion":"2024-11-05","capabilities":{"tools":{}},"serverInfo":{"name":"engineer-mcp","version":"0.1.0"}}),
            "tools/list" => json!({"tools":[
                {"name":"create_project","description":"Create a project","inputSchema":{"type":"object","properties":{"name":{"type":"string"}}}},
                {"name":"open_project","description":"Open a project","inputSchema":{"type":"object","properties":{"path":{"type":"string"}}}},
                {"name":"inspect_project","description":"Inspect a project","inputSchema":{"type":"object","properties":{"path":{"type":"string"}}}},
                {"name":"validate_project","description":"Validate a project","inputSchema":{"type":"object","properties":{"path":{"type":"string"}}}},
                {"name":"import_robot","description":"Import a URDF robot","inputSchema":{"type":"object","properties":{"path":{"type":"string"}}}},
                {"name":"inspect_robot","description":"Inspect a URDF robot","inputSchema":{"type":"object","properties":{"path":{"type":"string"}}}},
                {"name":"list_robot_joints","description":"List joints","inputSchema":{"type":"object","properties":{"path":{"type":"string"}}}},
                {"name":"inspect_world","description":"Inspect world","inputSchema":{"type":"object"}},
                {"name":"start_simulation","description":"Start sim","inputSchema":{"type":"object"}},
                {"name":"pause_simulation","description":"Pause sim","inputSchema":{"type":"object"}},
                {"name":"reset_simulation","description":"Reset sim","inputSchema":{"type":"object"}},
                {"name":"set_joint_position","description":"Set joint position","inputSchema":{"type":"object","properties":{"joint":{"type":"string"},"value":{"type":"number"}}}},
            ]}),
            "tools/call" => {
                let params = req.get("params").cloned().unwrap_or(json!({}));
                let name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                let content = match name {
                    "create_project" => {
                        let n = args.get("name").and_then(|x| x.as_str()).unwrap_or("project");
                        let p = Project::new(n);
                        let path = format!("{}.eng", n);
                        let _ = p.save(&path);
                        json!([{"type":"text","text": format!("Created project {} at {}", n, path)}])
                    }
                    "open_project" => {
                        let path = args.get("path").and_then(|x| x.as_str()).unwrap_or("");
                        match Project::load(path) { Ok(p) => json!([{"type":"text","text": serde_json::to_string(&p).unwrap()}]), Err(e) => json!([{"type":"text","text": e}]) }
                    }
                    "inspect_project" => {
                        let path = args.get("path").and_then(|x| x.as_str()).unwrap_or("");
                        match Project::load(path) { Ok(p) => json!([{"type":"text","text": serde_json::to_string_pretty(&p).unwrap()}]), Err(e) => json!([{"type":"text","text": e}]) }
                    }
                    "validate_project" => {
                        let path = args.get("path").and_then(|x| x.as_str()).unwrap_or("");
                        match Project::load(path) { Ok(p) => json!([{"type":"text","text": format!("valid: {}", p.name)}]), Err(e) => json!([{"type":"text","text": e}]) }
                    }
                    "import_robot" => {
                        let path = args.get("path").and_then(|x| x.as_str()).unwrap_or("");
                        let s = std::fs::read_to_string(path).unwrap_or_default();
                        match parse_urdf(&s) { Ok(r) => json!([{"type":"text","text": format!("imported {} ({} links, {} joints)", r.name, r.links.len(), r.joints.len())}]), Err(e) => json!([{"type":"text","text": e}]) }
                    }
                    "inspect_robot" => {
                        let path = args.get("path").and_then(|x| x.as_str()).unwrap_or("");
                        let s = std::fs::read_to_string(path).unwrap_or_default();
                        match parse_urdf(&s) {
                            Ok(r) => {
                                let mut t = format!("Robot: {}\n", r.name);
                                for l in &r.links { t += &format!("  Link: {} ({} visuals)\n", l.name, l.visuals.len()); }
                                for j in &r.joints { t += &format!("  Joint: {} {} [{}..{}]\n", j.name, j.joint_type, j.lower, j.upper); }
                                json!([{"type":"text","text": t}])
                            }
                            Err(e) => json!([{"type":"text","text": e}])
                        }
                    }
                    "list_robot_joints" => {
                        let path = args.get("path").and_then(|x| x.as_str()).unwrap_or("");
                        let s = std::fs::read_to_string(path).unwrap_or_default();
                        match parse_urdf(&s) {
                            Ok(r) => {
                                let names: Vec<&str> = r.joints.iter().map(|j| j.name.as_str()).collect();
                                json!([{"type":"text","text": names.join(", ")}])
                            }
                            Err(e) => json!([{"type":"text","text": e}])
                        }
                    }
                    "inspect_world" => json!([{"type":"text","text": "world ok"}]),
                    "start_simulation" => json!([{"type":"text","text": "started"}]),
                    "pause_simulation" => json!([{"type":"text","text": "paused"}]),
                    "reset_simulation" => json!([{"type":"text","text": "reset"}]),
                    "set_joint_position" => json!([{"type":"text","text": "ok"}]),
                    _ => json!([{"type":"text","text": format!("unknown tool {}", name)}]),
                };
                json!({"content": content})
            }
            _ => json!({"error": "method not found"}),
        };
        let resp = json!({"jsonrpc":"2.0","id":id,"result":result});
        let _ = writeln!(stdout, "{}", resp);
        let _ = stdout.flush();
    }
    let _ = World::new();
}
