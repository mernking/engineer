//! Scene Explorer panel - shows the hierarchy of the simulation world.

use egui::Ui;
use engineer_core::Project;

/// Draw the Scene Explorer panel.
pub fn draw_explorer(ui: &mut Ui, project: &Project) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.heading("World");
        
        ui.label(format!("Project: {}", project.name));
        ui.label(format!("Mode: {}", project.appearance.mode.label()));
        ui.separator();
        ui.label("(robots and objects will appear here after M15)");
    });
}