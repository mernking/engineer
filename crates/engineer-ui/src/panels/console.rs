//! Console panel - shows application messages and logs.

use egui::{Ui, ScrollArea};

/// A single log line with severity.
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
    Debug,
}

/// Draw the Console panel.
pub fn draw_console(ui: &mut Ui, _project: &engineer_core::Project) {
    ScrollArea::vertical()
        .stick_to_bottom(true)
        .show(ui, |ui| {
            ui.heading("Console");
            ui.separator();
            
            // In a real implementation, this would come from AppState
            // For now, show a placeholder
            ui.label("(console output will appear here)");
        });
}