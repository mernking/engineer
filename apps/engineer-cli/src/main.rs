//! Engineer headless CLI (M22): the same tool registry as the desktop
//! agent and MCP server, over a plain `Project` — no renderer.
//!
//! ```text
//! engineer-cli project create <name> --out project.json [--urdf robot.urdf]
//! engineer-cli project validate <project.json>
//! engineer-cli project inspect <project.json>
//! engineer-cli robot import <project.json> <robot.urdf> [--save]
//! engineer-cli robot inspect <project.json> <robot> [--link <link>]
//! engineer-cli robot set-joint <project.json> <robot> <joint> <value>
//! engineer-cli build <program> [--language cpp|c|py|rs] [--sdk <dir>]
//! engineer-cli simulation run <program> --project <project.json> [--seconds N]
//! engineer-cli simulation validate <project.json>
//! engineer-cli simulation export <project.json> <robot> <out.urdf>
//! engineer-cli agent run "<task>" --project <project.json>   # needs a provider key
//! engineer-cli agent tools                                  # list the registry
//! ```
//!
//! `--json` prints the raw tool result instead of a human summary.
//! Exit codes: 0 ok, 1 tool/usage error, 2 build/run failure.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use engineer_agent::headless::{HeadlessSession, execute_headless, link_pose};
use engineer_core::{
    Project, SourceLanguage, build_program, export_robot_urdf, run_program_bounded,
};
use serde_json::{Value, json};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("engineer-cli: {message}");
            ExitCode::from(1)
        }
    }
}

fn run(args: &[String]) -> Result<u8, String> {
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" || args[0] == "help" {
        print_help();
        return Ok(0);
    }
    let json_out = args.iter().any(|a| a == "--json");
    match args[0].as_str() {
        "project" => cmd_project(&args[1..], json_out),
        "robot" => cmd_robot(&args[1..], json_out),
        "build" => cmd_build(&args[1..], json_out),
        "simulation" => cmd_simulation(&args[1..], json_out),
        "agent" => cmd_agent(&args[1..], json_out),
        other => Err(format!("unknown command '{other}' (try --help)")),
    }
}

fn print_help() {
    println!(
        "Engineer CLI — headless project/robot/build/simulation/agent commands.\n\n\
         Usage:\n  \
         engineer-cli project create <name> --out project.json [--urdf robot.urdf]\n  \
         engineer-cli project validate <project.json>\n  \
         engineer-cli project inspect <project.json>\n  \
         engineer-cli robot import <project.json> <robot.urdf> [--save]\n  \
         engineer-cli robot inspect <project.json> <robot> [--link <link>]\n  \
         engineer-cli robot set-joint <project.json> <robot> <joint> <value>\n  \
         engineer-cli build <program> [--language cpp|c|py|rs] [--sdk <dir>]\n  \
         engineer-cli simulation run <program> --project <project.json> [--seconds N]\n  \
         engineer-cli simulation validate <project.json>\n  \
         engineer-cli simulation export <project.json> <robot> <out.urdf>\n  \
         engineer-cli agent run \"<task>\" --project <project.json>\n  \
         engineer-cli agent tools\n\n\
         --json prints the raw tool JSON. Exit codes: 0 ok, 1 error, 2 build/run failure."
    );
}

fn opt(args: &[String], flag: &str) -> Option<String> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| w[1].clone())
}

fn positional(args: &[String]) -> Vec<String> {
    // First element of `args` is the subcommand in most call sites
    // (project create …, robot import …, simulation run …). Handlers
    // index from 1 accordingly; `build`/`agent run` pass through here
    // with their own offset handling.
    let mut out = Vec::new();
    let mut skip_next = false;
    for a in args.iter() {
        if skip_next {
            skip_next = false;
            continue;
        }
        if a.starts_with("--") {
            if matches!(a.as_str(), "--out" | "--language" | "--sdk" | "--project" | "--seconds" | "--link" | "--provider" | "--model" | "--base-url") {
                skip_next = true;
            }
            continue;
        }
        out.push(a.clone());
    }
    out
}

