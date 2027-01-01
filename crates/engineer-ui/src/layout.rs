use serde::{Deserialize, Serialize};

use engineer_core::{DEFAULT_ACCENT_HEX, MonochromeIntensity, Rgba, ThemeMode};

/// Which tab the right panel shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RightTab {
    #[default]
    Properties,
    Programs,
    Agent,
}

/// Which tab the bottom panel shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BottomTab {
    #[default]
    Console,
    Timeline,
}

/// Where a panel is docked (which window edge it clings to).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DockPosition {
    Left,
    #[default]
    Right,
    Bottom,
}

impl DockPosition {
    pub fn label(self) -> &'static str {
        match self {
            DockPosition::Left => "Left",
            DockPosition::Right => "Right",
            DockPosition::Bottom => "Bottom",
        }
    }

    pub const ALL: [DockPosition; 3] = [DockPosition::Left, DockPosition::Right, DockPosition::Bottom];
}

/// Identity of a dockable panel (drag payload + dock assignment).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DockPanelId {
    Explorer,
    Properties,
    Programs,
    Agent,
    Console,
}

impl DockPanelId {
    pub const ALL: [DockPanelId; 5] = [
        DockPanelId::Explorer,
        DockPanelId::Properties,
        DockPanelId::Programs,
        DockPanelId::Agent,
        DockPanelId::Console,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DockPanelId::Explorer => "Scene Explorer",
            DockPanelId::Properties => "Properties",
            DockPanelId::Programs => "Programs",
            DockPanelId::Agent => "Agent",
            DockPanelId::Console => "Console / Timeline",
        }
    }
}

/// Interface density: spacing and row height.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiDensity {
    Compact,
    #[default]
    Standard,
    Comfortable,
}

impl UiDensity {
    pub const ALL: [UiDensity; 3] = [UiDensity::Compact, UiDensity::Standard, UiDensity::Comfortable];

    pub fn label(self) -> &'static str {
        match self {
            UiDensity::Compact => "Compact",
            UiDensity::Standard => "Standard",
            UiDensity::Comfortable => "Comfortable",
        }
    }

    /// (item_spacing, button_padding, row height) in egui points.
    pub fn metrics(self) -> ((f32, f32), (f32, f32), f32) {
        match self {
            UiDensity::Compact => ((6.0, 3.0), (6.0, 2.0), 20.0),
            UiDensity::Standard => ((8.0, 4.0), (8.0, 3.0), 24.0),
            UiDensity::Comfortable => ((10.0, 6.0), (10.0, 5.0), 30.0),
        }
    }
}

/// Rendering quality preset for the viewport.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RenderingQuality {
    Low,
    #[default]
    Medium,
    High,
}

impl RenderingQuality {
    pub const ALL: [RenderingQuality; 3] = [
        RenderingQuality::Low,
        RenderingQuality::Medium,
        RenderingQuality::High,
    ];

    pub fn label(self) -> &'static str {
        match self {
            RenderingQuality::Low => "Low (no shadows)",
            RenderingQuality::Medium => "Medium",
            RenderingQuality::High => "High",
        }
    }

    pub fn shadows_enabled(self) -> bool {
        !matches!(self, RenderingQuality::Low)
    }
}

/// Per-domain enable switches. A disabled domain is not loaded or
/// stepped; tools report it as disabled (ROADMAP principle 7).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DomainToggles {
    #[serde(default = "default_true")]
    pub kinematics: bool,
    #[serde(default)]
    pub mujoco: bool,
    #[serde(default)]
    pub chrono: bool,
    #[serde(default)]
    pub coupling: bool,
    #[serde(default)]
    pub firmware: bool,
    #[serde(default)]
    pub electronics: bool,
    #[serde(default)]
    pub thermal: bool,
    #[serde(default)]
    pub wear: bool,
}

fn default_true() -> bool {
    true
}

