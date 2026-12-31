//! The application shell: menu bar, panels, status bar, viewport, toolbar.
//!
//! Panel order matters in egui: panels are added from the outside in and
//! `CentralPanel` last. Top → status (bottom edge) → console → sides →
//! central.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use egui::{
    CentralPanel, Color32, MenuBar, Panel, Pos2, Rect, Sense, TextureId, Ui,
};
use engineer_core::{Project, ThemeTokens};

use crate::layout::{BottomTab, DockPanelId, DockPosition, LayoutState, RightTab};
use crate::panels::console::LogLine;
use crate::panels::programs::{ProgramCommand, ProgramsView};
use crate::panels::agent::AgentView;
use crate::panels::{agent, console, explorer, programs, properties, timeline};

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
    OpenUrdf,
    OpenSettings,
    Quit,
}

/// One-shot viewport toolbar commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewportCommand {
    PresetIsometric,
    PresetTop,
    PresetFront,
    PresetRight,
    Fit,
    ToggleProjection,
    ToggleGrid,
    ToggleAxes,
}

impl ViewportCommand {
    pub fn preset(self) -> Option<usize> {
        match self {
            ViewportCommand::PresetIsometric => Some(0),
            ViewportCommand::PresetTop => Some(1),
            ViewportCommand::PresetFront => Some(2),
            ViewportCommand::PresetRight => Some(3),
            _ => None,
        }
    }
}

/// Read-only viewport state the toolbar needs to label its toggles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewportViewState {
    pub orthographic: bool,
    pub grid_visible: bool,
    pub axes_visible: bool,
    /// Opacity of floating viewport overlays (toolbar), 0.3..=1.0.
    pub overlay_opacity: f32,
}

impl Default for ViewportViewState {
    fn default() -> Self {
        Self {
            orthographic: false,
            grid_visible: true,
            axes_visible: true,
            overlay_opacity: 0.85,
        }
    }
}

/// Selection as the UI sees it (mirrors the scene's selection resource,
/// without depending on it).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectionView {
    pub robot: Option<String>,
    pub link: Option<String>,
    pub joint: Option<String>,
}

impl SelectionView {
    pub fn label(&self) -> String {
        if let Some(joint) = &self.joint {
            format!("joint {joint}")
        } else if let Some(link) = &self.link {
            format!("link {link}")
        } else if let Some(robot) = &self.robot {
            format!("robot {robot}")
        } else {
            String::new()
        }
    }
}

/// One-shot commands from the timeline panel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TimelineCommand {
    TogglePlay,
    Stop,
    Scrub(f64),
    AddKeyframe,
    RemoveKeyframe(f64),
    SetSpeed(f32),
}

/// Read-only timeline state for the timeline panel.
#[derive(Clone, Debug, PartialEq)]
pub struct TimelineView {
    pub time: f64,
    pub duration: f64,
    pub playing: bool,
    pub keyframe_times: Vec<f64>,
    pub speed: f32,
    pub has_robots: bool,
}

impl Default for TimelineView {
    fn default() -> Self {
        Self {
            time: 0.0,
            duration: 0.0,
            playing: false,
            keyframe_times: Vec::new(),
            speed: 1.0,
            has_robots: false,
        }
    }
}

/// One-shot commands from the IK section.
#[derive(Clone, Debug, PartialEq)]
pub enum IkCommand {
    SetEnabled(bool),
    SetLink(String),
    SetTarget([f32; 3]),
    Solve,
}

/// Read-only IK state for the properties panel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IkView {
    pub enabled: bool,
    pub robot: String,
    /// Link names of the IK robot to choose the target link from.
    pub links: Vec<String>,
    pub link: String,
    /// Target position in robot-local coordinates, metres.
    pub target: [f32; 3],
    pub residual: Option<f32>,
    pub converged: bool,
}

/// Status bar contents.
#[derive(Clone, Debug, Default)]
pub struct StatusInfo {
    pub object_count: usize,
    pub selection_label: String,
}

/// Everything the shell needs for one frame, borrowed.
pub struct ShellFrame<'a> {
    pub project: &'a Project,
    #[allow(dead_code)]
    pub tokens: &'a ThemeTokens,
    pub viewport_texture: Option<TextureId>,
    pub view_state: ViewportViewState,
    pub log_lines: &'a [LogLine],
    pub status: StatusInfo,
    pub selection: SelectionView,
    /// Joint values keyed `"{robot}/{joint}"`.
    pub joint_values: &'a HashMap<String, f32>,
    /// Joint keys whose sliders are locked.
    pub joint_locks: &'a HashSet<String>,
    pub timeline: TimelineView,
    pub ik: IkView,
    pub programs: ProgramsView,
    /// Controller files per robot: (robot name, program-relative paths).
    pub controllers: Vec<(String, Vec<String>)>,
    /// Internal AI agent transcript + running state.
    pub agent: AgentView,
}

