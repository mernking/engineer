//! Engineer interface: egui shell, panels, and theme application.

pub mod layout;
pub mod panels;
pub mod shell;
pub mod theme;

pub use layout::LayoutState;
pub use shell::{draw_shell, draw_status_bar, draw_menu_bar, MenuAction, ShellOutput, UiState};
pub use theme::{apply_theme, to_color32};
pub use panels::settings::draw_settings;