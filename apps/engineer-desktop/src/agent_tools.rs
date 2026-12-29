//! Tool executor for the internal agent (M21): turns a model-requested
//! tool call into real actions on the desktop's `AppState` and the
//! scene's `JointValues`, returning a structured JSON result.
//!
//! Writes use the same data paths as the UI (so the scene refresh picks
//! them up). All results carry `ok`; domain switches produce
//! `disabled: true` (principle 7). Methods needing the desktop's
//! scene/selection/worker resources (URDF import, build/run, project
//! open, screenshot) return a structured "not available headless" with
//! the exact call the desktop UI performs, so the agent can relay it.

use std::path::PathBuf;

use engineer_agent::ToolCall;
use serde_json::{Value, json};

use crate::app::{
    absolutize, do_import_urdf, do_open_project, open_program_tab, refresh_programs,
    resolve_program_path, start_build_for, AppState, BuildJob, RunState,
};
use engineer_scene::JointValues;

/// Execute a tool call. `values` holds the live joint positions; motor
/// mode/velocity/enable are mirrored into them so FK/animation apply
/// them the same way the viewport sliders do.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_tool(
    call: ToolCall,
    app: &mut AppState,
    values: &mut JointValues,
    scene_robots: &mut engineer_scene::SceneRobots,
    selection: &mut engineer_scene::SceneSelection,
    run_state: &mut RunState,
    build_job: &mut BuildJob,
    transcript: &mut Vec<(String, String)>,
) -> Value {
    let ToolCall { name, arguments, .. } = call;
    let args = &arguments;
    let result = match name.as_str() {
        "scene.get_state" => tool_scene_get_state(app),
        "scene.list_robots" => tool_scene_list_robots(app),
        "robot.get_joints" => tool_robot_get_joints(app, values),
        "scene.import_urdf" => tool_scene_import_urdf(app, scene_robots, values, selection, args),
        "motor.get" => tool_motor_get(app, values, args),
        "robot.set_joint" => tool_robot_set_joint(app, values, args),
        "robot.set_joints" => tool_robot_set_joints(app, values, args),
        "motor.set_mode" => tool_motor_set_mode(app, values, args),
        "motor.set_velocity" => tool_motor_set_velocity(app, values, args),
        "motor.set_torque" => tool_motor_set_torque(app, values, args),
        "motor.set_enabled" => tool_motor_set_enabled(app, values, args),
        "timeline.add_keyframe" => tool_timeline_add_keyframe(app, values, args),
        "timeline.play" => tool_timeline_play(app),
        "timeline.pause" => tool_timeline_pause(app),
        "timeline.scrub" => tool_timeline_scrub(app, values, args),
        "ik.solve" => tool_ik_solve(app, values, args),
        "program.list" => tool_program_list(app),
        "program.read" => tool_program_read(app, args),
        "program.write" => tool_program_write(app, args),
        "program.compile" => tool_program_compile(app, build_job, args),
        "program.run" => tool_program_run(app, run_state, build_job, args),
        "project.save" => tool_project_save(app, args),
        "project.open" => tool_project_open(app, scene_robots, values, selection, args),
        "console.read_log" => tool_console_read_log(app, args),
        // Screenshot needs the renderer's viewport image; everything else
        // executes for real (see the note in the result).
        "viewport.screenshot" => unavailable("viewport.screenshot",
            "screenshot is captured by the desktop viewport renderer; ask the user to share one, or use MCP/headless screenshot in M22"),
        _ => json!({ "ok": false, "error": format!("unknown tool '{name}'") }),
    };
    transcript.push((
        "tool".to_string(),
        format!("{name}: {}", result_summary(&result)),
    ));
    result
}

fn result_summary(result: &Value) -> String {
    if result.get("ok").and_then(|v| v.as_bool()) == Some(true) {
        result
            .get("message")
            .or_else(|| result.get("result"))
            .and_then(|v| v.as_str())
            .map(|m| format!("ok: {m}"))
            .unwrap_or_else(|| "ok".to_string())
    } else {
        format!("error: {}", result.get("error").and_then(|v| v.as_str()).unwrap_or("failed"))
    }
}

fn unavailable(name: &str, why: &str) -> Value {
    json!({
        "ok": false,
        "error": format!("{name} unavailable in this integration: {why}"),
        "unavailable": true,
    })
}

