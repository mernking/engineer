//! Headless tool executor (M22): the same tool names/schemas as the
//! desktop agent, executed against a plain [`Project`] + joint-value
//! map with no renderer. `engineer-cli` shells out to it per command;
//! `engineer-mcp` serves it over stdio JSON-RPC.
//!
//! Permission tiers are enforced by the caller (see
//! [`crate::tools::tool_tier`]); this executor just runs the tool.
//! Domain switches come from the caller's `domains` bitmask.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use engineer_core::{
    MotorMode, Project, SourceLanguage, build_program, forward_kinematics, import_urdf_file,
    run_program_bounded, solve_ik_position, IkConfig,
};
use serde_json::{Value, json};

/// Headless session: a project plus live joint/motor state.
#[derive(Debug)]
pub struct HeadlessSession {
    pub project: Project,
    pub project_path: Option<PathBuf>,
    /// Joint positions keyed `"{robot}/{joint}"`.
    pub positions: HashMap<String, f32>,
    pub motor_modes: HashMap<String, MotorMode>,
    pub motor_velocities: HashMap<String, f32>,
    pub motor_torques: HashMap<String, f32>,
    pub motor_enabled: HashMap<String, bool>,
    /// In-memory console (headless tools log here).
    pub log: Vec<String>,
    /// Domain gates (principle 7): tool returns structured disabled.
    pub kinematics_enabled: bool,
    /// Root for program-relative paths (CLI/MCP session dir).
    pub programs_root: PathBuf,
    /// SDK include roots (workspace-relative "sdk/cpp" etc. resolved by callers).
    pub sdk_root: PathBuf,
}

impl HeadlessSession {
    pub fn new(project: Project) -> Self {
        let mut session = Self {
            project,
            project_path: None,
            positions: HashMap::new(),
            motor_modes: HashMap::new(),
            motor_velocities: HashMap::new(),
            motor_torques: HashMap::new(),
            motor_enabled: HashMap::new(),
            log: Vec::new(),
            kinematics_enabled: true,
            programs_root: PathBuf::from("programs"),
            sdk_root: PathBuf::from("sdk"),
        };
        session.seed_all();
        session
    }

    pub fn seed_all(&mut self) {
        for robot in &self.project.robots {
            for joint in robot.movable_joints() {
                let key = format!("{}/{}", robot.name, joint.name);
                self.positions.entry(key.clone()).or_insert_with(|| joint.clamped(0.0));
                self.motor_modes.entry(key.clone()).or_insert(joint.motor_mode);
                self.motor_enabled.entry(key).or_insert(true);
            }
        }
    }

    fn note(&mut self, message: impl Into<String>) {
        self.log.push(message.into());
    }

    fn program_path(&self, rel: &str) -> PathBuf {
        let p = Path::new(rel);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.programs_root.join(p)
        }
    }
}

fn jstr(args: &Value, key: &str) -> String {
    args.get(key).and_then(|v| v.as_str()).unwrap_or_default().to_string()
}
fn jnum(args: &Value, key: &str) -> Option<f64> {
    args.get(key).and_then(|v| v.as_f64())
}
fn ok_message(msg: impl Into<String>) -> Value {
    json!({ "ok": true, "message": msg.into() })
}
fn ok_object(v: Value) -> Value {
    let mut o = v.as_object().cloned().unwrap_or_default();
    o.insert("ok".to_string(), Value::Bool(true));
    Value::Object(o)
}
fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}
fn disabled(domain: &str) -> Value {
    json!({
        "ok": false,
        "disabled": true,
        "error": format!("disabled: the '{domain}' domain is turned off (enable it in Settings > Physics)"),
    })
}

