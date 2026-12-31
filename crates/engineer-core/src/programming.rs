//! Robot programming: compiler discovery/build + the simulation runtime
//! protocol spoken with compiled C/C++ programs.
//!
//! Programs run as isolated child processes (never in-process) and talk
//! JSON-lines over the child's stdin/stdout. [`Runtime`] is the host
//! side: pure request/response handling over the robot model, so it is
//! testable headless and reusable by the desktop, CLI, and agent.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::motor::MotorState;
use crate::robot::{Joint, MotorMode, Robot};

/// A robot programming language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceLanguage {
    Cpp,
    C,
    Python,
    Rust,
}

impl SourceLanguage {
    pub fn label(self) -> &'static str {
        match self {
            SourceLanguage::Cpp => "C++",
            SourceLanguage::C => "C",
            SourceLanguage::Python => "Python",
            SourceLanguage::Rust => "Rust",
        }
    }

    /// Parse a language name/extension ("cpp", "c++", "c", "py", "python",
    /// "rs", "rust"). Unknown names map to C++ so callers that already
    /// validated the CLI flag stay total.
    pub fn from_name(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "c" | "h" => SourceLanguage::C,
            "py" | "python" | "python3" => SourceLanguage::Python,
            "rs" | "rust" => SourceLanguage::Rust,
            _ => SourceLanguage::Cpp,
        }
    }

    /// Detect the language from a file extension.
    pub fn from_path(path: &Path) -> Self {
        match path.extension().and_then(|e| e.to_str()) {
            Some("c") => SourceLanguage::C,
            Some("py") => SourceLanguage::Python,
            Some("rs") => SourceLanguage::Rust,
            _ => SourceLanguage::Cpp,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            SourceLanguage::Cpp => "cpp",
            SourceLanguage::C => "c",
            SourceLanguage::Python => "py",
            SourceLanguage::Rust => "rs",
        }
    }

    pub fn std_flag(self) -> &'static str {
        match self {
            SourceLanguage::Cpp => "-std=c++17",
            SourceLanguage::C => "-std=c11",
            // Python/Rust builds do not use a -std flag (see build helpers).
            SourceLanguage::Python => "",
            SourceLanguage::Rust => "--edition=2021",
        }
    }

    fn env_var(self) -> &'static str {
        match self {
            SourceLanguage::Cpp => "ENGINEER_CPP_COMPILER",
            SourceLanguage::C => "ENGINEER_C_COMPILER",
            SourceLanguage::Python => "ENGINEER_PYTHON",
            SourceLanguage::Rust => "ENGINEER_RUSTC",
        }
    }

    fn candidates(self) -> &'static [&'static str] {
        match self {
            SourceLanguage::Cpp => &["clang++", "g++", "c++"],
            SourceLanguage::C => &["clang", "gcc", "cc"],
            SourceLanguage::Python => &["python3", "python"],
            SourceLanguage::Rust => &["rustc"],
        }
    }
}