impl Default for DomainToggles {
    fn default() -> Self {
        Self {
            kinematics: true,
            mujoco: false,
            chrono: false,
            coupling: false,
            firmware: false,
            electronics: false,
            thermal: false,
            wear: false,
        }
    }
}

impl DomainToggles {
    /// All domains on (for capable machines / testing).
    pub fn all_on() -> Self {
        Self {
            kinematics: true,
            mujoco: true,
            chrono: true,
            coupling: true,
            firmware: true,
            electronics: true,
            thermal: true,
            wear: true,
        }
    }
}

/// Application-level preferences, persisted in the config directory.
/// Project appearance (mode/accent/intensity) lives in the project and is
/// only used when `use_project_appearance` is explicitly on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiPreferences {
    #[serde(default)]
    pub mode: ThemeMode,
    #[serde(default = "default_accent_hex")]
    pub accent_hex: String,
    #[serde(default)]
    pub intensity: MonochromeIntensity,
    #[serde(default)]
    pub density: UiDensity,
    #[serde(default)]
    pub use_project_appearance: bool,
    #[serde(default = "default_grid_contrast")]
    pub grid_contrast: f32,
    #[serde(default = "default_selection_outline")]
    pub selection_outline: f32,
    #[serde(default = "default_overlay_opacity")]
    pub overlay_opacity: f32,
    #[serde(default)]
    pub rendering_quality: RenderingQuality,
    /// URDF material colors/finishes on links. Off by default: flat
    /// grayscale boxes (see `SceneRobots::textured` in engineer-scene).
    #[serde(default)]
    pub textured_materials: bool,
    #[serde(default)]
    pub domain_enabled: DomainToggles,
    /// MuJoCo solver settings (M23), only used while the domain is on.
    #[serde(default)]
    pub mujoco: MujocoSettings,
    /// Internal AI assistant configuration (M21). The API key lives
    /// only in app preferences (ui_prefs.json), never in projects.
    #[serde(default)]
    pub assistant: AssistantPrefs,
}

/// MuJoCo solver settings (Preferences > Physics > MuJoCo).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MujocoSettings {
    /// Fixed integration timestep (seconds).
    #[serde(default = "default_mujoco_timestep")]
    pub timestep: f32,
    /// Solver iterations per step (0 = engine default).
    #[serde(default)]
    pub iterations: u32,
}

fn default_mujoco_timestep() -> f32 {
    0.002
}

impl Default for MujocoSettings {
    fn default() -> Self {
        Self {
            timestep: default_mujoco_timestep(),
            iterations: 0,
        }
    }
}

/// AI assistant preferences (Preferences > Assistant).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AssistantPrefs {
    /// "openai" (OpenAI-compatible) or "anthropic".
    #[serde(default = "default_ai_provider")]
    pub provider: String,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub model: String,
    /// Plaintext on disk in ui_prefs.json — the UI warns about this.
    /// `ENGINEER_AI_API_KEY` env var overrides it when set.
    #[serde(default)]
    pub api_key: String,
    /// "ask" | "auto" | "full" permission mode.
    #[serde(default = "default_ai_permission")]
    pub permission: String,
}

fn default_ai_provider() -> String {
    "openai".to_string()
}

fn default_ai_permission() -> String {
    "ask".to_string()
}

impl Default for AssistantPrefs {
    fn default() -> Self {
        Self {
            provider: default_ai_provider(),
            base_url: String::new(),
            model: String::new(),
            api_key: String::new(),
            permission: default_ai_permission(),
        }
    }
}

fn default_accent_hex() -> String {
    DEFAULT_ACCENT_HEX.to_string()
}
fn default_grid_contrast() -> f32 {
    1.0
}
fn default_selection_outline() -> f32 {
    0.6
}
fn default_overlay_opacity() -> f32 {
    0.85
}

