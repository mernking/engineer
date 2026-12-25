//! Engineer interface: egui shell, panels, and theme application.

pub mod layout;
pub mod panels;
pub mod shell;
pub mod theme;

pub use layout::{BottomTab, LayoutState};
pub use panels::console::{LogLevel, LogLine};
pub use shell::{
    IkCommand, IkView, MenuAction, SelectionView, ShellFrame, ShellOutput, StatusInfo,
    TimelineCommand, TimelineView, UiState, ViewportCommand, ViewportViewState, draw_menu_bar,
    draw_shell, draw_status_bar,
};
pub use theme::{apply_theme, to_color32};
pub use panels::settings::draw_settings;