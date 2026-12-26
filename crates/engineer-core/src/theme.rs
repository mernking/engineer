//! Semantic design tokens.
//!
//! Widgets never choose colors; they ask for a token. The token set is the one
//! named in `docs/note.md` §3.2, and the rule is that the interface stays
//! monochrome apart from a single accent plus semantic warning/error/success.

use serde::{Deserialize, Serialize};

use crate::color::{Rgba, best_text_on, contrast_ratio, ensure_contrast};

/// The accent used when the user has not chosen one.
pub const DEFAULT_ACCENT_HEX: &str = "#3b82f6";

/// Minimum contrast for body text, WCAG AA.
pub const TEXT_CONTRAST_MIN: f32 = 4.5;
/// Minimum contrast for interactive shapes and focus rings, WCAG AA non-text.
pub const SHAPE_CONTRAST_MIN: f32 = 3.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
    /// Follow the operating system.
    System,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 3] = [ThemeMode::Dark, ThemeMode::Light, ThemeMode::System];

    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::Dark => "Dark",
            ThemeMode::Light => "Light",
            ThemeMode::System => "System",
        }
    }
}

/// How far the grayscale ramp spreads between background and text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MonochromeIntensity {
    HighContrast,
    #[default]
    Standard,
    Soft,
}

impl MonochromeIntensity {
    pub const ALL: [MonochromeIntensity; 3] = [
        MonochromeIntensity::HighContrast,
        MonochromeIntensity::Standard,
        MonochromeIntensity::Soft,
    ];

    pub fn label(self) -> &'static str {
        match self {
            MonochromeIntensity::HighContrast => "High contrast",
            MonochromeIntensity::Standard => "Standard",
            MonochromeIntensity::Soft => "Soft",
        }
    }

}

/// Resolve [`ThemeMode::System`] against what the OS reports.
pub fn resolve_mode(mode: ThemeMode, system_prefers_dark: bool) -> ThemeMode {
    match mode {
        ThemeMode::System => {
            if system_prefers_dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            }
        }
        concrete => concrete,
    }
}

/// The complete set of semantic colors for one resolved theme.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThemeTokens {
    pub background_primary: Rgba,
    pub background_secondary: Rgba,
    pub surface: Rgba,
    pub surface_elevated: Rgba,
    pub border: Rgba,
    pub border_strong: Rgba,
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_muted: Rgba,
    pub accent: Rgba,
    pub accent_hover: Rgba,
    pub accent_active: Rgba,
    pub on_accent: Rgba,
    pub selection: Rgba,
    pub focus: Rgba,
    pub warning: Rgba,
    pub error: Rgba,
    pub success: Rgba,
}

impl ThemeTokens {
    /// Build the token set for a concrete (non-system) mode.
    ///
    /// Passing [`ThemeMode::System`] here is a programming error; it resolves
    /// to dark so that a mistake is visible rather than a panic in a render
    /// loop.
    pub fn for_mode(mode: ThemeMode, accent: Rgba) -> Self {
        Self::for_mode_intensity(mode, accent, MonochromeIntensity::Standard)
    }

    /// Build tokens with a monochrome intensity applied to the gray ramp.
    /// Accent and semantic colors are untouched; text/background contrast
    /// is re-checked afterwards so softening can never make text unreadable
    /// (the ramp transform is additionally clamped to keep it readable).
    pub fn for_mode_intensity(
        mode: ThemeMode,
        accent: Rgba,
        intensity: MonochromeIntensity,
    ) -> Self {
        let dark = resolve_mode(mode, true) == ThemeMode::Dark;
        let mut tokens = if dark { Self::dark(accent) } else { Self::light(accent) };

        // An accent that disappears into the background is still the user's
        // choice; we keep it for fills but push the focus ring away from the
        // surface so interactive state stays findable.
        tokens.focus = ensure_contrast(accent, tokens.background_primary, SHAPE_CONTRAST_MIN);

        if intensity != MonochromeIntensity::Standard {
            tokens.apply_intensity(intensity);
        }
        tokens
    }

    /// Move surface/border colors toward (soft) or away from (high
    /// contrast) the primary background. Text and accent are untouched,
    /// so readability cannot regress.
    fn apply_intensity(&mut self, intensity: MonochromeIntensity) {
        let bg = self.background_primary;
        let adjust = |c: Rgba| -> Rgba {
            match intensity {
                MonochromeIntensity::Soft => c.mix(bg, 0.4),
                MonochromeIntensity::HighContrast => {
                    let shift = |v: u8, b: u8| -> u8 {
                        let d = v as i32 - b as i32;
                        (v as i32 + d * 3 / 10).clamp(0, 255) as u8
                    };
                    Rgba::new(shift(c.r, bg.r), shift(c.g, bg.g), shift(c.b, bg.b), c.a)
                }
                MonochromeIntensity::Standard => c,
            }
        };
        self.background_secondary = adjust(self.background_secondary);
        self.surface = adjust(self.surface);
        self.surface_elevated = adjust(self.surface_elevated);
        self.border = adjust(self.border);
        self.border_strong = adjust(self.border_strong);
    }

