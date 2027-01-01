//! The main Bevy application setup and systems.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};

use bevy::prelude::*;
use bevy_egui::{
    EguiContext, EguiContexts, EguiGlobalSettings, EguiPlugin, EguiPrimaryContextPass,
    PrimaryEguiContext, egui,
};
use engineer_core::{
    BuildOutcome, DEFAULT_ACCENT_HEX, Geom, IkConfig, MeshData, MonochromeIntensity,
    ProgrammingRuntime, Project, Rgba, Robot, SourceLanguage, ThemeMode, ThemeTokens,
    build_program, import_urdf_file, load_mesh, solve_ik_position,
};
use engineer_scene::{
    CameraPreset, IkTarget, JointValues, LinkNode, OrbitCamera, ProjectionMode, ScenePlugin,
    SceneRobots, SceneSelection, SceneTheme, ViewportCamera, ViewportSettings, ViewportTarget,
    scene_bounds, spawn_scene_cameras,
};
use engineer_ui::{
    AgentView, ExplorerAction, IkCommand, IkView, LayoutState, LogLevel, LogLine, MenuAction,
    ProgramCommand, ProgramsView, SelectionView, SettingsAction, SettingsModel, ShellFrame,
    StatusInfo, TimelineCommand, TimelineView, UiPreferences, UiState, ViewportCommand,
    ViewportViewState, draw_settings as ui_draw_settings, draw_shell,
};

use crate::bridge::{init_viewport_image, physical_size};
use crate::persist::{
    list_profiles, load_layout, load_profile, load_project, load_ui_prefs, save_layout,
    save_profile, save_project, save_ui_prefs,
};

/// The main application state. Single owner of project + UI state (design D6).
#[derive(Resource, Clone, Debug)]
pub struct AppState {
    pub project: Project,
    pub project_path: Option<PathBuf>,
    pub dirty: bool,
    pub tokens: ThemeTokens,
    pub ui_state: UiState,
    pub settings_open: bool,
    pub console_log: Vec<LogLine>,
    /// Loaded mesh data by resolved mesh path.
    pub mesh_library: HashMap<String, MeshData>,
    /// Joint keys (`"{robot}/{joint}"`) whose sliders are locked.
    pub joint_locks: HashSet<String>,
    /// Timeline playhead in seconds (UI state, not saved in the project).
    pub timeline_time: f64,
    pub timeline_playing: bool,
    pub timeline_speed: f32,
    /// IK state (UI-side; the target gizmo mirrors into a scene resource).
    pub ik_enabled: bool,
    pub ik_robot: String,
    pub ik_link: String,
    pub ik_target: [f32; 3],
    pub ik_residual: Option<f32>,
    pub ik_converged: bool,
    /// Application preferences (appearance source when no project override).
    pub ui_prefs: UiPreferences,
    /// Live Preferences-dialog model while the dialog is open.
    pub settings_model: Option<SettingsModel>,
    /// Program-relative paths (`cpp/...`, `controllers/<robot>/...`).
    pub programs_files: Vec<String>,
    pub program_status: String,
    pub program_running: bool,
    /// Internal AI agent session (transcript + running/stop handle).
    pub agent_session: crate::agent::AgentSession,
    /// Create-controller wizard state (Scene Explorer right-click).
    pub controller_wizard: Option<ControllerWizard>,
    /// Rename dialog state (robot or controller).
    pub prompt_dialog: Option<PromptDialog>,
}

/// "Create controller" wizard: pick a language + file name for a robot.
#[derive(Clone, Debug)]
pub struct ControllerWizard {
    pub robot: String,
    pub language: SourceLanguage,
    pub file_name: String,
    pub error: Option<String>,
}

/// Generic text-prompt dialog (rename robot / rename controller).
#[derive(Clone, Debug)]
pub struct PromptDialog {
    pub kind: PromptKind,
    pub target: String,
    pub text: String,
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptKind {
    RenameRobot,
    RenameController,
}

/// Events from a running program's runtime thread.
enum ProgEvent {
    Values(HashMap<String, f32>),
    Logs(Vec<String>),
    Exited(i32),
}

/// Background compile job (polled each frame). The receiver is
/// mutex-wrapped because bevy resources must be `Sync` and
/// `mpsc::Receiver` is not.
#[derive(Resource, Default)]
pub(crate) struct BuildJob {
    rx: Option<Mutex<std::sync::mpsc::Receiver<BuildOutcome>>>,
    run_after: bool,
}

/// Running program state (polled each frame), plus the internal AI
/// agent's channels (kept here to stay under Bevy's system-param limit).
#[derive(Resource, Default)]
pub(crate) struct RunState {
    events: Option<Mutex<std::sync::mpsc::Receiver<ProgEvent>>>,
    stop: Option<Arc<AtomicBool>>,
    /// Agent tool-call requests from the worker thread.
    pub agent_tool_rx: Option<Mutex<std::sync::mpsc::Receiver<engineer_agent::ToolRequest>>>,
    /// Agent events from the worker thread.
    pub agent_event_rx: Option<Mutex<std::sync::mpsc::Receiver<engineer_agent::AgentEvent>>>,
}

/// MuJoCo solver instances (M23), one per robot, active while the
/// MuJoCo domain is enabled in Settings > Physics. Rebuilt whenever
/// the robot set or solver config changes. The map is mutex-wrapped
/// because `dyn PhysicsSolver` is `Send` but not `Sync`.
#[derive(Resource, Default)]
pub(crate) struct MujocoState {
    solvers: std::sync::Mutex<std::collections::HashMap<String, Box<dyn engineer_core::PhysicsSolver>>>,
    /// Fingerprint of (robot names + config) the solvers were built for.
    fingerprint: String,
}

impl MujocoState {
    fn fingerprint(app_state: &AppState) -> String {
        let names: Vec<&str> = app_state.project.robots.iter().map(|r| r.name.as_str()).collect();
        format!(
            "{}|{:.6}|{}",
            names.join(","),
            app_state.ui_prefs.mujoco.timestep,
            app_state.ui_prefs.mujoco.iterations
        )
    }

    fn rebuild(&mut self, app_state: &AppState) {
        let config = engineer_core::SolverConfig {
            timestep: app_state.ui_prefs.mujoco.timestep.max(0.0001) as f64,
            iterations: app_state.ui_prefs.mujoco.iterations,
            gravity: [0.0, 0.0, -9.81],
        };
        let mut solvers: std::collections::HashMap<String, Box<dyn engineer_core::PhysicsSolver>> =
            std::collections::HashMap::new();
        for robot in &app_state.project.robots {
            match engineer_mujoco::MujocoSolver::new(robot.clone(), config) {
                Ok(solver) => {
                    solvers.insert(robot.name.clone(), Box::new(solver));
                }
                Err(e) => {
                    eprintln!("MuJoCo solver build failed for '{}': {e}", robot.name);
                }
            }
        }
        if let Ok(mut guard) = self.solvers.lock() {
            *guard = solvers;
        }
        self.fingerprint = Self::fingerprint(app_state);
    }
}

/// Step active MuJoCo solvers with the current motor commands and
/// write simulated joint positions back for the viewport. No-ops
/// (after clearing) while the domain is disabled.
fn step_mujoco(
    app_state: Res<AppState>,
    mut values: ResMut<JointValues>,
    mut mujoco: ResMut<MujocoState>,
) {
    if !app_state.ui_prefs.domain_enabled.mujoco {
        let was_empty = mujoco
            .solvers
            .lock()
            .map(|mut solvers| {
                let empty = solvers.is_empty();
                solvers.clear();
                empty
            })
            .unwrap_or(true);
        if !was_empty {
            mujoco.fingerprint.clear();
        }
        return;
    }
    let fp = MujocoState::fingerprint(&app_state);
    if mujoco.fingerprint != fp {
        mujoco.rebuild(&app_state);
    }
    // Mirror motor commands: position values are the setpoints; velocity/
    // torque/enabled ride along the shared JointValues maps.
    let robots = app_state.project.robots.clone();
    let timestep = app_state.ui_prefs.mujoco.timestep.max(0.0001) as f64;
    let Ok(mut solvers) = mujoco.solvers.lock() else {
        return;
    };
    if solvers.is_empty() {
        return;
    }
    for robot in &robots {
        let Some(solver) = solvers.get_mut(&robot.name) else {
            continue;
        };
        for joint in robot.movable_joints() {
            let key = JointValues::key(&robot.name, &joint.name);
            let mode = values.motor_modes.get(&key).copied().unwrap_or(joint.motor_mode);
            let enabled = values.motor_enabled.get(&key).copied().unwrap_or(true);
            let value = match mode {
                engineer_core::MotorMode::Velocity => {
                    values.motor_velocities.get(&key).copied().unwrap_or(0.0) as f64
                }
                engineer_core::MotorMode::Torque => {
                    values.motor_torques.get(&key).copied().unwrap_or(0.0) as f64
                }
                _ => values.get(&robot.name, &joint.name) as f64,
            };
            solver.set_joint_command(
                joint,
                engineer_core::JointCommand {
                    joint: joint.name.clone(),
                    value,
                    enabled,
                },
            );
        }
        solver.step(timestep);
        let state = solver.state();
        for (joint_name, q) in state.positions {
            values
                .positions
                .insert(JointValues::key(&robot.name, &joint_name), q as f32);
        }
    }
}

impl AppState {
    pub fn log(&mut self, level: LogLevel, message: impl Into<String>) {
        self.console_log.push(LogLine { level, message: message.into() });
    }
}

impl Default for AppState {
    fn default() -> Self {
        let project = Project::new_empty("Untitled");
        let tokens = ThemeTokens::for_mode(
            ThemeMode::Dark,
            engineer_core::Rgba::from_hex(engineer_core::DEFAULT_ACCENT_HEX).unwrap(),
        );
        Self {
            project,
            project_path: None,
            dirty: false,
            tokens,
            ui_state: UiState::default(),
            settings_open: false,
            console_log: vec![LogLine::info("Engineer started.")],
            mesh_library: HashMap::new(),
            joint_locks: HashSet::new(),
            timeline_time: 0.0,
            timeline_playing: false,
            timeline_speed: 1.0,
            ik_enabled: false,
            ik_robot: String::new(),
            ik_link: String::new(),
            ik_target: [0.0, 0.0, 0.0],
            ik_residual: None,
            ik_converged: false,
            ui_prefs: UiPreferences::default(),
            settings_model: None,
            programs_files: Vec::new(),
            program_status: "Not built yet.".to_string(),
            program_running: false,
            agent_session: crate::agent::AgentSession::default(),
            controller_wizard: None,
            prompt_dialog: None,
        }
    }
}

/// Plugin for the desktop application.
pub struct DesktopPlugin;

impl Plugin for DesktopPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AppState>()
            .init_resource::<BuildJob>()
            .init_resource::<RunState>()
            .init_resource::<MujocoState>()
            .add_plugins((EguiPlugin::default(), ScenePlugin))
            // We attach the primary egui context explicitly (setup_cameras).
            // Auto-create would attach it to the first-found camera, which
            // depends on archetype ordering and can pick the viewport camera.
            .insert_resource(EguiGlobalSettings {
                auto_create_primary_context: false,
                ..default()
            })
            .insert_resource(ClearColor(Color::BLACK))
            .add_systems(
                Startup,
                (init_viewport_image, setup_cameras, init_app_state).chain(),
            )
            .add_systems(EguiPrimaryContextPass, ui_system)
            .add_systems(Update, (persist_layout_on_change, playback_timeline, poll_jobs, step_mujoco));
    }
}

/// Spawn the window + viewport cameras once the viewport image exists, and
/// attach the primary egui context to the window camera explicitly.
fn setup_cameras(mut commands: Commands, target: Res<ViewportTarget>) {
    let handle = target
        .image()
        .cloned()
        .expect("viewport image created by init_viewport_image");
    let window_camera = spawn_scene_cameras(&mut commands, handle);
    commands
        .entity(window_camera)
        .insert((EguiContext::default(), PrimaryEguiContext));
}

/// Initialize app state from persisted layout.
fn init_app_state(
    mut commands: Commands,
    mut app_state: ResMut<AppState>,
    mut scene_robots: ResMut<SceneRobots>,
) {
    app_state.ui_state.layout = load_layout().clamp();
    app_state.ui_prefs = load_ui_prefs();
    scene_robots.textured = app_state.ui_prefs.textured_materials;
    refresh_programs(&mut app_state);
    refresh_tokens(&mut app_state);
    commands.insert_resource(viewport_settings_from_prefs(&app_state.ui_prefs));
}

/// The appearance source currently in effect: project (when the explicit
/// override is on) or application preferences.
fn effective_appearance(state: &AppState) -> (ThemeMode, String, MonochromeIntensity) {
    if state.ui_prefs.use_project_appearance {
        (
            state.project.appearance.mode,
            state.project.appearance.accent_hex.clone(),
            state.project.appearance.intensity,
        )
    } else {
        (
            state.ui_prefs.mode,
            state.ui_prefs.accent_hex.clone(),
            state.ui_prefs.intensity,
        )
    }
}

/// Theme tokens for the effective appearance source.
fn effective_tokens(state: &AppState) -> ThemeTokens {
    let (mode, accent_hex, intensity) = effective_appearance(state);
    let accent = Rgba::from_hex(&accent_hex)
        .unwrap_or_else(|_| Rgba::from_hex(DEFAULT_ACCENT_HEX).unwrap());
    ThemeTokens::for_mode_intensity(mode, accent, intensity)
}

fn refresh_tokens(state: &mut AppState) {
    state.tokens = effective_tokens(state);
}

/// Scene viewport settings derived from application preferences.
fn viewport_settings_from_prefs(prefs: &UiPreferences) -> ViewportSettings {
    ViewportSettings {
        grid_alpha_scale: prefs.grid_contrast,
        selection_strength: prefs.selection_outline,
        shadows_enabled: prefs.rendering_quality.shadows_enabled(),
        ..default()
    }
}

// ---------------------------------------------------------------------------
// Robot/project flows (plain functions over AppState — unit-testable)
// ---------------------------------------------------------------------------

/// A robot name that does not collide with one already in the project.
pub fn unique_robot_name(existing: &[Robot], base: &str) -> String {
    let base = if base.is_empty() { "robot" } else { base };
    if !existing.iter().any(|r| r.name == base) {
        return base.to_string();
    }
    for i in 2.. {
        let candidate = format!("{base}_{i}");
        if !existing.iter().any(|r| r.name == candidate) {
            return candidate;
        }
    }
    base.to_string()
}

/// Load every mesh referenced by `robots` that exists on disk.
pub fn collect_meshes(robots: &[Robot]) -> (HashMap<String, MeshData>, Vec<String>) {
    let mut library = HashMap::new();
    let mut diagnostics = Vec::new();
    for robot in robots {
        for link in &robot.links {
            for visual in link.draw_visuals() {
                if let Geom::Mesh { path, .. } = &visual.geom {
                    if library.contains_key(path) {
                        continue;
                    }
                    match load_mesh(Path::new(path)) {
                        Ok(data) => {
                            library.insert(path.clone(), data);
                        }
                        Err(e) => diagnostics.push(format!("Could not load mesh '{path}': {e}")),
                    }
                }
            }
        }
    }
    (library, diagnostics)
}