impl Default for UiPreferences {
    fn default() -> Self {
        Self {
            mode: ThemeMode::Dark,
            accent_hex: default_accent_hex(),
            intensity: MonochromeIntensity::Standard,
            density: UiDensity::Standard,
            use_project_appearance: false,
            grid_contrast: default_grid_contrast(),
            selection_outline: default_selection_outline(),
            overlay_opacity: default_overlay_opacity(),
            rendering_quality: RenderingQuality::Medium,
            textured_materials: false,
            domain_enabled: DomainToggles::default(),
            mujoco: MujocoSettings::default(),
            assistant: AssistantPrefs::default(),
        }
    }
}

impl UiPreferences {
    /// Clamp numeric ranges into sane bounds; repair an unparseable accent.
    pub fn clamp(mut self) -> Self {
        self.grid_contrast = self.grid_contrast.clamp(0.2, 1.5);
        self.selection_outline = self.selection_outline.clamp(0.0, 1.0);
        self.overlay_opacity = self.overlay_opacity.clamp(0.3, 1.0);
        if Rgba::from_hex(&self.accent_hex).is_err() {
            self.accent_hex = default_accent_hex();
        }
        self
    }
}

/// Persisted layout state for the application shell.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayoutState {
    /// Width of the left panel (Scene Explorer) in logical points.
    pub left_width: f32,
    /// Width of the right panel (Properties) in logical points.
    pub right_width: f32,
    /// Height of the bottom panel (Console/Timeline) in logical points.
    pub bottom_height: f32,
    /// Whether the left panel is open.
    pub left_open: bool,
    /// Whether the right panel is open.
    pub right_open: bool,
    /// Whether the bottom panel is open.
    pub bottom_open: bool,
    /// Active bottom-panel tab.
    #[serde(default)]
    pub bottom_tab: BottomTab,
    /// Active right-panel tab.
    #[serde(default)]
    pub right_tab: RightTab,
    /// Dock edge of the Scene Explorer panel.
    #[serde(default)]
    pub explorer_dock: DockPosition,
    /// Dock edge of the Properties panel.
    #[serde(default)]
    pub properties_dock: DockPosition,
    /// Dock edge of the Programs panel.
    #[serde(default)]
    pub programs_dock: DockPosition,
    /// Dock edge of the Agent panel.
    #[serde(default)]
    pub agent_dock: DockPosition,
    /// Dock edge of the Console/Timeline panel.
    #[serde(default)]
    pub console_dock: DockPosition,
}

impl Default for LayoutState {
    fn default() -> Self {
        Self {
            left_width: Self::DEFAULT_LEFT_WIDTH,
            right_width: Self::DEFAULT_RIGHT_WIDTH,
            bottom_height: Self::DEFAULT_BOTTOM_HEIGHT,
            left_open: true,
            right_open: true,
            bottom_open: true,
            bottom_tab: BottomTab::Console,
            right_tab: RightTab::Properties,
            explorer_dock: DockPosition::Left,
            properties_dock: DockPosition::Right,
            programs_dock: DockPosition::Right,
            agent_dock: DockPosition::Right,
            console_dock: DockPosition::Bottom,
        }
    }
}

impl LayoutState {
    /// Default layout dimensions.
    pub const DEFAULT_LEFT_WIDTH: f32 = 280.0;
    pub const DEFAULT_RIGHT_WIDTH: f32 = 320.0;
    pub const DEFAULT_BOTTOM_HEIGHT: f32 = 200.0;

    /// Current dock edge of a panel.
    pub fn dock_of(&self, panel: DockPanelId) -> DockPosition {
        match panel {
            DockPanelId::Explorer => self.explorer_dock,
            DockPanelId::Properties => self.properties_dock,
            DockPanelId::Programs => self.programs_dock,
            DockPanelId::Agent => self.agent_dock,
            DockPanelId::Console => self.console_dock,
        }
    }