/// Execute one tool call headlessly. Always returns a JSON object with
/// `ok`; unknown tools and bad arguments are structured errors.
pub fn execute_headless(session: &mut HeadlessSession, name: &str, args: &Value) -> Value {
    let result = match name {
        "scene.get_state" => tool_scene_get_state(session),
        "scene.list_robots" => tool_scene_list_robots(session),
        "scene.import_urdf" => tool_scene_import_urdf(session, args),
        "robot.get_joints" => tool_robot_get_joints(session, args),
        "robot.set_joint" => tool_robot_set_joint(session, args),
        "robot.set_joints" => tool_robot_set_joints(session, args),
        "motor.get" => tool_motor_get(session, args),
        "motor.set_mode" => tool_motor_set_mode(session, args),
        "motor.set_velocity" => tool_motor_set_velocity(session, args),
        "motor.set_torque" => tool_motor_set_torque(session, args),
        "motor.set_enabled" => tool_motor_set_enabled(session, args),
        "timeline.add_keyframe" => tool_timeline_add_keyframe(session, args),
        "timeline.play" => ok_message("Headless: timeline plays via scrub (no renderer)."),
        "timeline.pause" => ok_message("Headless: timeline paused."),
        "timeline.scrub" => tool_timeline_scrub(session, args),
        "ik.solve" => tool_ik_solve(session, args),
        "viewport.screenshot" => json!({
            "ok": false,
            "unavailable": true,
            "error": "viewport.screenshot unavailable headless (no renderer); use MCP/desktop or robot.get_joints",
        }),
        "program.list" => tool_program_list(session),
        "program.read" => tool_program_read(session, args),
        "program.write" => tool_program_write(session, args),
        "program.compile" => tool_program_compile(session, args, false, 0),
        "program.run" => tool_program_compile(session, args, true, 5),
        "project.save" => tool_project_save(session, args),
        "project.open" => tool_project_open(session, args),
        "console.read_log" => tool_console_read_log(session, args),
        other => fail(format!("unknown tool '{other}'")),
    };
    session.note(format!("{name}: {}", summarize(&result)));
    result
}

fn summarize(v: &Value) -> String {
    if v.get("ok").and_then(|x| x.as_bool()) == Some(true) {
        "ok".to_string()
    } else {
        v.get("error").and_then(|x| x.as_str()).unwrap_or("error").to_string()
    }
}

fn robot_json(_session: &HeadlessSession, r: &engineer_core::Robot) -> Value {
    json!({
        "name": r.name,
        "links": r.links.iter().map(|l| l.name.clone()).collect::<Vec<_>>(),
        "joints": r.joints.iter().map(|j| json!({
            "name": j.name,
            "type": j.kind.label(),
            "motor": j.is_motor(),
            "limit": j.limit.map(|l| json!({"lower": l.lower, "upper": l.upper, "velocity": l.velocity})),
        })).collect::<Vec<_>>(),
    })
}

fn tool_scene_get_state(s: &HeadlessSession) -> Value {
    if !s.kinematics_enabled {
        return disabled("kinematics");
    }
    ok_object(json!({
        "project": s.project.name,
        "project_path": s.project_path.as_ref().map(|p| p.display().to_string()),
        "robot_count": s.project.robots.len(),
        "robots": s.project.robots.iter().map(|r| robot_json(s, r)).collect::<Vec<_>>(),
    }))
}