/// Import a URDF file into the project. Returns diagnostics (possibly empty).
pub fn import_urdf_into(app_state: &mut AppState, path: &Path) -> Result<Vec<String>, String> {
    let report = import_urdf_file(path).map_err(|e| e.to_string())?;
    let mut robot = report.robot;
    if robot.name.is_empty() {
        robot.name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "robot".to_string());
    }
    robot.name = unique_robot_name(&app_state.project.robots, &robot.name);

    let (meshes, mut diagnostics) = collect_meshes(std::slice::from_ref(&robot));
    app_state.mesh_library.extend(meshes);
    diagnostics.extend(report.diagnostics);
    // Import diagnostics already cover missing meshes; drop duplicates.
    diagnostics.sort();
    diagnostics.dedup();
    app_state.project.robots.push(robot);
    app_state.dirty = true;
    Ok(diagnostics)
}

/// Replace the project with one loaded from disk. Returns (robot count, diagnostics).
pub fn open_project_into(app_state: &mut AppState, path: &Path) -> Result<(usize, Vec<String>), String> {
    let project = load_project(path).map_err(|e| e.to_string())?;
    let (meshes, diagnostics) = collect_meshes(&project.robots);
    let count = project.robots.len();
    app_state.project = project;
    app_state.project_path = Some(path.to_path_buf());
    app_state.mesh_library = meshes;
    app_state.dirty = false;
    Ok((count, diagnostics))
}

/// Directory holding C++ programs for the current project (or ./programs/cpp).
fn programs_dir(state: &AppState) -> PathBuf {
    match &state.project_path {
        Some(project_file) => project_file
            .parent()
            .map(|p| p.join("programs/cpp"))
            .unwrap_or_else(|| PathBuf::from("programs/cpp")),
        None => PathBuf::from("programs/cpp"),
    }
}

/// Root of the programs tree (`<project>/programs` or `./programs`).
/// Program-relative paths in UI state are relative to this root:
/// `cpp/<file>` for examples/loose files, `controllers/<robot>/<file>`
/// for robot controllers.
fn programs_root(state: &AppState) -> PathBuf {
    programs_dir(state)
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("programs"))
}

/// Directory holding every robot's controllers, grouped by robot stem:
/// `programs/controllers/<robot>/<file>`.
fn controllers_dir(state: &AppState) -> PathBuf {
    programs_root(state).join("controllers")
}

/// Resolve a program-relative path (see [`programs_root`]) to a disk
/// path. Legacy bare file names are looked up in the `cpp/` directory.
pub(crate) fn resolve_program_path(state: &AppState, rel: &str) -> PathBuf {
    let path = Path::new(rel);
    if path.is_absolute() {
        return path.to_path_buf();
    }
    if rel.contains('/') {
        programs_root(state).join(path)
    } else {
        programs_dir(state).join(path)
    }
}

/// Map a legacy bare file name to its current relative path when that
/// file is known; otherwise return it unchanged.
fn normalize_program_rel(files: &[String], rel: &str) -> String {
    if rel.contains('/') || Path::new(rel).is_absolute() {
        return rel.to_string();
    }
    let candidate = format!("cpp/{rel}");
    if files.contains(&candidate) {
        candidate
    } else {
        rel.to_string()
    }
}

/// Open (or focus) a program file in a new editor tab.
pub(crate) fn open_program_tab(state: &mut AppState, rel: &str) {
    let rel = normalize_program_rel(&state.programs_files.clone(), rel);
    if !state.ui_state.program_tabs.contains(&rel) {
        state.ui_state.program_tabs.push(rel.clone());
    }
    select_program(state, &rel);
}

/// Make a program file the active editor tab and load its source.
fn select_program(state: &mut AppState, rel: &str) {
    state.ui_state.program_selected = Some(rel.to_string());
    state.ui_state.program_source =
        std::fs::read_to_string(resolve_program_path(state, rel)).unwrap_or_default();
}

/// Close an editor tab; focus moves to the last remaining tab (if any).
fn close_program_tab(state: &mut AppState, rel: &str) {
    state.ui_state.program_tabs.retain(|t| t != rel);
    if state.ui_state.program_selected.as_deref() == Some(rel) {
        match state.ui_state.program_tabs.last().cloned() {
            Some(next) => select_program(state, &next),
            None => {
                state.ui_state.program_selected = None;
                state.ui_state.program_source.clear();
            }
        }
    }
}

/// Open a file in the user's external editor (IDE) via the OS handler.
fn open_externally(path: &Path) -> Result<(), String> {
    let result = if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(path).spawn()
    } else if cfg!(windows) {
        std::process::Command::new("cmd")
            .args(["/C", "start", ""])
            .arg(path)
            .spawn()
    } else {
        std::process::Command::new("xdg-open").arg(path).spawn()
    };
    result
        .map(|_| ())
        .map_err(|e| format!("could not open {}: {e}", path.display()))
}

const DEMO_PROGRAM: &str = include_str!("../../../examples/programs/demo_arm.cpp");
const DEMO_C_PROGRAM: &str = include_str!("../../../examples/programs/demo_arm.c");
const DEMO_PY_PROGRAM: &str = include_str!("../../../examples/programs/demo_arm.py");
const DEMO_RS_PROGRAM: &str = include_str!("../../../examples/programs/demo_arm.rs");

/// Seed an example program file, migrating older seeded copies (those
/// without the current version marker). Edited copies keep their marker
/// line and are preserved.
fn seed_demo(dir: &Path, name: &str, marker: &str, content: &str) {
    let path = dir.join(name);
    let stale = std::fs::read_to_string(&path)
        .map(|c| !c.contains(marker))
        .unwrap_or(true);
    if stale {
        let _ = std::fs::write(&path, content);
    }
}

#[allow(dead_code)]
const GENERATED_MARKER: &str = "engineer-generated:v2";

#[allow(dead_code)]
fn cpp_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Build a starter C++ control program for one robot. It loops forever,
/// sweeping every movable joint sinusoidally within its URDF limits, so
/// the robot animates in the viewport until Stop is pressed. Users edit
/// the loop body to write their own behaviour for this robot.
#[allow(dead_code)]
fn control_file_for_robot(robot: &engineer_core::Robot) -> String {
    let movable: Vec<&engineer_core::Joint> = robot.movable_joints().into_iter().collect();
    let safe: String = robot
        .name
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' })
        .collect();
    let robot_name = cpp_escape(&robot.name);

    let mut out = String::new();
    out.push_str(&format!(
        "// Control program for '{0}' ({1} links, {2} joints, {3} movable).\n\
         // {4}\n\
         // Generated from the imported URDF, one control file per robot.\n\
         // It sweeps every movable joint in a loop so the robot animates;\n\
         // replace the loop body with your own control code. Every joint\n\
         // below is a motor: set_joint (position), set_motor_mode +\n\
         // set_velocity / set_torque, get_joint, get_motor.\n\
         // Build in the Programs panel (Build/Run) or:\n\
         //   clang++ -std=c++17 -I sdk/cpp {0}.cpp -o {0}\n\n",
        safe,
        robot.links.len(),
        robot.joints.len(),
        movable.len(),
        GENERATED_MARKER
    ));
    out.push_str("#include \"engineer.hpp\"\n\n");
    out.push_str("#include <cmath>\n#include <string>\n\n");
    out.push_str("int main() {\n");
    out.push_str("    engineer::Simulation sim;\n\n");
    out.push_str(&format!(
        "    auto joints = sim.list_joint_names(\"{}\");\n",
        robot_name
    ));
    out.push_str(&format!(
        "    sim.log(\"{0}: found \" + std::to_string(joints.size()) + \
         \" joints; sweeping in a loop (Stop to end)\");\n",
        safe
    ));

    if movable.is_empty() {
        out.push_str("    sim.log(\"this robot has no movable joints (fixed only).\");\n");
        out.push_str("    return 0;\n}\n");
        return out;
    }

    out.push_str("\n    for (;;) {\n");
    out.push_str("        double t = sim.get_time();\n");
    for (i, joint) in movable.iter().enumerate() {
        let (mid, amp) = match &joint.limit {
            Some(limit) if limit.upper > limit.lower => {
                let mid = (limit.lower + limit.upper) / 2.0;
                let amp = (limit.upper - limit.lower) / 2.0 * 0.8;
                (mid, amp)
            }
            _ => (0.0, 0.5),
        };
        out.push_str(&format!(
            "        sim.set_joint(\"{}\", \"{}\", {:.6} + {:.6} * std::sin(t * {:.3} + {:.3}));\n",
            robot_name,
            cpp_escape(&joint.name),
            mid,
            amp,
            0.7 + 0.15 * i as f32,
            i as f32 * 0.7
        ));
    }
    out.push_str("        sim.sleep_ms(16);\n");
    out.push_str("    }\n}\n");
    out
}

#[allow(dead_code)]
const GENERATED_C_MARKER: &str = "engineer-generated-c:v1";
#[allow(dead_code)]
const GENERATED_PY_MARKER: &str = "engineer-generated-py:v1";
#[allow(dead_code)]
const GENERATED_RS_MARKER: &str = "engineer-generated-rs:v1";

/// (mid, amplitude, frequency, phase) for a joint's sinusoidal sweep,
/// shared by the C/Python/Rust control templates.
#[allow(dead_code)]
fn sweep_params(joint: &engineer_core::Joint, index: usize) -> (f32, f32, f32, f32) {
    let (mid, amp) = match &joint.limit {
        Some(limit) if limit.upper > limit.lower => (
            (limit.lower + limit.upper) / 2.0,
            (limit.upper - limit.lower) / 2.0 * 0.8,
        ),
        _ => (0.0, 0.5),
    };
    (mid, amp, 0.7 + 0.15 * index as f32, index as f32 * 0.7)
}

#[allow(dead_code)]
fn stem_of_name(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' })
        .collect()
}

#[allow(dead_code)]
fn robot_stem(robot: &engineer_core::Robot) -> String {
    stem_of_name(&robot.name)
}

/// C starter control program for one robot (loops, like the C++ one).
#[allow(dead_code)]
fn control_c_for_robot(robot: &engineer_core::Robot) -> String {
    let movable: Vec<&engineer_core::Joint> = robot.movable_joints().into_iter().collect();
    let stem = robot_stem(robot);
    let robot_name = cpp_escape(&robot.name);
    let mut out = format!(
        "/* Control program for '{stem}' ({links} links, {joints} joints, {mov} movable).\n * {marker}\n * Generated from the imported URDF; sweeps every movable joint in a loop.\n * Replace the loop body with your own control code (engineer.h).\n */\n\
         #include \"engineer.h\"\n\n#include <math.h>\n#include <stdio.h>\n\n\
         int main(void) {{\n    engineer_sim* sim = engineer_sim_new();\n    if (!sim) return 1;\n\n",
        links = robot.links.len(),
        joints = robot.joints.len(),
        mov = movable.len(),
        marker = GENERATED_C_MARKER
    );
    out.push_str("    char names[16][ENGINEER_NAME_MAX];\n");
    out.push_str(&format!(
        "    int count = engineer_list_joint_names(sim, \"{robot_name}\", names, 16);\n"
    ));
    out.push_str(&format!(
        "    char message[192];\n    snprintf(message, sizeof(message), \"{stem}: found %d joints; sweeping in a loop (Stop to end)\", count);\n    engineer_log(sim, message);\n"
    ));
    if movable.is_empty() {
        out.push_str("    engineer_log(sim, \"this robot has no movable joints (fixed only).\");\n    engineer_sim_free(sim);\n    return 0;\n}\n");
        return out;
    }
    out.push_str("\n    for (;;) {\n        double t = engineer_get_time(sim);\n");
    for (i, joint) in movable.iter().enumerate() {
        let (mid, amp, freq, phase) = sweep_params(joint, i);
        out.push_str(&format!(
            "        engineer_set_joint(sim, \"{robot_name}\", \"{}\", {mid:.6} + {amp:.6} * sin(t * {freq:.3} + {phase:.3}));\n",
            cpp_escape(&joint.name)
        ));
    }
    out.push_str("        engineer_sleep_ms(16);\n    }\n}\n");
    out
}

/// Python starter control program for one robot (loops, like the C++ one).
#[allow(dead_code)]
fn control_py_for_robot(robot: &engineer_core::Robot) -> String {
    let movable: Vec<&engineer_core::Joint> = robot.movable_joints().into_iter().collect();
    let stem = robot_stem(robot);
    let robot_name = cpp_escape(&robot.name);
    let mut out = format!(
        "# Control program for '{stem}' ({links} links, {joints} joints, {mov} movable).\n\
         # {marker}\n\
         # Generated from the imported URDF; sweeps every movable joint in a loop.\n\
         # Replace the loop body with your own control code (engineer.py).\n\
         import math\n\nfrom engineer import Simulation\n\n\ndef main():\n    sim = Simulation()\n\n",
        links = robot.links.len(),
        joints = robot.joints.len(),
        mov = movable.len(),
        marker = GENERATED_PY_MARKER
    );
    out.push_str(&format!("    joints = sim.list_joint_names(\"{robot_name}\")\n"));
    out.push_str(&format!(
        "    sim.log(f\"{stem}: found {{len(joints)}} joints; sweeping in a loop (Stop to end)\")\n"
    ));
    if movable.is_empty() {
        out.push_str("    sim.log(\"this robot has no movable joints (fixed only).\")\n\n\nif __name__ == \"__main__\":\n    main()\n");
        return out;
    }
    out.push_str("\n    while True:\n        t = sim.get_time()\n");
    for (i, joint) in movable.iter().enumerate() {
        let (mid, amp, freq, phase) = sweep_params(joint, i);
        out.push_str(&format!(
            "        sim.set_joint(\"{robot_name}\", \"{}\", {mid:.6} + {amp:.6} * math.sin(t * {freq:.3} + {phase:.3}))\n",
            cpp_escape(&joint.name)
        ));
    }
    out.push_str("        sim.sleep_ms(16)\n\n\nif __name__ == \"__main__\":\n    main()\n");
    out
}