/// Output from drawing the shell.
#[derive(Clone, Debug, Default)]
pub struct ShellOutput {
    pub menu: MenuAction,
    /// Logical-pixel rect of the viewport image this frame.
    pub viewport_rect: Option<Rect>,
    /// Left-drag delta (points, y down) for orbiting.
    pub orbit_delta: egui::Vec2,
    /// Middle/right/Shift-drag delta (points, y down) for panning.
    pub pan_delta: egui::Vec2,
    /// Smooth scroll delta while hovered (positive = wheel up = zoom in).
    pub scroll_delta: f32,
    /// A clean click on the viewport, as normalised (0..1) coordinates.
    pub viewport_click: Option<egui::Vec2>,
    pub viewport_command: Option<ViewportCommand>,
    /// Selection requested from Scene Explorer.
    pub selection_request: Option<SelectionView>,
    /// (joint key, new value) from a joint slider.
    pub joint_edit: Option<(String, f32)>,
    /// Joint key whose lock toggles.
    pub lock_toggle: Option<String>,
    pub timeline_command: Option<TimelineCommand>,
    /// Alt+drag delta for moving the IK target gizmo on its view plane.
    pub alt_drag_delta: egui::Vec2,
    /// True on the frame an Alt+drag ends (solve-on-release trigger).
    pub alt_drag_ended: bool,
    pub ik_command: Option<IkCommand>,
    pub program_command: Option<ProgramCommand>,
    pub program_source_changed: bool,
    /// Open this file in a new editor tab.
    pub program_tab_open: Option<String>,
    /// Close this editor tab.
    pub program_tab_close: Option<String>,
    /// Activate this editor tab.
    pub program_tab_activate: Option<String>,
    /// Action requested from the Scene Explorer (robot/controller menus).
    pub explorer_action: Option<explorer::ExplorerAction>,
    /// Agent prompt submitted from the Agent panel.
    pub agent_send: Option<String>,
    /// Stop button pressed in the Agent panel.
    pub agent_stop: bool,
    /// Approve the pending tool call.
    pub agent_approve: bool,
    /// Deny the pending tool call.
    pub agent_deny: bool,
}

/// Mutable UI state that persists across frames.
#[derive(Clone, Debug, Default)]
pub struct UiState {
    pub layout: LayoutState,
    pub project_path: Option<PathBuf>,
    pub project_dirty: bool,
    /// Persistent Programs editor buffer + selected file name.
    pub program_source: String,
    pub program_selected: Option<String>,
    /// Open editor tabs (program-relative paths), in display order.
    pub program_tabs: Vec<String>,
    /// Agent panel input buffer.
    pub agent_input: String,
}