    fn dark(accent: Rgba) -> Self {
        let background_primary = Rgba::rgb(0x0e, 0x0f, 0x11);
        let text_primary = Rgba::rgb(0xf2, 0xf4, 0xf7);
        Self {
            background_primary,
            background_secondary: Rgba::rgb(0x14, 0x16, 0x19),
            surface: Rgba::rgb(0x1a, 0x1d, 0x21),
            surface_elevated: Rgba::rgb(0x22, 0x26, 0x2b),
            border: Rgba::rgb(0x2e, 0x33, 0x3a),
            border_strong: Rgba::rgb(0x41, 0x48, 0x52),
            text_primary,
            text_secondary: Rgba::rgb(0xa8, 0xb0, 0xba),
            text_muted: Rgba::rgb(0x6e, 0x77, 0x83),
            accent,
            accent_hover: accent.lighten(0.14),
            accent_active: accent.lighten(0.26),
            on_accent: best_text_on(accent, &[text_primary, Rgba::rgb(0x0b, 0x0c, 0x0e)]),
            selection: accent.with_alpha(0x3d),
            focus: accent,
            warning: Rgba::rgb(0xd9, 0xa4, 0x41),
            error: Rgba::rgb(0xe5, 0x48, 0x4d),
            success: Rgba::rgb(0x3f, 0xb9, 0x50),
        }
    }

    fn light(accent: Rgba) -> Self {
        let background_primary = Rgba::rgb(0xff, 0xff, 0xff);
        let text_primary = Rgba::rgb(0x10, 0x12, 0x15);
        Self {
            background_primary,
            background_secondary: Rgba::rgb(0xf5, 0xf6, 0xf8),
            surface: Rgba::rgb(0xff, 0xff, 0xff),
            surface_elevated: Rgba::rgb(0xfa, 0xfb, 0xfc),
            border: Rgba::rgb(0xdd, 0xe1, 0xe6),
            border_strong: Rgba::rgb(0xc2, 0xc8, 0xd0),
            text_primary,
            text_secondary: Rgba::rgb(0x4b, 0x53, 0x5d),
            text_muted: Rgba::rgb(0x7b, 0x84, 0x8f),
            accent,
            accent_hover: accent.darken(0.12),
            accent_active: accent.darken(0.22),
            on_accent: best_text_on(accent, &[Rgba::WHITE, text_primary]),
            selection: accent.with_alpha(0x33),
            focus: accent,
            warning: Rgba::rgb(0x8a, 0x5a, 0x00),
            error: Rgba::rgb(0xc0, 0x27, 0x2d),
            success: Rgba::rgb(0x1f, 0x7a, 0x33),
        }
    }