/// Find an executable by name on PATH (no external `which` dependency).
pub fn find_on_path(program: &str) -> Option<PathBuf> {
    if program.contains('/') {
        let p = PathBuf::from(program);
        return p.exists().then_some(p);
    }
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(program);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Locate a compiler for `language` (env override first, then PATH).
pub fn find_compiler(language: SourceLanguage) -> Option<PathBuf> {
    if let Ok(override_path) = std::env::var(language.env_var()) {
        if !override_path.is_empty() {
            if let Some(found) = find_on_path(&override_path) {
                return Some(found);
            }
        }
    }
    language.candidates().iter().find_map(|c| find_on_path(c))
}

#[derive(Clone, Debug)]
pub struct BuildOutcome {
    pub success: bool,
    pub output_path: Option<PathBuf>,
    /// Compiler stdout+stderr (diagnostics), trimmed.
    pub diagnostics: String,
    pub compiler: String,
}

/// Compile `source` into `output_dir`, with `include_dir` on the include path.
pub fn build_program(
    language: SourceLanguage,
    source: &Path,
    output_dir: &Path,
    include_dir: &Path,
) -> BuildOutcome {
    let Some(compiler) = find_compiler(language) else {
        return BuildOutcome {
            success: false,
            output_path: None,
            diagnostics: format!(
                "No {} compiler found (tried {}). Install clang or gcc, or set {}.",
                language.label(),
                language.candidates().join(", "),
                language.env_var()
            ),
            compiler: String::new(),
        };
    };
    let compiler_name = compiler.to_string_lossy().into_owned();

    if let Err(e) = std::fs::create_dir_all(output_dir) {
        return BuildOutcome {
            success: false,
            output_path: None,
            diagnostics: format!("Could not create build directory {}: {e}", output_dir.display()),
            compiler: compiler_name,
        };
    }
    let stem = source
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "program".to_string());
    let exe_name = if cfg!(windows) { format!("{stem}.exe") } else { stem };
    let output_path = output_dir.join(exe_name);

    // Python and Rust have no single-command build like C/C++.
    match language {
        SourceLanguage::Python => {
            return build_python(&compiler, source, output_dir, include_dir, &output_path);
        }
        SourceLanguage::Rust => {
            return build_rust(&compiler, source, output_dir, include_dir, &output_path);
        }
        SourceLanguage::Cpp | SourceLanguage::C => {}
    }

    let mut command = Command::new(&compiler);
    command
        .arg(language.std_flag())
        .arg("-O2")
        .arg(format!("-I{}", include_dir.display()))
        .arg(source)
        .arg("-o")
        .arg(&output_path);
    // Math library for sin/cos in animation loops (glibc libm; not on
    // Windows MSVC-style toolchains).
    if !cfg!(windows) {
        command.arg("-lm");
    }
    let output = command.output();

    match output {
        Ok(out) => {
            let mut diagnostics = String::from_utf8_lossy(&out.stdout).into_owned();
            diagnostics.push_str(&String::from_utf8_lossy(&out.stderr));
            let success = out.status.success() && output_path.exists();
            BuildOutcome {
                success,
                output_path: success.then_some(output_path),
                diagnostics: diagnostics.trim().to_string(),
                compiler: compiler_name,
            }
        }
        Err(e) => BuildOutcome {
            success: false,
            output_path: None,
            diagnostics: format!("Failed to run compiler: {e}"),
            compiler: compiler_name,
        },
    }
}

/// Result of a bounded headless program run (CLI/MCP path).
#[derive(Clone, Debug)]
pub struct RunOutcome {
    pub exit_code: i32,
    /// True when the child was killed at the wall-clock bound.
    pub timed_out: bool,
    /// Final joint positions, keyed `"{robot}/{joint}"`.
    pub joint_values: HashMap<String, f32>,
    /// Program log lines (`log` command), in order.
    pub logs: Vec<String>,
    /// Simulated seconds advanced by the host runtime.
    pub sim_time: f64,
}

/// Run a compiled program headlessly against `robots` for at most
/// `budget` wall-clock seconds (killed on expiry), stepping the host
/// runtime at `dt` per answered request plus on a coarse timer loop.
/// This is the synchronous counterpart of the desktop's live runner:
/// same protocol, same `Runtime`, no renderer.
pub fn run_program_bounded(
    exe: &Path,
    robots: Vec<Robot>,
    budget: Duration,
) -> Result<RunOutcome, String> {
    let mut child = Command::new(exe)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| format!("could not start {}: {e}", exe.display()))?;
    let mut stdin = child.stdin.take().ok_or("child stdin unavailable")?;
    let stdout = child.stdout.take().ok_or("child stdout unavailable")?;
    let mut reader = BufReader::new(stdout);

    let mut runtime = Runtime::new(robots);
    let deadline = Instant::now() + budget;
    let mut timed_out = false;
    let mut line = String::new();

    loop {
        if Instant::now() >= deadline {
            timed_out = true;
            let _ = child.kill();
            break;
        }
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break, // EOF: child exited
            Ok(_) => {}
            Err(e) => return Err(format!("reading program output: {e}")),
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let response = runtime.handle_line(trimmed);
        runtime.step(1.0 / 60.0);
        if writeln!(stdin, "{response}").is_err() || stdin.flush().is_err() {
            let _ = child.kill();
            break;
        }
        // Poll for exit between lines so a silent looping program still
        // hits the deadline instead of blocking forever on read_line.
        if matches!(child.try_wait(), Ok(Some(_))) {
            break;
        }
    }

    let exit_code = match child.wait() {
        Ok(status) => status.code().unwrap_or(-1),
        Err(_) => -1,
    };
    let logs = runtime.take_logs();
    Ok(RunOutcome {
        exit_code,
        timed_out,
        joint_values: runtime.joint_values(),
        logs,
        sim_time: runtime.time(),
    })
}

