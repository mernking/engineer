//! Programs panel — C++ robot programs: file list, code editor, build/run.
//!
//! The panel is a pure view over desktop-owned state: it reports commands
//! and source edits; building/running/saving happen in the desktop app.

use egui::{ScrollArea, Ui};

/// Read-only programs state for one frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProgramsView {
    pub files: Vec<String>,
    pub selected: String,
    pub build_status: String,
    pub running: bool,
}

/// Actions requested from the Programs panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProgramCommand {
    Open(String),
    Build,
    Run,
    Stop,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProgramsOutput {
    pub command: Option<ProgramCommand>,
    pub source_changed: bool,
}

/// Draw the Programs panel. `source` is the persistent editor buffer
/// (owned by `UiState`); the caller saves it when `source_changed`.
pub fn draw_programs(ui: &mut Ui, view: &ProgramsView, source: &mut String) -> ProgramsOutput {
    let mut output = ProgramsOutput::default();

    ui.vertical(|ui| {
        ui.heading("Programs (C++)");
        ui.separator();

        if view.files.is_empty() {
            ui.weak("No C++ programs yet. A demo program is created in programs/cpp on startup.");
        }
        for file in &view.files {
            if ui.selectable_label(view.selected == *file, file).clicked() {
                output.command = Some(ProgramCommand::Open(file.clone()));
            }
        }

        ui.separator();
        ScrollArea::vertical()
            .id_salt("program_editor_scroll")
            .auto_shrink([false, false])
            .max_height(320.0)
            .show(ui, |ui| {
                let response = ui.add(
                    egui::TextEdit::multiline(source)
                        .code_editor()
                        .desired_width(f32::INFINITY)
                        .desired_rows(12),
                );
                output.source_changed = response.changed();
            });

        ui.separator();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!view.running && !view.selected.is_empty(), egui::Button::new("Build"))
                .clicked()
            {
                output.command = Some(ProgramCommand::Build);
            }
            if ui
                .add_enabled(!view.running && !view.selected.is_empty(), egui::Button::new("Run"))
                .clicked()
            {
                output.command = Some(ProgramCommand::Run);
            }
            if ui
                .add_enabled(view.running, egui::Button::new("Stop"))
                .clicked()
            {
                output.command = Some(ProgramCommand::Stop);
            }
        });
        if view.running {
            ui.label("Running… (Stop to end)");
        } else if !view.build_status.is_empty() {
            ui.weak(&view.build_status);
        }
    });

    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_view_by_default() {
        let view = ProgramsView::default();
        assert!(view.files.is_empty());
        assert!(!view.running);
    }
}
