//! Console panel — shows application messages and logs.
//!
//! Severity is always icon + text, never colour alone (project rule 14).

use egui::{Color32, RichText, ScrollArea, Ui};

/// A single log line with severity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogLine {
    pub level: LogLevel,
    pub message: String,
}

impl LogLine {
    pub fn info(message: impl Into<String>) -> Self {
        Self { level: LogLevel::Info, message: message.into() }
    }

    pub fn warning(message: impl Into<String>) -> Self {
        Self { level: LogLevel::Warning, message: message.into() }
    }

    pub fn error(message: impl Into<String>) -> Self {
        Self { level: LogLevel::Error, message: message.into() }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LogLevel {
    #[default]
    Info,
    Warning,
    Error,
    Debug,
}

impl LogLevel {
    /// Short tag shown before every line.
    pub fn tag(self) -> &'static str {
        match self {
            LogLevel::Info => "INFO",
            LogLevel::Warning => "WARN",
            LogLevel::Error => "ERROR",
            LogLevel::Debug => "DEBUG",
        }
    }

    /// Colour from the active theme's semantic palette.
    fn color(self, visuals: &egui::Visuals) -> Color32 {
        match self {
            LogLevel::Info => visuals.selection.stroke.color,
            LogLevel::Warning => visuals.warn_fg_color,
            LogLevel::Error => visuals.error_fg_color,
            LogLevel::Debug => visuals.weak_text_color(),
        }
    }
}

/// Draw the Console panel with the given log lines.
pub fn draw_console(ui: &mut Ui, lines: &[LogLine]) {
    ScrollArea::vertical()
        .id_salt("console_scroll")
        .stick_to_bottom(true)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if lines.is_empty() {
                ui.label("No messages yet. Actions you take — opening files, saving, loading robots — will be reported here.");
                return;
            }
            let visuals = ui.visuals().clone();
            ui.vertical(|ui| {
                for line in lines {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(line.level.tag())
                                .color(line.level.color(&visuals))
                                .monospace(),
                        );
                        ui.label(&line.message);
                    });
                }
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_have_distinct_tags() {
        assert_eq!(LogLevel::Info.tag(), "INFO");
        assert_eq!(LogLevel::Warning.tag(), "WARN");
        assert_eq!(LogLevel::Error.tag(), "ERROR");
        assert_eq!(LogLevel::Debug.tag(), "DEBUG");
    }

    #[test]
    fn level_constructors_set_the_level() {
        assert_eq!(LogLine::info("a").level, LogLevel::Info);
        assert_eq!(LogLine::warning("b").level, LogLevel::Warning);
        assert_eq!(LogLine::error("c").level, LogLevel::Error);
        assert_eq!(LogLine::error("c").message, "c");
    }
}
