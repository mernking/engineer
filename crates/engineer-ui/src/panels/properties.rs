//! Properties panel - shows properties of the selected object.

use egui::{Ui, ScrollArea};
use engineer_core::Project;

/// Draw the Properties panel.
pub fn draw_properties(ui: &mut Ui, _project: &Project) {
    ScrollArea::vertical().show(ui, |ui| {
        ui.heading("Properties");
        ui.label("Select an object to view its properties.");
    });
}