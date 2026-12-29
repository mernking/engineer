//! Tool registry schemas shared by the internal agent (M21) and the
//! MCP server (M22), plus permission-tier classification.

use serde_json::{Value, json};

/// JSON-schema description of one tool (OpenAI function-calling shape;
/// Anthropic uses the same fields).
#[derive(Clone, Debug)]
pub struct ToolSchema {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

/// Permission tier of a tool call. The desktop enforces: Ask =
/// confirm Write+Exec, Auto = confirm Exec only, Full = allow all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolTier {
    /// Reads state only; always allowed.
    Read,
    /// Mutates scene/project; confirmed under Ask.
    Write,
    /// Compiles/runs code or opens files; confirmed under Ask and Auto.
    Exec,
}

pub fn tool_tier_tag(tier: ToolTier) -> &'static str {
    match tier {
        ToolTier::Read => "read",
        ToolTier::Write => "write",
        ToolTier::Exec => "exec",
    }
}

pub fn tool_tier(name: &str) -> ToolTier {
    match name {
        "scene.get_state" | "scene.list_robots" | "robot.get_joints" | "motor.get"
        | "program.list" | "program.read" | "console.read_log" | "viewport.screenshot" => {
            ToolTier::Read
        }
        "program.compile" | "program.run" | "project.open" | "scene.import_urdf" => {
            ToolTier::Exec
        }
        _ => ToolTier::Write,
    }
}

fn schema(name: &str, description: &str, parameters: Value) -> ToolSchema {
    ToolSchema {
        name: name.to_string(),
        description: description.to_string(),
        parameters,
    }
}

fn object(props: Value, required: &[&str]) -> Value {
    json!({
        "type": "object",
        "properties": props,
        "required": required,
        "additionalProperties": false,
    })
}