/// Draw the complete application shell on the given root Ui.
pub fn draw_shell(root_ui: &mut Ui, ui_state: &mut UiState, frame: ShellFrame<'_>) -> ShellOutput {
    let mut output = ShellOutput::default();
    let ShellFrame {
        project,
        tokens: _,
        viewport_texture,
        view_state,
        log_lines,
        status,
        selection,
        joint_values,
        joint_locks,
        timeline: timeline_view,
        programs: programs_view,
        ik: ik_view,
        controllers,
        agent: agent_view,
    } = frame;

    // Menu bar — top edge.
    Panel::top("menu_bar").show(root_ui, |ui| {
        output.menu = draw_menu_bar(ui, ui_state, project);
    });

    // Status bar — outermost bottom panel, so it sits on the window edge.
    Panel::bottom("status_bar")
        .exact_size(24.0)
        .show_separator_line(true)
        .show(root_ui, |ui| {
            draw_status_bar(ui, project, &status);
        });

    // Dockable panels. Each panel renders on its configured edge with a
    // header menu (Dock to… / Close). Order matters in egui: outermost
    // panels first (bottom/status), then sides, central last.
    if ui_state.layout.console_dock == DockPosition::Bottom && ui_state.layout.bottom_open {
        let inner = Panel::bottom("console_panel")
            .resizable(true)
            .default_size(ui_state.layout.bottom_height)
            .size_range(120.0..=600.0)
            .show(root_ui, |ui| {
                draw_dock_header(ui, DockPanelId::Console, "Console / Timeline", &mut ui_state.layout.console_dock, &DockPosition::Bottom, &mut ui_state.layout.bottom_open, |ui| {
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut ui_state.layout.bottom_tab, BottomTab::Console, "Console");
                        ui.selectable_value(&mut ui_state.layout.bottom_tab, BottomTab::Timeline, "Timeline");
                    });
                });
                ui.separator();
                match ui_state.layout.bottom_tab {
                    BottomTab::Console => console::draw_console(ui, log_lines),
                    BottomTab::Timeline => {
                        if let Some(cmd) = timeline::draw_timeline(ui, &timeline_view) {
                            output.timeline_command = Some(cmd);
                        }
                    }
                }
            });
        ui_state.layout.bottom_height = inner.response.rect.height();
    }

    if ui_state.layout.explorer_dock == DockPosition::Bottom && ui_state.layout.left_open {
        let inner = Panel::bottom("explorer_panel")
            .resizable(true)
            .default_size(ui_state.layout.bottom_height)
            .size_range(140.0..=600.0)
            .show(root_ui, |ui| {
                draw_dock_header(ui, DockPanelId::Explorer, "Scene Explorer", &mut ui_state.layout.explorer_dock, &DockPosition::Bottom, &mut ui_state.layout.left_open, |_ui| {});
                ui.separator();
                let (picked, action) = explorer::draw_explorer(ui, project, &selection, &controllers, programs_view.selected.as_str());
                output.selection_request = picked;
                output.explorer_action = action;
            });
        ui_state.layout.bottom_height = inner.response.rect.height();
    }

    if ui_state.layout.properties_dock == DockPosition::Bottom && ui_state.layout.right_open {
        let inner = Panel::bottom("properties_panel")
            .resizable(true)
            .default_size(ui_state.layout.bottom_height)
            .size_range(140.0..=600.0)
            .show(root_ui, |ui| {
                draw_dock_header(ui, DockPanelId::Properties, "Properties", &mut ui_state.layout.properties_dock, &DockPosition::Bottom, &mut ui_state.layout.right_open, |ui| {
                    ui.selectable_value(&mut ui_state.layout.right_tab, RightTab::Properties, "Properties");
                });
                ui.separator();
                let props = properties::draw_properties(ui, project, &selection, joint_values, joint_locks, &ik_view);
                output.joint_edit = props.joint_edit;
                output.lock_toggle = props.lock_toggle;
                output.ik_command = props.ik_command;
            });
        ui_state.layout.bottom_height = inner.response.rect.height();
    }

    if ui_state.layout.programs_dock == DockPosition::Bottom && ui_state.layout.right_open {
        let inner = Panel::bottom("programs_panel")
            .resizable(true)
            .default_size(ui_state.layout.bottom_height)
            .size_range(180.0..=700.0)
            .show(root_ui, |ui| {
                draw_dock_header(ui, DockPanelId::Programs, "Programs", &mut ui_state.layout.programs_dock, &DockPosition::Bottom, &mut ui_state.layout.right_open, |ui| {
                    ui.selectable_value(&mut ui_state.layout.right_tab, RightTab::Programs, "Programs");
                });
                ui.separator();
                let pout = programs::draw_programs(ui, &programs_view, &mut ui_state.program_source);
                output.program_command = pout.command;
                output.program_source_changed = pout.source_changed;
                output.program_tab_open = pout.open_tab;
                output.program_tab_close = pout.close_tab;
                output.program_tab_activate = pout.activate_tab;
            });
        ui_state.layout.bottom_height = inner.response.rect.height();
    }

    if ui_state.layout.agent_dock == DockPosition::Bottom && ui_state.layout.bottom_open {
        let inner = Panel::bottom("agent_panel")
            .resizable(true)
            .default_size(ui_state.layout.bottom_height)
            .size_range(160.0..=600.0)
            .show(root_ui, |ui| {
                draw_dock_header(ui, DockPanelId::Agent, "Agent", &mut ui_state.layout.agent_dock, &DockPosition::Bottom, &mut ui_state.layout.bottom_open, |ui| {
                    ui.selectable_value(&mut ui_state.layout.right_tab, RightTab::Agent, "Agent");
                });
                ui.separator();
                let aout = agent::draw_agent(ui, &agent_view, &mut ui_state.agent_input);
                output.agent_send = aout.send;
                output.agent_stop = aout.stop;
                output.agent_approve = aout.approve;
                output.agent_deny = aout.deny;
            });
        ui_state.layout.bottom_height = inner.response.rect.height();
    }

    // Scene Explorer — left edge (unless docked elsewhere).
    if ui_state.layout.explorer_dock == DockPosition::Left && ui_state.layout.left_open {
        let inner = Panel::left("scene_explorer")
            .resizable(true)
            .default_size(ui_state.layout.left_width)
            .size_range(200.0..=600.0)
            .show(root_ui, |ui| {
                draw_dock_header(ui, DockPanelId::Explorer, "Scene Explorer", &mut ui_state.layout.explorer_dock, &DockPosition::Left, &mut ui_state.layout.left_open, |_ui| {});
                ui.separator();
                let (picked, action) = explorer::draw_explorer(
                    ui,
                    project,
                    &selection,
                    &controllers,
                    programs_view.selected.as_str(),
                );
                output.selection_request = picked;
                output.explorer_action = action;
            });
        ui_state.layout.left_width = inner.response.rect.width();
    }

    // Scene Explorer docked right (shares the edge as its own panel).
    if ui_state.layout.explorer_dock == DockPosition::Right && ui_state.layout.left_open {
        let inner = Panel::right("explorer_panel_right")
            .resizable(true)
            .default_size(ui_state.layout.right_width)
            .size_range(240.0..=700.0)
            .show(root_ui, |ui| {
                draw_dock_header(ui, DockPanelId::Explorer, "Scene Explorer", &mut ui_state.layout.explorer_dock, &DockPosition::Right, &mut ui_state.layout.left_open, |_ui| {});
                ui.separator();
                let (picked, action) = explorer::draw_explorer(
                    ui,
                    project,
                    &selection,
                    &controllers,
                    programs_view.selected.as_str(),
                );
                output.selection_request = picked;
                output.explorer_action = action;
            });
        ui_state.layout.right_width = inner.response.rect.width();
    }

    // Properties / Programs / Agent — right edge (unless docked elsewhere).
    // Shown as tabs when several share the right edge; each keeps its own
    // dock position in the header menu.
    let right_panels: Vec<RightTab> = [
        (RightTab::Properties, ui_state.layout.right_open && ui_state.layout.properties_dock == DockPosition::Right),
        (RightTab::Programs, ui_state.layout.right_open && ui_state.layout.programs_dock == DockPosition::Right),
        (RightTab::Agent, ui_state.layout.bottom_open && ui_state.layout.agent_dock == DockPosition::Right),
    ]
    .into_iter()
    .filter(|(_, visible)| *visible)
    .map(|(tab, _)| tab)
    .collect();
    if !right_panels.is_empty() {
        let shown_tab = if right_panels.contains(&ui_state.layout.right_tab) {
            ui_state.layout.right_tab
        } else {
            right_panels[0]
        };
        ui_state.layout.right_tab = shown_tab;
        let agent_on_right = ui_state.layout.agent_dock == DockPosition::Right && ui_state.layout.bottom_open;
        let inner = Panel::right("right_dock")
            .resizable(true)
            .default_size(ui_state.layout.right_width)
            .size_range(240.0..=700.0)
            .show(root_ui, |ui| {
                ui.horizontal(|ui| {
                    for tab in &right_panels {
                        let (label, panel) = match tab {
                            RightTab::Properties => ("Properties", DockPanelId::Properties),
                            RightTab::Programs => ("Programs", DockPanelId::Programs),
                            RightTab::Agent => ("Agent", DockPanelId::Agent),
                        };
                        // A small grip before each tab starts that panel's
                        // drag (the tab itself still selects on click).
                        draw_drag_handle(ui, panel);
                        ui.selectable_value(&mut ui_state.layout.right_tab, *tab, label);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let dock = match shown_tab {
                            RightTab::Properties => &mut ui_state.layout.properties_dock,
                            RightTab::Programs => &mut ui_state.layout.programs_dock,
                            RightTab::Agent => &mut ui_state.layout.agent_dock,
                        };
                        let open = match shown_tab {
                            RightTab::Agent => &mut ui_state.layout.bottom_open,
                            _ => &mut ui_state.layout.right_open,
                        };
                        draw_dock_menu(ui, dock, open, DockPosition::Right);
                    });
                });
                ui.separator();
                match shown_tab {
                    RightTab::Properties => {
                        let props = properties::draw_properties(
                            ui,
                            project,
                            &selection,
                            joint_values,
                            joint_locks,
                            &ik_view,
                        );
                        output.joint_edit = props.joint_edit;
                        output.lock_toggle = props.lock_toggle;
                        output.ik_command = props.ik_command;
                    }
                    RightTab::Programs => {
                        let pout = programs::draw_programs(
                            ui,
                            &programs_view,
                            &mut ui_state.program_source,
                        );
                        output.program_command = pout.command;
                        output.program_source_changed = pout.source_changed;
                        output.program_tab_open = pout.open_tab;
                        output.program_tab_close = pout.close_tab;
                        output.program_tab_activate = pout.activate_tab;
                    }
                    RightTab::Agent if agent_on_right => {
                        let aout = agent::draw_agent(ui, &agent_view, &mut ui_state.agent_input);
                        output.agent_send = aout.send;
                        output.agent_stop = aout.stop;
                        output.agent_approve = aout.approve;
                        output.agent_deny = aout.deny;
                    }
                    RightTab::Agent => {}
                }
            });
        ui_state.layout.right_width = inner.response.rect.width();
    }

    // Left-edge Agents (only when docked left, and not shown on the right).
    if ui_state.layout.agent_dock == DockPosition::Left && ui_state.layout.bottom_open {
        let inner = Panel::left("agent_panel_left")
            .resizable(true)
            .default_size(ui_state.layout.left_width)
            .size_range(240.0..=700.0)
            .show(root_ui, |ui| {
                draw_dock_header(ui, DockPanelId::Agent, "Agent", &mut ui_state.layout.agent_dock, &DockPosition::Left, &mut ui_state.layout.bottom_open, |ui| {
                    ui.selectable_value(&mut ui_state.layout.right_tab, RightTab::Agent, "Agent");
                });
                ui.separator();
                let aout = agent::draw_agent(ui, &agent_view, &mut ui_state.agent_input);
                output.agent_send = aout.send;
                output.agent_stop = aout.stop;
                output.agent_approve = aout.approve;
                output.agent_deny = aout.deny;
            });
        ui_state.layout.left_width = inner.response.rect.width();
    }

    // Properties/Programs docked left (rendered only when their dock is Left).
    if ui_state.layout.properties_dock == DockPosition::Left && ui_state.layout.right_open {
        let inner = Panel::left("properties_panel_left")
            .resizable(true)
            .default_size(ui_state.layout.left_width)
            .size_range(240.0..=700.0)
            .show(root_ui, |ui| {
                draw_dock_header(ui, DockPanelId::Properties, "Properties", &mut ui_state.layout.properties_dock, &DockPosition::Left, &mut ui_state.layout.right_open, |ui| {
                    ui.selectable_value(&mut ui_state.layout.right_tab, RightTab::Properties, "Properties");
                });
                ui.separator();
                let props = properties::draw_properties(ui, project, &selection, joint_values, joint_locks, &ik_view);
                output.joint_edit = props.joint_edit;
                output.lock_toggle = props.lock_toggle;
                output.ik_command = props.ik_command;
            });
        ui_state.layout.left_width = inner.response.rect.width();
    }

    if ui_state.layout.programs_dock == DockPosition::Left && ui_state.layout.right_open {
        let inner = Panel::left("programs_panel_left")
            .resizable(true)
            .default_size(ui_state.layout.left_width)
            .size_range(240.0..=700.0)
            .show(root_ui, |ui| {
                draw_dock_header(ui, DockPanelId::Programs, "Programs", &mut ui_state.layout.programs_dock, &DockPosition::Left, &mut ui_state.layout.right_open, |ui| {
                    ui.selectable_value(&mut ui_state.layout.right_tab, RightTab::Programs, "Programs");
                });
                ui.separator();
                let pout = programs::draw_programs(ui, &programs_view, &mut ui_state.program_source);
                output.program_command = pout.command;
                output.program_source_changed = pout.source_changed;
                output.program_tab_open = pout.open_tab;
                output.program_tab_close = pout.close_tab;
                output.program_tab_activate = pout.activate_tab;
            });
        ui_state.layout.left_width = inner.response.rect.width();
    }

    // Console docked right/left (only when its dock is not Bottom).
    if ui_state.layout.console_dock == DockPosition::Right && ui_state.layout.bottom_open {
        let inner = Panel::right("console_panel_right")
            .resizable(true)
            .default_size(ui_state.layout.right_width)
            .size_range(240.0..=700.0)
            .show(root_ui, |ui| {
                draw_dock_header(ui, DockPanelId::Console, "Console / Timeline", &mut ui_state.layout.console_dock, &DockPosition::Right, &mut ui_state.layout.bottom_open, |ui| {
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut ui_state.layout.bottom_tab, BottomTab::Console, "Console");
                        ui.selectable_value(&mut ui_state.layout.bottom_tab, BottomTab::Timeline, "Timeline");
                    });
                });
                ui.separator();
                match ui_state.layout.bottom_tab {
                    BottomTab::Console => console::draw_console(ui, log_lines),
                    BottomTab::Timeline => {
                        if let Some(cmd) = timeline::draw_timeline(ui, &timeline_view) {
                            output.timeline_command = Some(cmd);
                        }
                    }
                }
            });
        ui_state.layout.right_width = inner.response.rect.width();
    }

    if ui_state.layout.console_dock == DockPosition::Left && ui_state.layout.bottom_open {
        let inner = Panel::left("console_panel_left")
            .resizable(true)
            .default_size(ui_state.layout.left_width)
            .size_range(240.0..=700.0)
            .show(root_ui, |ui| {
                draw_dock_header(ui, DockPanelId::Console, "Console / Timeline", &mut ui_state.layout.console_dock, &DockPosition::Left, &mut ui_state.layout.bottom_open, |ui| {
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut ui_state.layout.bottom_tab, BottomTab::Console, "Console");
                        ui.selectable_value(&mut ui_state.layout.bottom_tab, BottomTab::Timeline, "Timeline");
                    });
                });
                ui.separator();
                match ui_state.layout.bottom_tab {
                    BottomTab::Console => console::draw_console(ui, log_lines),
                    BottomTab::Timeline => {
                        if let Some(cmd) = timeline::draw_timeline(ui, &timeline_view) {
                            output.timeline_command = Some(cmd);
                        }
                    }
                }
            });
        ui_state.layout.left_width = inner.response.rect.width();
    }

    // Central panel — the 3D viewport. Must be last.
    CentralPanel::default().show(root_ui, |ui| {
        draw_viewport(ui, viewport_texture, view_state, &mut output);
    });

    // While a panel is being dragged by its header, show translucent
    // drop strips on the three dockable edges and apply the drop.
    draw_dock_drop_strips(root_ui, &mut ui_state.layout);

    output
}