fn tool_scene_list_robots(s: &HeadlessSession) -> Value {
    ok_object(json!({
        "robots": s.project.robots.iter().map(|r| json!({
            "name": r.name,
            "links": r.links.len(),
            "joints": r.joints.iter().map(|j| j.name.clone()).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    }))
}

fn tool_scene_import_urdf(s: &mut HeadlessSession, args: &Value) -> Value {
    if !s.kinematics_enabled {
        return disabled("kinematics");
    }
    let path = PathBuf::from(jstr(args, "path"));
    match import_urdf_file(&path) {
        Ok(report) => {
            let mut robot = report.robot;
            if robot.name.is_empty() {
                robot.name = path.file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_else(|| "robot".to_string());
            }
            // Same uniquifier spirit as the desktop (suffix _2, _3…).
            let base = robot.name.clone();
            let mut n = 2;
            while s.project.robots.iter().any(|r| r.name == robot.name) {
                robot.name = format!("{base}_{n}");
                n += 1;
            }
            let name = robot.name.clone();
            s.project.robots.push(robot);
            s.seed_all();
            ok_message(format!("Imported '{}' ({} diagnostics).", name, report.diagnostics.len()))
        }
        Err(e) => fail(format!("import failed: {e}")),
    }
}

fn find_robot<'a>(s: &'a HeadlessSession, name: &str) -> Option<&'a engineer_core::Robot> {
    s.project.robots.iter().find(|r| r.name == name)
}

fn tool_robot_get_joints(s: &HeadlessSession, args: &Value) -> Value {
    let robot_name = jstr(args, "robot");
    let robot = match find_robot(s, &robot_name) {
        Some(r) => r,
        None => return fail(format!("unknown robot '{robot_name}'")),
    };
    let joints: serde_json::Map<String, Value> = robot
        .movable_joints()
        .iter()
        .map(|j| {
            (
                j.name.clone(),
                json!(s.positions.get(&format!("{}/{}", robot.name, j.name)).copied().unwrap_or(0.0)),
            )
        })
        .collect();
    ok_object(json!({ "robot": robot_name, "joints": joints }))
}

fn set_one(s: &mut HeadlessSession, robot_name: &str, joint_name: &str, value: f64) -> Result<f32, Value> {
    let clamped = {
        let robot = find_robot(s, robot_name).ok_or_else(|| fail(format!("unknown robot '{robot_name}'")))?;
        let joint = robot.joint(joint_name).ok_or_else(|| fail(format!("unknown joint '{joint_name}' on robot '{robot_name}'")))?;
        joint.clamped(value as f32)
    };
    s.positions.insert(format!("{robot_name}/{joint_name}"), clamped);
    Ok(clamped)
}

fn tool_robot_set_joint(s: &mut HeadlessSession, args: &Value) -> Value {
    if !s.kinematics_enabled {
        return disabled("kinematics");
    }
    let robot_name = jstr(args, "robot");
    let joint_name = jstr(args, "joint");
    let Some(value) = jnum(args, "value") else {
        return fail("missing numeric 'value'");
    };
    match set_one(s, &robot_name, &joint_name, value) {
        Ok(clamped) => ok_message(format!("Set {robot_name}/{joint_name} to {clamped} (requested {value}).")),
        Err(e) => e,
    }
}

fn tool_robot_set_joints(s: &mut HeadlessSession, args: &Value) -> Value {
    if !s.kinematics_enabled {
        return disabled("kinematics");
    }
    let robot_name = jstr(args, "robot");
    if find_robot(s, &robot_name).is_none() {
        return fail(format!("unknown robot '{robot_name}'"));
    }
    let Some(values) = args.get("values").and_then(|v| v.as_object()) else {
        return fail("missing 'values' object");
    };
    let mut count = 0;
    for (joint_name, value) in values {
        let Some(value) = value.as_f64() else {
            return fail(format!("value for '{joint_name}' is not numeric"));
        };
        if let Err(e) = set_one(s, &robot_name, joint_name, value) {
            return e;
        }
        count += 1;
    }
    ok_message(format!("Set {count} joint(s) on '{robot_name}'."))
}

fn motor_key(robot: &str, joint: &str) -> String {
    format!("{robot}/{joint}")
}

fn tool_motor_get(s: &HeadlessSession, args: &Value) -> Value {
    let robot_name = jstr(args, "robot");
    let joint_name = jstr(args, "joint");
    let Some(joint) = find_robot(s, &robot_name).and_then(|r| r.joint(&joint_name)) else {
        return fail(format!("unknown joint '{joint_name}' on robot '{robot_name}'"));
    };
    if !joint.is_motor() {
        return fail(format!("'{joint_name}' is fixed, not a motor"));
    }
    let key = motor_key(&robot_name, &joint_name);
    ok_object(json!({
        "robot": robot_name,
        "joint": joint_name,
        "mode": s.motor_modes.get(&key).map(|m| m.label()).unwrap_or_else(|| joint.motor_mode.label()),
        "position": s.positions.get(&key).copied().unwrap_or(0.0),
        "velocity": s.motor_velocities.get(&key).copied().unwrap_or(0.0),
        "torque": s.motor_torques.get(&key).copied().unwrap_or(0.0),
        "enabled": s.motor_enabled.get(&key).copied().unwrap_or(true),
    }))
}

fn tool_motor_set_mode(s: &mut HeadlessSession, args: &Value) -> Value {
    let robot_name = jstr(args, "robot");
    let joint_name = jstr(args, "joint");
    let Some(mode) = MotorMode::from_name(&jstr(args, "mode")) else {
        return fail(format!("unknown motor mode '{}'", jstr(args, "mode")));
    };
    let Some(joint) = find_robot(s, &robot_name).and_then(|r| r.joint(&joint_name)) else {
        return fail(format!("unknown joint '{joint_name}' on robot '{robot_name}'"));
    };
    if !joint.is_motor() {
        return fail(format!("'{joint_name}' is fixed, not a motor"));
    }
    s.motor_modes.insert(motor_key(&robot_name, &joint_name), mode);
    ok_message(format!("Set {robot_name}/{joint_name} motor mode to {}.", mode.label()))
}

fn tool_motor_set_velocity(s: &mut HeadlessSession, args: &Value) -> Value {
    let robot_name = jstr(args, "robot");
    let joint_name = jstr(args, "joint");
    let Some(value) = jnum(args, "value") else {
        return fail("missing numeric 'value'");
    };
    if find_robot(s, &robot_name).is_none() {
        return fail(format!("unknown robot '{robot_name}'"));
    }
    s.motor_velocities.insert(motor_key(&robot_name, &joint_name), value as f32);
    ok_message(format!("Velocity command {robot_name}/{joint_name} = {value}."))
}

fn tool_motor_set_torque(s: &mut HeadlessSession, args: &Value) -> Value {
    let robot_name = jstr(args, "robot");
    let joint_name = jstr(args, "joint");
    let Some(value) = jnum(args, "value") else {
        return fail("missing numeric 'value'");
    };
    if find_robot(s, &robot_name).is_none() {
        return fail(format!("unknown robot '{robot_name}'"));
    }
    s.motor_torques.insert(motor_key(&robot_name, &joint_name), value as f32);
    ok_message(format!("Torque command {robot_name}/{joint_name} = {value}."))
}

fn tool_motor_set_enabled(s: &mut HeadlessSession, args: &Value) -> Value {
    let robot_name = jstr(args, "robot");
    let joint_name = jstr(args, "joint");
    let enabled = args.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
    if find_robot(s, &robot_name).is_none() {
        return fail(format!("unknown robot '{robot_name}'"));
    }
    s.motor_enabled.insert(motor_key(&robot_name, &joint_name), enabled);
    ok_message(format!("Motor {robot_name}/{joint_name} {}.", if enabled { "enabled" } else { "disabled" }))
}

fn tool_timeline_add_keyframe(s: &mut HeadlessSession, args: &Value) -> Value {
    let Some(time) = jnum(args, "time") else {
        return fail("missing 'time'");
    };
    s.project.timeline.add(time, s.positions.clone());
    ok_message(format!("Keyframe added at {time:.3}s."))
}

fn tool_timeline_scrub(s: &mut HeadlessSession, args: &Value) -> Value {
    let Some(time) = jnum(args, "time") else {
        return fail("missing 'time'");
    };
    let at = time.clamp(0.0, s.project.timeline.duration().max(0.0));
    for (key, value) in s.project.timeline.sample(at) {
        s.positions.insert(key, value);
    }
    ok_message(format!("Scrubbed to {at:.3}s."))
}

fn tool_ik_solve(s: &mut HeadlessSession, args: &Value) -> Value {
    if !s.kinematics_enabled {
        return disabled("kinematics");
    }
    let robot_name = jstr(args, "robot");
    let link = jstr(args, "link");
    let Some(robot) = find_robot(s, &robot_name).cloned() else {
        return fail(format!("unknown robot '{robot_name}'"));
    };
    let target = match args.get("target").and_then(|v| v.as_array()) {
        Some(t) if t.len() == 3 => glam::Vec3::new(
            t[0].as_f64().unwrap_or(0.0) as f32,
            t[1].as_f64().unwrap_or(0.0) as f32,
            t[2].as_f64().unwrap_or(0.0) as f32,
        ),
        _ => return fail("'target' must be [x, y, z]"),
    };
    let initial: HashMap<String, f32> = robot
        .movable_joints()
        .iter()
        .map(|j| {
            (
                j.name.clone(),
                s.positions.get(&motor_key(&robot_name, &j.name)).copied().unwrap_or(0.0),
            )
        })
        .collect();
    match solve_ik_position(&robot, &initial, &link, target, &IkConfig::default()) {
        Ok(result) => {
            for (joint, value) in &result.values {
                s.positions.insert(motor_key(&robot_name, joint), *value);
            }
            ok_object(json!({
                "converged": result.converged,
                "residual": result.residual,
                "joints_written": result.values.len(),
            }))
        }
        Err(e) => fail(format!("IK failed: {e}")),
    }
}

fn sdk_subdir(language: SourceLanguage) -> &'static str {
    match language {
        SourceLanguage::Cpp => "cpp",
        SourceLanguage::C => "c",
        SourceLanguage::Python => "python",
        SourceLanguage::Rust => "rust",
    }
}