/// Rust starter control program for one robot (loops, like the C++ one).
#[allow(dead_code)]
fn control_rs_for_robot(robot: &engineer_core::Robot) -> String {
    let movable: Vec<&engineer_core::Joint> = robot.movable_joints().into_iter().collect();
    let stem = robot_stem(robot);
    let robot_name = cpp_escape(&robot.name);
    let mut out = format!(
        "// Control program for '{stem}' ({links} links, {joints} joints, {mov} movable).\n\
         // {marker}\n\
         // Generated from the imported URDF; sweeps every movable joint in a loop.\n\
         // Replace the loop body with your own control code (sdk/rust/engineer.rs).\n\
         use engineer::Simulation;\n\nfn main() {{\n    let mut sim = Simulation::new();\n\n",
        links = robot.links.len(),
        joints = robot.joints.len(),
        mov = movable.len(),
        marker = GENERATED_RS_MARKER
    );
    out.push_str(&format!("    let joints = sim.list_joint_names(\"{robot_name}\");\n"));
    out.push_str(&format!(
        "    sim.log(&format!(\"{stem}: found {{}} joints; sweeping in a loop (Stop to end)\", joints.len()));\n"
    ));
    if movable.is_empty() {
        out.push_str("    sim.log(\"this robot has no movable joints (fixed only).\");\n}\n");
        return out;
    }
    out.push_str("\n    loop {\n        let t = sim.get_time();\n");
    for (i, joint) in movable.iter().enumerate() {
        let (mid, amp, freq, phase) = sweep_params(joint, i);
        out.push_str(&format!(
            "        sim.set_joint(\"{robot_name}\", \"{}\", {mid:.6} + {amp:.6} * (t * {freq:.3} + {phase:.3}).sin());\n",
            cpp_escape(&joint.name)
        ));
    }
    out.push_str("        sim.sleep_ms(16);\n    }\n}\n");
    out
}

/// Ensure the programs directory exists (seeding the demo program),
/// refresh the file list, and load the selected file into the editor.
/// Controllers are NOT auto-created: users create them per robot from
/// the Scene Explorer right-click menu (Create Controller...).
pub(crate) fn refresh_programs(state: &mut AppState) {
    let dir = programs_dir(state);
    // Seed the example programs in every supported language.
    seed_demo(&dir, "demo_arm.cpp", "engineer-demo:v2", DEMO_PROGRAM);
    seed_demo(&dir, "demo_arm.c", "engineer-demo-c:v1", DEMO_C_PROGRAM);
    seed_demo(&dir, "demo_arm.py", "engineer-demo-py:v1", DEMO_PY_PROGRAM);
    seed_demo(&dir, "demo_arm.rs", "engineer-demo-rs:v1", DEMO_RS_PROGRAM);
    // Collect program-relative paths: loose files under cpp/, plus every
    // robot's controllers under controllers/<robot-stem>/.
    let mut files: Vec<String> = Vec::new();
    let collect = |dir_path: &Path, prefix: &str, files: &mut Vec<String>| {
        if let Ok(entries) = std::fs::read_dir(dir_path) {
            for entry in entries.flatten() {
                let path = entry.path();
                let ext = path.extension().and_then(|x| x.to_str());
                if !matches!(ext, Some("cpp" | "c" | "py" | "rs")) {
                    continue;
                }
                if let Some(name) = path.file_name() {
                    files.push(format!("{prefix}{}", name.to_string_lossy()));
                }
            }
        }
    };
    collect(&dir, "cpp/", &mut files);
    let controllers = controllers_dir(state);
    if let Ok(stems) = std::fs::read_dir(&controllers) {
        for stem_entry in stems.flatten() {
            if !stem_entry.path().is_dir() {
                continue;
            }
            let stem_name = stem_entry.file_name().to_string_lossy().into_owned();
            collect(&stem_entry.path(), &format!("controllers/{stem_name}/"), &mut files);
        }
    }
    files.sort();
    files.dedup();
    state.programs_files = files.clone();

    // Prune tabs whose files no longer exist; normalize legacy names.
    let mut tabs: Vec<String> = state
        .ui_state
        .program_tabs
        .iter()
        .map(|t| normalize_program_rel(&files, t))
        .filter(|t| files.contains(t))
        .collect();
    tabs.dedup();
    state.ui_state.program_tabs = tabs;

    // Selection: keep the current tab if it still exists, else the last
    // open tab, else nothing (VSCode-style empty editor, no auto-open).
    let selected = state
        .ui_state
        .program_selected
        .clone()
        .map(|sel| normalize_program_rel(&files, &sel))
        .filter(|sel| files.contains(sel))
        .or_else(|| state.ui_state.program_tabs.last().cloned());
    state.ui_state.program_selected = selected.clone();
    state.ui_state.program_source = selected
        .as_deref()
        .map(|rel| {
            std::fs::read_to_string(resolve_program_path(state, rel)).unwrap_or_default()
        })
        .unwrap_or_default();
}

/// Save the editor buffer back to the selected program file.
fn save_current_program(state: &AppState) {
    if let Some(selected) = &state.ui_state.program_selected {
        let path = resolve_program_path(state, selected);
        let _ = std::fs::write(&path, &state.ui_state.program_source);
    }
}

/// Push the project's robots into the scene and seed any missing joint values.
fn refresh_scene(app_state: &AppState, scene_robots: &mut SceneRobots, values: &mut JointValues) {
    for robot in &app_state.project.robots {
        values.seed_robot(robot);
    }
    scene_robots.textured = app_state.ui_prefs.textured_materials;
    scene_robots.set(app_state.project.robots.clone(), app_state.mesh_library.clone());
}

fn sample_robot_path() -> Option<PathBuf> {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let candidates = [
        manifest.join("../../examples/robots/sample_arm.urdf"),
        PathBuf::from("examples/robots/sample_arm.urdf"),
    ];
    candidates.into_iter().find(|p| p.exists())
}

// ---------------------------------------------------------------------------
// UI system
// ---------------------------------------------------------------------------

/// Main UI system — draws the shell, applies its output, resizes the viewport.
///
/// File dialogs here are the blocking `rfd` pickers: a desktop modal that
/// returns in well under a frame of userthink, and the established pattern
/// for this app. Moving them async (spawn + channel) is tracked in TASKS.
#[allow(clippy::too_many_arguments)]
fn ui_system(
    mut contexts: EguiContexts,
    mut app_state: ResMut<AppState>,
    mut images: ResMut<Assets<bevy::image::Image>>,
    mut target: ResMut<ViewportTarget>,
    mut scene_theme: ResMut<SceneTheme>,
    mut viewport_settings: ResMut<ViewportSettings>,
    mut scene_robots: ResMut<SceneRobots>,
    mut joint_values_res: ResMut<JointValues>,
    mut selection_res: ResMut<SceneSelection>,
    mut ik_target_res: ResMut<IkTarget>,
    mut build_job: ResMut<BuildJob>,
    mut run_state: ResMut<RunState>,
    nodes: Query<&LinkNode>,
    mut orbit_cameras: Query<&mut OrbitCamera, With<ViewportCamera>>,
    mut viewport_cameras: Query<&mut Camera, With<ViewportCamera>>,
    mut exit: bevy::ecs::message::MessageWriter<AppExit>,
) {
    let viewport_texture = target.image().and_then(|h| contexts.image_id(h));
    let Ok(ctx) = contexts.ctx_mut() else { return };

    let mut root_ui = egui::Ui::new(
        ctx.clone(),
        egui::Id::new("root"),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.viewport_rect()),
    );

    engineer_ui::apply_theme(ctx, &app_state.tokens, app_state.ui_prefs.density);

    let wanted_theme = SceneTheme::from_tokens(&app_state.tokens);
    if *scene_theme != wanted_theme {
        *scene_theme = wanted_theme;
    }
    for mut camera in &mut viewport_cameras {
        camera.clear_color = ClearColorConfig::Custom(scene_theme.background);
    }

    let view_state = ViewportViewState {
        orthographic: orbit_cameras
            .iter()
            .next()
            .map(|c| c.projection == ProjectionMode::Orthographic)
            .unwrap_or(false),
        grid_visible: viewport_settings.grid_visible,
        axes_visible: viewport_settings.axes_visible,
        overlay_opacity: app_state.ui_prefs.overlay_opacity,
    };
    let selection_view = SelectionView {
        robot: selection_res.robot.clone(),
        link: selection_res.link.clone(),
        joint: selection_res.joint.clone(),
    };
    let object_count: usize = app_state.project.robots.iter().map(|r| r.links.len()).sum();

    let output = {
        let project = app_state.project.clone();
        let tokens = app_state.tokens;
        let log_lines = app_state.console_log.clone();
        let joint_locks = app_state.joint_locks.clone();
        let frame = ShellFrame {
            project: &project,
            tokens: &tokens,
            viewport_texture,
            view_state,
            log_lines: &log_lines,
            status: StatusInfo {
                object_count,
                selection_label: selection_view.label(),
            },
            selection: selection_view.clone(),
            joint_values: &joint_values_res.positions,
            joint_locks: &joint_locks,
            timeline: TimelineView {
                time: app_state.timeline_time,
                duration: app_state.project.timeline.duration(),
                playing: app_state.timeline_playing,
                keyframe_times: app_state.project.timeline.times(),
                speed: app_state.timeline_speed,
                has_robots: !app_state.project.robots.is_empty(),
            },
            ik: ik_view_for(&app_state),
            programs: ProgramsView {
                files: app_state.programs_files.clone(),
                tabs: app_state.ui_state.program_tabs.clone(),
                selected: app_state
                    .ui_state
                    .program_selected
                    .clone()
                    .unwrap_or_default(),
                build_status: app_state.program_status.clone(),
                running: app_state.program_running,
                // Completion vocabulary: every robot and joint name.
                words: app_state
                    .project
                    .robots
                    .iter()
                    .flat_map(|robot| {
                        std::iter::once(robot.name.clone())
                            .chain(robot.joints.iter().map(|j| j.name.clone()))
                    })
                    .collect(),
            },
            // Controllers grouped by robot for the Explorer tree.
            controllers: app_state
                .project
                .robots
                .iter()
                .map(|robot| {
                    let stem = stem_of_name(&robot.name);
                    let prefix = format!("controllers/{stem}/");
                    let files = app_state
                        .programs_files
                        .iter()
                        .filter(|f| f.starts_with(&prefix))
                        .cloned()
                        .collect();
                    (robot.name.clone(), files)
                })
                .collect(),
            agent: AgentView {
                lines: app_state.agent_session.transcript.clone(),
                running: app_state.agent_session.running,
                pending: app_state
                    .agent_session
                    .pending
                    .as_ref()
                    .map(|p| p.label.clone()),
            },
        };
        draw_shell(&mut root_ui, &mut app_state.ui_state, frame)
    };

    // --- apply shell output ---------------------------------------------
    let mut fit_after_load = false;
    match output.menu {
        MenuAction::None => {}
        MenuAction::Quit => {
            exit.write(AppExit::Success);
        }
        MenuAction::NewProject => {
            app_state.project = Project::new_empty("Untitled");
            app_state.project_path = None;
            app_state.dirty = true;
            app_state.mesh_library.clear();
            app_state.joint_locks.clear();
            app_state.timeline_time = 0.0;
            app_state.timeline_playing = false;
            app_state.ik_enabled = false;
            app_state.ik_residual = None;
            joint_values_res.positions.clear();
            selection_res.clear();
            refresh_scene(&app_state, &mut scene_robots, &mut joint_values_res);
            refresh_tokens(&mut app_state);
            refresh_programs(&mut app_state);
            app_state.log(LogLevel::Info, "New empty project created.");
        }
        MenuAction::ResetLayout => {
            app_state.ui_state.layout = LayoutState::default().clamp();
            app_state.log(LogLevel::Info, "Layout reset to defaults.");
        }
        MenuAction::OpenSettings => {
            app_state.settings_open = true;
            if app_state.settings_model.is_none() {
                app_state.settings_model = Some(build_settings_model(&app_state));
            }
        }
        MenuAction::SaveProject => {
            if app_state.project_path.is_some() {
                do_save(&mut app_state);
            } else {
                do_save_as(&mut app_state);
            }
        }
        MenuAction::SaveProjectAs => do_save_as(&mut app_state),
        MenuAction::OpenProject => match pick_project_file() {
            Some(path) => fit_after_load = do_open_project(&mut app_state, &mut scene_robots, &mut joint_values_res, &mut selection_res, &path),
            None => app_state.log(LogLevel::Info, "Open cancelled."),
        },
        MenuAction::OpenUrdf => match pick_urdf_file() {
            Some(path) => fit_after_load = do_import_urdf(&mut app_state, &mut scene_robots, &mut joint_values_res, &mut selection_res, &path),
            None => app_state.log(LogLevel::Info, "Open URDF cancelled."),
        },
        MenuAction::LoadSampleRobot => match sample_robot_path() {
            Some(path) => fit_after_load = do_import_urdf(&mut app_state, &mut scene_robots, &mut joint_values_res, &mut selection_res, &path),
            None => app_state.log(
                LogLevel::Error,
                "Sample robot not found (expected examples/robots/sample_arm.urdf). Use File → Open URDF… instead.",
            ),
        },
    }

    if let Some(requested) = &output.selection_request {
        selection_res.robot = requested.robot.clone();
        selection_res.link = requested.link.clone();
        selection_res.joint = requested.joint.clone();
    }
    if let Some((key, value)) = &output.joint_edit {
        joint_values_res.positions.insert(key.clone(), clamp_joint_value(&app_state.project, key, *value));
        app_state.dirty = true;
    }
    if let Some(key) = &output.lock_toggle {
        if !app_state.joint_locks.remove(key) {
            app_state.joint_locks.insert(key.clone());
        }
    }
    if let Some(command) = output.timeline_command {
        apply_timeline_command(command, &mut app_state, &mut joint_values_res);
    }
    if let Some(command) = &output.ik_command {
        apply_ik_command(command.clone(), &mut app_state, &mut joint_values_res);
    }

    // Programs panel: save-on-edit, then build/run/stop dispatch.
    if output.program_source_changed {
        save_current_program(&app_state);
    }
    match &output.program_command {
        Some(ProgramCommand::Open(name)) => {
            open_program_tab(&mut app_state, name);
        }
        Some(ProgramCommand::OpenExternal) => {
            if let Some(selected) = app_state.ui_state.program_selected.clone() {
                let path = resolve_program_path(&app_state, &selected);
                if let Err(e) = open_externally(&path) {
                    app_state.log(LogLevel::Error, e);
                }
            }
        }
        Some(ProgramCommand::Build) => start_build(&mut app_state, &mut build_job, false),
        Some(ProgramCommand::Run) => start_build(&mut app_state, &mut build_job, true),
        Some(ProgramCommand::Stop) => {
            if let Some(stop) = &run_state.stop {
                stop.store(true, Ordering::SeqCst);
            }
        }
        None => {}
    }

    // Editor tab operations (open/activate/close).
    if let Some(rel) = output.program_tab_open.clone() {
        open_program_tab(&mut app_state, &rel);
    }
    if let Some(rel) = output.program_tab_activate.clone() {
        open_program_tab(&mut app_state, &rel);
    }
    if let Some(rel) = output.program_tab_close.clone() {
        close_program_tab(&mut app_state, &rel);
    }

    // Scene Explorer robot/controller context-menu actions.
    if let Some(action) = output.explorer_action.clone() {
        apply_explorer_action(
            &mut app_state,
            &mut scene_robots,
            &mut joint_values_res,
            &mut selection_res,
            action,
        );
    }

    // Internal AI agent: Send spawns the worker thread; Stop cancels it;
    // tool requests execute on this thread; events feed the transcript.
    if output.agent_stop {
        if let Some(stop) = &app_state.agent_session.stop {
            stop.store(true, Ordering::SeqCst);
        }
        app_state.agent_session.running = false;
    }
    if output.agent_approve || output.agent_deny {
        crate::agent::resolve_pending_tool(
            &mut app_state,
            &mut joint_values_res,
            &mut scene_robots,
            &mut selection_res,
            &mut run_state,
            &mut build_job,
            output.agent_approve,
        );
    }
    if let Some(prompt) = output.agent_send.clone() {
        crate::agent::start_agent_run(
            &mut app_state,
            &mut run_state,
            prompt,
        );
    }
    {
        let permission = app_state.ui_prefs.assistant.permission.clone();
        crate::agent::poll_agent_events(
            &mut app_state.agent_session,
            &mut run_state.agent_event_rx,
            &permission,
        );
        loop {
            let request = run_state
                .agent_tool_rx
                .as_ref()
                .and_then(|rx| rx.lock().ok().and_then(|guard| guard.try_recv().ok()));
            let Some(request) = request else { break };
            crate::agent::prompt_or_execute_tool(
                request,
                &mut app_state,
                &mut joint_values_res,
                &mut scene_robots,
                &mut selection_res,
                &mut run_state,
                &mut build_job,
                &permission,
            );
        }
    }
    if app_state.agent_session.running {
        ctx.request_repaint();
    }

    // Alt+drag moves the IK target on the view plane; releasing solves.
    if app_state.ik_enabled && output.alt_drag_delta != egui::Vec2::ZERO {
        if let Some(orbit) = orbit_cameras.iter().next().map(|o| *o) {
            let (right, up) = orbit.screen_axes();
            let scale = orbit.distance * 0.0016;
            let d = output.alt_drag_delta;
            let moved = Vec3::from_array(app_state.ik_target) + (right * d.x - up * d.y) * scale;
            app_state.ik_target = moved.to_array();
        }
    }
    if app_state.ik_enabled && output.alt_drag_ended {
        run_ik_solve(&mut app_state, &mut joint_values_res);
    }

    // Mirror IK state into the scene gizmo resource.
    {
        let setup = effective_ik_setup(&app_state);
        ik_target_res.active = app_state.ik_enabled && setup.is_some();
        if let Some((robot, link)) = setup {
            ik_target_res.robot = robot;
            ik_target_res.link = link;
        }
        ik_target_res.position = Vec3::from_array(app_state.ik_target);
    }

    // Viewport click → pick a link by ray-cast.
    if let Some(ndc) = output.viewport_click {
        if let Some(orbit) = orbit_cameras.iter().next().map(|o| *o) {
            apply_picking(ndc, orbit, &target, &scene_robots, &joint_values_res, &nodes, &mut selection_res);
        }
    }

    // Camera input + toolbar commands.
    if let Ok(mut orbit) = orbit_cameras.single_mut() {
        if fit_after_load {
            if let Some((centre, radius)) = scene_bounds(&scene_robots, &joint_values_res) {
                orbit.frame(centre, radius);
            }
        }
        if output.orbit_delta != egui::Vec2::ZERO {
            orbit.orbit(-output.orbit_delta.x * 0.005, -output.orbit_delta.y * 0.005);
        }
        if output.pan_delta != egui::Vec2::ZERO {
            orbit.pan(Vec2::new(output.pan_delta.x, output.pan_delta.y));
        }
        if output.scroll_delta != 0.0 {
            orbit.zoom((-output.scroll_delta * 0.0012).exp());
        }
        if let Some(command) = output.viewport_command {
            match command {
                ViewportCommand::Fit => {
                    if let Some((centre, radius)) = scene_bounds(&scene_robots, &joint_values_res) {
                        orbit.frame(centre, radius);
                    }
                }
                other => apply_viewport_command(&mut orbit, &mut viewport_settings, other),
            }
        }
    }

    if let Some(rect) = output.viewport_rect {
        let physical = physical_size(Vec2::new(rect.width(), rect.height()), ctx.pixels_per_point());
        target.ensure_size(&mut images, physical);
    }

    if app_state.settings_open {
        draw_settings_window(ctx, &mut app_state, &mut viewport_settings, &mut scene_robots);
    }
    draw_controller_wizard(ctx, &mut *app_state);
    draw_prompt_dialog(
        ctx,
        &mut *app_state,
        &mut scene_robots,
        &mut joint_values_res,
        &mut selection_res,
    );
}