    /// Move a panel to a dock edge.
    pub fn set_dock(&mut self, panel: DockPanelId, dock: DockPosition) {
        match panel {
            DockPanelId::Explorer => self.explorer_dock = dock,
            DockPanelId::Properties => self.properties_dock = dock,
            DockPanelId::Programs => self.programs_dock = dock,
            DockPanelId::Agent => self.agent_dock = dock,
            DockPanelId::Console => self.console_dock = dock,
        }
    }

    /// Clamp all dimensions to sensible bounds.
    pub fn clamp(mut self) -> Self {
        self.left_width = self.left_width.clamp(200.0, 600.0);
        self.right_width = self.right_width.clamp(240.0, 600.0);
        self.bottom_height = self.bottom_height.clamp(120.0, 500.0);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_clamped_is_sane() {
        let state = LayoutState::default().clamp();
        assert!(state.left_width >= 200.0);
        assert!(state.right_width >= 240.0);
        assert!(state.bottom_height >= 120.0);
        assert!(state.left_open && state.right_open && state.bottom_open);
    }

    #[test]
    fn layout_state_round_trips() {
        let state = LayoutState {
            left_width: 300.0,
            right_width: 350.0,
            bottom_height: 250.0,
            left_open: true,
            right_open: false,
            bottom_open: true,
            bottom_tab: BottomTab::Timeline,
            right_tab: RightTab::Programs,
            explorer_dock: DockPosition::Left,
            properties_dock: DockPosition::Bottom,
            programs_dock: DockPosition::Right,
            agent_dock: DockPosition::Right,
            console_dock: DockPosition::Bottom,
        };
        let json = serde_json::to_string(&state).unwrap();
        let back: LayoutState = serde_json::from_str(&json).unwrap();
        assert_eq!(state, back);
    }

    #[test]
    fn ui_preferences_round_trip_and_clamp() {
        let prefs = UiPreferences {
            density: UiDensity::Compact,
            grid_contrast: 99.0,
            selection_outline: -1.0,
            overlay_opacity: 4.0,
            accent_hex: "not-a-color".to_string(),
            ..UiPreferences::default()
        };
        let clamped = prefs.clone().clamp();
        assert_eq!(clamped.grid_contrast, 1.5);
        assert_eq!(clamped.selection_outline, 0.0);
        assert_eq!(clamped.overlay_opacity, 1.0);
        assert_eq!(clamped.accent_hex, DEFAULT_ACCENT_HEX);

        let json = serde_json::to_string(&clamped).unwrap();
        let back: UiPreferences = serde_json::from_str(&json).unwrap();
        assert_eq!(clamped, back);
    }

    #[test]
    fn dock_assignments_round_trip_and_map_per_panel() {
        let mut state = LayoutState::default();
        assert_eq!(state.dock_of(DockPanelId::Explorer), DockPosition::Left);
        assert_eq!(state.dock_of(DockPanelId::Agent), DockPosition::Right);
        assert_eq!(state.dock_of(DockPanelId::Console), DockPosition::Bottom);

        state.set_dock(DockPanelId::Agent, DockPosition::Bottom);
        state.set_dock(DockPanelId::Explorer, DockPosition::Right);
        assert_eq!(state.dock_of(DockPanelId::Agent), DockPosition::Bottom);
        assert_eq!(state.dock_of(DockPanelId::Explorer), DockPosition::Right);
        // Other panels untouched.
        assert_eq!(state.dock_of(DockPanelId::Properties), DockPosition::Right);

        let json = serde_json::to_string(&state).unwrap();
        let back: LayoutState = serde_json::from_str(&json).unwrap();
        assert_eq!(state, back);
    }

    #[test]
    fn density_metrics_increase_with_comfort() {
        let compact = UiDensity::Compact.metrics().2;
        let standard = UiDensity::Standard.metrics().2;
        let comfortable = UiDensity::Comfortable.metrics().2;
        assert!(compact < standard && standard < comfortable);
    }
}