fn capture_output(command: &mut Command) -> (bool, String) {
    match command.output() {
        Ok(out) => {
            let mut diagnostics = String::from_utf8_lossy(&out.stdout).into_owned();
            diagnostics.push_str(&String::from_utf8_lossy(&out.stderr));
            (out.status.success(), diagnostics.trim().to_string())
        }
        Err(e) => (false, format!("Failed to run compiler: {e}")),
    }
}

/// Python "build": syntax-check with py_compile, copy the SDK module
/// next to the program (so `from engineer import Simulation` works from
/// the script's own directory), and write an executable copy with a
/// shebang. On Windows the output is a `.py` file (no shebang exec).
fn build_python(
    interpreter: &Path,
    source: &Path,
    output_dir: &Path,
    include_dir: &Path,
    output_path: &Path,
) -> BuildOutcome {
    let compiler_name = interpreter.to_string_lossy().into_owned();
    let fail = |diagnostics: String| BuildOutcome {
        success: false,
        output_path: None,
        diagnostics,
        compiler: compiler_name.clone(),
    };

    let pyc = output_dir.join(".engineer-checked.pyc");
    let (checked, diagnostics) = capture_output(
        Command::new(interpreter)
            .arg("-c")
            .arg("import py_compile,sys; py_compile.compile(sys.argv[1], cfile=sys.argv[2], doraise=True)")
            .arg(source)
            .arg(&pyc),
    );
    if !checked {
        return fail(diagnostics);
    }
    let _ = std::fs::remove_file(&pyc);

    let sdk_module = include_dir.join("engineer.py");
    if sdk_module.exists() {
        let _ = std::fs::copy(&sdk_module, output_dir.join("engineer.py"));
    }

    let content = match std::fs::read_to_string(source) {
        Ok(c) => c,
        Err(e) => return fail(format!("Could not read program: {e}")),
    };
    let script = if content.starts_with("#!") {
        content
    } else {
        format!("#!/usr/bin/env python3\n{content}")
    };
    let out_path = if cfg!(windows) {
        output_path.with_extension("py")
    } else {
        output_path.to_path_buf()
    };
    if let Err(e) = std::fs::write(&out_path, script) {
        return fail(format!("Could not write program: {e}"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&out_path, std::fs::Permissions::from_mode(0o755));
    }
    BuildOutcome {
        success: true,
        output_path: Some(out_path),
        diagnostics,
        compiler: compiler_name,
    }
}

/// Rust build: compile `sdk/rust/engineer.rs` to an rlib, then link the
/// program against it with `--extern engineer=...`. Single-file programs,
/// no Cargo needed.
fn build_rust(
    rustc: &Path,
    source: &Path,
    output_dir: &Path,
    include_dir: &Path,
    output_path: &Path,
) -> BuildOutcome {
    let compiler_name = rustc.to_string_lossy().into_owned();
    let fail = |diagnostics: String| BuildOutcome {
        success: false,
        output_path: None,
        diagnostics,
        compiler: compiler_name.clone(),
    };

    let sdk_lib = include_dir.join("engineer.rs");
    if !sdk_lib.exists() {
        return fail(format!(
            "Rust SDK module not found at {} (expected sdk/rust/engineer.rs).",
            sdk_lib.display()
        ));
    }
    let rlib = output_dir.join("libengineer.rlib");
    let (sdk_ok, diagnostics) = capture_output(
        Command::new(rustc)
            .arg("--edition=2021")
            .arg("--crate-type")
            .arg("rlib")
            .arg(&sdk_lib)
            .arg("-o")
            .arg(&rlib),
    );
    if !sdk_ok {
        return fail(diagnostics);
    }

    let (ok, diagnostics) = capture_output(
        Command::new(rustc)
            .arg("--edition=2021")
            .arg("-O")
            .arg("--extern")
            .arg(format!("engineer={}", rlib.display()))
            .arg("-L")
            .arg(output_dir)
            .arg(source)
            .arg("-o")
            .arg(output_path),
    );
    BuildOutcome {
        success: ok && output_path.exists(),
        output_path: (ok && output_path.exists()).then(|| output_path.to_path_buf()),
        diagnostics,
        compiler: compiler_name,
    }
}

/// Host side of the programming protocol: owns robot motor states and
/// answers JSON-lines requests from compiled programs.
#[derive(Clone, Debug)]
pub struct Runtime {
    robots: Vec<Robot>,
    /// Keyed `"{robot}/{joint}"`.
    motors: HashMap<String, MotorState>,
    time: f64,
    logs: Vec<String>,
}

impl Runtime {
    pub fn new(robots: Vec<Robot>) -> Self {
        let mut motors = HashMap::new();
        for robot in &robots {
            for joint in robot.movable_joints() {
                motors.insert(
                    format!("{}/{}", robot.name, joint.name),
                    MotorState::new(joint),
                );
            }
        }
        Self { robots, motors, time: 0.0, logs: Vec::new() }
    }

    pub fn time(&self) -> f64 {
        self.time
    }

    /// Joint positions keyed `"{robot}/{joint}"` (for FK/host sync).
    pub fn joint_values(&self) -> HashMap<String, f32> {
        self.motors.iter().map(|(k, m)| (k.clone(), m.position)).collect()
    }

    /// Drain log messages sent by programs via the `log` command.
    pub fn take_logs(&mut self) -> Vec<String> {
        std::mem::take(&mut self.logs)
    }

    /// Advance velocity-mode motors and the runtime clock.
    pub fn step(&mut self, dt: f32) {
        self.time += dt as f64;
        let robots = self.robots.clone();
        for robot in &robots {
            for joint in robot.movable_joints() {
                let key = format!("{}/{}", robot.name, joint.name);
                if let Some(state) = self.motors.get_mut(&key) {
                    state.step(joint, dt);
                }
            }
        }
    }

    /// Handle one JSON-lines request; always returns a JSON response line.
    pub fn handle_line(&mut self, line: &str) -> String {
        let request: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => {
                return json!({ "ok": false, "error": format!("invalid request: {e}") })
                    .to_string();
            }
        };
        let cmd = request.get("cmd").and_then(|v| v.as_str()).unwrap_or("");
        let response = match cmd {
            "set_joint" => self.cmd_set_joint(&request, false),
            "get_joint" => self.cmd_get_joint(&request),
            "set_motor_mode" => self.cmd_set_motor_mode(&request),
            "set_velocity" => self.cmd_set_velocity(&request),
            "set_torque" => self.cmd_set_torque(&request),
            "set_motor_enabled" => self.cmd_set_motor_enabled(&request),
            "get_motor" => self.cmd_get_motor(&request),
            "list_joints" => self.cmd_list_joints(&request),
            "get_time" => json!({ "ok": true, "time": self.time }),
            "log" => {
                let message = request
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                self.logs.push(message);
                json!({ "ok": true })
            }
            _ => json!({ "ok": false, "error": format!("unknown command '{cmd}'") }),
        };
        response.to_string()
    }

    fn key(request: &Value) -> Option<String> {
        let robot = request.get("robot")?.as_str()?;
        let joint = request.get("joint")?.as_str()?;
        Some(format!("{robot}/{joint}"))
    }

    fn find_joint<'a>(&'a self, key: &str) -> Option<&'a Joint> {
        let (robot_name, joint_name) = key.split_once('/')?;
        self.robots
            .iter()
            .find(|r| r.name == robot_name)?
            .joint(joint_name)
    }

    fn motor_error(&self, key: &str) -> Option<Value> {
        if self.find_joint(key).is_none() {
            let (robot, joint) = key.split_once('/').unwrap_or((key, ""));
            return Some(json!({ "ok": false, "error": format!("unknown joint '{joint}' on robot '{robot}'") }));
        }
        if !self.motors.contains_key(key) {
            return Some(json!({ "ok": false, "error": format!("joint '{key}' is not a motor (fixed joints cannot be driven)") }));
        }
        None
    }

    fn cmd_set_joint(&mut self, request: &Value, _unused: bool) -> Value {
        let Some(key) = Self::key(request) else {
            return json!({ "ok": false, "error": "missing robot/joint" });
        };
        if let Some(err) = self.motor_error(&key) {
            return err;
        }
        let Some(value) = request.get("value").and_then(|v| v.as_f64()) else {
            return json!({ "ok": false, "error": "missing numeric value" });
        };
        let joint = self.find_joint(&key).expect("checked").clone();
        let state = self.motors.get_mut(&key).expect("checked");
        if !state.enabled {
            return json!({ "ok": false, "error": format!("motor '{key}' is disabled") });
        }
        if state.mode != MotorMode::Position {
            return json!({
                "ok": false,
                "error": format!("motor '{key}' is in {} mode; use its command or switch to position mode", state.mode.label())
            });
        }
        let clamped = state.set_position(&joint, value as f32);
        json!({ "ok": true, "value": clamped })
    }

    fn cmd_get_joint(&self, request: &Value) -> Value {
        let Some(key) = Self::key(request) else {
            return json!({ "ok": false, "error": "missing robot/joint" });
        };
        if let Some(err) = self.motor_error(&key) {
            return err;
        }
        let position = self.motors[&key].position;
        json!({ "ok": true, "value": position })
    }

    fn cmd_set_motor_mode(&mut self, request: &Value) -> Value {
        let Some(key) = Self::key(request) else {
            return json!({ "ok": false, "error": "missing robot/joint" });
        };
        if let Some(err) = self.motor_error(&key) {
            return err;
        }
        let Some(mode_name) = request.get("mode").and_then(|v| v.as_str()) else {
            return json!({ "ok": false, "error": "missing mode" });
        };
        let Some(mode) = MotorMode::from_name(mode_name) else {
            return json!({ "ok": false, "error": format!("unknown motor mode '{mode_name}'") });
        };
        self.motors.get_mut(&key).expect("checked").mode = mode;
        json!({ "ok": true, "mode": mode.label() })
    }

    fn cmd_set_velocity(&mut self, request: &Value) -> Value {
        self.cmd_set_motor_value(request, "velocity")
    }

    fn cmd_set_torque(&mut self, request: &Value) -> Value {
        self.cmd_set_motor_value(request, "torque")
    }

    fn cmd_set_motor_value(&mut self, request: &Value, field: &str) -> Value {
        let Some(key) = Self::key(request) else {
            return json!({ "ok": false, "error": "missing robot/joint" });
        };
        if let Some(err) = self.motor_error(&key) {
            return err;
        }
        let Some(value) = request.get("value").and_then(|v| v.as_f64()) else {
            return json!({ "ok": false, "error": "missing numeric value" });
        };
        let state = self.motors.get_mut(&key).expect("checked");
        if field == "velocity" {
            state.velocity = value as f32;
            json!({ "ok": true, "velocity": state.velocity })
        } else {
            state.torque = value as f32;
            json!({ "ok": true, "torque": state.torque })
        }
    }

    fn cmd_set_motor_enabled(&mut self, request: &Value) -> Value {
        let Some(key) = Self::key(request) else {
            return json!({ "ok": false, "error": "missing robot/joint" });
        };
        if let Some(err) = self.motor_error(&key) {
            return err;
        }
        let enabled = request.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
        self.motors.get_mut(&key).expect("checked").enabled = enabled;
        json!({ "ok": true, "enabled": enabled })
    }

    fn cmd_get_motor(&self, request: &Value) -> Value {
        let Some(key) = Self::key(request) else {
            return json!({ "ok": false, "error": "missing robot/joint" });
        };
        if let Some(err) = self.motor_error(&key) {
            return err;
        }
        let state = &self.motors[&key];
        json!({
            "ok": true,
            "mode": state.mode.label(),
            "position": state.position,
            "velocity": state.velocity,
            "torque": state.torque,
            "enabled": state.enabled,
        })
    }

    fn cmd_list_joints(&self, request: &Value) -> Value {
        let Some(robot_name) = request.get("robot").and_then(|v| v.as_str()) else {
            return json!({ "ok": false, "error": "missing robot" });
        };
        let Some(robot) = self.robots.iter().find(|r| r.name == robot_name) else {
            return json!({ "ok": false, "error": format!("unknown robot '{robot_name}'") });
        };
        let joints: Vec<Value> = robot
            .joints
            .iter()
            .map(|joint| {
                let key = format!("{}/{}", robot.name, joint.name);
                match self.motors.get(&key) {
                    Some(state) => json!({
                        "name": joint.name,
                        "kind": joint.kind.label(),
                        "motor": true,
                        "mode": state.mode.label(),
                        "position": state.position,
                        "enabled": state.enabled,
                    }),
                    None => json!({
                        "name": joint.name,
                        "kind": joint.kind.label(),
                        "motor": false,
                    }),
                }
            })
            .collect();
        json!({ "ok": true, "joints": joints })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::robot::{Geom, Joint, JointKind, JointLimit, Link, Origin, Visual};

    fn robot() -> Robot {
        let link = |name: &str| Link {
            name: name.to_string(),
            visuals: vec![Visual::new(Geom::Sphere { radius: 0.05 })],
            collision: None,
            inertial: None,
        };
        Robot {
            name: "arm".into(),
            links: vec![link("base"), link("tip")],
            joints: vec![
                Joint {
                    name: "shoulder".into(),
                    kind: JointKind::Revolute,
                    parent: "base".into(),
                    child: "tip".into(),
                    origin: Origin::default(),
                    axis: [0.0, 0.0, 1.0],
                    limit: Some(JointLimit { lower: -1.0, upper: 1.0, effort: 10.0, velocity: 2.0 }),
                    damping: 0.0,
                    friction: 0.0,
                    motor_mode: MotorMode::Position,
                },
                Joint {
                    name: "mount".into(),
                    kind: JointKind::Fixed,
                    parent: "tip".into(),
                    child: "base".into(),
                    origin: Origin::default(),
                    axis: [1.0, 0.0, 0.0],
                    limit: None,
                    damping: 0.0,
                    friction: 0.0,
                    motor_mode: MotorMode::Position,
                },
            ],
        }
    }

    fn call(runtime: &mut Runtime, request: Value) -> Value {
        serde_json::from_str(&runtime.handle_line(&request.to_string())).unwrap()
    }

    #[test]
    fn set_and_get_joint_round_trip_with_clamping() {
        let mut runtime = Runtime::new(vec![robot()]);
        let r = call(&mut runtime, json!({"cmd":"set_joint","robot":"arm","joint":"shoulder","value":5.0}));
        assert_eq!(r["ok"], true);
        assert_eq!(r["value"], 1.0, "clamped to limit");
        let r = call(&mut runtime, json!({"cmd":"get_joint","robot":"arm","joint":"shoulder"}));
        assert_eq!(r["value"], 1.0);
    }

    #[test]
    fn fixed_joints_are_not_motors() {
        let mut runtime = Runtime::new(vec![robot()]);
        let r = call(&mut runtime, json!({"cmd":"set_joint","robot":"arm","joint":"mount","value":1.0}));
        assert_eq!(r["ok"], false);
        assert!(r["error"].as_str().unwrap().contains("not a motor"));
    }

    #[test]
    fn velocity_mode_integrates_on_step() {
        let mut runtime = Runtime::new(vec![robot()]);
        assert_eq!(call(&mut runtime, json!({"cmd":"set_motor_mode","robot":"arm","joint":"shoulder","mode":"velocity"}))["ok"], true);
        // set_joint is rejected in velocity mode
        let r = call(&mut runtime, json!({"cmd":"set_joint","robot":"arm","joint":"shoulder","value":0.5}));
        assert_eq!(r["ok"], false);
        assert_eq!(call(&mut runtime, json!({"cmd":"set_velocity","robot":"arm","joint":"shoulder","value":0.5}))["ok"], true);
        runtime.step(1.0);
        let r = call(&mut runtime, json!({"cmd":"get_motor","robot":"arm","joint":"shoulder"}));
        assert_eq!(r["mode"], "velocity");
        assert_eq!(r["position"], 0.5);
    }

    #[test]
    fn disabled_motor_rejects_commands() {
        let mut runtime = Runtime::new(vec![robot()]);
        call(&mut runtime, json!({"cmd":"set_motor_enabled","robot":"arm","joint":"shoulder","enabled":false}));
        let r = call(&mut runtime, json!({"cmd":"set_joint","robot":"arm","joint":"shoulder","value":0.5}));
        assert_eq!(r["ok"], false);
        assert!(r["error"].as_str().unwrap().contains("disabled"));
    }

    #[test]
    fn list_joints_marks_motors() {
        let mut runtime = Runtime::new(vec![robot()]);
        let r = call(&mut runtime, json!({"cmd":"list_joints","robot":"arm"}));
        let joints = r["joints"].as_array().unwrap();
        assert_eq!(joints.len(), 2);
        assert_eq!(joints[0]["motor"], true);
        assert_eq!(joints[1]["motor"], false);
    }

    #[test]
    fn log_and_unknown_and_malformed() {
        let mut runtime = Runtime::new(vec![robot()]);
        assert_eq!(call(&mut runtime, json!({"cmd":"log","message":"hello"}))["ok"], true);
        assert_eq!(runtime.take_logs(), vec!["hello".to_string()]);
        let r = call(&mut runtime, json!({"cmd":"nope"}));
        assert_eq!(r["ok"], false);
        let bad = runtime.handle_line("{ not json");
        let parsed: Value = serde_json::from_str(&bad).unwrap();
        assert_eq!(parsed["ok"], false);
    }

    #[test]
    fn compiler_detection_matches_path() {
        if find_on_path("clang++").is_some() || find_on_path("g++").is_some() {
            assert!(find_compiler(SourceLanguage::Cpp).is_some());
        }
    }

    /// Build and run a looping demo program against the host runtime for
    /// a bounded number of protocol lines, then kill it (like Stop).
    /// Returns (joint values, log lines).
    fn run_looping_demo(
        language: SourceLanguage,
        source_rel: &str,
        include_rel: &str,
    ) -> (std::collections::HashMap<String, f32>, Vec<String>) {
        use std::io::{BufRead, BufReader, Write};
        use std::process::{Command, Stdio};

        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let include_dir = root.join(include_rel);
        let source = root.join(source_rel);
        let out_dir =
            std::env::temp_dir().join(format!("engineer-sdk-test-{}", language.extension()));

        let built = build_program(language, &source, &out_dir, &include_dir);
        assert!(built.success, "build diagnostics: {}", built.diagnostics);
        let exe = built.output_path.expect("built binary");

        let urdf = root.join("examples/robots/sample_arm.urdf");
        let report = crate::urdf::import_file(&urdf).expect("sample arm imports");
        let mut runtime = Runtime::new(vec![report.robot]);

        let mut child = Command::new(&exe)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("spawn demo program");
        let mut stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());

        let mut lines_seen = 0usize;
        for line in stdout.lines() {
            let line = line.expect("child stdout line");
            let response = runtime.handle_line(&line);
            runtime.step(0.05);
            lines_seen += 1;
            if lines_seen >= 80 {
                let _ = child.kill();
                break;
            }
            if writeln!(stdin, "{response}").is_err() || stdin.flush().is_err() {
                let _ = child.kill();
                break;
            }
        }
        let _ = child.wait().expect("wait for demo");

        let values = runtime.joint_values();
        let logs = runtime.take_logs();
        let _ = std::fs::remove_dir_all(&out_dir);
        (values, logs)
    }

    fn assert_demo_animates(values: &std::collections::HashMap<String, f32>, logs: &[String]) {
        let moved = values.values().filter(|v| v.abs() > 0.05).count();
        assert!(moved >= 2, "demo loop should move joints, got {values:?}");
        assert!(logs.iter().any(|l| l.contains("found")), "{logs:?}");
    }

    #[test]
    fn sdk_example_compiles_and_runs_against_the_runtime() {
        if find_compiler(SourceLanguage::Cpp).is_none() {
            return;
        }
        let (values, logs) =
            run_looping_demo(SourceLanguage::Cpp, "examples/programs/demo_arm.cpp", "sdk/cpp");
        assert_demo_animates(&values, &logs);
    }

    #[test]
    fn c_sdk_example_compiles_and_runs_against_the_runtime() {
        if find_compiler(SourceLanguage::C).is_none() {
            return;
        }
        let (values, logs) =
            run_looping_demo(SourceLanguage::C, "examples/programs/demo_arm.c", "sdk/c");
        assert_demo_animates(&values, &logs);
    }

    #[test]
    fn python_sdk_example_builds_and_runs_against_the_runtime() {
        if find_compiler(SourceLanguage::Python).is_none() {
            return;
        }
        let (values, logs) =
            run_looping_demo(SourceLanguage::Python, "examples/programs/demo_arm.py", "sdk/python");
        assert_demo_animates(&values, &logs);
    }

    #[test]
    fn rust_sdk_example_compiles_and_runs_against_the_runtime() {
        if find_compiler(SourceLanguage::Rust).is_none() {
            return;
        }
        let (values, logs) =
            run_looping_demo(SourceLanguage::Rust, "examples/programs/demo_arm.rs", "sdk/rust");
        assert_demo_animates(&values, &logs);
    }

    #[test]
    fn builds_a_hello_program_and_reports_errors() {
        if find_compiler(SourceLanguage::Cpp).is_none() {
            return; // no compiler on this machine; detection path covered above
        }
        let dir = std::env::temp_dir().join("engineer-build-test");
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("hello.cpp");
        std::fs::write(&src, "#include <cstdio>\nint main(){ std::printf(\"hi\\n\"); return 0; }\n").unwrap();
        let out = build_program(SourceLanguage::Cpp, &src, &dir, &dir);
        assert!(out.success, "diagnostics: {}", out.diagnostics);
        assert!(out.output_path.unwrap().exists());

        let bad = dir.join("bad.cpp");
        std::fs::write(&bad, "int main( { broken").unwrap();
        let out = build_program(SourceLanguage::Cpp, &bad, &dir, &dir);
        assert!(!out.success);
        assert!(out.diagnostics.contains("error"), "diagnostics: {}", out.diagnostics);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bounded_run_times_out_and_reports_moved_joints() {
        if find_compiler(SourceLanguage::Python).is_none() {
            return;
        }
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let source = root.join("examples/programs/demo_arm.py");
        let out_dir = std::env::temp_dir().join("engineer-bounded-run-test");
        let built = build_program(
            SourceLanguage::Python,
            &source,
            &out_dir,
            &root.join("sdk/python"),
        );
        assert!(built.success, "diagnostics: {}", built.diagnostics);
        let exe = built.output_path.expect("built program");

        let urdf = root.join("examples/robots/sample_arm.urdf");
        let robot = crate::urdf::import_file(&urdf).expect("sample arm imports").robot;
        let outcome = run_program_bounded(
            &exe,
            vec![robot],
            std::time::Duration::from_millis(1500),
        )
        .expect("bounded run completes");
        assert!(outcome.timed_out, "looping demo must be killed at the bound: {outcome:?}");
        let moved = outcome
            .joint_values
            .values()
            .filter(|v| v.abs() > 0.05)
            .count();
        assert!(moved >= 1, "demo should move joints, got {:?}", outcome.joint_values);
        assert!(outcome.sim_time > 0.0, "sim clock should advance");
        let _ = std::fs::remove_dir_all(&out_dir);
    }
}