fn sibling_sdk_dir() -> PathBuf {
    // sdk/ sits next to examples/: walk up from CWD looking for it,
    // falling back to ./sdk (tests run from the workspace root).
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

fn session_for_project(path: &Path) -> Result<HeadlessSession, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("could not read {}: {e}", path.display()))?;
    let project: Project =
        serde_json::from_str(&text).map_err(|e| format!("could not parse {}: {e}", path.display()))?;
    let mut session = HeadlessSession::new(project);
    session.project_path = Some(path.to_path_buf());
    if let Some(parent) = path.parent() {
        session.programs_root = parent.join("programs");
    }
    session.sdk_root = sibling_sdk_dir();
    Ok(session)
}

fn save_session(session: &HeadlessSession, path: &Path) -> Result<(), String> {
    std::fs::write(path, serde_json::to_string_pretty(&session.project).unwrap_or_default())
        .map_err(|e| format!("could not save {}: {e}", path.display()))
}

fn emit(result: &Value, json_out: bool, ok_text: impl Fn(&Value) -> String) -> u8 {
    if json_out {
        println!("{}", serde_json::to_string_pretty(result).unwrap_or_default());
    } else if result.get("ok").and_then(|v| v.as_bool()) == Some(true) {
        println!("{}", ok_text(result));
    } else {
        eprintln!(
            "error: {}",
            result.get("error").and_then(|v| v.as_str()).unwrap_or("tool failed")
        );
    }
    if result.get("ok").and_then(|v| v.as_bool()) == Some(true) {
        0
    } else {
        1
    }
}

fn cmd_project(args: &[String], json_out: bool) -> Result<u8, String> {
    let Some(sub) = args.first().map(|s| s.as_str()) else {
        return Err("project <create|validate|inspect>".to_string());
    };
    match sub {
        "create" => {
            let pos = positional(args);
            let name = pos.get(1).cloned().unwrap_or_else(|| "Untitled".to_string());
            let out = opt(args, "--out").unwrap_or_else(|| "project.json".to_string());
            let project = Project::new_empty(name.clone());
            let mut session = HeadlessSession::new(project);
            session.sdk_root = sibling_sdk_dir();
            if let Some(urdf) = opt(args, "--urdf") {
                let r = execute_headless(&mut session, "scene.import_urdf", &json!({ "path": urdf }));
                if r.get("ok").and_then(|v| v.as_bool()) != Some(true) {
                    return Err(format!("import failed: {}", r.get("error").and_then(|v| v.as_str()).unwrap_or("?")));
                }
            }
            let out_path = PathBuf::from(&out);
            save_session(&session, &out_path)?;
            if json_out {
                println!("{}", json!({"ok": true, "created": out, "name": name}));
            } else {
                println!("Created project '{name}' at {out}.");
            }
            Ok(0)
        }
        "validate" => {
            let pos = positional(args);
            let path = pos.get(1).ok_or("missing <project.json>")?;
            let session = session_for_project(Path::new(path))?;
            let problems: Vec<String> = session
                .project
                .robots
                .iter()
                .flat_map(|r| r.validate())
                .collect();
            if json_out {
                println!("{}", json!({"ok": problems.is_empty(), "problems": problems}));
            } else if problems.is_empty() {
                println!("Project '{}' is valid ({} robot(s)).", path, session.project.robots.len());
            } else {
                for p in &problems {
                    eprintln!("problem: {p}");
                }
            }
            Ok(if problems.is_empty() { 0 } else { 1 })
        }
        "inspect" => {
            let pos = positional(args);
            let path = pos.get(1).ok_or("missing <project.json>")?;
            let session = session_for_project(Path::new(path))?;
            let mut session = session;
            let r = execute_headless(&mut session, "scene.get_state", &json!({}));
            Ok(emit(&r, json_out, |v| {
                format!(
                    "Project '{}': {} robot(s), {} link(s), {} joint(s).",
                    v.get("project").and_then(|x| x.as_str()).unwrap_or("?"),
                    v.get("robot_count").and_then(|x| x.as_u64()).unwrap_or(0),
                    v.get("robots")
                        .and_then(|x| x.as_array())
                        .map(|arr| arr.iter().map(|r| r.get("links").and_then(|l| l.as_array()).map(|a| a.len()).unwrap_or(0)).sum::<usize>())
                        .unwrap_or(0),
                    v.get("robots")
                        .and_then(|x| x.as_array())
                        .map(|arr| arr.iter().map(|r| r.get("joints").and_then(|l| l.as_array()).map(|a| a.len()).unwrap_or(0)).sum::<usize>())
                        .unwrap_or(0),
                )
            }))
        }
        other => Err(format!("unknown project command '{other}'")),
    }
}

