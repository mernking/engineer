//! The main Bevy application setup and systems.

use std::path::PathBuf;

use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPlugin, EguiPrimaryContextPass, egui};
use engineer_core::{Project, ThemeMode, ThemeTokens};
use engineer_scene::{
    CameraPreset, OrbitCamera, ProjectionMode, ScenePlugin, SceneTheme, ViewportCamera,
    ViewportSettings, ViewportTarget, spawn_scene_cameras,
};
use engineer_ui::{
    LayoutState, LogLevel, LogLine, MenuAction, ShellFrame, StatusInfo, UiState, ViewportCommand,
    ViewportViewState, draw_settings as ui_draw_settings, draw_shell,
};

use crate::bridge::{init_viewport_image, physical_size};
use crate::persist::{load_layout, save_layout, save_project};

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
    /// Human-readable selection label for the status bar.
    pub selection_label: String,
    /// Set when a save needs a file dialog (M15 wires rfd).
    pub save_requested: bool,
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
            selection_label: String::new(),
            settings_open: false,
            console_log: vec![LogLine::info("Engineer started. Use File → Load Sample Robot after M15, or open a project.")],
            save_requested: false,
        }
    }
}

/// Plugin for the desktop application.
pub struct DesktopPlugin;

impl Plugin for DesktopPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AppState>()
            .add_plugins((EguiPlugin::default(), ScenePlugin))
            .insert_resource(ClearColor(Color::BLACK))
            .add_systems(
                Startup,
                (init_viewport_image, setup_cameras, init_app_state).chain(),
            )
            .add_systems(EguiPrimaryContextPass, ui_system)
            .add_systems(Update, (handle_file_operations, persist_layout_on_change));
    }
}

/// Spawn the window + viewport cameras once the viewport image exists.
fn setup_cameras(mut commands: Commands, target: Res<ViewportTarget>) {
    let handle = target
        .image()
        .cloned()
        .expect("viewport image created by init_viewport_image");
    spawn_scene_cameras(&mut commands, handle);
}

/// Initialize app state from persisted layout.
fn init_app_state(mut app_state: ResMut<AppState>) {
    app_state.ui_state.layout = load_layout().clamp();
    app_state.tokens = ThemeTokens::for_mode(
        app_state.project.appearance.mode,
        engineer_core::Rgba::from_hex(&app_state.project.appearance.accent_hex).unwrap(),
    );
}

/// Main UI system — draws the shell, applies its output, resizes the viewport.
#[allow(clippy::too_many_arguments)]
fn ui_system(
    mut contexts: EguiContexts,
    mut app_state: ResMut<AppState>,
    mut images: ResMut<Assets<bevy::image::Image>>,
    mut target: ResMut<ViewportTarget>,
    mut scene_theme: ResMut<SceneTheme>,
    mut viewport_settings: ResMut<ViewportSettings>,
    mut orbit_cameras: Query<&mut OrbitCamera, With<ViewportCamera>>,
    mut viewport_cameras: Query<&mut Camera, With<ViewportCamera>>,
    mut exit: bevy::ecs::message::MessageWriter<AppExit>,
) {
    // Texture id must be fetched before ctx_mut() (borrow rules in bevy_egui).
    let viewport_texture = target.image().and_then(|h| contexts.image_id(h));

    let Ok(ctx) = contexts.ctx_mut() else { return };

    let mut root_ui = egui::Ui::new(
        ctx.clone(),
        egui::Id::new("root"),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.viewport_rect()),
    );

    engineer_ui::apply_theme(ctx, &app_state.tokens);

    // Keep the 3D scene colours in step with the interface tokens.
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
    };

    let status = StatusInfo {
        object_count: 0,
        selection_label: app_state.selection_label.clone(),
    };
    let output = {
        let project = app_state.project.clone();
        let tokens = app_state.tokens;
        let log_lines = app_state.console_log.clone();
        let frame = ShellFrame {
            project: &project,
            tokens: &tokens,
            viewport_texture,
            view_state,
            log_lines: &log_lines,
            status,
        };
        draw_shell(&mut root_ui, &mut app_state.ui_state, frame)
    };

    // --- apply shell output ---------------------------------------------
    match output.menu {
        MenuAction::NewProject => {
            app_state.project = Project::new_empty("Untitled");
            app_state.project_path = None;
            app_state.dirty = true;
            app_state.selection_label.clear();
            app_state.log(LogLevel::Info, "New empty project created.");
        }
        MenuAction::OpenProject => app_state.log(LogLevel::Warning, "Open Project arrives with rfd dialogs in M15."),
        MenuAction::SaveProject => app_state.save_requested = true,
        MenuAction::SaveProjectAs => app_state.save_requested = true,
        MenuAction::ResetLayout => {
            app_state.ui_state.layout = LayoutState::default().clamp();
            app_state.log(LogLevel::Info, "Layout reset to defaults.");
        }
        MenuAction::LoadSampleRobot => app_state.log(LogLevel::Warning, "Sample robot arrives in M15."),
        MenuAction::Quit => {
            exit.write(AppExit::Success);
        }
        MenuAction::None => {}
    }
    app_state.settings_open = output.settings_open || app_state.settings_open;

    // Camera input from the viewport.
    if let Ok(mut orbit) = orbit_cameras.single_mut() {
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
            apply_viewport_command(&mut orbit, &mut viewport_settings, command);
        }
    }

    // Resize the render target to the panel (physical pixels).
    if let Some(rect) = output.viewport_rect {
        let physical = physical_size(Vec2::new(rect.width(), rect.height()), ctx.pixels_per_point());
        target.ensure_size(&mut images, physical);
    }

    if app_state.settings_open {
        draw_settings_window(ctx, &mut app_state);
    }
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

/// Draw the settings window.
fn draw_settings_window(ctx: &egui::Context, app_state: &mut AppState) {
    let mut mode = app_state.project.appearance.mode;
    let mut accent_hex = app_state.project.appearance.accent_hex.clone();
    let mut tokens = app_state.tokens;

    egui::Window::new("Settings")
        .id(egui::Id::new("settings_window"))
        .open(&mut app_state.settings_open)
        .resizable(false)
        .show(ctx, |ui| {
            if ui_draw_settings(ui, &mut tokens, &mut mode, &mut accent_hex) {
                app_state.tokens = tokens;
                app_state.project.appearance.mode = mode;
                app_state.project.appearance.accent_hex = accent_hex;
                app_state.dirty = true;
            }
        });
}

/// Save when requested and a path is known; dialog flow lands in M15.
fn handle_file_operations(mut app_state: ResMut<AppState>) {
    if !app_state.save_requested {
        return;
    }
    app_state.save_requested = false;
    let path = app_state.project_path.clone();
    match path {
        Some(path) => match save_project(&app_state.project, &path) {
            Ok(()) => {
                app_state.dirty = false;
                app_state.log(LogLevel::Info, format!("Saved project to {}", path.display()));
            }
            Err(e) => app_state.log(LogLevel::Error, format!("Could not save project: {e}")),
        },
        None => app_state.log(LogLevel::Warning, "Save As arrives with file dialogs in M15."),
    }
}

/// Persist layout only when it changed.
fn persist_layout_on_change(
    app_state: Res<AppState>,
    mut last_saved: Local<Option<LayoutState>>,
) {
    let layout = app_state.ui_state.layout.clone();
    if last_saved.as_ref() != Some(&layout) {
        save_layout(&layout);
        *last_saved = Some(layout);
    }
}