/// Drag payload carried by panel headers/tabs.
#[derive(Clone, Copy, Debug)]
struct PanelDrag {
    panel: DockPanelId,
}

/// One drop-strip edge while dragging.
fn draw_dock_drop_strips(root_ui: &mut Ui, layout: &mut LayoutState) {
    let Some(dragged) = egui::DragAndDrop::payload::<PanelDrag>(root_ui.ctx()).map(|p| p.panel)
    else {
        return;
    };
    let screen = root_ui.ctx().viewport_rect();
    let strip = 28.0;
    let pointer = root_ui.ctx().pointer_interact_pos();
    let released = root_ui.input(|i| i.pointer.any_released());

    let edges: [(Rect, DockPosition); 3] = [
        (
            Rect::from_min_size(screen.min, egui::vec2(strip, screen.height())),
            DockPosition::Left,
        ),
        (
            Rect::from_min_size(
                egui::pos2(screen.max.x - strip, screen.min.y),
                egui::vec2(strip, screen.height()),
            ),
            DockPosition::Right,
        ),
        (
            Rect::from_min_size(
                egui::pos2(screen.min.x, screen.max.y - strip),
                egui::vec2(screen.width(), strip),
            ),
            DockPosition::Bottom,
        ),
    ];

    let mut dropped: Option<DockPosition> = None;
    for (rect, pos) in edges {
        let hovered = pointer.map(|p| rect.contains(p)).unwrap_or(false);
        let mut fill = root_ui.visuals().selection.bg_fill;
        if !hovered {
            fill[3] = 70;
        }
        root_ui.painter().rect_filled(rect, egui::CornerRadius::ZERO, fill);
        // Edge labels so the drop targets read clearly.
        let label = pos.label();
        let text_pos = rect.center();
        root_ui.painter().text(
            text_pos,
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(12.0),
            root_ui.visuals().strong_text_color(),
        );
        if hovered && released {
            dropped = Some(pos);
        }
    }

    if let Some(pos) = dropped {
        layout.set_dock(dragged, pos);
        // Re-open the panel if it was closed (dragging implies intent).
        match dragged {
            DockPanelId::Explorer => layout.left_open = true,
            DockPanelId::Properties | DockPanelId::Programs => layout.right_open = true,
            DockPanelId::Agent | DockPanelId::Console => layout.bottom_open = true,
        }
    }
}