fn cmd_robot(args: &[String], json_out: bool) -> Result<u8, String> {
    let Some(sub) = args.first().map(|s| s.as_str()) else {
        return Err("robot <import|inspect|set-joint>".to_string());
    };
    let pos = positional(args);
    match sub {
        "import" => {
            let project_path = pos.get(1).ok_or("missing <project.json>")?;
            let urdf = pos.get(2).ok_or("missing <robot.urdf>")?;
            let mut session = session_for_project(Path::new(project_path))?;
            let r = execute_headless(&mut session, "scene.import_urdf", &json!({ "path": urdf }));
            let code = emit(&r, json_out, |v| {
                v.get("message").and_then(|x| x.as_str()).unwrap_or("imported").to_string()
            });
            if code == 0 && args.iter().any(|a| a == "--save") {
                save_session(&session, Path::new(project_path))?;
                if !json_out {
                    println!("Saved {}.", project_path);
                }
            }
            Ok(code)
        }
        "inspect" => {
            let project_path = pos.get(1).ok_or("missing <project.json>")?;
            let robot_name = pos.get(2).ok_or("missing <robot>")?;
            let mut session = session_for_project(Path::new(project_path))?;
            let r = execute_headless(&mut session, "robot.get_joints", &json!({ "robot": robot_name }));
            let code = emit(&r, json_out, |v| {
                let mut lines = Vec::new();
                if let Some(joints) = v.get("joints").and_then(|x| x.as_object()) {
                    for (name, value) in joints {
                        lines.push(format!("  {name} = {}", value.as_f64().unwrap_or(0.0)));
                    }
                }
                format!("{} joints:\n{}", robot_name, lines.join("\n"))
            });
            if code == 0 {
                if let Some(link) = opt(args, "--link") {
                    match link_pose(&session, robot_name, &link) {
                        Some((x, y, z)) => println!("{robot_name}/{link} at ({x:.4}, {y:.4}, {z:.4})"),
                        None => eprintln!("error: unknown link '{link}' on '{robot_name}'"),
                    }
                }
            }
            Ok(code)
        }
        "set-joint" => {
            let project_path = pos.get(1).ok_or("missing <project.json>")?;
            let robot_name = pos.get(2).ok_or("missing <robot>")?;
            let joint = pos.get(3).ok_or("missing <joint>")?;
            let value: f64 = pos
                .get(4)
                .ok_or("missing <value>")?
                .parse()
                .map_err(|_| "value must be a number".to_string())?;
            let mut session = session_for_project(Path::new(project_path))?;
            let r = execute_headless(
                &mut session,
                "robot.set_joint",
                &json!({ "robot": robot_name, "joint": joint, "value": value }),
            );
            Ok(emit(&r, json_out, |v| {
                v.get("message").and_then(|x| x.as_str()).unwrap_or("set").to_string()
            }))
        }
        other => Err(format!("unknown robot command '{other}'")),
    }
}

fn cmd_build(args: &[String], json_out: bool) -> Result<u8, String> {
    let pos = positional(args);
    let program = pos.first().ok_or("missing <program>")?;
    let source = PathBuf::from(program);
    if !source.exists() {
        return Err(format!("program file not found: {program}"));
    }
    let language = match opt(args, "--language") {
        Some(name) => SourceLanguage::from_name(&name),
        None => SourceLanguage::from_path(&source),
    };
    let sdk_root = match opt(args, "--sdk") {
        Some(dir) => PathBuf::from(dir),
        None => sibling_sdk_dir(),
    };
    let subdir = match language {
        SourceLanguage::Cpp => "cpp",
        SourceLanguage::C => "c",
        SourceLanguage::Python => "python",
        SourceLanguage::Rust => "rust",
    };
    let out_dir = source
        .parent()
        .map(|p| p.join("build"))
        .unwrap_or_else(|| PathBuf::from("build"));
    let outcome = build_program(language, &source, &out_dir, &sdk_root.join(subdir));
    let result = json!({
        "ok": outcome.success,
        "output": outcome.output_path.as_ref().map(|p| p.display().to_string()),
        "diagnostics": outcome.diagnostics,
        "compiler": outcome.compiler,
    });
    if json_out {
        println!("{}", serde_json::to_string_pretty(&result).unwrap_or_default());
    } else if outcome.success {
        println!("Built {} → {}", program, outcome.output_path.map(|p| p.display().to_string()).unwrap_or_default());
    } else {
        eprintln!("build failed:\n{}", outcome.diagnostics);
    }
    Ok(if outcome.success { 0 } else { 2 })
}