fn apply_viewport_command(
    orbit: &mut OrbitCamera,
    settings: &mut ViewportSettings,
    command: ViewportCommand,
) {
    match command {
        ViewportCommand::ToggleProjection => orbit.projection = orbit.projection.toggled(),
        ViewportCommand::ToggleGrid => settings.grid_visible = !settings.grid_visible,
        ViewportCommand::ToggleAxes => settings.axes_visible = !settings.axes_visible,
        ViewportCommand::Fit => orbit.frame(Vec3::ZERO, 2.0),
        _ => {
            if let Some(index) = command.preset() {
                orbit.set_preset(CameraPreset::ALL[index.min(3)]);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_picking(
    ndc: egui::Vec2,
    orbit: OrbitCamera,
    target: &ViewportTarget,
    scene_robots: &SceneRobots,
    values: &JointValues,
    nodes: &Query<&LinkNode>,
    selection: &mut SceneSelection,
) {
    let (origin, dir) = orbit.ray(Vec2::new(ndc.x, ndc.y), target.aspect());

    // Offsets as spawned (LinkNode carries them).
    let mut offsets: HashMap<String, Vec3> = HashMap::new();
    for node in nodes {
        offsets.entry(node.robot.clone()).or_insert(node.offset);
    }
    let mesh_radii = scene_robots.mesh_radii();

    let mut best: Option<(f32, String, String)> = None;
    for robot in &scene_robots.robots {
        let Ok(mut transforms) =
            engineer_core::forward_kinematics(robot, &values.for_robot(&robot.name))
        else {
            continue;
        };
        let offset = offsets.get(&robot.name).copied().unwrap_or(Vec3::ZERO);
        if offset != Vec3::ZERO {
            let shift = glam::Mat4::from_translation(glam::Vec3::from_array(offset.to_array()));
            for m in transforms.values_mut() {
                *m = shift * *m;
            }
        }
        if let Some(hit) = engineer_core::pick_link(robot, &transforms, &mesh_radii, origin, dir) {
            if best.as_ref().map(|(d, _, _)| hit.distance < *d).unwrap_or(true) {
                best = Some((hit.distance, robot.name.clone(), hit.link));
            }
        }
    }

    match best {
        Some((_, robot, link)) => {
            selection.robot = Some(robot);
            selection.link = Some(link);
            selection.joint = None;
        }
        None => selection.clear(),
    }
}

// ---------------------------------------------------------------------------
// File flows: dialogs + state updates
// ---------------------------------------------------------------------------

fn pick_urdf_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("URDF robot", &["urdf"])
        .pick_file()
}

fn pick_project_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Engineer project", &["json"])
        .pick_file()
}

fn do_save(app_state: &mut AppState) {
    let Some(path) = app_state.project_path.clone() else {
        do_save_as(app_state);
        return;
    };
    match save_project(&app_state.project, &path) {
        Ok(()) => {
            app_state.dirty = false;
            app_state.log(LogLevel::Info, format!("Saved project to {}", path.display()));
        }
        Err(e) => app_state.log(LogLevel::Error, format!("Could not save project: {e}")),
    }
}

fn do_save_as(app_state: &mut AppState) {
    let picked = rfd::FileDialog::new()
        .add_filter("Engineer project", &["json"])
        .set_file_name("project.json")
        .save_file();
    let Some(path) = picked else {
        app_state.log(LogLevel::Info, "Save cancelled.");
        return;
    };
    app_state.project_path = Some(path);
    do_save(app_state);
}

pub(crate) fn do_open_project(
    app_state: &mut AppState,
    scene_robots: &mut SceneRobots,
    values: &mut JointValues,
    selection: &mut SceneSelection,
    path: &Path,
) -> bool {
    match open_project_into(app_state, path) {
        Ok((count, diagnostics)) => {
            values.positions.clear();
            app_state.joint_locks.clear();
            app_state.timeline_time = 0.0;
            app_state.timeline_playing = false;
            app_state.ik_enabled = false;
            app_state.ik_residual = None;
            app_state.ik_robot.clear();
            app_state.ik_link.clear();
            selection.clear();
            for robot in &app_state.project.robots {
                values.seed_robot(robot);
            }
            scene_robots.set(app_state.project.robots.clone(), app_state.mesh_library.clone());
            refresh_tokens(app_state);
            refresh_programs(app_state);
            app_state.log(LogLevel::Info, format!("Opened project with {count} robot(s)."));
            for d in diagnostics {
                app_state.log(LogLevel::Warning, d);
            }
            true
        }
        Err(e) => {
            app_state.log(LogLevel::Error, format!("Could not open project: {e}. Choose a valid Engineer project (.json) file."));
            false
        }
    }
}

pub(crate) fn do_import_urdf(
    app_state: &mut AppState,
    scene_robots: &mut SceneRobots,
    values: &mut JointValues,
    selection: &mut SceneSelection,
    path: &Path,
) -> bool {
    match import_urdf_into(app_state, path) {
        Ok(diagnostics) => {
            let robot = app_state.project.robots.last().expect("just pushed").clone();
            values.seed_robot(&robot);
            scene_robots.set(app_state.project.robots.clone(), app_state.mesh_library.clone());
            if let Some(root) = robot.root_links().first() {
                selection.robot = Some(robot.name.clone());
                selection.link = Some(root.name.clone());
                selection.joint = None;
            }
            app_state.log(
                LogLevel::Info,
                format!("Loaded robot '{}' ({} links, {} joints).", robot.name, robot.links.len(), robot.joints.len()),
            );
            // Controllers are created explicitly: right-click the robot
            // in the Scene Explorer > Create Controller...
            refresh_programs(app_state);
            app_state.log(
                LogLevel::Info,
                format!(
                    "Right-click '{}' in the Scene Explorer to create a controller for it.",
                    robot.name
                ),
            );
            for d in diagnostics {
                app_state.log(LogLevel::Warning, format!("URDF: {d}"));
            }
            true
        }
        Err(e) => {
            app_state.log(LogLevel::Error, format!("Could not load URDF '{}': {e}. Check the file is a valid URDF robot description.", path.display()));
            false
        }
    }
}

/// Build the Preferences-dialog model from current state.
/// Execute a Scene Explorer context-menu action.
fn apply_explorer_action(
    app_state: &mut AppState,
    scene_robots: &mut SceneRobots,
    values: &mut JointValues,
    selection: &mut SceneSelection,
    action: ExplorerAction,
) {
    match action {
        ExplorerAction::CreateController(robot) => {
            app_state.controller_wizard = Some(wizard_for_robot(&robot));
        }
        ExplorerAction::RenameRobot(robot) => {
            app_state.prompt_dialog = Some(PromptDialog {
                kind: PromptKind::RenameRobot,
                target: robot.clone(),
                text: robot,
                error: None,
            });
        }
        ExplorerAction::DeleteRobot(robot) => {
            delete_robot_from_project(app_state, scene_robots, values, selection, &robot);
        }
        ExplorerAction::ExportRobot(robot) => {
            export_robot_action(app_state, &robot);
        }
        ExplorerAction::OpenController(rel) => {
            open_program_tab(app_state, &rel);
        }
        ExplorerAction::OpenControllerExternal(rel) => {
            let path = resolve_program_path(app_state, &rel);
            if let Err(e) = open_externally(&path) {
                app_state.log(LogLevel::Error, e);
            }
        }
        ExplorerAction::RenameController(rel) => {
            let text = Path::new(&rel)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| rel.clone());
            app_state.prompt_dialog = Some(PromptDialog {
                kind: PromptKind::RenameController,
                target: rel,
                text,
                error: None,
            });
        }
        ExplorerAction::DeleteController(rel) => {
            delete_controller_file(app_state, &rel);
        }
    }
}

fn wizard_for_robot(robot_name: &str) -> ControllerWizard {
    let stem = stem_of_name(robot_name);
    ControllerWizard {
        robot: robot_name.to_string(),
        language: SourceLanguage::Cpp,
        file_name: format!("{stem}.cpp"),
        error: None,
    }
}

/// Validate/normalize a controller file name for `language`: no path
/// separators, letters/digits/`_`/`-`, extension forced to the language's.
fn sanitize_controller_name(name: &str, language: SourceLanguage) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.contains('/') || trimmed.contains('\\') {
        return Err("File name must not contain path separators.".to_string());
    }
    let stem_part = trimmed
        .rsplit_once('.')
        .map(|(stem, _)| stem)
        .unwrap_or(trimmed);
    if stem_part.is_empty() {
        return Err("File name is empty.".to_string());
    }
    if !stem_part
        .chars()
        .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
    {
        return Err("Use letters, numbers, '_' or '-' in the file name.".to_string());
    }
    Ok(format!("{stem_part}.{}", language.extension()))
}

/// Create a controller file for a robot from its language template.
/// Returns the program-relative path of the new file.
fn create_controller_file(
    state: &mut AppState,
    robot_name: &str,
    language: SourceLanguage,
    file_name: &str,
) -> Result<String, String> {
    let robot = state
        .project
        .robots
        .iter()
        .find(|r| r.name == robot_name)
        .cloned()
        .ok_or_else(|| format!("Robot '{robot_name}' no longer exists."))?;
    let clean = sanitize_controller_name(file_name, language)?;
    let stem = stem_of_name(&robot.name);
    let rel = format!("controllers/{stem}/{clean}");
    let path = resolve_program_path(state, &rel);
    if path.exists() {
        return Err(format!("A controller named '{clean}' already exists for this robot."));
    }
    let content = match language {
        SourceLanguage::Cpp => control_file_for_robot(&robot),
        SourceLanguage::C => control_c_for_robot(&robot),
        SourceLanguage::Python => control_py_for_robot(&robot),
        SourceLanguage::Rust => control_rs_for_robot(&robot),
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Could not create controllers folder: {e}"))?;
    }
    std::fs::write(&path, content)
        .map_err(|e| format!("Could not write controller file: {e}"))?;
    Ok(rel)
}

/// Delete a controller file, close its tab if open, refresh the list.
fn delete_controller_file(state: &mut AppState, rel: &str) {
    let path = resolve_program_path(state, rel);
    match std::fs::remove_file(&path) {
        Ok(()) => {
            close_program_tab(state, rel);
            refresh_programs(state);
            state.log(LogLevel::Info, format!("Deleted controller '{rel}'."));
        }
        Err(e) => state.log(
            LogLevel::Error,
            format!("Could not delete controller '{rel}': {e}"),
        ),
    }
}