/// Header row for a docked panel: drag handle + title + tab strip
/// (left) and a dock menu (right). Dragging the handle (✥ glyph area)
/// by its header shows edge drop-strips; dropping docks the panel on
/// that edge. The menu remains as an alternative to dragging.
fn draw_dock_header(
    ui: &mut Ui,
    panel: DockPanelId,
    title: &str,
    dock: &mut DockPosition,
    _current: &DockPosition,
    open: &mut bool,
    tabs: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        draw_drag_handle(ui, panel);
        ui.strong(title);
        let tabs_scope = |ui: &mut Ui| tabs(ui);
        tabs_scope(ui);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            draw_dock_menu(ui, dock, open, *_current);
        });
    });
}

/// Small grip widget that starts a panel drag. Uses an explicit
/// `Sense::drag` rect (Labels have no drag sense, so
/// `dnd_set_drag_payload` on them never fires — the original bug).
fn draw_drag_handle(ui: &mut Ui, panel: DockPanelId) {
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(14.0, 16.0),
        egui::Sense::drag(),
    );
    // Grip dots.
    let painter = ui.painter();
    let color = ui.visuals().weak_text_color();
    for dx in [4.0f32, 10.0] {
        for dy in [4.0f32, 8.0, 12.0] {
            painter.circle_filled(rect.min + egui::vec2(dx, dy), 1.3, color);
        }
    }
    if response.drag_started() {
        egui::DragAndDrop::set_payload(ui.ctx(), PanelDrag { panel });
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
    if response.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
}