fn tool_program_compile(
    s: &mut HeadlessSession,
    args: &Value,
    run: bool,
    budget_secs: u64,
) -> Value {
    if !s.kinematics_enabled {
        return disabled("kinematics");
    }
    let rel = jstr(args, "path");
    if rel.is_empty() {
        return fail("missing program 'path'");
    }
    let source = s.program_path(&rel);
    if !source.exists() {
        return fail(format!("program file not found: '{rel}'"));
    }
    let language = SourceLanguage::from_path(&source);
    let include_dir = s.sdk_root.join(sdk_subdir(language));
    let out_dir = s.programs_root.join("build");
    let built = build_program(language, &source, &out_dir, &include_dir);
    if !built.success {
        return json!({
            "ok": false,
            "error": "build failed",
            "diagnostics": built.diagnostics,
            "compiler": built.compiler,
        });
    }
    let exe = built.output_path.expect("built output");
    if !run {
        return ok_object(json!({
            "message": format!("Built '{rel}' → {}.", exe.display()),
            "output": exe.display().to_string(),
            "diagnostics": built.diagnostics,
        }));
    }
    let budget = if budget_secs == 0 { Duration::from_secs(5) } else { Duration::from_secs(budget_secs) };
    match run_program_bounded(&exe, s.project.robots.clone(), budget) {
        Ok(outcome) => {
            for (key, value) in &outcome.joint_values {
                s.positions.insert(key.clone(), *value);
            }
            ok_object(json!({
                "message": format!("Ran '{rel}' for {:.1}s (sim {:.2}s, exit {}).", budget.as_secs_f64(), outcome.sim_time, outcome.exit_code),
                "exit_code": outcome.exit_code,
                "timed_out": outcome.timed_out,
                "sim_time": outcome.sim_time,
                "logs": outcome.logs,
                "joints_moved": outcome.joint_values.values().filter(|v| v.abs() > 1e-6).count(),
            }))
        }
        Err(e) => fail(format!("run failed: {e}")),
    }
}

