use serde::{Deserialize, Serialize};

/// Which tab the bottom panel shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BottomTab {
    #[default]
    Console,
    Timeline,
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
        }
    }
}

impl LayoutState {
    /// Default layout dimensions.
    pub const DEFAULT_LEFT_WIDTH: f32 = 280.0;
    pub const DEFAULT_RIGHT_WIDTH: f32 = 320.0;
    pub const DEFAULT_BOTTOM_HEIGHT: f32 = 200.0;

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
        };
        let json = serde_json::to_string(&state).unwrap();
        let back: LayoutState = serde_json::from_str(&json).unwrap();
        assert_eq!(state, back);
    }
}