/// The "Dock to…" menu button (right-aligned in a panel header).
fn draw_dock_menu(ui: &mut Ui, dock: &mut DockPosition, open: &mut bool, current: DockPosition) {
    ui.menu_button("Dock", |ui| {
        for pos in DockPosition::ALL {
            let label = format!("Dock {}", pos.label());
            if ui.selectable_label(*dock == pos, label).clicked() {
                let _ = current;
                *dock = pos;
                ui.close();
            }
        }
        ui.separator();
        if ui.button("Close panel").clicked() {
            *open = false;
            ui.close();
        }
    });
}

/// Draw the viewport image, capture camera input, and float the toolbar.
fn draw_viewport(
    ui: &mut Ui,
    viewport_texture: Option<TextureId>,
    view_state: ViewportViewState,
    output: &mut ShellOutput,
) {
    let rect = ui.available_rect_before_wrap();
    let (allocated, response) = ui.allocate_exact_size(rect.size(), Sense::click_and_drag());
    output.viewport_rect = Some(allocated);

    match viewport_texture {
        Some(texture_id) => {
            let uv = Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0));
            ui.painter().image(texture_id, allocated, uv, Color32::WHITE);
        }
        None => {
            ui.vertical_centered(|ui| {
                ui.add_space(50.0);
                ui.heading("3D Viewport");
                ui.label("No viewport texture yet.");
            });
        }
    }

    if response.dragged() {
        let delta = response.drag_delta();
        let shift = ui.input(|i| i.modifiers.shift);
        let alt = ui.input(|i| i.modifiers.alt);
        let pan = shift
            || response.dragged_by(egui::PointerButton::Middle)
            || response.dragged_by(egui::PointerButton::Secondary);
        if alt {
            output.alt_drag_delta = delta;
        } else if pan {
            output.pan_delta = delta;
        } else {
            output.orbit_delta = delta;
        }
    }
    if response.drag_stopped() && ui.input(|i| i.modifiers.alt) {
        output.alt_drag_ended = true;
    }

    if response.hovered() {
        output.scroll_delta = ui.input(|i| i.smooth_scroll_delta.y);
    }

    if response.clicked() {
        if let Some(pos) = response.interact_pointer_pos() {
            let size = allocated.size();
            if size.x > 0.0 && size.y > 0.0 {
                output.viewport_click = Some(egui::vec2(
                    (pos.x - allocated.min.x) / size.x,
                    (pos.y - allocated.min.y) / size.y,
                ));
            }
        }
    }

    draw_viewport_toolbar(ui, allocated, view_state, output);
}