fn tool_program_list(s: &HeadlessSession) -> Value {
    let mut files = Vec::new();
    let mut stack = vec![s.programs_root.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().map(|n| n == "build").unwrap_or(false) {
                    continue;
                }
                stack.push(path);
            } else if matches!(path.extension().and_then(|e| e.to_str()), Some("cpp" | "c" | "py" | "rs")) {
                if let Ok(rel) = path.strip_prefix(&s.programs_root) {
                    files.push(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
    }
    files.sort();
    ok_object(json!({ "files": files }))
}

fn tool_program_read(s: &HeadlessSession, args: &Value) -> Value {
    let rel = jstr(args, "path");
    let path = s.program_path(&rel);
    match std::fs::read_to_string(&path) {
        Ok(content) => ok_object(json!({ "path": rel, "content": content })),
        Err(e) => fail(format!("could not read '{rel}': {e}")),
    }
}

fn tool_program_write(s: &mut HeadlessSession, args: &Value) -> Value {
    let rel = jstr(args, "path");
    if rel.is_empty() {
        return fail("missing program 'path'");
    }
    let content = args.get("content").and_then(|v| v.as_str()).unwrap_or_default();
    let path = s.program_path(&rel);
    if let Some(parent) = path.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            return fail(format!("could not create folder {}: {e}", parent.display()));
        }
    }
    match std::fs::write(&path, content) {
        Ok(()) => ok_message(format!("Wrote '{rel}'.").to_string()),
        Err(e) => fail(format!("could not write '{rel}': {e}")),
    }
}

fn tool_project_save(s: &mut HeadlessSession, args: &Value) -> Value {
    let path = PathBuf::from(jstr(args, "path"));
    match std::fs::write(&path, serde_json::to_string_pretty(&s.project).unwrap_or_default()) {
        Ok(()) => {
            s.project_path = Some(path.clone());
            ok_message(format!("Saved project to {}.", path.display()))
        }
        Err(e) => fail(format!("could not save project: {e}")),
    }
}