/// Rename a controller file (same folder, extension forced to its
/// language). Returns the new program-relative path.
fn rename_controller_file(
    state: &mut AppState,
    rel: &str,
    new_name: &str,
) -> Result<String, String> {
    let language = match Path::new(rel).extension().and_then(|x| x.to_str()) {
        Some("c") => SourceLanguage::C,
        Some("py") => SourceLanguage::Python,
        Some("rs") => SourceLanguage::Rust,
        _ => SourceLanguage::Cpp,
    };
    let clean = sanitize_controller_name(new_name, language)?;
    let dir_rel = Path::new(rel)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let new_rel = if dir_rel.is_empty() {
        clean.clone()
    } else {
        format!("{dir_rel}/{clean}")
    };
    if new_rel == rel {
        return Ok(rel.to_string());
    }
    let new_path = resolve_program_path(state, &new_rel);
    if new_path.exists() {
        return Err(format!("A controller named '{clean}' already exists."));
    }
    std::fs::rename(resolve_program_path(state, rel), &new_path)
        .map_err(|e| format!("Could not rename controller: {e}"))?;
    for tab in &mut state.ui_state.program_tabs {
        if tab == rel {
            *tab = new_rel.clone();
        }
    }
    if state.ui_state.program_selected.as_deref() == Some(rel) {
        state.ui_state.program_selected = Some(new_rel.clone());
    }
    Ok(new_rel)
}

/// Rename a robot everywhere it matters: project, joint-value keys,
/// scene selection, controllers folder on disk, and open tab paths.
fn rename_robot_in_project(
    state: &mut AppState,
    scene_robots: &mut SceneRobots,
    values: &mut JointValues,
    selection: &mut SceneSelection,
    old_name: &str,
    new_name_raw: &str,
) -> Result<(), String> {
    let new_name = new_name_raw.trim();
    if new_name.is_empty() {
        return Err("Robot name is empty.".to_string());
    }
    if new_name == old_name {
        return Ok(());
    }
    if state.project.robots.iter().any(|r| r.name == new_name) {
        return Err(format!("Another robot is already named '{new_name}'."));
    }
    let Some(robot) = state.project.robots.iter_mut().find(|r| r.name == old_name) else {
        return Err(format!("Robot '{old_name}' no longer exists."));
    };
    robot.name = new_name.to_string();

    let old_stem = stem_of_name(old_name);
    let new_stem = stem_of_name(new_name);
    if old_stem != new_stem {
        let old_dir = controllers_dir(state).join(&old_stem);
        let new_dir = controllers_dir(state).join(&new_stem);
        if old_dir.exists() && !new_dir.exists() {
            let _ = std::fs::create_dir_all(controllers_dir(state));
            let _ = std::fs::rename(&old_dir, &new_dir);
        }
        let old_prefix = format!("controllers/{old_stem}/");
        let new_prefix = format!("controllers/{new_stem}/");
        for tab in &mut state.ui_state.program_tabs {
            if let Some(rest) = tab.strip_prefix(&old_prefix) {
                *tab = format!("{new_prefix}{rest}");
            }
        }
        if let Some(selected) = &mut state.ui_state.program_selected {
            if let Some(rest) = selected.strip_prefix(&old_prefix).map(|s| s.to_string()) {
                *selected = format!("{new_prefix}{rest}");
            }
        }
    }

    let old_prefix = format!("{old_name}/");
    let new_prefix = format!("{new_name}/");
    let remapped: HashMap<String, f32> = values
        .positions
        .iter()
        .map(|(k, v)| {
            if let Some(rest) = k.strip_prefix(&old_prefix) {
                (format!("{new_prefix}{rest}"), *v)
            } else {
                (k.clone(), *v)
            }
        })
        .collect();
    values.positions = remapped;

    if selection.robot.as_deref() == Some(old_name) {
        selection.robot = Some(new_name.to_string());
    }
    state.dirty = true;
    refresh_scene(state, scene_robots, values);
    refresh_programs(state);
    Ok(())
}

/// Delete a robot, its controllers folder, its joint values, and any
/// open editor tabs pointing at its controllers.
fn delete_robot_from_project(
    state: &mut AppState,
    scene_robots: &mut SceneRobots,
    values: &mut JointValues,
    selection: &mut SceneSelection,
    name: &str,
) {
    let Some(pos) = state.project.robots.iter().position(|r| r.name == name) else {
        return;
    };
    let robot = state.project.robots.remove(pos);
    let stem = stem_of_name(&robot.name);
    let robot_dir = controllers_dir(state).join(&stem);
    if robot_dir.exists() {
        let _ = std::fs::remove_dir_all(&robot_dir);
    }
    values.positions.retain(|k, _| !k.starts_with(&format!("{name}/")));
    if selection.robot.as_deref() == Some(name) {
        selection.clear();
    }
    let prefix = format!("controllers/{stem}/");
    let closing: Vec<String> = state
        .ui_state
        .program_tabs
        .iter()
        .filter(|t| t.starts_with(&prefix))
        .cloned()
        .collect();
    for rel in &closing {
        close_program_tab(state, rel);
    }
    state.dirty = true;
    refresh_scene(state, scene_robots, values);
    refresh_programs(state);
    state.log(
        LogLevel::Warning,
        format!("Deleted robot '{name}' and its controllers."),
    );
}

/// Export a robot as a URDF file via a save dialog.
fn export_robot_action(state: &mut AppState, robot_name: &str) {
    let Some(robot) = state
        .project
        .robots
        .iter()
        .find(|r| r.name == robot_name)
        .cloned()
    else {
        state.log(LogLevel::Error, format!("Robot '{robot_name}' not found to export."));
        return;
    };
    let stem = stem_of_name(&robot.name);
    let picked = rfd::FileDialog::new()
        .set_file_name(format!("{stem}.urdf"))
        .add_filter("URDF robot", &["urdf"])
        .save_file();
    let Some(path) = picked else {
        state.log(LogLevel::Info, "Export cancelled.");
        return;
    };
    let xml = engineer_core::export_robot_urdf(&robot);
    match std::fs::write(&path, xml) {
        Ok(()) => state.log(
            LogLevel::Info,
            format!("Exported robot '{robot_name}' to {}.", path.display()),
        ),
        Err(e) => state.log(
            LogLevel::Error,
            format!("Could not export robot '{robot_name}': {e}"),
        ),
    }
}

/// Draw the Create Controller wizard (language + file name), if open.
fn draw_controller_wizard(ctx: &egui::Context, app_state: &mut AppState) {
    let Some(mut wizard) = app_state.controller_wizard.take() else {
        return;
    };
    let mut keep_open = true;
    let mut create_requested = false;

    egui::Window::new("Create controller")
        .id(egui::Id::new("create_controller_wizard"))
        .resizable(false)
        .default_width(360.0)
        .show(ctx, |ui| {
            ui.label(format!("Robot: {}", wizard.robot));
            ui.add_space(4.0);
            ui.weak("Programming language:");
            for (language, label) in [
                (SourceLanguage::Cpp, "C++"),
                (SourceLanguage::C, "C"),
                (SourceLanguage::Python, "Python"),
                (SourceLanguage::Rust, "Rust"),
            ] {
                if ui.selectable_label(wizard.language == language, label).clicked() {
                    wizard.language = language;
                    wizard.file_name =
                        format!("{}.{}", stem_of_name(&wizard.robot), language.extension());
                    wizard.error = None;
                }
            }
            ui.add_space(4.0);
            ui.label("File name:");
            ui.add(egui::TextEdit::singleline(&mut wizard.file_name).desired_width(280.0));
            ui.weak("Saved under programs/controllers/<robot>/ and opened in a new editor tab.");
            if let Some(error) = &wizard.error {
                ui.colored_label(ui.visuals().warn_fg_color, error);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Create").clicked() {
                    create_requested = true;
                }
                if ui.button("Cancel").clicked() {
                    keep_open = false;
                }
            });
        });

    if create_requested {
        match create_controller_file(app_state, &wizard.robot, wizard.language, &wizard.file_name) {
            Ok(rel) => {
                keep_open = false;
                refresh_programs(app_state);
                open_program_tab(app_state, &rel);
                app_state.log(
                    LogLevel::Info,
                    format!("Created controller '{rel}' for robot '{}'.", wizard.robot),
                );
            }
            Err(e) => wizard.error = Some(e),
        }
    }
    if keep_open {
        app_state.controller_wizard = Some(wizard);
    }
}

/// Draw the rename prompt dialog (robot or controller), if open.
fn draw_prompt_dialog(
    ctx: &egui::Context,
    app_state: &mut AppState,
    scene_robots: &mut SceneRobots,
    values: &mut JointValues,
    selection: &mut SceneSelection,
) {
    let Some(mut dialog) = app_state.prompt_dialog.take() else {
        return;
    };
    let mut keep_open = true;
    let mut save_requested = false;
    let title = match dialog.kind {
        PromptKind::RenameRobot => "Rename robot",
        PromptKind::RenameController => "Rename controller",
    };

    egui::Window::new(title)
        .id(egui::Id::new("rename_prompt"))
        .resizable(false)
        .default_width(320.0)
        .show(ctx, |ui| {
            ui.label(match dialog.kind {
                PromptKind::RenameRobot => "New robot name:",
                PromptKind::RenameController => "New file name:",
            });
            let response =
                ui.add(egui::TextEdit::singleline(&mut dialog.text).desired_width(260.0));
            if response.lost_focus()
                && ui.input(|i| i.key_pressed(egui::Key::Enter))
            {
                save_requested = true;
            }
            if let Some(error) = &dialog.error {
                ui.colored_label(ui.visuals().warn_fg_color, error);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    save_requested = true;
                }
                if ui.button("Cancel").clicked() {
                    keep_open = false;
                }
            });
        });

    if save_requested {
        let result = match dialog.kind {
            PromptKind::RenameRobot => rename_robot_in_project(
                app_state,
                scene_robots,
                values,
                selection,
                &dialog.target,
                &dialog.text,
            )
            .map(|()| {
                app_state.log(
                    LogLevel::Info,
                    format!("Renamed robot '{}' to '{}'.", dialog.target, dialog.text.trim()),
                );
            }),
            PromptKind::RenameController => rename_controller_file(
                app_state,
                &dialog.target,
                &dialog.text,
            )
            .map(|new_rel| {
                refresh_programs(app_state);
                select_program(app_state, &new_rel);
                app_state.log(
                    LogLevel::Info,
                    format!("Renamed controller to '{new_rel}'."),
                );
            }),
        };
        match result {
            Ok(()) => keep_open = false,
            Err(e) => dialog.error = Some(e),
        }
    }
    if keep_open {
        app_state.prompt_dialog = Some(dialog);
    }
}

fn build_settings_model(state: &AppState) -> SettingsModel {
    let (mode, accent_hex, intensity) = effective_appearance(state);
    SettingsModel {
        page: engineer_ui::SettingsPage::General,
        search: String::new(),
        mode,
        accent_hex,
        intensity,
        density: state.ui_prefs.density,
        grid_contrast: state.ui_prefs.grid_contrast,
        selection_outline: state.ui_prefs.selection_outline,
        overlay_opacity: state.ui_prefs.overlay_opacity,
        rendering_quality: state.ui_prefs.rendering_quality,
        textured_materials: state.ui_prefs.textured_materials,
        domains: state.ui_prefs.domain_enabled,
        mujoco_timestep: state.ui_prefs.mujoco.timestep,
        mujoco_iterations: state.ui_prefs.mujoco.iterations,
        use_project_appearance: state.ui_prefs.use_project_appearance,
        editing_project: state.ui_prefs.use_project_appearance,
        ai_provider: state.ui_prefs.assistant.provider.clone(),
        ai_base_url: state.ui_prefs.assistant.base_url.clone(),
        ai_model: state.ui_prefs.assistant.model.clone(),
        ai_api_key: state.ui_prefs.assistant.api_key.clone(),
        ai_permission: state.ui_prefs.assistant.permission.clone(),
        ai_key_from_env: std::env::var("ENGINEER_AI_API_KEY")
            .map(|k| !k.trim().is_empty())
            .unwrap_or(false),
        panel_left: state.ui_state.layout.left_open,
        panel_right: state.ui_state.layout.right_open,
        panel_bottom: state.ui_state.layout.bottom_open,
        profiles: list_profiles(),
        profile_name: String::new(),
        selected_profile: None,
    }
}

/// Full preferences snapshot of a model (for saving profiles).
fn prefs_from_model(model: &SettingsModel) -> UiPreferences {
    UiPreferences {
        mode: model.mode,
        accent_hex: model.accent_hex.clone(),
        intensity: model.intensity,
        density: model.density,
        use_project_appearance: model.use_project_appearance,
        grid_contrast: model.grid_contrast,
        selection_outline: model.selection_outline,
        overlay_opacity: model.overlay_opacity,
        rendering_quality: model.rendering_quality,
        textured_materials: model.textured_materials,
        domain_enabled: model.domains,
        mujoco: engineer_ui::MujocoSettings {
            timestep: model.mujoco_timestep,
            iterations: model.mujoco_iterations,
        },
        assistant: assistant_prefs_from_model(model),
    }
    .clamp()
}

/// Map the Preferences model to the assistant preferences.
fn assistant_prefs_from_model(model: &SettingsModel) -> engineer_ui::AssistantPrefs {
    engineer_ui::AssistantPrefs {
        provider: model.ai_provider.clone(),
        base_url: model.ai_base_url.clone(),
        model: model.ai_model.clone(),
        api_key: model.ai_api_key.clone(),
        permission: model.ai_permission.clone(),
    }
}

/// Copy a loaded profile's values into the dialog model (preview only).
fn apply_profile_to_model(model: &mut SettingsModel, prefs: &UiPreferences) {
    model.mode = prefs.mode;
    model.accent_hex = prefs.accent_hex.clone();
    model.intensity = prefs.intensity;
    model.density = prefs.density;
    model.grid_contrast = prefs.grid_contrast;
    model.selection_outline = prefs.selection_outline;
    model.overlay_opacity = prefs.overlay_opacity;
    model.rendering_quality = prefs.rendering_quality;
    model.textured_materials = prefs.textured_materials;
    model.domains = prefs.domain_enabled;
    model.mujoco_timestep = prefs.mujoco.timestep;
    model.mujoco_iterations = prefs.mujoco.iterations;
    model.use_project_appearance = prefs.use_project_appearance;
    model.ai_provider = prefs.assistant.provider.clone();
    model.ai_base_url = prefs.assistant.base_url.clone();
    model.ai_model = prefs.assistant.model.clone();
    model.ai_api_key = prefs.assistant.api_key.clone();
    model.ai_permission = prefs.assistant.permission.clone();
    model.ai_key_from_env = std::env::var("ENGINEER_AI_API_KEY")
        .map(|k| !k.trim().is_empty())
        .unwrap_or(false);
}