/// Floating toolbar pinned to the viewport's top-left corner.
fn draw_viewport_toolbar(
    ui: &mut Ui,
    viewport_rect: Rect,
    view_state: ViewportViewState,
    output: &mut ShellOutput,
) {
    egui::Area::new(egui::Id::new("viewport_toolbar"))
        .fixed_pos(viewport_rect.min + egui::vec2(8.0, 8.0))
        .show(ui.ctx(), |ui| {
            let panel = ui.visuals().panel_fill;
            let alpha = (255.0 * view_state.overlay_opacity.clamp(0.0, 1.0)) as u8;
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_unmultiplied(panel.r(), panel.g(), panel.b(), alpha))
                .corner_radius(egui::CornerRadius::same(4))
                .inner_margin(egui::Margin::same(4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                let mut cmd = |c: ViewportCommand, label: &str, ui: &mut Ui| {
                    if ui.small_button(label).clicked() {
                        output.viewport_command = Some(c);
                    }
                };
                cmd(ViewportCommand::PresetIsometric, "Iso", ui);
                cmd(ViewportCommand::PresetTop, "Top", ui);
                cmd(ViewportCommand::PresetFront, "Front", ui);
                cmd(ViewportCommand::PresetRight, "Right", ui);
                ui.separator();
                cmd(ViewportCommand::Fit, "Fit", ui);
                cmd(
                    ViewportCommand::ToggleProjection,
                    if view_state.orthographic { "Persp" } else { "Ortho" },
                    ui,
                );
                cmd(
                    ViewportCommand::ToggleGrid,
                    if view_state.grid_visible { "Grid On" } else { "Grid Off" },
                    ui,
                );
                cmd(
                    ViewportCommand::ToggleAxes,
                    if view_state.axes_visible { "Axes On" } else { "Axes Off" },
                    ui,
                );
                    });
                });
        });
}