fn cmd_simulation(args: &[String], json_out: bool) -> Result<u8, String> {
    let Some(sub) = args.first().map(|s| s.as_str()) else {
        return Err("simulation <run|validate|export>".to_string());
    };
    let pos = positional(args);
    match sub {
        "run" => {
            let program = pos.get(1).ok_or("missing <program>")?;
            let project_path = opt(args, "--project").ok_or("missing --project <project.json>")?;
            let seconds: u64 = opt(args, "--seconds")
                .and_then(|s| s.parse().ok())
                .unwrap_or(5);
            let mut session = session_for_project(Path::new(&project_path))?;
            session.programs_root = Path::new(program)
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| PathBuf::from("."));
            // Compile first (bounded), then run bounded.
            let r = execute_headless(
                &mut session,
                "program.compile",
                &json!({ "path": Path::new(program).file_name().unwrap_or_default().to_string_lossy() }),
            );
            if r.get("ok").and_then(|v| v.as_bool()) != Some(true) {
                if json_out {
                    println!("{}", serde_json::to_string_pretty(&r).unwrap_or_default());
                } else {
                    eprintln!("compile failed: {}", r.get("error").and_then(|v| v.as_str()).unwrap_or("?"));
                }
                return Ok(2);
            }
            let source = PathBuf::from(program);
            let _language = SourceLanguage::from_path(&source);
            let stem = source.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let exe_name = if cfg!(windows) { format!("{stem}.exe") } else { stem };
            let exe = session.programs_root.join("build").join(exe_name);
            match run_program_bounded(&exe, session.project.robots.clone(), std::time::Duration::from_secs(seconds)) {
                Ok(outcome) => {
                    let result = json!({
                        "ok": true,
                        "exit_code": outcome.exit_code,
                        "timed_out": outcome.timed_out,
                        "sim_time": outcome.sim_time,
                        "logs": outcome.logs,
                        "joints": outcome.joint_values,
                    });
                    let code = if json_out {
                        println!("{}", serde_json::to_string_pretty(&result).unwrap_or_default());
                        0
                    } else {
                        for line in &outcome.logs {
                            println!("[program] {line}");
                        }
                        if outcome.timed_out {
                            println!("Stopped at the {seconds}s bound (program still running).");
                        } else {
                            println!("Exited with code {}.", outcome.exit_code);
                        }
                        if outcome.exit_code == 0 || outcome.timed_out { 0 } else { 2 }
                    };
                    Ok(code)
                }
                Err(e) => Err(format!("run failed: {e}")),
            }
        }
        "validate" => {
            let path = pos.get(1).ok_or("missing <project.json>")?;
            let session = session_for_project(Path::new(path))?;
            let problems: Vec<String> = session.project.robots.iter().flat_map(|r| r.validate()).collect();
            if json_out {
                println!("{}", json!({"ok": problems.is_empty(), "problems": problems}));
            } else if problems.is_empty() {
                println!("Simulation valid ({} robot(s)).", session.project.robots.len());
            } else {
                for p in &problems {
                    eprintln!("problem: {p}");
                }
            }
            Ok(if problems.is_empty() { 0 } else { 1 })
        }
        "export" => {
            let project_path = pos.get(1).ok_or("missing <project.json>")?;
            let robot_name = pos.get(2).ok_or("missing <robot>")?;
            let out = pos.get(3).ok_or("missing <out.urdf>")?;
            let session = session_for_project(Path::new(project_path))?;
            let Some(robot) = session.project.robots.iter().find(|r| r.name == *robot_name) else {
                return Err(format!("unknown robot '{robot_name}'"));
            };
            let xml = export_robot_urdf(robot);
            std::fs::write(out, xml).map_err(|e| format!("could not write {out}: {e}"))?;
            if json_out {
                println!("{}", json!({"ok": true, "exported": out, "robot": robot_name}));
            } else {
                println!("Exported robot '{robot_name}' → {out}.");
            }
            Ok(0)
        }
        other => Err(format!("unknown simulation command '{other}'")),
    }
}