/// Draw the Preferences dialog with Apply/OK/Cancel semantics.
/// The model lives in `AppState` while open; Cancel discards it.
fn draw_settings_window(
    ctx: &egui::Context,
    app_state: &mut AppState,
    viewport_settings: &mut ViewportSettings,
    scene_robots: &mut SceneRobots,
) {
    let Some(mut model) = app_state.settings_model.take() else { return };
    let mut settings_open = app_state.settings_open;
    let mut action = SettingsAction::None;

    // Open centred on screen (and movable/resizable afterwards) so the
    // dialog never spawns half off-screen on small displays.
    let centred = ctx.viewport_rect().center() - egui::vec2(380.0, 260.0);
    egui::Window::new("Preferences")
        .id(egui::Id::new("settings_window"))
        .open(&mut settings_open)
        .resizable(true)
        .default_pos(centred)
        .default_width(760.0)
        .default_height(520.0)
        .min_width(560.0)
        .min_height(380.0)
        .show(ctx, |ui| {
            action = ui_draw_settings(ui, &mut model);
        });

    let mut discard = !settings_open;
    match action {
        SettingsAction::Apply | SettingsAction::ResetLayout => {
            apply_settings_model(app_state, &model);
            *viewport_settings = viewport_settings_from_prefs(&app_state.ui_prefs);
            sync_textured(app_state, scene_robots);
            if matches!(action, SettingsAction::ResetLayout) {
                app_state.ui_state.layout = LayoutState::default().clamp();
            }
            app_state.settings_model = Some(model);
        }
        SettingsAction::Ok => {
            apply_settings_model(app_state, &model);
            *viewport_settings = viewport_settings_from_prefs(&app_state.ui_prefs);
            sync_textured(app_state, scene_robots);
            discard = true;
        }
        SettingsAction::Cancel => {
            discard = true;
        }
        SettingsAction::SaveProfile(name) => {
            let prefs = prefs_from_model(&model);
            match save_profile(&name, &prefs) {
                Ok(()) => {
                    app_state.log(LogLevel::Info, format!("Saved preferences profile '{name}'."));
                    model.profiles = list_profiles();
                    model.selected_profile = Some(name);
                }
                Err(e) => app_state.log(LogLevel::Error, format!("Could not save profile: {e}")),
            }
            app_state.settings_model = Some(model);
        }
        SettingsAction::LoadProfile(name) => {
            match load_profile(&name) {
                Ok(prefs) => {
                    apply_profile_to_model(&mut model, &prefs);
                    model.selected_profile = Some(name);
                    app_state.log(LogLevel::Info, "Profile loaded into Preferences (Apply to use it).");
                }
                Err(e) => app_state.log(LogLevel::Error, format!("Could not load profile: {e}")),
            }
            app_state.settings_model = Some(model);
        }
        SettingsAction::ImportProfile => {
            app_state.settings_model = Some(model);
            match rfd::FileDialog::new()
                .add_filter("Engineer preferences", &["json"])
                .pick_file()
            {
                Some(path) => match std::fs::read_to_string(&path)
                    .map_err(|e| e.to_string())
                    .and_then(|text| {
                        serde_json::from_str::<UiPreferences>(&text).map_err(|e| e.to_string())
                    }) {
                    Ok(prefs) => {
                        if let Some(model) = app_state.settings_model.as_mut() {
                            apply_profile_to_model(model, &prefs.clamp());
                        }
                        app_state.log(LogLevel::Info, format!("Imported preferences from {}.", path.display()));
                    }
                    Err(e) => app_state.log(
                        LogLevel::Error,
                        format!("Could not import preferences: {e}"),
                    ),
                },
                None => {}
            }
        }
        SettingsAction::None => {
            if !discard {
                app_state.settings_model = Some(model);
            }
        }
    }

    if discard {
        app_state.settings_model = None;
        app_state.settings_open = false;
    } else {
        app_state.settings_open = settings_open;
    }
}

/// Push the textured-materials flag into the scene (rebuilds materials).
fn sync_textured(app_state: &AppState, scene_robots: &mut SceneRobots) {
    if scene_robots.textured != app_state.ui_prefs.textured_materials {
        scene_robots.textured = app_state.ui_prefs.textured_materials;
        scene_robots.set(
            app_state.project.robots.clone(),
            app_state.mesh_library.clone(),
        );
    }
}

/// Store the model's appearance in the destination selected by the
/// model's *final* override state.
///
/// The destination must follow `model.use_project_appearance` as left by
/// the user in the dialog — not the source snapshot taken when the dialog
/// opened (`editing_project`). Otherwise, toggling the override on in the
/// dialog writes the edits to application prefs while
/// `effective_appearance` then reads the (stale) project values, so the
/// user's edits silently vanish. Symmetrically, toggling it off writes
/// the visible values to application prefs and leaves the project intact.
fn store_appearance_from_model(app_state: &mut AppState, model: &SettingsModel) {
    if model.use_project_appearance {
        app_state.project.appearance.mode = model.mode;
        app_state.project.appearance.accent_hex = model.accent_hex.clone();
        app_state.project.appearance.intensity = model.intensity;
        app_state.dirty = true;
    } else {
        app_state.ui_prefs.mode = model.mode;
        app_state.ui_prefs.accent_hex = model.accent_hex.clone();
        app_state.ui_prefs.intensity = model.intensity;
    }
}

/// Write a settings edit back to its source (project or preferences),
/// persist preferences, and refresh the effective theme tokens.
fn apply_settings_model(app_state: &mut AppState, model: &SettingsModel) {
    store_appearance_from_model(app_state, model);
    app_state.ui_prefs.density = model.density;
    app_state.ui_prefs.grid_contrast = model.grid_contrast;
    app_state.ui_prefs.selection_outline = model.selection_outline;
    app_state.ui_prefs.overlay_opacity = model.overlay_opacity;
    app_state.ui_prefs.rendering_quality = model.rendering_quality;
    app_state.ui_prefs.textured_materials = model.textured_materials;
    app_state.ui_prefs.domain_enabled = model.domains;
    app_state.ui_prefs.mujoco = engineer_ui::MujocoSettings {
        timestep: model.mujoco_timestep,
        iterations: model.mujoco_iterations,
    };
    app_state.ui_prefs.use_project_appearance = model.use_project_appearance;
    app_state.ui_prefs.assistant = assistant_prefs_from_model(model);
    app_state.ui_state.layout.left_open = model.panel_left;
    app_state.ui_state.layout.right_open = model.panel_right;
    app_state.ui_state.layout.bottom_open = model.panel_bottom;
    app_state.ui_prefs = app_state.ui_prefs.clone().clamp();
    save_ui_prefs(&app_state.ui_prefs);
    refresh_tokens(app_state);
}

/// Resolve a possibly-relative path against the current directory and
/// lexical-normalize `.`/`..` components (no filesystem canon needed
/// beyond existence checks by callers).
pub(crate) fn absolutize(path: &Path) -> PathBuf {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    };
    let mut normalized = PathBuf::new();
    for component in joined.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

/// Start a background compile of the selected program.
/// `run_after` starts the program when the build succeeds.
fn start_build(app_state: &mut AppState, build_job: &mut BuildJob, run_after: bool) {
    let Some(selected) = app_state.ui_state.program_selected.clone() else {
        app_state.log(LogLevel::Warning, "No program file selected to build.");
        return;
    };
    start_build_for(app_state, build_job, &selected, run_after);
}

/// Start a background compile of an arbitrary program (path relative to
/// the programs root, or absolute). Agent tools use this so they can
/// compile without changing the user's editor selection.
pub(crate) fn start_build_for(
    app_state: &mut AppState,
    build_job: &mut BuildJob,
    rel_path: &str,
    run_after: bool,
) {
    let dir = programs_dir(app_state);
    let source = resolve_program_path(app_state, rel_path);
    let out_dir = dir.join("build");
    // Language + SDK include dir follow the file extension.
    let (language, sdk_subdir) =
        match source.extension().and_then(|x| x.to_str()) {
            Some("c") => (SourceLanguage::C, "sdk/c"),
            Some("py") => (SourceLanguage::Python, "sdk/python"),
            Some("rs") => (SourceLanguage::Rust, "sdk/rust"),
            _ => (SourceLanguage::Cpp, "sdk/cpp"),
        };
    let include_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../").join(sdk_subdir);
    let (tx, rx) = std::sync::mpsc::channel::<BuildOutcome>();
    std::thread::spawn(move || {
        let outcome = build_program(language, &source, &out_dir, &include_dir);
        let _ = tx.send(outcome);
    });
    build_job.rx = Some(Mutex::new(rx));
    build_job.run_after = run_after;
    app_state.program_status = "Building…".to_string();
}