/// Draw the menu bar.
pub fn draw_menu_bar(ui: &mut Ui, ui_state: &mut UiState, project: &Project) -> MenuAction {
    let mut action = MenuAction::None;

    MenuBar::new().ui(ui, |ui| {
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
            if ui.button("Open URDF…").clicked() {
                action = MenuAction::OpenUrdf;
                ui.close();
            }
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

        ui.menu_button("Edit", |ui| {
            if ui.button("Settings…").clicked() {
                action = MenuAction::OpenSettings;
                ui.close();
            }
        });

        ui.menu_button("View", |ui| {
            let mut left = ui_state.layout.left_open;
            if ui.checkbox(&mut left, "Scene Explorer").changed() {
                ui_state.layout.left_open = left;
            }
            let mut right = ui_state.layout.right_open;
            if ui.checkbox(&mut right, "Properties / Programs").changed() {
                ui_state.layout.right_open = right;
            }
            let mut bottom = ui_state.layout.bottom_open;
            if ui.checkbox(&mut bottom, "Console / Timeline / Agent").changed() {
                ui_state.layout.bottom_open = bottom;
            }
            ui.separator();
            if ui.button("Reset Layout").clicked() {
                action = MenuAction::ResetLayout;
                ui.close();
            }
        });

        ui.add_space(20.0);
        ui.label(&project.name);
        if ui_state.project_dirty {
            ui.weak("(unsaved changes)");
        }
    });

    action
}

/// Draw the status bar.
pub fn draw_status_bar(ui: &mut Ui, project: &Project, status: &StatusInfo) {
    ui.horizontal(|ui| {
        ui.label(format!("Project: {}", project.name));
        ui.separator();
        ui.label(format!("{} object{}", status.object_count, if status.object_count == 1 { "" } else { "s" }));
        ui.separator();
        if status.selection_label.is_empty() {
            ui.label("Nothing selected");
        } else {
            ui.label(format!("Selected: {}", status.selection_label));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.weak("Engineer 0.1.0");
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_commands_map_to_indices() {
        assert_eq!(ViewportCommand::PresetIsometric.preset(), Some(0));
        assert_eq!(ViewportCommand::PresetTop.preset(), Some(1));
        assert_eq!(ViewportCommand::PresetFront.preset(), Some(2));
        assert_eq!(ViewportCommand::PresetRight.preset(), Some(3));
        assert_eq!(ViewportCommand::Fit.preset(), None);
        assert_eq!(ViewportCommand::ToggleGrid.preset(), None);
    }

    #[test]
    fn default_view_state_shows_grid_and_axes_in_perspective() {
        let state = ViewportViewState::default();
        assert!(!state.orthographic);
        assert!(state.grid_visible && state.axes_visible);
    }

    #[test]
    fn selection_labels_name_the_kind() {
        assert_eq!(SelectionView::default().label(), "");
        let link = SelectionView { robot: Some("arm".into()), link: Some("tip".into()), joint: None };
        assert_eq!(link.label(), "link tip");
        let joint = SelectionView {
            robot: Some("arm".into()),
            link: Some("tip".into()),
            joint: Some("j1".into()),
        };
        assert_eq!(joint.label(), "joint j1");
    }
}