fn disabled(domain: &str) -> Value {
    serde_json::json!({
        "ok": false,
        "disabled": true,
        "error": format!("disabled: the '{domain}' domain is turned off in Settings > Physics (turn it on in Settings > Physics)"),
    })
}

fn gate_kinematics(app: &AppState) -> Option<Value> {
    if app.ui_prefs.domain_enabled.kinematics {
        None
    } else {
        Some(disabled("kinematics"))
    }
}

fn jstr(args: &Value, key: &str) -> String {
    args.get(key).and_then(|v| v.as_str()).unwrap_or_default().to_string()
}

fn jnum(args: &Value, key: &str) -> Option<f64> {
    args.get(key).and_then(|v| v.as_f64())
}

fn ok_message(message: impl Into<String>) -> Value {
    json!({ "ok": true, "message": message.into() })
}

fn ok_object(object: Value) -> Value {
    let mut object = object.as_object().cloned().unwrap_or_default();
    object.insert("ok".to_string(), Value::Bool(true));
    Value::Object(object)
}

fn fail(error: impl Into<String>) -> Value {
    json!({ "ok": false, "error": error.into() })
}

fn tool_scene_get_state(app: &AppState) -> Value {
    if let Some(disabled) = gate_kinematics(app) {
        return disabled;
    }
    ok_object(json!({
        "project_path": app.project_path.as_ref().map(|p| p.display().to_string()),
        "program_running": app.program_running,
        "current_program": app.ui_state.program_selected,
        "robot_count": app.project.robots.len(),
        "link_count": app.project.robots.iter().map(|r| r.links.len()).sum::<usize>(),
        "joint_count": app.project.robots.iter().map(|r| r.joints.len()).sum::<usize>(),
        "robots": app.project.robots.iter().map(|r| json!({
            "name": r.name,
            "links": r.links.iter().map(|l| l.name.clone()).collect::<Vec<_>>(),
            "joints": r.joints.iter().map(|j| json!({
                "name": j.name,
                "type": j.kind.label(),
                "motor": j.is_motor(),
                "limit": j.limit.map(|l| json!({"lower": l.lower, "upper": l.upper, "velocity": l.velocity})),
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    }))
}

fn tool_scene_list_robots(app: &AppState) -> Value {
    ok_object(json!({
        "robots": app.project.robots.iter().map(|r| json!({
            "name": r.name,
            "links": r.links.len(),
            "joints": r.joints.iter().map(|j| json!({"name": j.name, "type": j.kind.label(), "motor": j.is_motor()})).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    }))
}

fn tool_robot_get_joints(app: &AppState, values: &JointValues) -> Value {
    // Joint values are keyed "robot/joint"; without a robot argument we
    // return every robot's movable joints from the current values.
    let by_robot: serde_json::Map<String, Value> = app
        .project
        .robots
        .iter()
        .map(|robot| {
            let joints: Vec<Value> = robot
                .movable_joints()
                .iter()
                .map(|joint| {
                    json!({
                        "name": joint.name,
                        "value": values.get(&robot.name, &joint.name),
                    })
                })
                .collect();
            (robot.name.clone(), Value::Array(joints))
        })
        .collect();
    ok_object(json!({ "joints_by_robot": by_robot }))
}

fn tool_robot_set_joint(app: &mut AppState, values: &mut JointValues, args: &Value) -> Value {
    if let Some(disabled) = gate_kinematics(app) {
        return disabled;
    }
    let robot_name = jstr(args, "robot");
    let joint_name = jstr(args, "joint");
    let Some(joint) = app
        .project
        .robots
        .iter()
        .find(|r| r.name == robot_name)
        .and_then(|r| r.joint(&joint_name))
    else {
        return fail(format!("unknown joint '{joint_name}' on robot '{robot_name}'"));
    };
    let Some(value) = jnum(args, "value") else {
        return fail("missing numeric 'value'");
    };
    let clamped = joint.clamped(value as f32);
    values.positions.insert(JointValues::key(&robot_name, &joint_name), clamped);
    app.dirty = true;
    ok_message(format!("Set {robot_name}/{joint_name} to {clamped} (requested {value})."))
}

fn tool_robot_set_joints(app: &mut AppState, values: &mut JointValues, args: &Value) -> Value {
    let robot_name = jstr(args, "robot");
    let Some(robot) = app.project.robots.iter().find(|r| r.name == robot_name) else {
        return fail(format!("unknown robot '{robot_name}'"));
    };
    let Some(values_obj) = args.get("values").and_then(|v| v.as_object()) else {
        return fail("missing 'values' object");
    };
    let mut count = 0;
    for (joint_name, value) in values_obj {
        let Some(value) = value.as_f64() else {
            return fail(format!("value for '{joint_name}' is not numeric"));
        };
        let Some(joint) = robot.joint(joint_name) else {
            return fail(format!("unknown joint '{joint_name}' on robot '{robot_name}'"));
        };
        values.positions.insert(JointValues::key(&robot_name, joint_name), joint.clamped(value as f32));
        count += 1;
    }
    app.dirty = true;
    ok_message(format!("Set {count} joint(s) on '{robot_name}'."))
}

fn tool_motor_set_mode(
    app: &mut AppState,
    values: &mut JointValues,
    args: &Value,
) -> Value {
    if let Some(disabled) = gate_kinematics(app) {
        return disabled;
    }
    let robot_name = jstr(args, "robot");
    let joint_name = jstr(args, "joint");
    let Some(mode) = engineer_core::MotorMode::from_name(&jstr(args, "mode")) else {
        return fail(format!("unknown motor mode '{}'", jstr(args, "mode")));
    };
    let Some(joint) = app
        .project
        .robots
        .iter()
        .find(|r| r.name == robot_name)
        .and_then(|r| r.joint(&joint_name))
    else {
        return fail(format!("unknown joint '{joint_name}' on robot '{robot_name}'"));
    };
    if !joint.is_motor() {
        return fail(format!("'{joint_name}' is fixed, not a motor"));
    }
    values.motor_modes.insert(JointValues::key(&robot_name, &joint_name), mode);
    ok_message(format!("Set {robot_name}/{joint_name} motor mode to {}.", mode.label()))
}

fn tool_motor_set_velocity(
    app: &mut AppState,
    values: &mut JointValues,
    args: &Value,
) -> Value {
    let robot_name = jstr(args, "robot");
    let joint_name = jstr(args, "joint");
    let Some(value) = jnum(args, "value") else {
        return fail("missing numeric 'value'");
    };
    if !app.project.robots.iter().any(|r| r.name == robot_name) {
        return fail(format!("unknown robot '{robot_name}'"));
    }
    values.motor_velocities.insert(JointValues::key(&robot_name, &joint_name), value as f32);
    ok_message(format!("Velocity command {robot_name}/{joint_name} = {value} (integrated by the running simulation)."))
}

fn tool_motor_set_torque(
    app: &mut AppState,
    values: &mut JointValues,
    args: &Value,
) -> Value {
    let robot_name = jstr(args, "robot");
    let joint_name = jstr(args, "joint");
    let Some(value) = jnum(args, "value") else {
        return fail("missing numeric 'value'");
    };
    if !app.project.robots.iter().any(|r| r.name == robot_name) {
        return fail(format!("unknown robot '{robot_name}'"));
    }
    values.motor_torques.insert(JointValues::key(&robot_name, &joint_name), value as f32);
    ok_message(format!("Torque command {robot_name}/{joint_name} = {value} (consumed by a dynamics backend)."))
}

fn tool_motor_set_enabled(
    app: &mut AppState,
    values: &mut JointValues,
    args: &Value,
) -> Value {
    let robot_name = jstr(args, "robot");
    let joint_name = jstr(args, "joint");
    let enabled = args.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
    if !app.project.robots.iter().any(|r| r.name == robot_name) {
        return fail(format!("unknown robot '{robot_name}'"));
    }
    values.motor_enabled.insert(
        JointValues::key(&robot_name, &joint_name),
        enabled,
    );
    ok_message(format!("Motor {robot_name}/{joint_name} {}.", if enabled { "enabled" } else { "disabled" }))
}

fn tool_timeline_add_keyframe(
    app: &mut AppState,
    values: &mut JointValues,
    args: &Value,
) -> Value {
    let Some(time) = jnum(args, "time") else {
        return fail("missing 'time'");
    };
    let snapshot: std::collections::HashMap<String, f32> = values
        .positions
        .iter()
        .filter(|(k, _)| k.contains('/'))
        .map(|(k, v)| (k.clone(), *v))
        .collect();
    app.project.timeline.add(time, snapshot);
    app.dirty = true;
    ok_message(format!("Keyframe added at {time:.3}s."))
}

fn tool_timeline_play(app: &mut AppState) -> Value {
    if app.project.timeline.is_empty() {
        return fail("timeline has no keyframes to play");
    }
    app.timeline_playing = true;
    ok_message("Timeline playing.")
}

fn tool_timeline_pause(app: &mut AppState) -> Value {
    app.timeline_playing = false;
    ok_message("Timeline paused.")
}

fn tool_timeline_scrub(
    app: &mut AppState,
    values: &mut JointValues,
    args: &Value,
) -> Value {
    let Some(time) = jnum(args, "time") else {
        return fail("missing 'time'");
    };
    let at = time.clamp(0.0, app.project.timeline.duration().max(0.0));
    app.timeline_time = at;
    for (key, value) in app.project.timeline.sample(at) {
        values.positions.insert(key, value);
    }
    ok_message(format!("Scrubbed to {at:.3}s."))
}

fn tool_ik_solve(
    app: &mut AppState,
    values: &mut JointValues,
    args: &Value,
) -> Value {
    if let Some(disabled) = gate_kinematics(app) {
        return disabled;
    }
    let robot_name = jstr(args, "robot");
    let link = jstr(args, "link");
    let target = match args.get("target").and_then(|v| v.as_array()) {
        Some(t) if t.len() == 3 => glam::Vec3::new(
            t[0].as_f64().unwrap_or(0.0) as f32,
            t[1].as_f64().unwrap_or(0.0) as f32,
            t[2].as_f64().unwrap_or(0.0) as f32,
        ),
        _ => return fail("'target' must be [x, y, z]"),
    };
    let Some(robot) = app.project.robots.iter().find(|r| r.name == robot_name).cloned() else {
        return fail(format!("unknown robot '{robot_name}'"));
    };
    let initial = values.for_robot(&robot_name);
    match engineer_core::solve_ik_position(&robot, &initial, &link, target, &Default::default()) {
        Ok(result) => {
            for (joint, value) in &result.values {
                values.positions.insert(JointValues::key(&robot_name, joint), *value);
            }
            app.dirty = true;
            ok_object(json!({
                "converged": result.converged,
                "residual": result.residual,
                "joints_written": result.values.len(),
            }))
        }
        Err(e) => fail(format!("IK failed: {e}")),
    }
}

fn tool_program_list(app: &AppState) -> Value {
    ok_object(json!({"files": app.programs_files}))
}

fn tool_program_read(app: &AppState, args: &Value) -> Value {
    let rel = jstr(args, "path");
    let path = resolve_program_path(app, &rel);
    match std::fs::read_to_string(&path) {
        Ok(content) => ok_object(json!({"path": rel, "content": content})),
        Err(e) => fail(format!("could not read '{rel}': {e}")),
    }
}

fn tool_program_write(app: &mut AppState, args: &Value) -> Value {
    let rel = jstr(args, "path");
    let content = args
        .get("content")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let path = resolve_program_path(app, &rel);
    if let Some(parent) = path.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            return fail(format!("could not create folder {}: {e}", parent.display()));
        }
    }
    match std::fs::write(&path, content) {
        Ok(()) => {
            refresh_programs(app);
            open_program_tab(app, &rel);
            ok_message(format!("Wrote '{rel}'."))
        }
        Err(e) => fail(format!("could not write '{rel}': {e}")),
    }
}

fn tool_project_save(app: &mut AppState, args: &Value) -> Value {
    let path = absolutize(&PathBuf::from(jstr(args, "path")));
    match std::fs::write(&path, serde_json::to_string_pretty(&app.project).unwrap_or_default()) {
        Ok(()) => {
            app.project_path = Some(path.clone());
            app.dirty = false;
            ok_message(format!("Saved project to {}.", path.display()))
        }
        Err(e) => fail(format!("could not save project: {e}")),
    }
}

fn tool_console_read_log(app: &AppState, args: &Value) -> Value {
    let count = args.get("lines").and_then(|v| v.as_u64()).unwrap_or(50) as usize;
    let start = app.console_log.len().saturating_sub(count);
    let lines: Vec<String> = app.console_log[start..]
        .iter()
        .map(|line| line.message.clone())
        .collect();
    ok_object(json!({"lines": lines}))
}

fn tool_scene_import_urdf(
    app: &mut AppState,
    scene_robots: &mut engineer_scene::SceneRobots,
    values: &mut JointValues,
    selection: &mut engineer_scene::SceneSelection,
    args: &Value,
) -> Value {
    if let Some(disabled) = gate_kinematics(app) {
        return disabled;
    }
    let path = absolutize(&PathBuf::from(jstr(args, "path")));
    if !path.exists() {
        return fail(format!("URDF file not found: {}", path.display()));
    }
    match do_import_urdf(app, scene_robots, values, selection, &path) {
        true => {
            let robot = app.project.robots.last().map(|r| r.name.clone()).unwrap_or_default();
            ok_message(format!("Imported URDF {} as robot '{robot}'.", path.display()))
        }
        false => fail(format!(
            "Import failed for {} (see console for diagnostics).",
            path.display()
        )),
    }
}

fn tool_motor_get(app: &AppState, values: &JointValues, args: &Value) -> Value {
    let robot_name = jstr(args, "robot");
    let joint_name = jstr(args, "joint");
    let Some(joint) = app
        .project
        .robots
        .iter()
        .find(|r| r.name == robot_name)
        .and_then(|r| r.joint(&joint_name))
    else {
        return fail(format!("unknown joint '{joint_name}' on robot '{robot_name}'"));
    };
    if !joint.is_motor() {
        return fail(format!("'{joint_name}' is fixed, not a motor"));
    }
    let key = JointValues::key(&robot_name, &joint_name);
    ok_object(json!({
        "robot": robot_name,
        "joint": joint_name,
        "mode": values
            .motor_modes
            .get(&key)
            .map(|m| m.label())
            .unwrap_or_else(|| joint.motor_mode.label()),
        "position": values.get(&robot_name, &joint_name),
        "velocity": values.motor_velocities.get(&key).copied().unwrap_or(0.0),
        "torque": values.motor_torques.get(&key).copied().unwrap_or(0.0),
        "enabled": values.motor_enabled.get(&key).copied().unwrap_or(true),
        "limit": joint.limit.map(|l| json!({"lower": l.lower, "upper": l.upper, "velocity": l.velocity})),
    }))
}

fn tool_program_compile(app: &mut AppState, build_job: &mut BuildJob, args: &Value) -> Value {
    if let Some(disabled) = gate_kinematics(app) {
        return disabled;
    }
    let rel = jstr(args, "path");
    if rel.is_empty() {
        return fail("missing program 'path'");
    }
    let path = resolve_program_path(app, &rel);
    if !path.exists() {
        return fail(format!("program file not found: '{rel}'"));
    }
    open_program_tab(app, &rel);
    start_build_for(app, build_job, &rel, false);
    ok_message(format!("Compiling '{rel}' in the background (see Programs panel / console)."))
}

fn tool_program_run(
    app: &mut AppState,
    _run_state: &mut RunState,
    build_job: &mut BuildJob,
    args: &Value,
) -> Value {
    if let Some(disabled) = gate_kinematics(app) {
        return disabled;
    }
    let rel = jstr(args, "path");
    if rel.is_empty() {
        return fail("missing program 'path'");
    }
    if app.program_running {
        return fail("a program is already running (Stop it in the Programs panel first)");
    }
    let path = resolve_program_path(app, &rel);
    if !path.exists() {
        return fail(format!("program file not found: '{rel}'"));
    }
    open_program_tab(app, &rel);
    start_build_for(app, build_job, &rel, true);
    ok_message(format!("Building and running '{rel}' (Stop in the Programs panel to end it)."))
}

fn tool_project_open(
    app: &mut AppState,
    scene_robots: &mut engineer_scene::SceneRobots,
    values: &mut JointValues,
    selection: &mut engineer_scene::SceneSelection,
    args: &Value,
) -> Value {
    if let Some(disabled) = gate_kinematics(app) {
        return disabled;
    }
    let path = absolutize(&PathBuf::from(jstr(args, "path")));
    if !path.exists() {
        return fail(format!("project file not found: {}", path.display()));
    }
    match do_open_project(app, scene_robots, values, selection, &path) {
        true => ok_message(format!("Opened project {}.", path.display())),
        false => fail(format!(
            "Open failed for {} (see console for diagnostics).",
            path.display()
        )),
    }
}