/// Spawn a compiled program and its runtime thread. Joint values and
/// program logs stream back through `RunState` events (see `poll_jobs`).
fn start_run(app_state: &mut AppState, run_state: &mut RunState, exe: PathBuf) {
    if run_state.events.is_some() {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel::<ProgEvent>();
    let stop = Arc::new(AtomicBool::new(false));
    let robots = app_state.project.robots.clone();
    let cwd = absolutize(&programs_dir(app_state));
    // The build output path may be relative (programs/cpp/build/<name>);
    // resolving it against the process cwd BEFORE setting the child's
    // cwd avoids the programs/cpp/programs/cpp double-prefix bug.
    let exe = absolutize(&exe);
    if !exe.exists() {
        app_state.log(
            LogLevel::Error,
            format!("Program binary not found: {} (build it first)", exe.display()),
        );
        app_state.program_status = "Binary not found (build first).".to_string();
        return;
    }
    run_state.stop = Some(Arc::clone(&stop));
    std::thread::spawn(move || {
        let spawned = Command::new(&exe)
            .current_dir(&cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn();
        let mut child = match spawned {
            Ok(c) => c,
            Err(e) => {
                let _ = tx.send(ProgEvent::Logs(vec![format!(
                    "Could not start program '{}': {e}",
                    exe.display()
                )]));
                let _ = tx.send(ProgEvent::Exited(-1));
                return;
            }
        };
        let stdin = child.stdin.take();
        let stdout = BufReader::new(child.stdout.take().expect("piped stdout"));

        // One runtime shared by the reader (child protocol) and the
        // stepper (physics) through a mutex. Stepping advances on wall
        // clock and does NOT depend on the child printing, so an animation
        // loop runs even if the program is silent; the reader answers the
        // child's requests and streams its logs.
        let runtime = Arc::new(Mutex::new(ProgrammingRuntime::new(robots)));
        let stdin = Arc::new(Mutex::new(stdin));

        // Reader thread: read lines the child writes, answer them on
        // stdin, forward any host logs back to the UI.
        let reader_runtime = Arc::clone(&runtime);
        let reader_stdin = Arc::clone(&stdin);
        let reader_tx = tx.clone();
        let reader_stop = Arc::clone(&stop);
        let reader_handle = std::thread::spawn(move || {
            for line in stdout.lines() {
                if reader_stop.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(line) = line else { break };
                let response = {
                    let mut rt = reader_runtime.lock().expect("runtime lock");
                    rt.handle_line(&line)
                };
                let logs = {
                    let mut rt = reader_runtime.lock().expect("runtime lock");
                    rt.take_logs()
                };
                if !logs.is_empty() {
                    let _ = reader_tx.send(ProgEvent::Logs(logs));
                }
                // Write under the lock WITHOUT taking the handle: taking
                // it would drop ChildStdin after the first response and
                // close the child's pipe (the "does not animate" bug).
                let mut guard = match reader_stdin.lock() {
                    Ok(g) => g,
                    Err(p) => p.into_inner(),
                };
                let write_ok = match guard.as_mut() {
                    Some(stdin) => {
                        writeln!(stdin, "{response}").is_ok() && stdin.flush().is_ok()
                    }
                    None => false,
                };
                if !write_ok {
                    break;
                }
            }
        });

        // Stepper thread: advance physics at ~60 Hz and stream joint
        // values + logs to the UI on every tick.
        let stepper_runtime = Arc::clone(&runtime);
        let stepper_tx = tx.clone();
        let stepper_stop = Arc::clone(&stop);
        let stepper_handle = std::thread::spawn(move || {
            let mut last = std::time::Instant::now();
            while !stepper_stop.load(Ordering::SeqCst) {
                let now = std::time::Instant::now();
                let dt = now.duration_since(last).as_secs_f32().min(0.1);
                last = now;
                let (snapshot, logs) = {
                    let mut rt = stepper_runtime.lock().expect("runtime lock");
                    rt.step(dt);
                    (rt.joint_values(), rt.take_logs())
                };
                let _ = stepper_tx.send(ProgEvent::Values(snapshot));
                if !logs.is_empty() {
                    let _ = stepper_tx.send(ProgEvent::Logs(logs));
                }
                std::thread::sleep(std::time::Duration::from_millis(16));
            }
        });

        // Supervise the child: poll for exit, and kill it when Stop is
        // pressed. (Blocking in wait() here would hang forever on a
        // looping program, which is exactly what animation programs do.)
        let code = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status.code().unwrap_or(-1),
                Ok(None) => {
                    if stop.load(Ordering::SeqCst) {
                        let _ = child.kill();
                        break child
                            .wait()
                            .map(|s| s.code().unwrap_or(-1))
                            .unwrap_or(-1);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                Err(_) => break -1,
            }
        };
        stop.store(true, Ordering::SeqCst);
        let _ = reader_handle.join();
        let _ = stepper_handle.join();
        let _ = tx.send(ProgEvent::Exited(code));
    });
    run_state.events = Some(Mutex::new(rx));
    app_state.program_running = true;
    app_state.program_status = "Running…".to_string();
}

/// Poll build/run job channels and apply results to app state.
fn poll_jobs(
    mut app_state: ResMut<AppState>,
    mut build_job: ResMut<BuildJob>,
    mut run_state: ResMut<RunState>,
    mut values: ResMut<JointValues>,
) {
    // Build completion.
    let build_result = build_job
        .rx
        .as_ref()
        .map(|rx| rx.lock().expect("build rx lock").try_recv());
    match build_result {
        Some(Ok(outcome)) => {
            let run_after = build_job.run_after;
            build_job.rx = None;
            build_job.run_after = false;
            if outcome.success {
                app_state.program_status = "Build succeeded.".to_string();
                app_state.log(LogLevel::Info, "Program built successfully.");
                if run_after {
                    if let Some(exe) = outcome.output_path.clone() {
                        start_run(&mut app_state, &mut run_state, exe);
                    }
                }
            } else {
                app_state.program_status = "Build failed (see console).".to_string();
                for line in outcome.diagnostics.lines() {
                    app_state.log(LogLevel::Error, line.to_string());
                }
            }
        }
        Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
            build_job.rx = None;
        }
        _ => {}
    }

    // Program events.
    let mut events: Vec<ProgEvent> = Vec::new();
    if let Some(rx) = &run_state.events {
        let guard = rx.lock().expect("run events lock");
        while let Ok(event) = guard.try_recv() {
            events.push(event);
        }
    }
    for event in events {
        match event {
            ProgEvent::Values(snapshot) => {
                for (key, value) in snapshot {
                    values.positions.insert(key, value);
                }
            }
            ProgEvent::Logs(lines) => {
                for line in lines {
                    app_state.log(LogLevel::Info, line);
                }
            }
            ProgEvent::Exited(code) => {
                // A killed looping program reports code -1/None; that is
                // a normal Stop, not an error.
                let was_stopped = run_state
                    .stop
                    .as_ref()
                    .map(|s| s.load(Ordering::SeqCst))
                    .unwrap_or(false);
                run_state.events = None;
                run_state.stop = None;
                app_state.program_running = false;
                if code == 0 {
                    app_state.program_status = "Exited (0).".to_string();
                    app_state.log(LogLevel::Info, "Program exited successfully.");
                } else if was_stopped {
                    app_state.program_status = "Stopped.".to_string();
                    app_state.log(LogLevel::Info, "Program stopped.");
                } else {
                    app_state.program_status = format!("Exited ({code}).");
                    app_state.log(LogLevel::Error, format!("Program exited with code {code}."));
                }
            }
        }
    }
}

/// Persist layout only when it changed.
fn persist_layout_on_change(app_state: Res<AppState>, mut last_saved: Local<Option<LayoutState>>) {
    let layout = app_state.ui_state.layout.clone();
    if last_saved.as_ref() != Some(&layout) {
        save_layout(&layout);
        *last_saved = Some(layout);
    }
}

/// Advance the playhead by `dt` seconds, wrapping at the end (looping preview).
pub fn advance_time(time: f64, dt: f64, duration: f64) -> f64 {
    if duration <= 0.0 {
        return 0.0;
    }
    (time + dt).rem_euclid(duration)
}

/// Write the timeline sample at `time` into the joint values.
pub fn apply_timeline_sample(
    timeline: &engineer_core::Timeline,
    time: f64,
    values: &mut JointValues,
) {
    for (key, value) in timeline.sample(time) {
        values.positions.insert(key, value);
    }
}

/// Advance playback and drive joint values from the timeline.
fn playback_timeline(
    time: Res<Time>,
    mut app_state: ResMut<AppState>,
    mut values: ResMut<JointValues>,
) {
    if !app_state.timeline_playing {
        return;
    }
    let duration = app_state.project.timeline.duration();
    if duration <= 0.0 {
        app_state.timeline_playing = false;
        return;
    }
    let dt = time.delta_secs_f64() * app_state.timeline_speed as f64;
    app_state.timeline_time = advance_time(app_state.timeline_time, dt, duration);
    let at = app_state.timeline_time;
    apply_timeline_sample(&app_state.project.timeline, at, &mut values);
}

fn apply_timeline_command(
    command: TimelineCommand,
    app_state: &mut AppState,
    values: &mut JointValues,
) {
    match command {
        TimelineCommand::TogglePlay => {
            if app_state.project.timeline.is_empty() {
                app_state.log(
                    LogLevel::Warning,
                    "Nothing to play yet. Pose the joints and add a keyframe first.",
                );
            } else {
                app_state.timeline_playing = !app_state.timeline_playing;
            }
        }
        TimelineCommand::Stop => {
            app_state.timeline_playing = false;
            app_state.timeline_time = 0.0;
            apply_timeline_sample(&app_state.project.timeline, 0.0, values);
        }
        TimelineCommand::Scrub(t) => {
            let duration = app_state.project.timeline.duration();
            app_state.timeline_time = t.clamp(0.0, duration.max(0.0));
            let at = app_state.timeline_time;
            apply_timeline_sample(&app_state.project.timeline, at, values);
        }
        TimelineCommand::AddKeyframe => {
            let snapshot: HashMap<String, f32> = app_state
                .project
                .robots
                .iter()
                .flat_map(|robot| robot.movable_joints().into_iter().map(|j| (format!("{}/{}", robot.name, j.name), values.get(&robot.name, &j.name))))
                .collect();
            if snapshot.is_empty() {
                app_state.log(LogLevel::Warning, "No movable joints to keyframe. Load a robot first.");
            } else {
                let at = app_state.timeline_time;
                app_state.project.timeline.add(at, snapshot);
                app_state.dirty = true;
                app_state.log(LogLevel::Info, format!("Keyframe added at {at:.2}s."));
            }
        }
        TimelineCommand::RemoveKeyframe(t) => {
            if app_state.project.timeline.remove(t) {
                app_state.dirty = true;
                let at = app_state.timeline_time;
                apply_timeline_sample(&app_state.project.timeline, at, values);
                app_state.log(LogLevel::Info, format!("Keyframe at {t:.2}s removed."));
            }
        }
        TimelineCommand::SetSpeed(speed) => {
            app_state.timeline_speed = speed.clamp(0.1, 3.0);
        }
    }
}

/// The robot/link IK currently targets: the stored selection if it exists,
/// else the first robot and its last link.
fn effective_ik_setup(app_state: &AppState) -> Option<(String, String)> {
    let robot = app_state
        .project
        .robots
        .iter()
        .find(|r| r.name == app_state.ik_robot)
        .or_else(|| app_state.project.robots.first())?;
    let link = if robot.link(&app_state.ik_link).is_some() {
        app_state.ik_link.clone()
    } else {
        robot.links.last()?.name.clone()
    };
    Some((robot.name.clone(), link))
}

fn ik_view_for(app_state: &AppState) -> IkView {
    match effective_ik_setup(app_state) {
        Some((robot_name, link)) => {
            let robot = app_state
                .project
                .robots
                .iter()
                .find(|r| r.name == robot_name)
                .expect("setup robot exists");
            IkView {
                enabled: app_state.ik_enabled,
                robot: robot_name,
                links: robot.links.iter().map(|l| l.name.clone()).collect(),
                link,
                target: app_state.ik_target,
                residual: app_state.ik_residual,
                converged: app_state.ik_converged,
            }
        }
        None => IkView {
            enabled: app_state.ik_enabled,
            ..Default::default()
        },
    }
}

/// Current world (robot-local) position of a link under `values`.
fn current_link_position(
    app_state: &AppState,
    values: &JointValues,
    robot_name: &str,
    link: &str,
) -> Option<Vec3> {
    let robot = app_state.project.robots.iter().find(|r| r.name == robot_name)?;
    let transforms =
        engineer_core::forward_kinematics(robot, &values.for_robot(robot_name)).ok()?;
    transforms.get(link).map(|m| m.transform_point3(Vec3::ZERO))
}

/// Run the IK solver once; writes joint values and stores the outcome.
fn run_ik_solve(app_state: &mut AppState, values: &mut JointValues) -> Option<(bool, f32)> {
    let (robot_name, link) = effective_ik_setup(app_state)?;
    let robot = app_state
        .project
        .robots
        .iter()
        .find(|r| r.name == robot_name)?
        .clone();
    let initial = values.for_robot(&robot_name);
    let target = Vec3::from_array(app_state.ik_target);
    match solve_ik_position(&robot, &initial, &link, target, &IkConfig::default()) {
        Ok(result) => {
            for (joint, value) in &result.values {
                values.positions.insert(JointValues::key(&robot_name, joint), *value);
            }
            app_state.ik_residual = Some(result.residual);
            app_state.ik_converged = result.converged;
            app_state.dirty = true;
            if result.converged {
                app_state.log(
                    LogLevel::Info,
                    format!("IK reached the target (residual {:.4} m).", result.residual),
                );
            } else {
                app_state.log(
                    LogLevel::Warning,
                    format!("IK could not reach the target (residual {:.3} m).", result.residual),
                );
            }
            Some((result.converged, result.residual))
        }
        Err(e) => {
            app_state.log(LogLevel::Error, format!("IK failed: {e}"));
            None
        }
    }
}

fn apply_ik_command(command: IkCommand, app_state: &mut AppState, values: &mut JointValues) {
    match command {
        IkCommand::SetEnabled(enabled) => {
            app_state.ik_enabled = enabled;
            if enabled {
                if let Some((robot, link)) = effective_ik_setup(app_state) {
                    app_state.ik_robot = robot.clone();
                    app_state.ik_link = link.clone();
                    // Seed the target at the link's current position so the
                    // gizmo starts where the tool already is.
                    if let Some(pos) = current_link_position(app_state, values, &robot, &link) {
                        app_state.ik_target = pos.to_array();
                    }
                }
            }
        }
        IkCommand::SetLink(link) => {
            app_state.ik_link = link;
            app_state.ik_residual = None;
            if let Some((robot, effective)) = effective_ik_setup(app_state) {
                if let Some(pos) = current_link_position(app_state, values, &robot, &effective) {
                    app_state.ik_target = pos.to_array();
                }
            }
        }
        IkCommand::SetTarget(target) => {
            app_state.ik_target = target;
        }
        IkCommand::Solve => {
            run_ik_solve(app_state, values);
        }
    }
}

/// Clamp a slider value through the named joint's own limits.
fn clamp_joint_value(project: &Project, key: &str, value: f32) -> f32 {
    let Some((robot_name, joint_name)) = key.split_once('/') else { return value };
    let Some(robot) = project.robots.iter().find(|r| r.name == robot_name) else { return value };
    let Some(joint) = robot.joint(joint_name) else { return value };
    joint.clamped(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn robot_names_are_made_unique() {
        let existing = vec![Robot { name: "arm".into(), ..Default::default() }];
        assert_eq!(unique_robot_name(&existing, "arm"), "arm_2");
        assert_eq!(unique_robot_name(&existing, "leg"), "leg");
        assert_eq!(unique_robot_name(&[], ""), "robot");
    }

    #[test]
    fn import_adds_the_robot_and_seeds_values() {
        let dir = std::env::temp_dir().join("engineer-import-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tiny.urdf");
        std::fs::write(
            &path,
            r#"<robot name="tiny">
  <link name="base"><visual><geometry><box size="0.1 0.1 0.1"/></geometry></visual></link>
  <link name="tip"><visual><geometry><sphere radius="0.05"/></geometry></visual></link>
  <joint name="j1" type="revolute">
    <parent link="base"/><child link="tip"/>
    <axis xyz="0 0 1"/>
    <limit lower="-1" upper="1" effort="1" velocity="1"/>
  </joint>
</robot>"#,
        )
        .unwrap();

        let mut state = AppState::default();
        let diagnostics = import_urdf_into(&mut state, &path).expect("imports");
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(state.project.robots.len(), 1);

        let mut values = JointValues::default();
        values.seed_robot(&state.project.robots[0]);
        assert_eq!(values.get("tiny", "j1"), 0.0);

        // Second import of the same robot gets a fresh name and keys.
        import_urdf_into(&mut state, &path).unwrap();
        assert_eq!(state.project.robots[1].name, "tiny_2");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn generated_control_files_compile_in_all_languages() {
        let path = sample_robot_path().expect("sample_arm.urdf should exist");
        let report = import_urdf_file(&path).expect("sample arm imports");
        let robot = report.robot;
        let cases: [(SourceLanguage, &str, String, &str, &str); 4] = [
            (
                SourceLanguage::Cpp,
                "sample_arm.cpp",
                control_file_for_robot(&robot),
                "sdk/cpp",
                GENERATED_MARKER,
            ),
            (
                SourceLanguage::C,
                "sample_arm.c",
                control_c_for_robot(&robot),
                "sdk/c",
                GENERATED_C_MARKER,
            ),
            (
                SourceLanguage::Python,
                "sample_arm.py",
                control_py_for_robot(&robot),
                "sdk/python",
                GENERATED_PY_MARKER,
            ),
            (
                SourceLanguage::Rust,
                "sample_arm.rs",
                control_rs_for_robot(&robot),
                "sdk/rust",
                GENERATED_RS_MARKER,
            ),
        ];

        let dir = std::env::temp_dir().join("engineer-control-file-test");
        std::fs::create_dir_all(&dir).unwrap();
        for (language, file_name, source, sdk_subdir, marker) in &cases {
            for joint in robot.movable_joints() {
                assert!(
                    source.contains(&format!("\"{}\"", joint.name)),
                    "{file_name} must reference joint {}",
                    joint.name
                );
            }
            assert!(source.contains(marker), "{file_name} must carry its marker");
            if engineer_core::find_compiler(*language).is_none() {
                continue; // shape checks above still ran
            }
            let src = dir.join(file_name);
            std::fs::write(&src, &source).expect("write generated source");
            let include_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../").join(sdk_subdir);
            let built = build_program(*language, &src, &dir, &include_dir);
            assert!(built.success, "{file_name}: diagnostics: {}", built.diagnostics);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn create_controller_writes_template_and_rejects_duplicates() {
        let dir = std::env::temp_dir().join("engineer-wizard-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut state = AppState::default();
        state.project_path = Some(dir.join("project.json"));
        let urdf = sample_robot_path().expect("sample_arm.urdf exists");
        import_urdf_into(&mut state, &urdf).expect("sample imports");

        let rel = create_controller_file(&mut state, "sample_arm", SourceLanguage::Python, "my_ctrl")
            .expect("creates");
        assert_eq!(rel, "controllers/sample_arm/my_ctrl.py");
        let content =
            std::fs::read_to_string(resolve_program_path(&state, &rel)).expect("reads back");
        assert!(content.contains(GENERATED_PY_MARKER), "{content}");
        assert!(content.contains("\"shoulder_yaw\""), "{content}");

        let dup = create_controller_file(&mut state, "sample_arm", SourceLanguage::Python, "my_ctrl.py");
        assert!(dup.unwrap_err().contains("already exists"));

        let bad = create_controller_file(&mut state, "sample_arm", SourceLanguage::Rust, "../evil");
        assert!(bad.is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rename_robot_moves_controllers_dir_values_and_tabs() {
        let dir = std::env::temp_dir().join("engineer-rename-robot-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut state = AppState::default();
        state.project_path = Some(dir.join("project.json"));
        let urdf = sample_robot_path().expect("sample_arm.urdf exists");
        import_urdf_into(&mut state, &urdf).expect("sample imports");
        let rel = create_controller_file(&mut state, "sample_arm", SourceLanguage::Cpp, "ctrl")
            .expect("creates");
        refresh_programs(&mut state);
        open_program_tab(&mut state, &rel);

        let mut scene = SceneRobots::default();
        let mut values = JointValues::default();
        values.seed_robot(&state.project.robots[0]);
        let mut selection = SceneSelection::default();
        selection.robot = Some("sample_arm".to_string());

        rename_robot_in_project(
            &mut state,
            &mut scene,
            &mut values,
            &mut selection,
            "sample_arm",
            "arm_mk2",
        )
        .expect("renames");

        assert_eq!(state.project.robots[0].name, "arm_mk2");
        assert!(resolve_program_path(&state, "controllers/arm_mk2/ctrl.cpp").exists());
        assert_eq!(
            state.ui_state.program_tabs,
            vec!["controllers/arm_mk2/ctrl.cpp".to_string()]
        );
        assert!(values.positions.keys().all(|k| k.starts_with("arm_mk2/")), "{:?}", values.positions.keys().collect::<Vec<_>>());
        assert_eq!(selection.robot.as_deref(), Some("arm_mk2"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_program_path_handles_legacy_and_relative_paths() {
        let mut state = AppState::default();
        state.project_path = Some(PathBuf::from("/tmp/engineer-proj/project.json"));
        assert_eq!(
            resolve_program_path(&state, "demo_arm.cpp"),
            PathBuf::from("/tmp/engineer-proj/programs/cpp/demo_arm.cpp")
        );
        assert_eq!(
            resolve_program_path(&state, "controllers/sample_arm/x.py"),
            PathBuf::from("/tmp/engineer-proj/programs/controllers/sample_arm/x.py")
        );
        assert_eq!(
            normalize_program_rel(&["cpp/demo_arm.cpp".to_string()], "demo_arm.cpp"),
            "cpp/demo_arm.cpp"
        );
    }

    #[test]
    fn agent_tools_move_joints_and_respect_disabled_domain() {
        let dir = std::env::temp_dir().join("engineer-agent-tools-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("programs/cpp")).unwrap();
        std::fs::write(dir.join("programs/cpp/demo_arm.cpp"), "int main() { return 0; }\n").unwrap();

        let mut state = AppState::default();
        state.project_path = Some(dir.join("project.json"));
        let urdf = sample_robot_path().expect("sample_arm.urdf exists");
        import_urdf_into(&mut state, &urdf).expect("sample imports");
        let mut values = JointValues::default();
        values.seed_robot(&state.project.robots[0]);
        let mut scene_robots = SceneRobots::default();
        let mut selection = SceneSelection::default();
        let mut run_state = RunState::default();
        let mut build_job = BuildJob::default();
        let mut transcript: Vec<(String, String)> = Vec::new();
        refresh_programs(&mut state);

        let call = engineer_agent::ToolCall {
            id: "t1".to_string(),
            name: "robot.set_joint".to_string(),
            arguments: serde_json::json!({
                "robot": "sample_arm",
                "joint": "shoulder_yaw",
                "value": 0.75,
            }),
        };
        let result = crate::agent_tools::run_tool(
            call, &mut state, &mut values, &mut scene_robots, &mut selection,
            &mut run_state, &mut build_job, &mut transcript,
        );
        assert_eq!(result["ok"], true, "{result}");
        assert!((values.get("sample_arm", "shoulder_yaw") - 0.75).abs() < 1e-6);
        assert!(transcript.iter().any(|(_, text)| text.contains("robot.set_joint")));

        // With kinematics disabled, the same tool returns structured disabled.
        state.ui_prefs.domain_enabled.kinematics = false;
        let call = engineer_agent::ToolCall {
            id: "t2".to_string(),
            name: "robot.set_joint".to_string(),
            arguments: serde_json::json!({
                "robot": "sample_arm",
                "joint": "shoulder_yaw",
                "value": 0.0,
            }),
        };
        let result = crate::agent_tools::run_tool(
            call, &mut state, &mut values, &mut scene_robots, &mut selection,
            &mut run_state, &mut build_job, &mut transcript,
        );
        assert_eq!(result["ok"], false, "{result}");
        assert_eq!(result["disabled"], true, "{result}");
        state.ui_prefs.domain_enabled.kinematics = true;

        // motor.get reads live motor state; program.run starts the real
        // build pipeline (and leaves a build job queued).
        let call = engineer_agent::ToolCall {
            id: "t3".to_string(),
            name: "motor.get".to_string(),
            arguments: serde_json::json!({"robot": "sample_arm", "joint": "shoulder_yaw"}),
        };
        let result = crate::agent_tools::run_tool(
            call, &mut state, &mut values, &mut scene_robots, &mut selection,
            &mut run_state, &mut build_job, &mut transcript,
        );
        assert_eq!(result["ok"], true, "{result}");
        assert_eq!(result["mode"], "position", "{result}");

        let call = engineer_agent::ToolCall {
            id: "t4".to_string(),
            name: "program.run".to_string(),
            arguments: serde_json::json!({"path": "demo_arm.cpp"}),
        };
        let result = crate::agent_tools::run_tool(
            call, &mut state, &mut values, &mut scene_robots, &mut selection,
            &mut run_state, &mut build_job, &mut transcript,
        );
        assert_eq!(result["ok"], true, "{result}");
        assert!(build_job.rx.is_some(), "program.run should queue a build");

        // scene.import_urdf goes through the real import pipeline.
        let call = engineer_agent::ToolCall {
            id: "t5".to_string(),
            name: "scene.import_urdf".to_string(),
            arguments: serde_json::json!({"path": urdf.to_string_lossy()}),
        };
        let before = state.project.robots.len();
        let result = crate::agent_tools::run_tool(
            call, &mut state, &mut values, &mut scene_robots, &mut selection,
            &mut run_state, &mut build_job, &mut transcript,
        );
        assert_eq!(result["ok"], true, "{result}");
        assert_eq!(state.project.robots.len(), before + 1, "{result}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn agent_permission_parks_gated_tools_until_approved() {
        let mut state = AppState::default();
        let urdf = sample_robot_path().expect("sample_arm.urdf exists");
        import_urdf_into(&mut state, &urdf).expect("sample imports");
        let mut values = JointValues::default();
        values.seed_robot(&state.project.robots[0]);
        let mut scene_robots = SceneRobots::default();
        let mut selection = SceneSelection::default();
        let mut run_state = RunState::default();
        let mut build_job = BuildJob::default();

        let (reply_tx, reply_rx) = std::sync::mpsc::channel();
        let request = engineer_agent::ToolRequest {
            call: engineer_agent::ToolCall {
                id: "p1".to_string(),
                name: "robot.set_joint".to_string(),
                arguments: serde_json::json!({
                    "robot": "sample_arm", "joint": "shoulder_yaw", "value": 0.9,
                }),
            },
            reply: reply_tx,
        };
        let parked = crate::agent::prompt_or_execute_tool(
            request, &mut state, &mut values, &mut scene_robots, &mut selection,
            &mut run_state, &mut build_job, "ask",
        );
        assert_eq!(parked["pending"], true, "{parked}");
        assert!(state.agent_session.pending.is_some());
        assert!((values.get("sample_arm", "shoulder_yaw") - 0.0).abs() < 1e-6,
            "gated tool must not execute before approval");

        crate::agent::resolve_pending_tool(
            &mut state, &mut values, &mut scene_robots, &mut selection,
            &mut run_state, &mut build_job, true,
        );
        assert!(state.agent_session.pending.is_none());
        let reply = reply_rx.try_recv().expect("approved tool replies");
        assert_eq!(reply["ok"], true, "{reply}");
        assert!((values.get("sample_arm", "shoulder_yaw") - 0.9).abs() < 1e-6);

        // Deny path: structured denial, no mutation.
        let (reply_tx, reply_rx) = std::sync::mpsc::channel();
        let request = engineer_agent::ToolRequest {
            call: engineer_agent::ToolCall {
                id: "p2".to_string(),
                name: "robot.set_joint".to_string(),
                arguments: serde_json::json!({
                    "robot": "sample_arm", "joint": "shoulder_yaw", "value": -0.5,
                }),
            },
            reply: reply_tx,
        };
        let _ = crate::agent::prompt_or_execute_tool(
            request, &mut state, &mut values, &mut scene_robots, &mut selection,
            &mut run_state, &mut build_job, "ask",
        );
        crate::agent::resolve_pending_tool(
            &mut state, &mut values, &mut scene_robots, &mut selection,
            &mut run_state, &mut build_job, false,
        );
        let reply = reply_rx.try_recv().expect("denied tool replies");
        assert_eq!(reply["denied"], true, "{reply}");
        assert!((values.get("sample_arm", "shoulder_yaw") - 0.9).abs() < 1e-6);
    }

    #[test]
    fn the_sample_robot_is_bundled_and_findable() {
        let path = sample_robot_path().expect("sample_arm.urdf should exist in examples/");
        assert!(path.ends_with("sample_arm.urdf"));
    }

    #[test]
    fn playhead_wraps_at_the_end() {
        assert!((advance_time(1.8, 0.5, 2.0) - 0.3).abs() < 1e-9);
        assert_eq!(advance_time(0.0, 0.25, 2.0), 0.25);
        assert_eq!(advance_time(1.0, 0.5, 0.0), 0.0);
    }

    #[test]
    fn sampling_writes_interpolated_joint_values() {
        let mut timeline = engineer_core::Timeline::new();
        timeline.add(0.0, HashMap::from([("arm/j1".to_string(), 0.0)]));
        timeline.add(2.0, HashMap::from([("arm/j1".to_string(), 2.0)]));
        let mut values = JointValues::default();
        apply_timeline_sample(&timeline, 1.0, &mut values);
        assert_eq!(values.get("arm", "j1"), 1.0);
    }

    #[test]
    fn project_appearance_only_applies_with_the_override() {
        let mut state = AppState::default();
        // Application prefs: dark. Project: light.
        state.ui_prefs.mode = ThemeMode::Dark;
        state.project.appearance.mode = ThemeMode::Light;

        let tokens = effective_tokens(&state);
        assert!(tokens.background_primary.relative_luminance() < 0.1, "prefs dark wins by default");

        state.ui_prefs.use_project_appearance = true;
        let tokens = effective_tokens(&state);
        assert!(tokens.background_primary.relative_luminance() > 0.5, "project light wins with override");
    }

    #[test]
    fn toggling_the_override_on_writes_appearance_to_the_project() {
        // Regression: dialog opened with override off (editing_project=false),
        // user toggles it on and edits; Apply must write to the project —
        // the destination is the final checkbox state, not the snapshot.
        let mut state = AppState::default();
        state.ui_prefs.mode = ThemeMode::Dark;
        state.ui_prefs.accent_hex = "#3b82f6".to_string();
        state.project.appearance.mode = ThemeMode::Light;
        state.project.appearance.accent_hex = "#22c55e".to_string();

        let mut model = build_settings_model(&state);
        assert!(!model.editing_project);
        model.use_project_appearance = true;
        model.mode = ThemeMode::Light;
        model.accent_hex = "#ef4444".to_string();
        store_appearance_from_model(&mut state, &model);

        assert_eq!(state.project.appearance.accent_hex, "#ef4444");
        assert_eq!(state.project.appearance.mode, ThemeMode::Light);
        assert_eq!(state.ui_prefs.accent_hex, "#3b82f6", "app prefs untouched");
        assert!(state.dirty);
        // And effective tokens now read the project values just written.
        state.ui_prefs.use_project_appearance = true;
        assert_eq!(effective_tokens(&state).accent, Rgba::from_hex("#ef4444").unwrap());
    }

    #[test]
    fn toggling_the_override_off_writes_appearance_to_prefs() {
        let mut state = AppState::default();
        state.ui_prefs.use_project_appearance = true;
        state.ui_prefs.accent_hex = "#3b82f6".to_string();
        state.project.appearance.accent_hex = "#22c55e".to_string();

        let mut model = build_settings_model(&state);
        assert!(model.editing_project);
        assert_eq!(model.accent_hex, "#22c55e", "model starts from project values");
        model.use_project_appearance = false;
        model.accent_hex = "#06b6d4".to_string();
        store_appearance_from_model(&mut state, &model);

        assert_eq!(state.ui_prefs.accent_hex, "#06b6d4", "visible values preserved in prefs");
        assert_eq!(state.project.appearance.accent_hex, "#22c55e", "project untouched");
        assert!(!state.dirty);
    }

    #[test]
    fn absolutize_joins_relative_paths_without_double_prefixes() {
        let cwd = std::env::current_dir().unwrap();
        let rel = absolutize(Path::new("programs/cpp/build/demo"));
        assert!(rel.is_absolute());
        assert_eq!(rel, cwd.join("programs/cpp/build/demo"));

        let dotted = absolutize(Path::new("programs/cpp/../cpp/build/demo"));
        assert_eq!(dotted, cwd.join("programs/cpp/build/demo"));

        let abs = absolutize(&cwd.join("x/y"));
        assert_eq!(abs, cwd.join("x/y"));
    }

    #[test]
    fn ik_solve_moves_the_tool_to_the_target() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/robots/sample_6dof_arm.urdf");
        let mut state = AppState::default();
        import_urdf_into(&mut state, &path).expect("sample arm imports");
        let mut values = JointValues::default();
        values.seed_robot(&state.project.robots[0]);

        let start = current_link_position(&state, &values, "sample_6dof_arm", "tool_link")
            .expect("tool position");
        state.ik_target = (start + Vec3::new(0.3, 0.1, -0.2)).to_array();
        state.ik_enabled = true;

        let (converged, residual) = run_ik_solve(&mut state, &mut values).expect("solve runs");
        assert!(converged, "residual {residual}");
        assert!(residual < 1e-3);

        let end = current_link_position(&state, &values, "sample_6dof_arm", "tool_link").unwrap();
        let target = Vec3::from_array(state.ik_target);
        assert!((end - target).length() < 2e-3, "end {end} vs target {target}");
    }

    #[test]
    fn joint_edits_clamp_through_limits() {
        let mut state = AppState::default();
        let dir = std::env::temp_dir().join("engineer-clamp-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tiny.urdf");
        std::fs::write(
            &path,
            r#"<robot name="tiny">
  <link name="base"/><link name="tip"/>
  <joint name="j1" type="revolute">
    <parent link="base"/><child link="tip"/>
    <limit lower="-1" upper="1" effort="1" velocity="1"/>
  </joint>
</robot>"#,
        )
        .unwrap();
        import_urdf_into(&mut state, &path).unwrap();
        assert_eq!(clamp_joint_value(&state.project, "tiny/j1", 5.0), 1.0);
        assert_eq!(clamp_joint_value(&state.project, "tiny/j1", -5.0), -1.0);
        assert_eq!(clamp_joint_value(&state.project, "nope/j1", 5.0), 5.0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod runspawn_tests {
    use super::*;
    use std::process::Command as Cmd;

    /// Mimic exactly what start_run does: build an exe path relative to
    /// programs dir, absolutize it, absolutize cwd, spawn with that cwd.
    /// A relative exe with a relative cwd used to fail with ENOENT.
    #[test]
    fn start_run_spawns_with_absolute_paths() {
        let dir = std::env::temp_dir().join(format!(
            "eng-run-test-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        // Build a tiny "program" that prints nothing and exits 0.
        let exe = dir.join("prog");
        std::fs::write(&exe, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&exe, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let cwd = absolutize(&dir);
        let exe_abs = absolutize(&exe);
        assert!(exe_abs.is_absolute(), "exe must be absolute, got {exe_abs:?}");
        assert!(exe_abs.exists());
        assert!(cwd.is_absolute());
        let out = Cmd::new(&exe_abs).current_dir(&cwd).output().unwrap();
        assert!(out.status.success());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