fn tool_project_open(s: &mut HeadlessSession, args: &Value) -> Value {
    if !s.kinematics_enabled {
        return disabled("kinematics");
    }
    let path = PathBuf::from(jstr(args, "path"));
    match std::fs::read_to_string(&path) {
        Ok(text) => match serde_json::from_str::<Project>(&text) {
            Ok(project) => {
                let count = project.robots.len();
                *s = HeadlessSession::new(project);
                s.project_path = Some(path.clone());
                ok_message(format!("Opened project {} ({count} robot(s)).", path.display()))
            }
            Err(e) => fail(format!("could not parse project: {e}")),
        },
        Err(e) => fail(format!("could not read {}: {e}", path.display())),
    }
}

fn tool_console_read_log(s: &HeadlessSession, args: &Value) -> Value {
    let count = args.get("lines").and_then(|v| v.as_u64()).unwrap_or(50) as usize;
    let start = s.log.len().saturating_sub(count);
    ok_object(json!({ "lines": s.log[start..].to_vec() }))
}

/// FK end-effector pose for a robot/link at the session's current joint
/// values (used by the CLI `robot inspect` command).
pub fn link_pose(s: &HeadlessSession, robot_name: &str, link: &str) -> Option<(f32, f32, f32)> {
    let robot = find_robot(s, robot_name)?;
    let values: HashMap<String, f32> = robot
        .movable_joints()
        .iter()
        .map(|j| (j.name.clone(), s.positions.get(&motor_key(robot_name, &j.name)).copied().unwrap_or(0.0)))
        .collect();
    let transforms = forward_kinematics(robot, &values).ok()?;
    let m = transforms.get(link)?;
    let t = m.transform_point3(glam::Vec3::ZERO);
    Some((t.x, t.y, t.z))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session_with_sample() -> HeadlessSession {
        let urdf = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/robots/sample_arm.urdf");
        let report = import_urdf_file(&urdf).expect("sample imports");
        let mut project = Project::new_empty("t");
        project.robots.push(report.robot);
        HeadlessSession::new(project)
    }

    #[test]
    fn headless_tools_move_joints_and_gate_disabled() {
        let mut s = session_with_sample();
        let v = execute_headless(&mut s, "robot.set_joint", &json!({
            "robot": "sample_arm", "joint": "shoulder_yaw", "value": 3.0,
        }));
        assert_eq!(v["ok"], true, "{v}");
        assert!((s.positions["sample_arm/shoulder_yaw"] - 2.5).abs() < 1e-6, "clamped to limit");

        s.kinematics_enabled = false;
        let v = execute_headless(&mut s, "robot.set_joint", &json!({
            "robot": "sample_arm", "joint": "shoulder_yaw", "value": 0.0,
        }));
        assert_eq!(v["disabled"], true, "{v}");
        s.kinematics_enabled = true;

        let v = execute_headless(&mut s, "motor.get", &json!({
            "robot": "sample_arm", "joint": "elbow_pitch",
        }));
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(v["mode"], "position", "{v}");

        let v = execute_headless(&mut s, "nope.tool", &json!({}));
        assert_eq!(v["ok"], false, "{v}");
    }

    #[test]
    fn headless_program_run_moves_joints() {
        if engineer_core::find_compiler(SourceLanguage::Python).is_none() {
            return;
        }
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut s = session_with_sample();
        s.programs_root = root.join("examples/programs");
        s.sdk_root = root.join("sdk");
        // program.run on the shipped python demo (built into a temp dir
        // via programs_root/build would pollute examples/…/build; point
        // programs_root at a temp copy instead).
        let dir = std::env::temp_dir().join("engineer-headless-run-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(root.join("examples/programs/demo_arm.py"), dir.join("demo_arm.py")).unwrap();
        s.programs_root = dir.clone();
        let v = execute_headless(&mut s, "program.run", &json!({"path": "demo_arm.py"}));
        assert_eq!(v["ok"], true, "{v}");
        assert!(v["joints_moved"].as_u64().unwrap_or(0) >= 1, "{v}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