fn cmd_agent(args: &[String], json_out: bool) -> Result<u8, String> {
    let Some(sub) = args.first().map(|s| s.as_str()) else {
        return Err("agent <run|tools>".to_string());
    };
    match sub {
        "tools" => {
            let schemas = engineer_agent::tools::builtin_tool_schemas();
            if json_out {
                let arr: Vec<Value> = schemas
                    .iter()
                    .map(|s| json!({"name": s.name, "description": s.description, "parameters": s.parameters, "tier": engineer_agent::tools::tool_tier_tag(engineer_agent::tools::tool_tier(&s.name))}))
                    .collect();
                println!("{}", serde_json::to_string_pretty(&arr).unwrap_or_default());
            } else {
                for s in &schemas {
                    println!("{:24} {:6} {}", s.name, engineer_agent::tools::tool_tier_tag(engineer_agent::tools::tool_tier(&s.name)), s.description);
                }
            }
            Ok(0)
        }
        "run" => {
            let pos = positional(args);
            let task = pos.get(1).cloned().ok_or("missing \"<task>\"")?;
            let project_path = opt(args, "--project").unwrap_or_else(|| "project.json".to_string());
            let provider_kind = opt(args, "--provider").unwrap_or_else(|| "openai".to_string());
            let model = opt(args, "--model").unwrap_or_default();
            let base_url = opt(args, "--base-url").unwrap_or_default();
            let Some(api_key) = engineer_agent::resolve_api_key("") else {
                return Err("no API key: set ENGINEER_AI_API_KEY".to_string());
            };
            let mut session = if Path::new(&project_path).exists() {
                session_for_project(Path::new(&project_path))?
            } else {
                let mut s = HeadlessSession::new(Project::new_empty("cli"));
                s.sdk_root = sibling_sdk_dir();
                s
            };
            // Run the agent loop synchronously: dispatch tool calls to
            // the headless executor on this thread.
            let (tool_tx, tool_rx) = std::sync::mpsc::channel();
            let (event_tx, event_rx) = std::sync::mpsc::channel();
            let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let provider: Box<dyn engineer_agent::Provider> = if provider_kind == "anthropic" {
                let base = if base_url.is_empty() { engineer_agent::DEFAULT_ANTHROPIC_BASE.to_string() } else { base_url };
                let model = if model.is_empty() { engineer_agent::DEFAULT_ANTHROPIC_MODEL.to_string() } else { model };
                Box::new(engineer_agent::providers::AnthropicProvider::new(base, api_key, model))
            } else {
                let base = if base_url.is_empty() { engineer_agent::DEFAULT_OPENAI_BASE.to_string() } else { base_url };
                let model = if model.is_empty() { engineer_agent::DEFAULT_OPENAI_MODEL.to_string() } else { model };
                Box::new(engineer_agent::providers::OpenAiCompatProvider::new(base, api_key, model))
            };
            let tools = engineer_agent::tools::builtin_tool_schemas();
            let system = engineer_agent::SYSTEM_PROMPT.to_string();
            let stop_thread = std::sync::Arc::clone(&stop);
            let handle = std::thread::spawn(move || {
                engineer_agent::run_loop(provider, tools, &system, task, tool_tx, event_tx, stop_thread);
            });
            // Service tool requests on this thread.
            while let Ok(request) = tool_rx.recv_timeout(std::time::Duration::from_millis(200)) {
                let result = execute_headless(&mut session, &request.call.name, &request.call.arguments);
                let _ = request.reply.send(result);
                if handle.is_finished() {
                    break;
                }
            }
            let _ = handle.join();
            let mut text = String::new();
            while let Ok(event) = event_rx.try_recv() {
                match event {
                    engineer_agent::AgentEvent::AssistantText(t) => text = t,
                    engineer_agent::AgentEvent::Error(e) => eprintln!("agent error: {e}"),
                    _ => {}
                }
            }
            if json_out {
                println!("{}", json!({"ok": true, "text": text}));
            } else if !text.is_empty() {
                println!("{text}");
            }
            Ok(0)
        }
        other => Err(format!("unknown agent command '{other}'")),
    }
}
