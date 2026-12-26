//! Viewport colors, derived from the interface tokens so the 3D area and the
//! panels never drift apart.

use bevy::prelude::*;
use engineer_core::{Rgba, ThemeTokens};

/// Colors the 3D scene draws with.
///
/// This is the only bridge from design tokens into Bevy; `engineer-scene`
/// never depends on `engineer-ui` or on egui.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct SceneTheme {
    pub background: Color,
    pub grid_minor: Color,
    pub grid_major: Color,
    pub axis_x: Color,
    pub axis_y: Color,
    pub axis_z: Color,
    /// The user accent, for selection highlighting in the viewport.
    pub accent: Color,
}

impl Default for SceneTheme {
    fn default() -> Self {
        Self::from_tokens(&ThemeTokens::for_mode(
            engineer_core::ThemeMode::Dark,
            Rgba::rgb(0x3b, 0x82, 0xf6),
        ))
    }
}

impl SceneTheme {
    pub fn from_tokens(tokens: &ThemeTokens) -> Self {
        let background = tokens.background_primary;
        Self {
            // A touch darker than the panel background so the viewport reads
            // as a distinct surface without a border.
            background: to_color(background.darken(0.12)),
            grid_minor: to_color(tokens.border.with_alpha(0x55)),
            grid_major: to_color(tokens.border_strong.with_alpha(0xaa)),
            // Axis colors are engineering convention, not decoration: X red,
            // Y green, Z blue. They are adjusted for the theme so they stay
            // legible on both backgrounds.
            axis_x: to_color(tokens.error),
            axis_y: to_color(tokens.success),
            axis_z: to_color(tokens.accent),
            accent: to_color(tokens.accent),
        }
    }
}

/// Convert a core color into a Bevy color.
pub fn to_color(c: Rgba) -> Color {
    Color::srgba(
        c.r as f32 / 255.0,
        c.g as f32 / 255.0,
        c.b as f32 / 255.0,
        c.a as f32 / 255.0,
    )
}

/// What the viewport draws, independent of the theme.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ViewportSettings {
    pub grid_visible: bool,
    pub axes_visible: bool,
    /// Half-extent of the floor grid, in metres.
    pub grid_extent: u32,
    /// Every nth line is drawn as a major line.
    pub grid_major_every: u32,
    /// Multiplier for grid line alpha (0.2..=1.5).
    pub grid_alpha_scale: f32,
    /// Selection highlight strength (0..=1).
    pub selection_strength: f32,
    pub shadows_enabled: bool,
}

impl Default for ViewportSettings {
    fn default() -> Self {
        Self {
            grid_visible: true,
            axes_visible: true,
            grid_extent: 20,
            grid_major_every: 5,
            grid_alpha_scale: 1.0,
            selection_strength: 0.6,
            shadows_enabled: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_and_light_produce_different_backgrounds() {
        let dark = SceneTheme::from_tokens(&ThemeTokens::for_mode(
            engineer_core::ThemeMode::Dark,
            Rgba::rgb(0x3b, 0x82, 0xf6),
        ));
        let light = SceneTheme::from_tokens(&ThemeTokens::for_mode(
            engineer_core::ThemeMode::Light,
            Rgba::rgb(0x3b, 0x82, 0xf6),
        ));
        assert_ne!(dark.background, light.background);
    }

    #[test]
    fn the_accent_reaches_the_scene() {
        let blue = SceneTheme::from_tokens(&ThemeTokens::for_mode(
            engineer_core::ThemeMode::Dark,
            Rgba::rgb(0x3b, 0x82, 0xf6),
        ));
        let green = SceneTheme::from_tokens(&ThemeTokens::for_mode(
            engineer_core::ThemeMode::Dark,
            Rgba::rgb(0x22, 0xc5, 0x5e),
        ));
        assert_ne!(blue.axis_z, green.axis_z);
    }

    #[test]
    fn default_settings_show_grid_and_axes() {
        let s = ViewportSettings::default();
        assert!(s.grid_visible && s.axes_visible);
    }
}
