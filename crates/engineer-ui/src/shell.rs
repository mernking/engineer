//! The application shell: menu bar, panels, status bar, and settings window.

use std::path::PathBuf;

use egui::{CentralPanel, MenuBar, Panel, Ui};
use engineer_core::{Project, ThemeTokens};

use crate::layout::LayoutState;
use crate::panels::{console, explorer, properties};

/// Actions that can come from the menu bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MenuAction {
    #[default]
    None,
    NewProject,
    OpenProject,
    SaveProject,
    SaveProjectAs,
    ResetLayout,
    LoadSampleRobot,
    Quit,
}

/// Output from drawing the shell.
#[derive(Clone, Debug, Default)]
pub struct ShellOutput {
    pub menu: MenuAction,
    pub settings_open: bool,
}

/// Mutable UI state that persists across frames.
#[derive(Clone, Debug, Default)]
pub struct UiState {
    pub layout: LayoutState,
    pub settings_open: bool,
    pub project_path: Option<PathBuf>,
    pub project_dirty: bool,
}

/// Draw the complete application shell on the given root Ui.
///
/// The root Ui should be created by the caller (e.g., in the bevy_egui system)
/// using `Ui::new(ctx.clone(), "root".into(), UiBuilder::new()...)`.
pub fn draw_shell(
    root_ui: &mut Ui,
    ui_state: &mut UiState,
    project: &Project,
    _tokens: &ThemeTokens,
) -> ShellOutput {
    let mut output = ShellOutput::default();

    // Menu bar - top panel
    Panel::top("menu_bar").show(root_ui, |ui| {
        output.menu = draw_menu_bar(ui, ui_state, project);
    });

    // Settings window (windows can be shown directly on context, but we'll use the root_ui approach)
    // Note: Windows are handled differently - they use ctx directly
    // For now, we'll skip the settings window here and handle it separately

    // Left panel - Scene Explorer
    if ui_state.layout.left_open {
        Panel::left("scene_explorer")
            .resizable(true)
            .default_size(ui_state.layout.left_width)
            .size_range(200.0..=600.0)
            .show(root_ui, |ui| {
                explorer::draw_explorer(ui, project);
                ui_state.layout.left_width = ui.available_width();
            });
    }

    // Right panel - Properties
    if ui_state.layout.right_open {
        Panel::right("properties")
            .resizable(true)
            .default_size(ui_state.layout.right_width)
            .size_range(240.0..=600.0)
            .show(root_ui, |ui| {
                properties::draw_properties(ui, project);
                ui_state.layout.right_width = ui.available_width();
            });
    }

    // Bottom panel - Console
    if ui_state.layout.bottom_open {
        Panel::bottom("console")
            .resizable(true)
            .default_size(ui_state.layout.bottom_height)
            .size_range(120.0..=500.0)
            .show(root_ui, |ui| {
                console::draw_console(ui, project);
                ui_state.layout.bottom_height = ui.available_height();
            });
    }

    // Central panel - Viewport (placeholder for now)
    CentralPanel::default().show(root_ui, |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(50.0);
            ui.heading("3D Viewport");
            ui.label("(Bevy viewport will appear here)");
        });
    });

    // Status bar - bottom panel (after console, but CentralPanel must be last!)
    // Note: In egui, CentralPanel must be added last. Status bar will be on top of CentralPanel
    // if we add it after. For now, we'll skip the status bar or add it as part of the bottom panel.
    
    output
}

/// Draw the menu bar.
pub fn draw_menu_bar(ui: &mut Ui, ui_state: &mut UiState, project: &Project) -> MenuAction {
    let mut action = MenuAction::None;
    
    MenuBar::new().ui(ui, |ui| {
        // File menu
        ui.menu_button("File", |ui| {
            if ui.button("New Project").clicked() {
                action = MenuAction::NewProject;
                ui.close();
            }
            if ui.button("Open Project…").clicked() {
                action = MenuAction::OpenProject;
                ui.close();
            }
            ui.separator();
            if ui.button("Save Project").clicked() {
                action = MenuAction::SaveProject;
                ui.close();
            }
            if ui.button("Save Project As…").clicked() {
                action = MenuAction::SaveProjectAs;
                ui.close();
            }
            ui.separator();
            if ui.button("Load Sample Robot").clicked() {
                action = MenuAction::LoadSampleRobot;
                ui.close();
            }
            ui.separator();
            if ui.button("Reset Layout").clicked() {
                action = MenuAction::ResetLayout;
                ui.close();
            }
            ui.separator();
            if ui.button("Quit").clicked() {
                action = MenuAction::Quit;
                ui.close();
            }
        });

        // Edit menu
        ui.menu_button("Edit", |ui| {
            if ui.button("Settings…").clicked() {
                ui_state.settings_open = true;
                ui.close();
            }
        });

        // View menu
        ui.menu_button("View", |ui| {
            if ui.button("Toggle Theme").clicked() {
                // Handled in settings window
                ui.close();
            }
        });

        // Project name
        ui.add_space(20.0);
        ui.label(&project.name);
        
        // Dirty indicator
        if ui_state.project_dirty {
            ui.colored_label(ui.visuals().warn_fg_color, "●");
        }
    });

    action
}

/// Draw the status bar.
pub fn draw_status_bar(ui: &mut Ui, project: &Project) {
    ui.horizontal(|ui| {
        ui.label(format!("Project: {}", project.name));
        ui.separator();
        ui.label(format!("Mode: {}", project.appearance.mode.label()));
        ui.separator();
        ui.label("Ready");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label("Engineer 0.1.0");
        });
    });
}