/// The v1 tool set (same schemas the MCP server exposes in M22).
pub fn builtin_tool_schemas() -> Vec<ToolSchema> {
    vec![
        schema(
            "scene.get_state",
            "Summary of the whole scene: robots with links/joints, selection, program running state, project path.",
            object(json!({}), &[]),
        ),
        schema(
            "scene.list_robots",
            "List robots with their links and joints (name, kind, motor or fixed).",
            object(json!({}), &[]),
        ),
        schema(
            "scene.import_urdf",
            "Import a URDF file from disk into the project.",
            object(json!({"path": {"type": "string", "description": "Path to the .urdf file"}}), &["path"]),
        ),
        schema(
            "robot.get_joints",
            "Current values of all movable joints of a robot, keyed by joint name.",
            object(json!({"robot": {"type": "string"}}), &["robot"]),
        ),
        schema(
            "robot.set_joint",
            "Set one movable joint to a value (rad or m), clamped to its limits. Position-mode motor command.",
            object(json!({
                "robot": {"type": "string"},
                "joint": {"type": "string"},
                "value": {"type": "number"}
            }), &["robot", "joint", "value"]),
        ),
        schema(
            "robot.set_joints",
            "Set several joints of a robot at once. Values object keyed by joint name.",
            object(json!({
                "robot": {"type": "string"},
                "values": {"type": "object", "description": "Map of joint name to value"}
            }), &["robot", "values"]),
        ),
        schema(
            "motor.get",
            "Full motor state (mode, position, velocity, torque, enabled) of one movable joint.",
            object(json!({
                "robot": {"type": "string"},
                "joint": {"type": "string"}
            }), &["robot", "joint"]),
        ),
        schema(
            "motor.set_mode",
            "Set a joint motor's mode: position, velocity, torque, or disabled.",
            object(json!({
                "robot": {"type": "string"},
                "joint": {"type": "string"},
                "mode": {"type": "string", "enum": ["position", "velocity", "torque", "disabled"]}
            }), &["robot", "joint", "mode"]),
        ),
        schema(
            "motor.set_velocity",
            "Command a velocity-mode motor's velocity (rad/s or m/s). Integrates over time in the viewport.",
            object(json!({
                "robot": {"type": "string"},
                "joint": {"type": "string"},
                "value": {"type": "number"}
            }), &["robot", "joint", "value"]),
        ),
        schema(
            "motor.set_torque",
            "Command a torque-mode motor's torque/effort. Recorded; consumed when a dynamics backend runs.",
            object(json!({
                "robot": {"type": "string"},
                "joint": {"type": "string"},
                "value": {"type": "number"}
            }), &["robot", "joint", "value"]),
        ),
        schema(
            "motor.set_enabled",
            "Enable or disable a joint motor. Disabled motors hold position and reject commands.",
            object(json!({
                "robot": {"type": "string"},
                "joint": {"type": "string"},
                "enabled": {"type": "boolean"}
            }), &["robot", "joint", "enabled"]),
        ),
        schema(
            "timeline.add_keyframe",
            "Capture the current pose of all robots as a keyframe at the given time (seconds).",
            object(json!({"time": {"type": "number"}}), &["time"]),
        ),
        schema(
            "timeline.play",
            "Start playing the timeline animation.",
            object(json!({}), &[]),
        ),
        schema(
            "timeline.pause",
            "Pause the timeline animation.",
            object(json!({}), &[]),
        ),
        schema(
            "timeline.scrub",
            "Move the timeline playhead to a time (seconds) and pose the robots from keyframes.",
            object(json!({"time": {"type": "number"}}), &["time"]),
        ),
        schema(
            "ik.solve",
            "Solve IK so a link reaches a robot-local target position [x, y, z]; writes joint values.",
            object(json!({
                "robot": {"type": "string"},
                "link": {"type": "string"},
                "target": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3}
            }), &["robot", "link", "target"]),
        ),
        schema(
            "viewport.screenshot",
            "Screenshot of the 3D viewport, returned as an image the model can see.",
            object(json!({}), &[]),
        ),
        schema(
            "program.list",
            "List program/controller files (program-relative paths) known to the project.",
            object(json!({}), &[]),
        ),
        schema(
            "program.read",
            "Read a program file's source by program-relative path.",
            object(json!({"path": {"type": "string"}}), &["path"]),
        ),
        schema(
            "program.write",
            "Write a program file (creates parent folders). Path is program-relative.",
            object(json!({
                "path": {"type": "string"},
                "content": {"type": "string"}
            }), &["path", "content"]),
        ),
        schema(
            "program.compile",
            "Start compiling a program file in the background (C++/C/Python/Rust by extension).",
            object(json!({"path": {"type": "string"}}), &["path"]),
        ),
        schema(
            "program.run",
            "Compile then run a program file; its joint commands animate the viewport until stopped.",
            object(json!({"path": {"type": "string"}}), &["path"]),
        ),
        schema(
            "project.save",
            "Save the current project to a JSON file path.",
            object(json!({"path": {"type": "string"}}), &["path"]),
        ),
        schema(
            "project.open",
            "Open a project JSON file, replacing the current project.",
            object(json!({"path": {"type": "string"}}), &["path"]),
        ),
        schema(
            "console.read_log",
            "Read recent console lines (oldest first).",
            object(json!({"lines": {"type": "integer", "description": "How many recent lines, default 50"}}), &[]),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schemas_cover_the_v1_tools_with_tiers() {
        let schemas = builtin_tool_schemas();
        let names: Vec<&str> = schemas.iter().map(|s| s.name.as_str()).collect();
        for expected in [
            "scene.get_state",
            "robot.set_joint",
            "motor.set_mode",
            "ik.solve",
            "program.run",
            "console.read_log",
        ] {
            assert!(names.contains(&expected), "missing {expected}");
        }
        assert_eq!(tool_tier("scene.list_robots"), ToolTier::Read);
        assert_eq!(tool_tier("robot.set_joint"), ToolTier::Write);
        assert_eq!(tool_tier("program.run"), ToolTier::Exec);
        assert_eq!(tool_tier("program.compile"), ToolTier::Exec);
    }
}
