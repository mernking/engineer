//! Engineer interface: egui shell, panels, and theme application.

pub mod layout;
pub mod panels;
pub mod shell;
pub mod theme;

pub use layout::{
    AssistantPrefs, BottomTab, DockPanelId, DockPosition, DomainToggles, LayoutState, MujocoSettings,
    RenderingQuality, RightTab, UiDensity, UiPreferences,
};
pub use panels::programs::{ProgramCommand, ProgramsOutput, ProgramsView};
pub use panels::explorer::ExplorerAction;
pub use panels::agent::{AgentOutput, AgentView};
pub use panels::console::{LogLevel, LogLine};
pub use shell::{
    IkCommand, IkView, MenuAction, SelectionView, ShellFrame, ShellOutput, StatusInfo,
    TimelineCommand, TimelineView, UiState, ViewportCommand, ViewportViewState, draw_menu_bar,
    draw_shell, draw_status_bar,
};
pub use theme::{apply_theme, to_color32};
pub use panels::settings::{SettingsAction, SettingsModel, SettingsPage, draw_settings};