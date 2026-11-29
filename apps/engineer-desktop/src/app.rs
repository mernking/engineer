//! The main Bevy application setup and systems.

use std::path::PathBuf;

use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPlugin, EguiPrimaryContextPass, egui};
use engineer_core::{Project, ThemeMode, ThemeTokens};
use engineer_scene::{ScenePlugin, ViewportTarget, spawn_scene_cameras};
use engineer_ui::{draw_shell, draw_settings as ui_draw_settings, LayoutState, UiState, MenuAction};

use crate::bridge::ViewportBridge;
use crate::persist::{load_layout, save_layout, load_project, save_project};

/// The main application state.
#[derive(Resource, Clone, Debug)]
pub struct AppState {
    pub project: Project,
    pub project_path: Option<PathBuf>,
    pub dirty: bool,
    pub tokens: ThemeTokens,
    pub ui_state: UiState,
    pub selection: Option<Selection>,
    pub settings_open: bool,
    pub console_log: Vec<LogLine>,
}

/// A log line for the console.
#[derive(Clone, Debug)]
pub struct LogLine {
    pub level: LogLevel,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Warning,
    Error,
}

/// What is currently selected in the viewport.
#[derive(Clone, Debug)]
pub enum Selection {
    None,
    Entity(Entity),
}

/// Plugin for the desktop application.
pub struct DesktopPlugin;

impl Plugin for DesktopPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AppState>()
            .add_plugins((
                EguiPlugin::default(),
                ScenePlugin,
            ))
            .add_systems(Startup, (setup, init_app_state))
            .add_systems(
                EguiPrimaryContextPass,
                (
                    ui_system,
                    handle_menu_actions,
                    handle_settings,
                ).chain(),
            )
            .add_systems(Update, (
                handle_file_operations,
                persist_layout_on_change,
            ));
    }
}

/// One-time setup for the application.
fn setup(mut commands: Commands) {
    // Spawn the two cameras and lights
    spawn_scene_cameras(&mut commands);
}

/// Initialize app state from persisted data.
fn init_app_state(
    mut commands: Commands,
    mut app_state: ResMut<AppState>,
    mut images: ResMut<Assets<bevy::image::Image>>,
) {
    app_state.ui_state.layout = load_layout();
    app_state.ui_state.layout = app_state.ui_state.layout.clone().clamp();
    
    // Create the viewport target
    let viewport_target = engineer_scene::viewport::ViewportTarget::new(&mut images, UVec2::new(1280, 720));
    commands.insert_resource(viewport_target);
    
    // Apply the theme
    app_state.tokens = ThemeTokens::for_mode(
        app_state.project.appearance.mode,
        engineer_core::Rgba::from_hex(&app_state.project.appearance.accent_hex).unwrap(),
    );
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
            selection: None,
            settings_open: false,
            console_log: vec![],
        }
    }
}

/// Main UI system - draws the application shell.
fn ui_system(
    mut contexts: EguiContexts,
    mut app_state: ResMut<AppState>,
    viewport_target: Res<ViewportTarget>,
    mut bridge: ViewportBridge,
) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    
    // Create root UI for panels
    let mut root_ui = egui::Ui::new(
        ctx.clone(),
        egui::Id::new("root"),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.viewport_rect()),
    );
    
    // Prepare viewport texture
    let viewport_size = viewport_target.size();
    let viewport_texture_id = bridge.prepare(viewport_size);
    
    // Apply theme
    engineer_ui::apply_theme(ctx, &app_state.tokens);
    
    // Draw the shell (panels, menu bar, etc.)
    let project = app_state.project.clone();
    let tokens = app_state.tokens;
    let output = draw_shell(&mut root_ui, &mut app_state.ui_state, &project, &tokens);
    
    // Handle menu actions
    match output.menu {
        MenuAction::NewProject => {
            app_state.project = engineer_core::Project::new_empty("Untitled");
            app_state.project_path = None;
            app_state.dirty = true;
        }
        MenuAction::OpenProject => {
            // Handled in handle_file_operations
        }
        MenuAction::SaveProject => {
            app_state.dirty = true; // Trigger save
        }
        MenuAction::SaveProjectAs => {
            // Handled in handle_file_operations
        }
        MenuAction::ResetLayout => {
            app_state.ui_state.layout = LayoutState::default().clamp();
        }
        MenuAction::LoadSampleRobot => {
            // TODO: Load sample robot in M15
        }
        MenuAction::Quit => {
            std::process::exit(0);
        }
        MenuAction::None => {}
    }
    
    app_state.settings_open = output.settings_open;
    
    // Draw the viewport texture in the central panel area
    draw_viewport(ctx, viewport_texture_id, viewport_size);
    
    // Draw settings window if open
    if app_state.settings_open {
        draw_settings(ctx, &mut app_state);
    }
}

/// Draw the viewport texture as an image in the central area.
fn draw_viewport(ctx: &egui::Context, texture_id: egui::TextureId, size: UVec2) {
    // Use a CentralPanel to show the viewport
    // We need to create a root UI first
    let mut root_ui = egui::Ui::new(
        ctx.clone(),
        egui::Id::new("viewport_overlay"),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.viewport_rect()),
    );
    
    egui::CentralPanel::default().show(&mut root_ui, |ui| {
        let rect = ui.available_rect_before_wrap();
        let image = egui::Image::new((texture_id, egui::vec2(rect.width(), rect.height())))
            .fit_to_exact_size(egui::vec2(rect.width(), rect.height()));
        ui.add(image);
    });
}

/// Draw the settings window.
fn draw_settings(ctx: &egui::Context, app_state: &mut AppState) {
    let mut mode = app_state.project.appearance.mode;
    let mut accent_hex = app_state.project.appearance.accent_hex.clone();
    let mut tokens = app_state.tokens;
    
    egui::Window::new("Settings")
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

/// Handle file operations (open, save, save as).
fn handle_file_operations(
    mut app_state: ResMut<AppState>,
    mut contexts: EguiContexts,
) {
    let Ok(_ctx) = contexts.ctx_mut() else {
        return;
    };
    
    // TODO: Implement file dialogs using rfd
    // For now, just log
    if app_state.dirty && app_state.project_path.is_some() {
        if let Err(e) = save_project(&app_state.project, app_state.project_path.as_ref().unwrap()) {
            app_state.console_log.push(LogLine {
                level: LogLevel::Error,
                message: format!("Failed to save project: {}", e),
            });
        } else {
            app_state.dirty = false;
            app_state.console_log.push(LogLine {
                level: LogLevel::Info,
                message: "Project saved".to_string(),
            });
        }
    }
}

/// Handle menu actions that need file dialogs.
fn handle_menu_actions(
    mut app_state: ResMut<AppState>,
    mut contexts: EguiContexts,
) {
    // File dialogs will be handled here
    let Ok(_ctx) = contexts.ctx_mut() else {
        return;
    };
}

/// Handle settings changes.
fn handle_settings(
    mut app_state: ResMut<AppState>,
) {
    // Settings are applied in draw_settings_window
}

/// Persist layout when it changes.
fn persist_layout_on_change(
    app_state: Res<AppState>,
) {
    // Save layout every frame for simplicity (could be optimized)
    save_layout(&app_state.ui_state.layout);
}