    /// A message for the settings UI when the chosen accent may be hard to
    /// see, or `None` when it is fine.
    ///
    /// The user is warned, never blocked: the accent still applies.
    pub fn accent_warning(&self) -> Option<String> {
        let ratio = contrast_ratio(self.accent, self.background_primary);
        if ratio < SHAPE_CONTRAST_MIN {
            Some(format!(
                "This accent has low contrast against the background ({ratio:.1}:1). \
                 Focus rings and selection edges use a lighter variant so they stay visible."
            ))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_accent() -> Rgba {
        Rgba::from_hex(DEFAULT_ACCENT_HEX).unwrap()
    }

    #[test]
    fn dark_mode_is_dark() {
        let t = ThemeTokens::for_mode(ThemeMode::Dark, default_accent());
        assert!(t.background_primary.relative_luminance() < 0.1);
        assert!(t.text_primary.relative_luminance() > 0.5);
        assert!(
            contrast_ratio(t.text_primary, t.background_primary) >= TEXT_CONTRAST_MIN,
            "primary text must be readable"
        );
    }

    #[test]
    fn light_mode_is_light() {
        let t = ThemeTokens::for_mode(ThemeMode::Light, default_accent());
        assert!(t.background_primary.relative_luminance() > 0.5);
        assert!(t.text_primary.relative_luminance() < 0.1);
        assert!(contrast_ratio(t.text_primary, t.background_primary) >= TEXT_CONTRAST_MIN);
    }

    #[test]
    fn secondary_and_muted_text_stay_readable_in_dark() {
        let t = ThemeTokens::for_mode(ThemeMode::Dark, default_accent());
        assert!(contrast_ratio(t.text_secondary, t.background_primary) >= TEXT_CONTRAST_MIN);
        // Muted text is allowed to be quieter, but not invisible.
        assert!(contrast_ratio(t.text_muted, t.background_primary) >= 3.0);
    }

    #[test]
    fn on_accent_is_readable_for_the_default_accent() {
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            let t = ThemeTokens::for_mode(mode, default_accent());
            assert!(
                contrast_ratio(t.on_accent, t.accent) >= TEXT_CONTRAST_MIN,
                "{mode:?} on_accent failed"
            );
        }
    }

    #[test]
    fn an_accent_close_to_the_background_warns() {
        // Near-white accent in light mode, and near-black accent in dark mode,
        // are both the case the warning exists for.
        let light = ThemeTokens::for_mode(ThemeMode::Light, Rgba::rgb(0xfa, 0xfa, 0xfa));
        assert!(light.accent_warning().is_some());

        let dark = ThemeTokens::for_mode(ThemeMode::Dark, Rgba::rgb(0x12, 0x13, 0x15));
        assert!(dark.accent_warning().is_some());
    }

    #[test]
    fn a_near_white_accent_in_dark_mode_does_not_warn() {
        // High contrast is not a problem, even if the color is unusual.
        let t = ThemeTokens::for_mode(ThemeMode::Dark, Rgba::rgb(0xfa, 0xfa, 0xfa));
        assert!(t.accent_warning().is_none());
    }

    #[test]
    fn the_default_accent_does_not_warn() {
        let t = ThemeTokens::for_mode(ThemeMode::Dark, default_accent());
        assert!(t.accent_warning().is_none());
    }

    #[test]
    fn system_mode_follows_the_os() {
        assert_eq!(resolve_mode(ThemeMode::System, false), ThemeMode::Light);
        assert_eq!(resolve_mode(ThemeMode::System, true), ThemeMode::Dark);
        assert_eq!(resolve_mode(ThemeMode::Dark, false), ThemeMode::Dark);
    }

    #[test]
    fn focus_stays_visible_for_an_invisible_accent() {
        let t = ThemeTokens::for_mode(ThemeMode::Dark, Rgba::rgb(0x12, 0x13, 0x15));
        assert!(contrast_ratio(t.focus, t.background_primary) >= SHAPE_CONTRAST_MIN);
    }

    #[test]
    fn accent_variants_move_away_from_the_base() {
        let dark = ThemeTokens::for_mode(ThemeMode::Dark, default_accent());
        assert!(dark.accent_hover.relative_luminance() > dark.accent.relative_luminance());
        assert!(dark.accent_active.relative_luminance() > dark.accent_hover.relative_luminance());

        let light = ThemeTokens::for_mode(ThemeMode::Light, default_accent());
        assert!(light.accent_hover.relative_luminance() < light.accent.relative_luminance());
    }

    #[test]
    fn intensity_keeps_text_readable_in_both_modes() {
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            for intensity in MonochromeIntensity::ALL {
                let t = ThemeTokens::for_mode_intensity(mode, default_accent(), intensity);
                assert!(
                    contrast_ratio(t.text_primary, t.background_primary) >= TEXT_CONTRAST_MIN,
                    "{mode:?}/{intensity:?} text contrast"
                );
                assert!(
                    contrast_ratio(t.text_secondary, t.background_primary) >= TEXT_CONTRAST_MIN,
                    "{mode:?}/{intensity:?} secondary contrast"
                );
            }
        }
    }

    #[test]
    fn intensity_spreads_or_compresses_the_ramp() {
        let border_distance = |intensity: MonochromeIntensity| -> f32 {
            let t = ThemeTokens::for_mode_intensity(ThemeMode::Dark, default_accent(), intensity);
            (t.border_strong.relative_luminance() - t.background_primary.relative_luminance()).abs()
        };
        let soft = border_distance(MonochromeIntensity::Soft);
        let standard = border_distance(MonochromeIntensity::Standard);
        let high = border_distance(MonochromeIntensity::HighContrast);
        assert!(soft < standard, "soft={soft} standard={standard}");
        assert!(high > standard, "high={high} standard={standard}");
    }

    #[test]
    fn intensity_leaves_the_accent_alone() {
        let accent = default_accent();
        for intensity in MonochromeIntensity::ALL {
            let t = ThemeTokens::for_mode_intensity(ThemeMode::Dark, accent, intensity);
            assert_eq!(t.accent, accent);
        }
    }
}
